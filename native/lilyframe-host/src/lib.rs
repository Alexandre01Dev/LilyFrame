//! What every LilyFrame host does around the core, once, for every host (LILYFRAME_PLAN.md §2: `desktop-light` and
//! `desktop-managed`): the page bundle and its precomputed CSS states, the core document built from it, Chromium's
//! scrolling, the scrollbar, text selection, form fields, the cursor, and a draw list in CSS's painting order.
//! FrogLight (Rust, no .NET) links it directly; the FrogEngine C# host can call the same logic through the C ABI in
//! `ffi` (`include/lilyframe_host.h`), becoming a thin layer over it.
#![deny(unsafe_op_in_unsafe_fn)]

// What this crate prints with `eprintln!`/`println!` (the diagnostic switches' lines) is also kept by the engine's
// black box (blackbox.rs): these shadow the std macros in every module below.
macro_rules! eprintln {
    ($($arg:tt)*) => { $crate::lf_eprintln!($($arg)*) };
}
macro_rules! println {
    ($($arg:tt)*) => { $crate::lf_println!($($arg)*) };
}

pub mod blackbox;
mod border_image;

pub mod app_window;
pub mod approvals;
pub mod bundle;
pub mod bytecode;
pub mod clusters;
pub mod marks;
mod cold;
pub mod core;
mod culled;
pub mod desktop;
pub mod decode;
mod date_picker;
mod editing;
mod dates;
pub mod document;
pub mod external;
pub mod failed;
pub mod family;
pub mod draw;
pub mod electron;
pub mod ffi;
pub mod field;
pub mod files;
pub mod froglet;
pub mod froglet_fetch;
pub mod frames;
#[cfg(feature = "inspector")]
pub mod inspect;
#[cfg(feature = "inspector")]
pub mod inspect_agent;
mod goes;
pub mod grants;
pub mod held;
#[cfg(test)]
mod held_tests;
#[cfg(test)]
mod sticky_tests;
pub mod images;
pub mod inflate;
mod in_view;
mod input;
pub mod json;
pub mod jsbridge;
pub mod keyboard;
pub mod composing;
pub mod language;
pub mod last_resort;
pub mod lead;
pub mod live;
mod mask;
pub mod media;
pub mod memory;
pub mod motion;
pub mod node;
pub mod number_map;
pub mod page;
pub mod paint;
pub mod paint_order;
pub mod pinch;
mod planes;
#[cfg(test)]
mod planes_tests;
pub mod plugins;
mod pointer_lock;
pub mod project;
pub mod pty;
pub mod raster;
pub mod record;
pub mod remembered;
pub mod rounded;
pub mod scripts;
pub mod scroll;
pub mod scrollbar;
mod snap;
pub mod selection;
pub mod session;
pub mod switches;
pub mod view_link;
pub mod view_pages;
pub mod shadow;
mod spelling;
mod slider;
pub mod style;
pub mod svg;
mod taps;
pub mod svg_motion;
mod svg_pointer;
mod text_stroke;
mod ticks;
#[cfg(test)]
mod test_host;
#[cfg(test)]
#[path = "../tests/support/arial.rs"]
mod test_arial;
mod text_at;
pub mod text_lines;
pub mod trace;
pub mod truetype;
pub mod video;
pub mod view;
/// The graphics device a program's engine lends to its pages' WebGL (`graphic_angle::Lender`).
#[cfg(all(windows, feature = "webgl"))]
pub mod webgl_device {
    pub use lilyframe_webgl::graphic::{Lender, is_lent, keep_stages, set_lender, stages};
}
mod web_name;
pub mod web_sites;

/// Font fallback by character (the compiler's): the host that loads the engine installs its `font_fallback_runs` here.
pub use lilyframe_compiler::fallback as font_fallback;
pub use lilyframe_compiler::html::{TopEnd, script_runs_first, top_of};
pub use lilyframe_compiler::site::late_fonts;
pub use lilyframe_compiler::prepared;
pub use lilyframe_compiler::site::full_path;
/// A page's files whose names are gone, read as the others are.
pub use lilyframe_compiler::held as held_files;
pub use lilyframe_compiler::cascade::kept;
/// prefers-color-scheme for every page the process compiles or restyles (FrogLight's --color-scheme).
pub use lilyframe_compiler::site::set_color_scheme;
/// prefers-reduced-motion for every page the process shows (FrogLight's --reduced-motion).
pub use lilyframe_compiler::motion_preference::{reduced_motion, set_reduced_motion};
/// Whether the pages opened are shown as with their scripts running (their noscripts, `@media (scripting)`).
pub use lilyframe_compiler::site::set_scripting;
/// The pixels a CSS pixel covers on the window's screen (2 on a Retina one), the page's zoom apart: what its lines'
/// heights are rounded to, what its `resolution` queries answer and the density its images are chosen for. Said before
/// the first page and at each frame; 1 until then.
pub fn set_screen_scale(scale: f64) {
    lilyframe_truetype::set_screen_scale(scale);
    lilyframe_ui::text::set_screen_scale(lilyframe_truetype::screen_scale());
    lilyframe_compiler::device::set_pixel_ratio(scale);
}
/// This thread measures for a page zoomed so much until the value is dropped (`Document::zoomed`): its lines' heights and
/// their baselines are rounded to the pixels its zoom gives it on the screen, as in a browser, which lays a zoomed page out
/// in them. (The screen's scale alone rounded them: at 110 % most lines were a pixel off Edge's.)
pub(crate) struct Zoomed(f64, f64);
impl Zoomed {
    pub(crate) fn new(zoom: f64) -> Zoomed {
        Zoomed(lilyframe_truetype::set_zoom(zoom), lilyframe_ui::text::set_zoom(zoom))
    }
}
impl Drop for Zoomed {
    fn drop(&mut self) {
        lilyframe_truetype::set_zoom(self.0);
        lilyframe_ui::text::set_zoom(self.1);
    }
}
/// Whether pages are styled dark (`set_color_scheme`, or the platform's scheme): the host evaluates media queries with it.
pub use lilyframe_compiler::site::platform_dark;
/// Populate the compiler's process-wide list while a renderer waits for its
/// window. This uses the same lookup as the first layout, without site faces.
pub fn prepare_platform_fonts() {
    let _ = lilyframe_compiler::site::platform_faces();
}

#[cfg(target_os = "macos")]
pub use lilyframe_compiler::var_instance::prepare_ui_font;

/// The device pages are shown on (platform, form factor, touch, safe area): what the host says, pages adapt to.
pub use lilyframe_compiler::device;
pub use text_at::{MenuAt, WordAt};
pub use input::{Pointer, PointerKind, keys, pinch_phase, scroll_phase};

use std::collections::HashMap;

/// A page read from its bundle, ready to show: the view and the bundle's images (kept packed until uploaded).
pub struct Opened {
    pub view: view::View,
    pub images: HashMap<String, bundle::BundleImage>,
    pub meta: HashMap<String, String>,
    pub viewport: (f64, f64),
    /// The page's scripts as QuickJS bytecode, for the JS bridge (`lfjs_load_bytecode`).
    pub scripts: Vec<bytecode::Bytecode>,
    /// The page's DOM for its scripts (`DOMS`), if any.
    pub dom: Option<scripts::Dom>,
    /// The page compiled in the process (`open_site`), compiled again as its scripts change it.
    pub live: Option<live::LiveSite>,
    /// The site's folder of a page compiled in the process (`open_site`, `open_app`): its raster images are read from it
    /// (`ImageStore::set_site`). None for a bundle's page, whose images it carries.
    pub site: Option<String>,
}

/// Reads a bundle and builds its page and document (not laid out yet: the first frame does).
pub fn open(path: &std::path::Path, options: Option<view::ViewOptions>) -> Result<Opened, String> {
    open_bundle(bundle::Bundle::read_file(path)?, options)
}

/// Compiles the page `page` of the static site in `folder` in the process (no .NET, no bundle file) for a window of
/// `width` by `height`, and builds it as `open` does; its scripts' changes compile it again.
pub fn open_site(folder: &str, page: &str, width: f64, height: f64, options: Option<view::ViewOptions>) -> Result<Opened, String> {
    let mut live = live::LiveSite::open(folder, page, width, height)?;
    trace::mark("page's document read");
    // The MathML assembly glyphs the page shares with its frames (security audit R1).
    let budget = lilyframe_compiler::compiler::MathBudget::new();
    let key = budget.key();
    live.share_math_budget(budget.clone(), key);
    let options = with_page_scrollbar(&live, width, height, options);
    // The page leaves its window's bar the room the bar's style takes (none for an overlay bar).
    live.set_gutters(&options.as_ref().map_or_else(scrollbar::ScrollbarStyle::platform, |o| o.scrollbar.clone()));
    let bundle = live.compile()?;
    trace::mark("page's bundle made");
    let mut opened = open_bundle(bundle, options)?;
    (opened.view.math_budget, opened.view.math_budget_key) = (budget, key);
    // (The document's title as its markup gives it, known before any script runs: the window's from its first frame.)
    opened.view.document_title = app_window::document_title_of(live.dom());
    opened.live = Some(live);
    opened.site = Some(folder.to_owned());
    Ok(opened)
}

/// The options a page opens with, its window's bar the one its code asks for (`app_window::scrollbar_of`) over the
/// host's, unless the options keep theirs (`page_scrollbar` off: the user chose one).
fn with_page_scrollbar(live: &live::LiveSite, width: f64, height: f64, options: Option<view::ViewOptions>) -> Option<view::ViewOptions> {
    if options.as_ref().is_some_and(|o| !o.page_scrollbar) {
        return options;
    }
    let media = app_window::viewport_media(width, height, lilyframe_compiler::site::platform_dark());
    match app_window::scrollbar_of(live.dom(), media) {
        Some(bar) => Some(view::ViewOptions { scrollbar: bar, ..options.unwrap_or_default() }),
        None => options,
    }
}

/// `open_site` for a site shown as an installed app (FrogLight's `--app`): its manifest's display mode, and with a
/// Window Controls Overlay (`display_override: ["window-controls-overlay"]`) the page compiled for the title bar area
/// the window's buttons leave (`env(titlebar-area-*)`) and `View::app_window` set, for the host to draw the buttons
/// and give the window its title bar regions. A page without a manifest opens as `open_site` opens it.
/// `overlay`: whether the host can give the window a title bar the page draws (the engine hit-tests it: FrogEngine's
/// window_set_title_regions on Windows); without, an app asking for the overlay is shown as a standalone one, its
/// window keeping the system's title bar.
pub fn open_app(folder: &str, page: &str, width: f64, height: f64, options: Option<view::ViewOptions>, overlay: bool) -> Result<Opened, String> {
    open_app_as(folder, page, width, height, options, overlay, |live| live.app_manifest().map(app_window::AppWindow::new))
}

/// `open_app` with the window the app asks for given by `app` (from the opened site: its manifest's for `open_app`; an
/// Electron window's, from its BrowserWindow's options, has no manifest).
pub fn open_app_as(
    folder: &str,
    page: &str,
    width: f64,
    height: f64,
    options: Option<view::ViewOptions>,
    overlay: bool,
    app: impl FnOnce(&live::LiveSite) -> Option<app_window::AppWindow>,
) -> Result<Opened, String> {
    let mut live = live::LiveSite::open(folder, page, width, height)?;
    trace::mark("page's document read");
    let app = app(&live).map(|mut app| {
        if !overlay {
            app.controls = None;
        }
        app
    });
    live.set_titlebar_area(app.as_ref().and_then(|a| a.titlebar_area()));
    let options = with_page_scrollbar(&live, width, height, options);
    // (As open_site: without it the first compilation kept the default 15 px beside every scrolling box under an
    // overlay bar, until something compiled the page again.)
    live.set_gutters(&options.as_ref().map_or_else(scrollbar::ScrollbarStyle::platform, |o| o.scrollbar.clone()));
    let bundle = live.compile()?;
    trace::mark("page's bundle made");
    let mut opened = open_bundle(bundle, options)?;
    if let Some(mut app) = app {
        app.theme_color = app_window::theme_color_of(live.dom(), app_window::viewport_media(width, height, lilyframe_compiler::site::platform_dark()));
        opened.view.app_window = Some(app);
    }
    opened.view.document_title = app_window::document_title_of(live.dom());
    opened.live = Some(live);
    opened.site = Some(folder.to_owned());
    Ok(opened)
}

/// Builds a bundle's page and document.
pub fn open_bundle(mut bundle: bundle::Bundle, options: Option<view::ViewOptions>) -> Result<Opened, String> {
    let compiled = bundle.live.is_none();
    let mut page = page::Page::from_bundle(&bundle)?.with_live(bundle.live.take());
    // Live pages choose per sequence in the compiler. A prebuilt page already owns its text nodes
    // and state indices, so a change of face is possible for a complete emoji run only.
    if compiled && let Some(file) = font_fallback::emoji_file() {
        for node in &mut page.nodes {
            if let Some(text) = &node.text
                && font_fallback::emoji_runs(text).is_some_and(|runs| runs.len() == 1 && runs[0] == (0..text.len()))
            {
                node.text_style.face = font_fallback::EMOJI_FACE.to_owned();
            }
        }
        bundle.faces.retain(|(face, _)| face != font_fallback::EMOJI_FACE);
        bundle.faces.push((font_fallback::EMOJI_FACE.to_owned(), file.to_owned()));
    }
    // The records and states read into the page: given back before the core builds its document (the load's peak).
    (bundle.nodes, bundle.deltas) = (Vec::new(), Vec::new());
    // The bundle's font files as it names them, but a share's or a device's: reading one would reach the network (and
    // hand it the user's credentials) as the page opens. A bundle chooses no file off this machine (N1, the video's
    // counter-check of 2026-11-25), as it chooses no root (`meta["site"]` is not one).
    // An absolute path on a local disk only, closed by default (files::local_font_file: not `\??\`, `\\?\`, `\\.\`, a
    // network drive's letter, a relative path either: the audit of cambria-collection's B4).
    let local = |f: &String| files::local_font_file(f);
    let default_file = bundle.faces.iter().find(|f| f.0.is_empty()).map(|f| f.1.clone()).filter(local).unwrap_or_default();
    let default_file = if default_file.is_empty() { "C:/Windows/Fonts/times.ttf".to_owned() } else { default_file };
    let faces: HashMap<String, String> = bundle.faces.iter().filter(|f| !f.0.is_empty() && local(&f.1)).cloned().collect();
    let fonts = document::FontFiles::new(default_file, faces);
    let doc = document::Document::new(fonts, page.nodes.len()).map_err(|e| e.0)?;
    let mut options = options.unwrap_or_default();
    if let Some(bar) = bundle.scrollbar.take() {
        options.scrollbar = bar;
    }
    if let Some(bg) = bundle.meta_rgba("selection.background") {
        options.selection.background = bg;
    }
    if let Some(text) = bundle.meta_rgba("selection.text") {
        options.selection.text = text;
    }
    if let Some(t) = bundle.meta.get("selection.trailing-whitespace") {
        options.selection.select_trailing_whitespace = t == "1";
    }
    let viewport = (bundle.meta_f64("viewport.width").unwrap_or(1100.0), bundle.meta_f64("viewport.height").unwrap_or(720.0));
    let mut view = view::View::new(page, doc, options);
    view.window_border = lilyframe_compiler::compiler::WindowBorder {
        active: bundle.meta_rgba("window.border"),
        inactive: bundle.meta_rgba("window.border.inactive"),
        radius: bundle.meta_f64("window.radius").map(|v| v as f32),
    };
    // A page compiled here that styles its window's bar: that look for the window's bar only (the gutters its scripts'
    // compilations leave and its boxes' bars still start from the window's style, as Chromium's do from the platform's).
    if let Some((spec, gutter)) = bundle.page_scrollbar.take() {
        let look = view.options.scrollbar.styled(&spec, gutter);
        view.page_bar_style(look);
    }
    if let Some(dom) = &bundle.dom {
        view.origin = frames::origin_of(&dom.href);
        view.within = frames::shown_at(&dom.href).into_iter().collect();
    }
    if let Some(y) = bundle.meta_f64("scroll").filter(|&y| y > 0.0) {
        view.set_scroll_y(y as f32);
    }
    Ok(Opened {
        view,
        images: std::mem::take(&mut bundle.images),
        meta: std::mem::take(&mut bundle.meta),
        viewport,
        scripts: std::mem::take(&mut bundle.scripts),
        dom: bundle.dom.take(),
        live: None,
        site: None,
    })
}

/// The window's bar of a page compiled in the process, as its root styles it: until plan H4.5 the C# host wrote that
/// look into the bundle (SBAR, `LilyScrollbarStyle.FromPage`); without it scroll-color, scroll-webkit, scroll-thin and
/// tw2-ghostwind lost their bar's colours and shape (0.4 to 1.5 points against Edge on the corpus, 2026-12-01).
#[cfg(test)]
mod page_scrollbar_tests {
    use crate::scrollbar::{ScrollbarKind, ScrollbarStyle};
    use crate::view::ViewOptions;

    fn opened(tag: &str, css: &str) -> crate::Opened {
        let dir = std::env::temp_dir().join(format!("lf-page-bar-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let page = format!("<!doctype html><style>{css} body {{ margin: 0; height: 3000px; }}</style><body></body>");
        std::fs::write(dir.join("index.html"), page).unwrap();
        let options = ViewOptions { scrollbar: ScrollbarStyle::windows11(), ..ViewOptions::default() };
        let opened = crate::open_site(&dir.to_string_lossy(), "index.html", 400.0, 300.0, Some(options)).unwrap();
        std::fs::remove_dir_all(&dir).ok();
        opened
    }

    #[test]
    fn the_window_bar_takes_the_roots_scrollbar_color_and_the_window_style_stays() {
        let o = opened("color", "html { scrollbar-color: #d9480f #ffe8cc; }");
        let bar = &o.view.bar.style;
        assert_eq!((bar.thumb, bar.thumb_hover, bar.thumb_active, bar.track), (0xD948_0FFF, 0xD948_0FFF, 0xD948_0FFF, 0xFFE8_CCFF));
        assert_eq!((o.view.hbar.style.thumb, o.view.hbar.style.track), (0xD948_0FFF, 0xFFE8_CCFF));
        assert_eq!(bar.gutter, ScrollbarStyle::windows11().gutter, "the platform's shape");
        // The style the boxes' bars and the scripts' compilations start from is still the window's.
        assert_eq!(o.view.options.scrollbar, ScrollbarStyle::windows11());
        // A page that asks nothing: the window's look.
        assert_eq!(opened("plain", "").view.bar.style, ScrollbarStyle::windows11());
    }

    #[test]
    fn a_thin_root_thins_the_window_bar() {
        let o = opened("thin", "html { scrollbar-width: thin; }");
        assert_eq!((o.view.bar.style.gutter, o.view.bar.style.width), (10.0, 10.0));
        assert!(o.view.bar.style.thumb_width < ScrollbarStyle::windows11().thumb_width);
    }

    #[test]
    fn webkit_scrollbar_rules_make_the_window_bar_the_pages_own() {
        let o = opened("webkit", "::-webkit-scrollbar { width: 8px; } ::-webkit-scrollbar-thumb { background: #123456; } ::-webkit-scrollbar-track { background: #abcdef; }");
        let bar = &o.view.bar.style;
        assert_eq!(bar.kind, ScrollbarKind::Custom);
        assert_eq!((bar.gutter, bar.thumb, bar.track, bar.arrow_length), (8.0, 0x1234_56FF, 0xABCD_EFFF, 0.0));
    }

    #[test]
    fn a_root_without_scrollbars_keeps_the_window_look() {
        // scrollbar-width: none lays the page out without a gutter; the window's bar is left as it was.
        assert_eq!(opened("none", "html { scrollbar-width: none; }").view.bar.style, ScrollbarStyle::windows11());
    }
}
