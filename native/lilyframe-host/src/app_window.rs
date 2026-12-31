//! An app's window that draws its own title bar, as Edge shows an installed web app: the manifest's display mode and
//! its Window Controls Overlay (`display_override: ["window-controls-overlay"]`), the title bar area the window's
//! buttons leave to the page (CSS `env(titlebar-area-*)`, the JS bridge's `navigator.windowControlsOverlay`), the
//! page's draggable regions (CSS `app-region`) for the window to hit-test, and the window's three buttons drawn over
//! the page. Nothing here is VS Code's: any web app with such a manifest gets it, in FrogLight and (through these
//! calls) the C# host.

use crate::draw::{DrawList, Rect};
use crate::view::View;
use lilyframe_compiler::compiler::TitlebarArea;
use lilyframe_compiler::html::Dom;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

/// What a web app's manifest says of its window (Web App Manifest; Window Controls Overlay).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AppManifest {
    pub name: Option<String>,
    pub display: Option<String>,
    pub display_override: Vec<String>,
    /// `theme_color`, straight 0xRRGGBBAA: the title bar's colour until the page says another (`<meta name=theme-color>`).
    pub theme_color: Option<u32>,
    pub background_color: Option<u32>,
    /// `icons`: the images a window, a task bar or the Dock may show for the app (`ManifestIcon::for_window`).
    pub icons: Vec<ManifestIcon>,
    /// `layout_width` (LilyFrame's, not the Web App Manifest's): on a phone or a tablet, the app laid out at this desktop
    /// width in CSS px and shown scaled to the screen (the "desktop scaled" mode, docs/mobile.md); 200 to 10000, else None.
    pub layout_width: Option<f64>,
    /// `inspector` (LilyFrame's too): what opens the inspector in the app's window, `true` (its keys, F12 among them),
    /// `"program"` or `false` (docs/inspector.md, "An optional module"); None: not said, the host's own choice.
    pub inspector: Option<crate::json::Json>,
}

/// One of a manifest's `icons` (Web App Manifest, ImageResource: `src`, `sizes`, `type`, `purpose`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ManifestIcon {
    pub src: String,
    /// `sizes`' "WxH" words, as given; empty when it says none or only "any".
    pub sizes: Vec<(u32, u32)>,
    /// `sizes` says "any": a scalable image (an SVG).
    pub any_size: bool,
    /// `type`, lowercase: "image/png", or None when it says none.
    pub mime: Option<String>,
    /// `purpose`'s words, lowercase; empty means "any".
    pub purpose: Vec<String>,
    /// The site's file `src` names, relative to the manifest's folder (`manifest_of`; `files::inside_site`: nothing
    /// above the site, no other drive, share or web address). None when `parse` read it, or when `src` names no file of
    /// the site.
    pub file: Option<String>,
}

/// A side in `sizes` (HTML's "valid non-negative integer" with no leading zero, more than 0): None for anything else,
/// "+16" and "016" included.
fn size_number(text: &str) -> Option<u32> {
    if text.is_empty() || text.starts_with('0') || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

/// The most icons a manifest's list gives (the rest are not read).
pub const MAX_MANIFEST_ICONS: usize = 32;

impl ManifestIcon {
    /// Whether a window, a task bar or the Dock may show it as it is, as Chromium picks an installed app's icon: its
    /// purpose "any" (said or not: "maskable" is cut to a shape, "monochrome" is a tint), a PNG (its type "image/png", or
    /// none said and a `.png` file).
    pub fn for_window(&self) -> bool {
        let any = self.purpose.is_empty() || self.purpose.iter().any(|p| p == "any");
        let png = match &self.mime {
            Some(m) => m == "image/png",
            None => {
                let path = self.src.split(['?', '#']).next().unwrap_or("");
                path.len() > 4 && path.as_bytes()[path.len() - 4..].eq_ignore_ascii_case(b".png")
            }
        };
        any && png
    }

    fn parse(json: &crate::json::Json) -> Option<ManifestIcon> {
        let string = |key: &str| json.get(key).and_then(|v| v.str()).map(|s| s.trim().to_owned());
        let src = string("src").filter(|s| !s.is_empty())?;
        let (mut sizes, mut any_size) = (Vec::new(), false);
        for word in string("sizes").unwrap_or_default().split_ascii_whitespace() {
            if word.eq_ignore_ascii_case("any") {
                any_size = true;
            } else if let Some((w, h)) = word.split_once(['x', 'X'])
                && let (Some(w), Some(h)) = (size_number(w), size_number(h))
            {
                sizes.push((w, h));
            }
        }
        Some(ManifestIcon {
            src,
            sizes,
            any_size,
            mime: string("type").filter(|t| !t.is_empty()).map(|t| t.to_ascii_lowercase()),
            purpose: string("purpose").unwrap_or_default().split_ascii_whitespace().map(|p| p.to_ascii_lowercase()).collect(),
            file: None,
        })
    }
}

/// The display modes an app's window on a desktop has, in the order Chromium falls back through them.
const DESKTOP_MODES: [&str; 5] = ["borderless", "window-controls-overlay", "standalone", "minimal-ui", "browser"];
/// The mode of a window that is its page's whole: no title bar, no button of the system's nor of the host's (the web's
/// proposal of that name; there it asks the user first, here the app is one the user started).
const BORDERLESS: &str = "borderless";

impl AppManifest {
    /// The manifest's JSON; None when it is not an object.
    pub fn parse(text: &str) -> Option<AppManifest> {
        // A manifest is a flat object with a few short arrays and objects (icons, shortcuts): deeper is none.
        let json = crate::json::parse_limited(text.trim_start_matches('\u{feff}'), MAX_MANIFEST_DEPTH)?;
        let string = |key: &str| json.get(key).and_then(|v| v.str()).map(|s| s.trim().to_owned());
        let color = |key: &str| string(key).and_then(|s| lilyframe_compiler::compiler::parse_color(&s.to_ascii_lowercase()));
        if !matches!(json, crate::json::Json::Object(_)) {
            return None;
        }
        Some(AppManifest {
            name: string("name").or_else(|| string("short_name")).map(|n| window_title(&n)),
            display: string("display"),
            display_override: json
                .get("display_override")
                .map(|v| v.array().iter().filter_map(|m| m.str().map(|s| s.trim().to_owned())).collect())
                .unwrap_or_default(),
            theme_color: color("theme_color"),
            background_color: color("background_color"),
            icons: json
                .get("icons")
                .map(|v| v.array().iter().take(MAX_MANIFEST_ICONS).filter_map(ManifestIcon::parse).collect())
                .unwrap_or_default(),
            inspector: json.get("inspector").cloned(),
            layout_width: json.get("layout_width").and_then(|v| v.num()).filter(|w| w.is_finite() && (200.0..=10000.0).contains(w)),
        })
    }

    /// The display mode the app's window takes: the first of `display_override` a desktop window has, then `display`
    /// if it has it, else standalone (an installed app's window; `fullscreen` falls back to it on a desktop).
    pub fn display_mode(&self) -> &'static str {
        let known = |m: &str| DESKTOP_MODES.iter().copied().find(|d| *d == m);
        self.display_override
            .iter()
            .find_map(|m| known(m))
            .or_else(|| self.display.as_deref().and_then(known).filter(|m| *m != "window-controls-overlay" && *m != BORDERLESS))
            .unwrap_or("standalone")
    }

    /// Whether the app says it has a window of its own (`display`, `display_override`), a browser's tab apart: what makes
    /// a page a bundle is built from an application without `--app`.
    pub fn has_its_window(&self) -> bool {
        const MODES: [&str; 6] = ["fullscreen", "standalone", "minimal-ui", "window-controls-overlay", BORDERLESS, "browser"];
        self.display_override.iter().chain(&self.display).find(|m| MODES.contains(&m.as_str())).is_some_and(|m| m != "browser")
    }

    /// Whether the app asks for the whole screen on a phone or a tablet, as Chrome on Android's installed app does:
    /// the first of `display_override` a phone's window has (`fullscreen`, `standalone`, `minimal-ui`, `browser`) is
    /// `fullscreen`, else `display` is. The system bars are then hidden (`SystemBars::AllHidden`).
    pub fn fullscreen(&self) -> bool {
        const MOBILE_MODES: [&str; 4] = ["fullscreen", "standalone", "minimal-ui", "browser"];
        self.display_override
            .iter()
            .find(|m| MOBILE_MODES.contains(&m.as_str()))
            .or(self.display.as_ref())
            .is_some_and(|m| m == "fullscreen")
    }
}

/// The manifest a page links (`<link rel="manifest" href>`, the first), read from the page's folder `directory`: a file
/// of the site `root` only (`files::inside_site`: no `..` above it, no other drive, share or web address).
pub fn manifest_of(dom: &Dom, directory: &str, root: &str) -> Option<AppManifest> {
    let href = dom.descendants_and_self(0).into_iter().find_map(|e| {
        let e = &dom[e];
        let rel = e.attr("rel")?;
        (e.tag == "link" && rel.split_ascii_whitespace().any(|r| r.eq_ignore_ascii_case("manifest"))).then(|| e.attr("href")).flatten()
    })?;
    let href = href.trim();
    let file = if href.starts_with("file:") {
        crate::files::within_site(root, href)?
    } else if href.contains(':') || href.starts_with(['/', '\\']) {
        // A web address, another drive, the drive's root: not the site's.
        return None;
    } else {
        let relative = lilyframe_compiler::site::unescape(href.split(['?', '#']).next().unwrap_or(""));
        crate::files::inside_site(root, &format!("{directory}\\{relative}"))?
    };
    let mut manifest = AppManifest::parse(&read_small_file(&lilyframe_compiler::site::os_path(&file), MAX_MANIFEST_BYTES)?)?;
    let folder = file.rsplit_once(['\\', '/']).map_or(directory, |(folder, _)| folder);
    for icon in &mut manifest.icons {
        icon.file = icon_file(&icon.src, folder, root);
    }
    Some(manifest)
}

/// The site's file an icon's `src` names: relative to the manifest's folder `folder`, or to the site's root when it
/// starts with one `/` (a web app's "/icons/192.png"); never a web address, another drive or a share, and nothing
/// outside the site however it is written (`files::inside_site`).
fn icon_file(src: &str, folder: &str, root: &str) -> Option<String> {
    let src = src.trim();
    if src.starts_with("file:") {
        return crate::files::within_site(root, src);
    }
    if src.contains(':') || src.starts_with("//") || src.starts_with('\\') {
        return None;
    }
    let path = lilyframe_compiler::site::unescape(src.split(['?', '#']).next().unwrap_or(""));
    match path.strip_prefix('/') {
        Some(below_root) => crate::files::inside_site(root, &format!("{root}\\{below_root}")),
        None => crate::files::inside_site(root, &format!("{folder}\\{path}")),
    }
}

/// The largest manifest read, and how deep its JSON may nest.
pub const MAX_MANIFEST_BYTES: u64 = 64 * 1024;
pub const MAX_MANIFEST_DEPTH: u32 = 16;

/// A regular file's text when it is no larger than `max` bytes: never a folder, a device or a pipe (whose read could
/// block the host), never more than `max` bytes read.
fn read_small_file(path: &str, max: u64) -> Option<String> {
    use std::io::Read;
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() > max {
        return None;
    }
    let mut text = String::new();
    std::fs::File::open(path).ok()?.take(max).read_to_string(&mut text).ok()?;
    Some(text)
}

/// The page's theme colour, which Edge gives an installed app's title bar (its window controls overlay included) over
/// the manifest's, as Chromium's Document::UpdateThemeColorCache takes it: the first `<meta name="theme-color">` in
/// document order (the ones in the document: a removed one is not) whose `media` the window answers (none, or a list
/// that matches the viewport `media`: `prefers-color-scheme` with the system's scheme) and whose content is a colour.
/// Read again after each batch of the page's scripts (VS Code sets it from its theme, and dims it under a modal).
pub fn theme_color_of(dom: &Dom, media: lilyframe_compiler::cascade::Media) -> Option<u32> {
    let queries = lilyframe_compiler::cascade::Cascade::new(media, None);
    dom.descendants_and_self(0).into_iter().find_map(|id| {
        let e = &dom[id];
        if e.tag != "meta" || !e.attr("name")?.trim().eq_ignore_ascii_case("theme-color") {
            return None;
        }
        if e.attr("media").is_some_and(|m| queries.evaluate(m) != Some(true)) {
            return None;
        }
        lilyframe_compiler::compiler::parse_color(&e.attr("content")?.trim().to_ascii_lowercase())
    })
}

/// The window bar a page's code asks for: the first `<meta name="scrollbar" content="…">` in document order whose
/// `media` the window answers (as `theme_color_of`) and whose content names a look (`ScrollbarStyle::parse`: `none`,
/// `mobile`, `platform`, `chrome`, `win11`, `win10`, `macos`, `linux`, `custom`). None when the page asks for none:
/// the host's own (`ScrollbarStyle::platform`, no bar on a phone). Read as the page opens.
pub fn scrollbar_of(dom: &Dom, media: lilyframe_compiler::cascade::Media) -> Option<crate::scrollbar::ScrollbarStyle> {
    let queries = lilyframe_compiler::cascade::Cascade::new(media, None);
    dom.descendants_and_self(0).into_iter().find_map(|id| {
        let e = &dom[id];
        if e.tag != "meta" || !e.attr("name")?.trim().eq_ignore_ascii_case("scrollbar") {
            return None;
        }
        if e.attr("media").is_some_and(|m| queries.evaluate(m) != Some(true)) {
            return None;
        }
        crate::scrollbar::ScrollbarStyle::parse(e.attr("content")?.trim())
    })
}

/// The system bars a phone or a tablet keeps over an app's window (Android's status bar and navigation bar, the gesture
/// bar or the three buttons). A hidden bar comes back over the page for a moment when the user swipes from its edge,
/// as in Chrome's full screen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SystemBars {
    /// Both bars (the default).
    #[default]
    Shown,
    /// The navigation bar hidden, the status bar kept.
    NavigationHidden,
    /// Both hidden: the page has the whole screen (the cutout still keeps its inset).
    AllHidden,
}

impl SystemBars {
    /// `shown`, `navigation` (the navigation bar hidden) or `all` (both hidden; also `hidden`, `none`, `fullscreen`),
    /// ASCII case-insensitive; None for anything else.
    pub fn parse(text: &str) -> Option<SystemBars> {
        match text.trim().to_ascii_lowercase().as_str() {
            "shown" | "show" | "visible" => Some(SystemBars::Shown),
            "navigation" | "navigation-hidden" | "hide-navigation" => Some(SystemBars::NavigationHidden),
            "all" | "hidden" | "none" | "fullscreen" => Some(SystemBars::AllHidden),
            _ => None,
        }
    }

    /// The shell's number for it (FrogLight's `set_system_bars`): 0 shown, 1 the navigation bar hidden, 2 both hidden.
    pub fn code(self) -> i32 {
        self as i32
    }
}

/// The system bars a page's code asks for: the first `<meta name="system-bars" content="…">` in document order whose
/// `media` the window answers (as `theme_color_of`) and whose content names a mode (`SystemBars::parse`). None when the
/// page asks for none. Read as the page opens, at the window's size then.
pub fn system_bars_of(dom: &Dom, media: lilyframe_compiler::cascade::Media) -> Option<SystemBars> {
    let queries = lilyframe_compiler::cascade::Cascade::new(media, None);
    dom.descendants_and_self(0).into_iter().find_map(|id| {
        let e = &dom[id];
        if e.tag != "meta" || !e.attr("name")?.trim().eq_ignore_ascii_case("system-bars") {
            return None;
        }
        if e.attr("media").is_some_and(|m| queries.evaluate(m) != Some(true)) {
            return None;
        }
        SystemBars::parse(e.attr("content")?)
    })
}

/// What the page's first `<meta name="viewport" content="…">` asks, as Chrome on Android reads it
/// (`lilyframe_compiler::device::ViewportMeta`): `width=<n>` for its desktop layout shown scaled down on a phone or a
/// tablet, `viewport-fit=cover` to lay out under the system's bars. None when the page has none. Read as the page opens.
pub fn viewport_of(dom: &Dom) -> Option<lilyframe_compiler::device::ViewportMeta> {
    dom.descendants_and_self(0).into_iter().find_map(|id| {
        let e = &dom[id];
        if e.tag != "meta" || !e.attr("name")?.trim().eq_ignore_ascii_case("viewport") {
            return None;
        }
        Some(lilyframe_compiler::device::ViewportMeta::parse(e.attr("content").unwrap_or("")))
    })
}

/// The title a page's markup gives its document, as `document.title` reads it before any script runs: the text of the
/// first `<title>` in document order that is the document's own (not an SVG's, which describes a shape; a template's is
/// no part of it), made a window's title (`window_title`). None without one, or for one that says nothing. Read as the
/// page opens, so that its window is titled before its first frame.
pub fn document_title_of(dom: &Dom) -> Option<String> {
    let own = |mut id: usize| {
        while let Some(parent) = dom[id].parent {
            if dom[parent].tag == "svg" {
                return false;
            }
            id = parent;
        }
        true
    };
    let title = dom.descendants_and_self(0).into_iter().find(|&id| dom[id].tag == "title" && own(id))?;
    let text: String = dom[title].children.iter().filter_map(|&c| dom[c].text.as_deref()).collect();
    let title = window_title(&text);
    (!title.is_empty()).then_some(title)
}

/// What a page's `media` attributes are answered for in a viewport `width` by `height` CSS pixels: the colour scheme
/// `dark` (`site::platform_dark`, or the one the system just changed to), scripting on.
pub fn viewport_media(width: f64, height: f64, dark: bool) -> lilyframe_compiler::cascade::Media {
    lilyframe_compiler::cascade::Media { width, height, dark, scripting: true }
}

/// The longest window title a page may give (Chromium's kMaxTitleChars).
pub const MAX_TITLE_CHARS: usize = 4096;
/// The most regions a page's `app-region` boxes give the window (the engine keeps as many; the buttons are always kept).
pub const MAX_TITLE_REGIONS: usize = 512;

/// What a title loses: the characters a text shows nothing of, so that a name padded or split with them reads as
/// another. All of Unicode's Default_Ignorable_Code_Point (the bidirectional controls among them: an override that would
/// show "photo" U+202E "gpj.exe" as "photoexe.jpg"; zero width spaces, word joiners, invisible operators, BOM, soft
/// hyphen, Hangul fillers, variation selectors, tags, the deprecated format characters) and the other format characters
/// (Cf: Arabic and Syriac marks, interlinear annotation, Egyptian format controls), and the blank Braille pattern
/// U+2800, which shows as a space. The joiners U+200C and U+200D stay: Persian words and emoji sequences need them.
/// The JS bridge's windowTitle takes out the same.
pub fn title_ignorable(c: char) -> bool {
    if matches!(c, '\u{200C}' | '\u{200D}') {
        return false;
    }
    matches!(c as u32,
        // Default_Ignorable_Code_Point (Unicode 15.1, DerivedCoreProperties.txt).
        0x00AD | 0x034F | 0x061C | 0x115F..=0x1160 | 0x17B4..=0x17B5 | 0x180B..=0x180F | 0x200B..=0x200F
        | 0x202A..=0x202E | 0x2060..=0x206F | 0x3164 | 0xFE00..=0xFE0F | 0xFEFF | 0xFFA0 | 0xFFF0..=0xFFF8
        | 0x1BCA0..=0x1BCA3 | 0x1D173..=0x1D17A | 0xE0000..=0xE0FFF
        // Format characters (Cf) not in it.
        | 0x0600..=0x0605 | 0x06DD | 0x070F | 0x0890..=0x0891 | 0x08E2 | 0x110BD | 0x110CD | 0x13430..=0x1343F
        | 0xFFF9..=0xFFFB
        // The blank Braille pattern.
        | 0x2800)
}

/// A page's title as the system shows it in the window's title bar and the taskbar: its control characters (a new
/// line, a bell, C1 controls) as spaces, the bidirectional controls taken out (an override that would show
/// "photo" U+202E "gpj.exe" as "photoexe.jpg", isolates, embeddings, marks), spaces collapsed, at most
/// [`MAX_TITLE_CHARS`] characters: a page cannot spoof another application's name by direction or layout tricks.
pub fn window_title(raw: &str) -> String {
    let mut out = String::new();
    let mut space = false;
    for c in raw.chars() {
        if title_ignorable(c) {
            continue;
        }
        if c.is_control() || c.is_whitespace() {
            space = !out.is_empty();
            continue;
        }
        if space {
            out.push(' ');
            space = false;
        }
        out.push(c);
        if out.chars().count() >= MAX_TITLE_CHARS {
            break;
        }
    }
    out
}

/// The window's own buttons the host draws on an overlay, as Edge draws them on this platform, in CSS pixels: each
/// `button_width` wide and `height` tall (the title bar area's), on the right; on macOS the system's own buttons sit on
/// the left (the engine's `window_install_system_buttons`) and the host draws none.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Controls {
    pub button_width: f32,
    pub height: f32,
    /// The area the buttons take on the left (macOS) and on the right.
    pub left: f32,
    pub right: f32,
    /// Whether the host draws the buttons (not on macOS).
    pub drawn: bool,
}

impl Controls {
    /// This platform's. Windows: Edge 158's app window measured at 100 % (an Edge --app window, whose caption buttons are
    /// Chromium's as on an overlay): buttons 46 wide in a caption 31 tall, its top row under the system's 1 px border,
    /// their symbols 10 by 10 in rows 11 to 20, 18 from each button's left. macOS (not measured): the system's buttons.
    pub fn platform() -> Controls {
        if cfg!(target_os = "macos") {
            Controls { button_width: 0.0, height: 28.0, left: 72.0, right: 0.0, drawn: false }
        } else {
            Controls { button_width: 46.0, height: 31.0, left: 0.0, right: 3.0 * 46.0, drawn: true }
        }
    }

    pub fn titlebar_area(&self) -> TitlebarArea {
        TitlebarArea { x: self.left as f64, y: 0.0, right: self.right as f64, height: self.height as f64 }
    }
}

/// The buttons of [`AppWindow`] (as the engine's `window_set_title_regions` kinds).
pub const MINIMIZE: u8 = 2;
pub const MAXIMIZE: u8 = 3;
pub const CLOSE: u8 = 4;

// ---- What a borderless window's page asks of it. ----

/// Whether this program's window is borderless, and what its page asked of it: [`MINIMIZE`], [`MAXIMIZE`], [`CLOSE`], 0 nothing.
static BORDERLESS_WINDOW: AtomicBool = AtomicBool::new(false);
static ASKED: AtomicU8 = AtomicU8::new(0);

/// Whether this program was started as the application it shows (its own archive beside it, or a site's folder given with
/// `--app`), not to open an archive somebody sent.
static MAY_BE_BORDERLESS: AtomicBool = AtomicBool::new(false);

/// The user started this application itself: its window may be its page's whole. Said before its page is opened.
pub fn may_be_borderless() {
    MAY_BE_BORDERLESS.store(true, Ordering::Relaxed);
}

/// The host has made its window borderless: its page may ask from now on.
pub fn hears_its_page(on: bool) {
    BORDERLESS_WINDOW.store(on, Ordering::Relaxed);
}

/// Whether the page's own logic may open the inspector, and whether it asked to since the last time.
static OPENS_INSPECTOR: AtomicBool = AtomicBool::new(false);
static INSPECTOR_ASKED: Mutex<Option<InspectorAsked>> = Mutex::new(None);

/// What the page's own logic asks of the inspector.
#[derive(Clone, Debug, PartialEq)]
pub enum InspectorAsked {
    /// To be opened, or closed when it is open.
    Toggle,
    /// To be open, on the first element this selector matches.
    On(String),
}

/// `on`: this is an application whose manifest says `"inspector": true` (docs/inspector.md, "An optional module"): its page may
/// give the user a button beside F12. (Only an application's own native logic sends on `window`: a page of the web that is shown
/// in it, or in a view of its own, runs in another process, whose words go elsewhere.)
pub fn may_open_inspector(on: bool) {
    OPENS_INSPECTOR.store(on, Ordering::Relaxed);
}

/// What the page asked of it since the last time, the last word alone.
pub fn inspector_asked() -> Option<InspectorAsked> {
    INSPECTOR_ASKED.lock().unwrap_or_else(|e| e.into_inner()).take()
}

/// `inspector`, or `{"do":"inspector","select":"<selector>"}`.
fn of_the_inspector(what: &str) -> Option<InspectorAsked> {
    if what == "inspector" {
        return Some(InspectorAsked::Toggle);
    }
    let said = what.starts_with('{').then(|| crate::json::parse(what))??;
    if said.get("do")?.str()? != "inspector" {
        return None;
    }
    let selector = said.get("select").and_then(|s| s.str()).map(str::trim).filter(|s| !s.is_empty());
    Some(selector.map_or(InspectorAsked::Toggle, |s| InspectorAsked::On(s.to_owned())))
}

/// What the page's own logic sends on the channel `window`: `minimize`, `maximize` (and back), `close`, and `inspector`
/// (`may_open_inspector`). False where the window is not borderless (it has its buttons), and for any other word: the message goes
/// where the others go.
pub fn ask(what: &str) -> bool {
    if let Some(asked) = of_the_inspector(what) {
        let may = OPENS_INSPECTOR.load(Ordering::Relaxed);
        if may {
            *INSPECTOR_ASKED.lock().unwrap_or_else(|e| e.into_inner()) = Some(asked);
        }
        return may;
    }
    let kind = match what {
        "minimize" => MINIMIZE,
        "maximize" => MAXIMIZE,
        "close" => CLOSE,
        _ => return false,
    };
    let heard = BORDERLESS_WINDOW.load(Ordering::Relaxed);
    if heard {
        ASKED.store(kind, Ordering::Relaxed);
    }
    heard
}

/// What was asked since the last time, for the host to do.
pub fn asked() -> Option<u8> {
    Some(ASKED.swap(0, Ordering::Relaxed)).filter(|k| *k != 0)
}

/// A region of the window's title bar for the window to hit-test, in the window's CSS pixels: `kind` 0 a part the page
/// keeps inside a drag region, 1 a drag region, then [`MINIMIZE`], [`MAXIMIZE`], [`CLOSE`] (the engine's kinds).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TitleRegion {
    pub rect: Rect,
    pub kind: u8,
}

/// What an app's own code says of its window's title bar, over its manifest and its page: an Electron app's
/// BrowserWindow options (`titleBarStyle`, `titleBarOverlay`, `setWindowButtonVisibility`…, through FrogLight).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TitleBarOptions {
    /// The page sees the overlay (navigator.windowControlsOverlay visible, display-mode window-controls-overlay,
    /// env(titlebar-area-*)): Electron's `titleBarOverlay`. Else its page is in Chromium's browser display mode, beside
    /// the title bar it draws all the same (VS Code's desktop on macOS).
    pub page_overlay: bool,
    /// macOS: whether the system's buttons are in the window (none in a frameless one, or once hidden).
    pub system_buttons: bool,
    /// macOS: the height in points of the bar they are centred in; None, the page's tallest drag region's.
    pub buttons_bar: Option<f32>,
    /// The overlay's colour and its symbols' where the host draws its buttons (straight 0xRRGGBBAA), over the page's
    /// theme colour and the contrasting ink.
    pub color: Option<u32>,
    pub symbol_color: Option<u32>,
}

/// A CSS colour (`#rgb`, `rgb()`, a name…) as straight 0xRRGGBBAA, as a manifest's colours are read.
pub fn css_color(text: &str) -> Option<u32> {
    lilyframe_compiler::compiler::parse_color(&text.trim().to_ascii_lowercase())
}

/// An app's window: what its manifest asked, whether the page draws its title bar under an overlay, and the state the
/// buttons are drawn in.
#[derive(Clone, Debug, PartialEq)]
pub struct AppWindow {
    pub manifest: AppManifest,
    /// Some while the overlay is shown: the page draws the title bar beside these buttons.
    pub controls: Option<Controls>,
    /// What the app's code says of its title bar (an Electron window's), None for an installed web app's.
    pub options: Option<TitleBarOptions>,
    /// The page's theme colour (`theme_color_of`), over the manifest's.
    pub theme_color: Option<u32>,
    /// The button hovered and the one pressed (the engine's `window_title_button_state`), 0 for none.
    pub hovered: u8,
    pub pressed: u8,
    pub maximized: bool,
    /// The window has the focus (its buttons' symbols are dimmed when it has not, as Edge's).
    pub active: bool,
    /// The colour scheme the window follows, the system's (`site::platform_dark`, then each change `View::
    /// set_color_scheme` hears): the frame's colour while neither the page nor the manifest gives one.
    pub dark: bool,
}

/// The frame of an app's window without a theme colour, as Edge's follows the system's theme: Edge's light frame, and
/// the dark one of Windows' and Edge's dark title bars.
pub const LIGHT_FRAME: u32 = 0xFFFF_FFFF;
pub const DARK_FRAME: u32 = 0x2020_20FF;

impl AppWindow {
    /// The window an app's manifest asks for on this platform. (`borderless` only where the user started this very application
    /// ([`may_be_borderless`]): a window that shows nothing of the system's can pass for another's.)
    pub fn new(mut manifest: AppManifest) -> AppWindow {
        if !MAY_BE_BORDERLESS.load(Ordering::Relaxed) {
            manifest.display_override.retain(|mode| mode != BORDERLESS);
        }
        let borderless = manifest.display_mode() == BORDERLESS;
        let controls = match manifest.display_mode() {
            "window-controls-overlay" => Some(Controls::platform()),
            BORDERLESS => Some(Controls { button_width: 0.0, height: Controls::platform().height, left: 0.0, right: 0.0, drawn: false }),
            _ => None,
        };
        let options = borderless.then(TitleBarOptions::default);
        let dark = lilyframe_compiler::site::platform_dark();
        AppWindow { manifest, controls, options, theme_color: None, hovered: 0, pressed: 0, maximized: false, active: true, dark }
    }

    /// Whether the window is its page's whole, which draws its own buttons and asks for what they do ([`ask`]).
    pub fn borderless(&self) -> bool {
        self.controls.is_some() && self.manifest.display_mode() == BORDERLESS
    }

    /// Whether the page sees the overlay its window has (an Electron window's only with `titleBarOverlay`).
    fn page_sees_overlay(&self) -> bool {
        self.controls.is_some() && self.options.is_none_or(|o| o.page_overlay)
    }

    /// The display mode its page sees (`display-mode` media queries).
    pub fn display_mode(&self) -> &'static str {
        if self.borderless() {
            BORDERLESS
        } else if self.options.is_some() && !self.page_sees_overlay() {
            // (An Electron window's page: Chromium's browser mode, its title bar the page's all the same.)
            "browser"
        } else if self.controls.is_some() { "window-controls-overlay" } else if self.manifest.display_mode() == "window-controls-overlay" { "standalone" } else { self.manifest.display_mode() }
    }

    /// The title bar area for the compiler (`env(titlebar-area-*)`); None without the overlay.
    pub fn titlebar_area(&self) -> Option<TitlebarArea> {
        self.controls.filter(|_| self.page_sees_overlay()).map(|c| c.titlebar_area())
    }

    /// The title bar area in a viewport `width` wide (`getTitlebarAreaRect`).
    pub fn titlebar_rect(&self, width: f32) -> Option<Rect> {
        self.controls.filter(|_| self.page_sees_overlay()).map(|c| Rect::new(c.left, 0.0, (width - c.left - c.right).max(0.0), c.height))
    }

    /// The window as the JS bridge hears it (`__lily_load`'s `window`, `__lily_window`).
    pub fn window_json(&self, width: f32) -> String {
        let wco = match self.titlebar_rect(width) {
            Some(r) => format!("{{\"visible\":true,\"rect\":[{},{},{},{}]}}", r.x, r.y, r.w, r.h),
            None => "{\"visible\":false}".into(),
        };
        format!("{{\"displayMode\":\"{}\",\"wco\":{wco}}}", self.display_mode())
    }

    /// The buttons the host draws, in a viewport `width` wide: minimise, maximise (restore), close from left to right.
    pub fn buttons(&self, width: f32) -> Vec<(u8, Rect)> {
        let Some(c) = self.controls.filter(|c| c.drawn) else { return Vec::new() };
        [MINIMIZE, MAXIMIZE, CLOSE]
            .iter()
            .enumerate()
            .map(|(i, &kind)| (kind, Rect::new(width - c.right + i as f32 * c.button_width, 0.0, c.button_width, c.height)))
            .collect()
    }

    /// What is under the overlay when the app's colour lets it show: the page's theme colour, else the manifest's, else
    /// the frame of the system's theme (opaque, as Chromium takes a theme colour).
    fn ground_rgba(&self) -> u32 {
        self.theme_color.or(self.manifest.theme_color).map_or(if self.dark { DARK_FRAME } else { LIGHT_FRAME }, |c| c | 0xFF)
    }

    /// The overlay's own colour under the buttons: the app's as it gives it, its alpha kept (Electron's titleBarOverlay
    /// `color`, `#00000000` for none: the page shows through), else the ground (`ground_rgba`, opaque: Chromium's band).
    pub fn overlay_rgba(&self) -> u32 {
        self.options.and_then(|o| o.color).unwrap_or_else(|| self.ground_rgba())
    }

    /// The title bar's colour as it is seen, opaque: the overlay's over the ground (the app's colour, else the page's
    /// theme colour, else the manifest's, else the frame of the system's theme).
    pub fn frame_rgba(&self) -> u32 {
        over(self.overlay_rgba(), self.ground_rgba())
    }

    /// The window's title bar regions: the page's (`View::app_regions`), then the buttons over them.
    pub fn title_regions(&self, view: &View) -> Vec<TitleRegion> {
        if self.controls.is_none() {
            return Vec::new();
        }
        let mut regions = view.app_regions();
        // A page with more app-region boxes than the window takes: the first ones (the buttons are always added).
        regions.truncate(MAX_TITLE_REGIONS);
        regions.extend(self.buttons(view.bounds.w).into_iter().map(|(kind, rect)| TitleRegion { rect, kind }));
        regions
    }

    /// The buttons drawn over the page (the end of the frame's list), in CSS pixels of a viewport `width` wide.
    pub fn draw(&self, list: &mut DrawList, width: f32) {
        let buttons = self.buttons(width);
        let Some(first) = buttons.first() else { return };
        // The symbols: the app's colour, else the ink that stands out on what is seen there (through a transparent
        // overlay, the page's theme colour, which follows its theme, rather than the overlay's own colour).
        let symbol = self.options.and_then(|o| o.symbol_color).map_or_else(|| contrasting(self.frame_rgba()), |c| c | 0xFF);
        // The overlay's ground under all three buttons: none where the app's colour is transparent, blended where it is
        // partly so (the hovered and pressed grounds stay as they are).
        let ground = self.overlay_rgba();
        if ground & 0xFF != 0 {
            let all = Rect::new(first.1.x, 0.0, width - first.1.x, first.1.h);
            list.rect(all, ground, 0.0, None);
        }
        for (kind, r) in buttons {
            let hot = self.hovered == kind;
            let down = self.pressed == kind && hot;
            let (ground, ink) = if kind == CLOSE && (hot || down) {
                (if down { 0xC42B_1CE6 } else { 0xC42B_1CFF }, 0xFFFF_FFFF)
            } else if down {
                (with_alpha(symbol, 0x33), symbol)
            } else if hot {
                (with_alpha(symbol, 0x1A), symbol)
            } else {
                (0, symbol)
            };
            if ground != 0 {
                list.rect(r, ground, 0.0, None);
            }
            let ink = if self.active || hot { ink } else { with_alpha(ink, 0x66) };
            draw_symbol(list, kind, self.maximized, r, ink);
        }
    }
}

/// Black or white, whichever stands out more against `rgba` (Chromium's GetColorWithMaxContrast).
fn contrasting(rgba: u32) -> u32 {
    let channel = |shift: u32| {
        let c = ((rgba >> shift) & 0xFF) as f32 / 255.0;
        if c <= 0.03928 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    };
    let luminance = 0.2126 * channel(24) + 0.7152 * channel(16) + 0.0722 * channel(8);
    if luminance > 0.179_129 { 0x0000_00FF } else { 0xFFFF_FFFF }
}

/// `top` (straight 0xRRGGBBAA, any alpha) over the opaque `under`: opaque.
fn over(top: u32, under: u32) -> u32 {
    let a = top & 0xFF;
    let channel = |shift: u32| {
        let (t, u) = ((top >> shift) & 0xFF, (under >> shift) & 0xFF);
        ((t * a + u * (255 - a) + 127) / 255) << shift
    };
    channel(24) | channel(16) | channel(8) | 0xFF
}

fn with_alpha(rgba: u32, alpha: u32) -> u32 {
    (rgba & 0xFFFF_FF00) | alpha
}

/// A button's symbol, 10 by 10 CSS pixels in its middle (under the system's 1 px border at the window's top, as Edge
/// centres it), in 1-pixel strokes: a bar (on the half pixel, as Edge's), a square, two squares (restore), a cross.
fn draw_symbol(list: &mut DrawList, kind: u8, maximized: bool, r: Rect, ink: u32) {
    let (x, y) = ((r.x + (r.w - 10.0) / 2.0).round(), (r.y + 1.0 + (r.h - 11.0) / 2.0).round());
    match kind {
        MINIMIZE => list.rect(Rect::new(x, y + 4.5, 10.0, 1.0), ink, 0.0, None),
        MAXIMIZE if maximized => {
            // The window behind: its top and right edges, then the window in front.
            list.rect(Rect::new(x + 2.0, y, 7.0, 1.0), ink, 0.0, None);
            list.rect(Rect::new(x + 9.0, y, 1.0, 8.0), ink, 0.0, None);
            list.ring(Rect::new(x, y + 2.0, 8.0, 8.0), ink, 1.0, 1.0);
        }
        MAXIMIZE => list.ring(Rect::new(x, y, 10.0, 10.0), ink, 1.0, 1.0),
        _ => {
            // Two strokes through the middle, turned a quarter of a right angle each way.
            let (cx, cy) = (x + 5.0, y + 5.0);
            let length = 10.0 * std::f32::consts::SQRT_2;
            for angle in [std::f32::consts::FRAC_PI_4, -std::f32::consts::FRAC_PI_4] {
                let (s, c) = angle.sin_cos();
                list.push_matrix([c, s, -s, c, cx - c * cx + s * cy, cy - s * cx - c * cy]);
                list.rect(Rect::new(cx - length / 2.0, cy - 0.5, length, 1.0), ink, 0.0, None);
                list.pop_matrix();
            }
        }
    }
}

/// The system's theme, followed while a page runs as Edge follows it (any page, not only an app's): read again every
/// second; `changed` says when it is another.
pub struct ThemeWatch {
    checked: std::time::Instant,
    dark: bool,
    less_motion: bool,
}

impl Default for ThemeWatch {
    fn default() -> Self {
        ThemeWatch {
            checked: std::time::Instant::now(),
            dark: lilyframe_compiler::site::platform_dark(),
            less_motion: lilyframe_compiler::motion_preference::reduced_motion(),
        }
    }
}

impl ThemeWatch {
    /// The theme as last read: dark or not.
    pub fn dark(&self) -> bool {
        self.dark
    }

    /// Some(dark) when the pages' theme changed since the last look: the system's (looked at once a second), or the one
    /// chosen for them (`set_color_scheme`), at once.
    pub fn changed(&mut self) -> Option<bool> {
        let dark = if self.checked.elapsed() < std::time::Duration::from_secs(1) {
            lilyframe_compiler::site::platform_dark()
        } else {
            self.checked = std::time::Instant::now();
            lilyframe_compiler::motion_preference::reduced_motion_now();
            lilyframe_compiler::site::platform_dark_now()
        };
        (dark != self.dark).then(|| {
            self.dark = dark;
            dark
        })
    }

    /// Whether the user's wish for less motion changed since the last look (`changed` reads the system's setting): the
    /// next frame of each page follows it by itself, so one is to be drawn.
    pub fn motion_changed(&mut self) -> bool {
        let less = lilyframe_compiler::motion_preference::reduced_motion();
        std::mem::replace(&mut self.less_motion, less) != less
    }
}

impl View {
    /// The page's draggable regions (CSS `app-region` on its boxes), in tree order, in the window's CSS pixels: `kind`
    /// 1 drags the window, 0 does not (a part kept inside a drag region). A later region applies over an earlier one,
    /// as Chromium's draggable regions.
    pub fn app_regions(&self) -> Vec<TitleRegion> {
        let mut regions = Vec::new();
        // (Asked at each picture of a page host: an article of some thousands of nodes, which has none, was gone through each time.)
        let at = (self.subtrees_version, self.page_serial, self.page.nodes.len());
        let mut kept = self.region_nodes.borrow_mut();
        if kept.as_ref().is_none_or(|(found_at, _)| *found_at != at) {
            *kept = Some((at, (0..self.page.nodes.len()).filter(|&n| self.page.nodes[n].app_region != 0).collect()));
        }
        debug_assert!(
            kept.iter().all(|(_, nodes)| (0..self.page.nodes.len()).filter(|&n| self.page.nodes[n].app_region != 0).eq(nodes.iter().copied())),
            "the regions kept are the page's"
        );
        for &n in kept.iter().flat_map(|(_, nodes)| nodes) {
            let node = &self.page.nodes[n];
            let Some(b) = self.doc.box_of(n) else { continue };
            let dy = self.shift(Some(n));
            let rect = Rect::new(b.x as f32 - self.across(n), b.y as f32 + dy, b.width as f32, b.height as f32);
            regions.push(TitleRegion { rect, kind: if node.app_region == crate::page::APP_REGION_DRAG { 1 } else { 0 } });
        }
        regions
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_application_that_says_so_opens_the_inspector_from_its_page() {
        let on = r##"{"do":"inspector","select":" #lily-frog "}"##;
        assert!(!ask("inspector") && !ask(on) && inspector_asked().is_none(), "no application says so by default");
        may_open_inspector(true);
        assert!(ask("inspector") && ask("inspector"));
        assert_eq!((inspector_asked(), inspector_asked()), (Some(InspectorAsked::Toggle), None), "once, whatever the presses in a frame");
        assert!(ask(on));
        assert_eq!(inspector_asked(), Some(InspectorAsked::On("#lily-frog".into())));
        assert!(ask(r#"{"do":"inspector"}"#) && inspector_asked() == Some(InspectorAsked::Toggle));
        assert!(!ask(r#"{"do":"open"}"#) && !ask("{") && inspector_asked().is_none());
        may_open_inspector(false);
        assert!(!ask("inspector") && !ask(on) && inspector_asked().is_none());
    }

    #[test]
    fn a_borderless_window_has_no_button_and_hears_its_page() {
        let m = AppManifest::parse(r#"{"display":"standalone","display_override":["borderless","window-controls-overlay"]}"#).unwrap();
        assert_eq!((m.display_mode(), m.has_its_window()), (BORDERLESS, true));
        // (Only among the overrides, as the overlay.)
        assert_eq!(AppManifest::parse(r#"{"display":"borderless"}"#).unwrap().display_mode(), "standalone");
        // An archive somebody sent keeps what the system shows of its window: the next mode it asks for.
        let sent = AppWindow::new(m.clone());
        assert_eq!((sent.borderless(), sent.display_mode()), (false, "window-controls-overlay"));
        may_be_borderless();
        let w = AppWindow::new(m);
        assert!(w.borderless() && !w.options.unwrap().system_buttons && !w.controls.unwrap().drawn);
        assert_eq!((w.display_mode(), w.titlebar_area().is_none()), (BORDERLESS, true));
        assert!(!AppWindow::new(AppManifest::default()).borderless());
        // Nobody listens before the host says its window is one; a word it does not know is a message like another.
        assert!(!ask("close"));
        assert_eq!(asked(), None);
        hears_its_page(true);
        assert!(!ask("explode") && ask("minimize") && ask("close"));
        assert_eq!((asked(), asked()), (Some(CLOSE), None));
        hears_its_page(false);
    }

    #[test]
    fn a_manifests_display_mode_falls_back_as_chromiums_does() {
        let m = AppManifest::parse(r##"{"name":"Code","display":"standalone","display_override":["tabbed","window-controls-overlay"],"theme_color":"#1F1F1F"}"##).unwrap();
        assert_eq!(m.display_mode(), "window-controls-overlay");
        assert_eq!(m.theme_color, Some(0x1F1F_1FFF));
        assert_eq!(AppManifest::parse(r#"{"display":"minimal-ui"}"#).unwrap().display_mode(), "minimal-ui");
        assert_eq!(AppManifest::parse(r#"{"display":"fullscreen"}"#).unwrap().display_mode(), "standalone");
        assert_eq!(AppManifest::parse("{}").unwrap().display_mode(), "standalone");
        for (manifest, window) in [
            (r#"{"display":"fullscreen"}"#, true),
            (r#"{"display":"browser","display_override":["tabbed","minimal-ui"]}"#, true),
            (r#"{"display":"standalone","display_override":["browser"]}"#, false),
            (r#"{"display":"window"}"#, false),
            ("{}", false),
        ] {
            assert_eq!(AppManifest::parse(manifest).unwrap().has_its_window(), window, "{manifest}");
        }
        assert!(AppManifest::parse("[1]").is_none());
    }

    /// A page's manifest is read from its site only: not above it (`..`), not from another drive or the drive's root,
    /// not from the web.
    #[test]
    fn a_manifest_outside_the_site_is_not_read() {
        let base = std::env::temp_dir().join(format!("lilyframe-host-manifest-{}", std::process::id()));
        let site = base.join("site");
        std::fs::create_dir_all(site.join("sub")).unwrap();
        let manifest = r#"{"display_override":["window-controls-overlay"]}"#;
        std::fs::write(base.join("outside.json"), manifest).unwrap();
        std::fs::write(site.join("sub").join("inside.json"), manifest).unwrap();
        let (root, directory) = (site.to_string_lossy().into_owned(), site.join("sub").to_string_lossy().into_owned());
        let with = |href: &str| {
            let mut dom = Dom::default();
            let mut link = lilyframe_compiler::html::Element::new("link");
            link.attributes = vec![("rel".into(), "manifest".into()), ("href".into(), href.into())];
            let link = dom.create(link);
            dom.add(0, link);
            manifest_of(&dom, &directory, &root)
        };
        assert!(with("inside.json").is_some());
        let outside = base.join("outside.json").to_string_lossy().replace('\\', "/");
        for href in [
            "../../outside.json",
            "..\\..\\outside.json",
            "%2e%2e/%2e%2e/outside.json",
            "/outside.json",
            &format!("file:///{outside}"),
            &outside,
            "https://example.com/m.json",
            // A share (an SMB connection with the user's identity) and devices (a read that blocks).
            "//attacker.example/share/m.json",
            "\\\\attacker.example\\share\\m.json",
            "file://attacker.example/share/m.json",
            "//./CONIN$",
            "\\\\.\\CONIN$",
            "file:////./CONIN$",
        ] {
            assert!(with(href).is_none(), "{href}");
        }
        // In the site but no manifest: nested past what a manifest nests (8 KB, 3 500 levels: the stack is not run
        // out), larger than a manifest is, a folder.
        let sub = site.join("sub");
        std::fs::write(sub.join("deep.json"), format!("{}{}", "[".repeat(3500), "]".repeat(3500))).unwrap();
        std::fs::write(sub.join("big.json"), format!("{{\"name\":\"{}\"}}", "a".repeat(MAX_MANIFEST_BYTES as usize))).unwrap();
        std::fs::create_dir_all(sub.join("folder.json")).unwrap();
        for href in ["deep.json", "big.json", "folder.json"] {
            assert!(with(href).is_none(), "{href}");
        }
        std::fs::remove_dir_all(&base).ok();
    }

    /// The manifest's icons as Web App Manifest gives them: each one's sizes, type and purpose, what a window may show
    /// (purpose any, a PNG), the words a size is not, and no more than `MAX_MANIFEST_ICONS`.
    #[test]
    fn a_manifests_icons_are_read_with_their_sizes_type_and_purpose() {
        let m = AppManifest::parse(
            r#"{"name":"App","icons":[
                {"src":"code-192.png","type":"image/png","sizes":"192x192"},
                {"src":" icons/all.png ","sizes":"16x16 32X32 any 016x16 +48x48 0x0 64x64x2 x64 128x"},
                {"src":"mask.png","type":"image/png","sizes":"512x512","purpose":"maskable"},
                {"src":"both.png","sizes":"512x512","purpose":"monochrome ANY"},
                {"src":"logo.svg","type":"image/svg+xml","sizes":"any"},
                {"src":"logo.PNG?v=2"},
                {"src":"","sizes":"16x16"},
                {"sizes":"16x16"},
                {"src":"plain.webp"},
                {"src":"éabc"}
            ]}"#,
        )
        .unwrap();
        let srcs: Vec<&str> = m.icons.iter().map(|i| i.src.as_str()).collect();
        assert_eq!(srcs, ["code-192.png", "icons/all.png", "mask.png", "both.png", "logo.svg", "logo.PNG?v=2", "plain.webp", "éabc"]);
        assert_eq!(m.icons[0].sizes, [(192, 192)]);
        assert_eq!(m.icons[0].mime.as_deref(), Some("image/png"));
        assert_eq!(m.icons[1].sizes, [(16, 16), (32, 32)], "016, +48, 0x0, 64x64x2, x64 and 128x are no sizes");
        assert!(m.icons[1].any_size && !m.icons[0].any_size);
        assert_eq!(m.icons[3].purpose, ["monochrome", "any"]);
        assert!(m.icons.iter().all(|i| i.file.is_none()), "parse resolves no file");
        let shown: Vec<&str> = m.icons.iter().filter(|i| i.for_window()).map(|i| i.src.as_str()).collect();
        assert_eq!(shown, ["code-192.png", "icons/all.png", "both.png", "logo.PNG?v=2"]);

        let many = format!(r#"{{"icons":[{}]}}"#, vec![r#"{"src":"i.png"}"#; MAX_MANIFEST_ICONS + 5].join(","));
        assert_eq!(AppManifest::parse(&many).unwrap().icons.len(), MAX_MANIFEST_ICONS);
        assert!(AppManifest::parse(r#"{"icons":"i.png"}"#).unwrap().icons.is_empty(), "not a list: none");
    }

    /// An icon's file is the site's, relative to the manifest's folder or (one `/` first) to the site's root, and
    /// nothing outside the site, a share or a web address, however `src` writes it.
    #[test]
    fn a_manifests_icon_files_are_the_sites_only() {
        let base = std::env::temp_dir().join(format!("lilyframe-host-manifest-icons-{}", std::process::id()));
        let site = base.join("site");
        std::fs::create_dir_all(site.join("app").join("icons")).unwrap();
        std::fs::write(base.join("outside.png"), b"x").unwrap();
        std::fs::write(site.join("app").join("icons").join("192.png"), b"x").unwrap();
        std::fs::write(site.join("top.png"), b"x").unwrap();
        let outside = base.join("outside.png").to_string_lossy().replace('\\', "/");
        let icons = [
            "icons/192.png",
            "/top.png",
            "../top.png",
            "../../outside.png",
            "%2e%2e/%2e%2e/outside.png",
            "/../outside.png",
            &format!("file:///{outside}"),
            &outside,
            "https://example.com/i.png",
            "//attacker.example/share/i.png",
            "\\\\attacker.example\\share\\i.png",
        ];
        let list: Vec<String> = icons.iter().map(|s| format!(r#"{{"src":{}}}"#, crate::json::stringify(&crate::json::Json::String((*s).to_owned())))).collect();
        std::fs::write(site.join("app").join("manifest.json"), format!(r#"{{"icons":[{}]}}"#, list.join(","))).unwrap();
        let mut dom = Dom::default();
        let mut link = lilyframe_compiler::html::Element::new("link");
        link.attributes = vec![("rel".into(), "manifest".into()), ("href".into(), "manifest.json".into())];
        let link = dom.create(link);
        dom.add(0, link);
        let (root, directory) = (site.to_string_lossy().into_owned(), site.join("app").to_string_lossy().into_owned());
        let manifest = manifest_of(&dom, &directory, &root).unwrap();
        let file = |i: usize| manifest.icons[i].file.as_deref().map(|f| f.replace('\\', "/"));
        assert!(file(0).unwrap().ends_with("/site/app/icons/192.png"), "{:?}", file(0));
        assert!(file(1).unwrap().ends_with("/site/top.png"), "{:?}", file(1));
        assert!(file(2).unwrap().ends_with("/site/top.png"), "{:?}", file(2));
        for i in [3, 4, 5, 6, 8, 9, 10] {
            assert_eq!(file(i), None, "{}", icons[i]);
        }
        // An absolute path: another drive on Windows (refused), one `/` first elsewhere, so the site's root's (as a web
        // app's "/icons/192.png" is): never the file outside.
        let site_dir = site.to_string_lossy().replace('\\', "/");
        assert!(file(7).is_none_or(|f| f.starts_with(&format!("{site_dir}/"))), "{:?}", file(7));
        std::fs::remove_dir_all(&base).ok();
    }

    /// A page's title in the window's title bar: no control character, no bidirectional control to show another name,
    /// no title longer than Chromium's.
    #[test]
    fn a_pages_title_cannot_spoof_the_window_title() {
        assert_eq!(window_title("  main.rs  \n\t- VsCompiled "), "main.rs - VsCompiled");
        assert_eq!(window_title("a\u{7}b\u{1b}[31mc\u{85}d\u{0}"), "a b [31mc d");
        assert_eq!(window_title("photo\u{202E}gpj.exe"), "photogpj.exe");
        assert_eq!(window_title("\u{2067}evil\u{2069} \u{200F}Bank\u{200E}\u{202B}\u{202C}"), "evil Bank");
        assert_eq!(window_title("\u{5E2}\u{5D1}\u{5E8}\u{5D9}\u{5EA} \u{627}\u{644}\u{639}\u{631}\u{628}\u{64A}\u{629}").chars().count(), 13);
        let giant = "é".repeat(100_000);
        assert_eq!(window_title(&giant).chars().count(), MAX_TITLE_CHARS);
        assert_eq!(window_title("\u{202E}\n\u{7}"), "");
        // Invisible characters taken out; the joiners kept (an emoji family, a Persian word).
        assert_eq!(window_title("Pay\u{200B}Pal\u{FEFF}\u{2060}\u{00AD}"), "PayPal");
        // Hangul fillers (blank letters), variation selectors and tag characters.
        assert_eq!(window_title("Bank\u{3164}\u{115F}\u{1160}\u{FFA0}"), "Bank");
        assert_eq!(window_title("\u{2764}\u{FE0F}A\u{FE0E}B\u{E0100}C\u{E0067}\u{E007F}"), "\u{2764}ABC");
        // The rest of Default_Ignorable_Code_Point and of Cf, and the blank Braille pattern (the audit's N2).
        assert_eq!(
            window_title("B\u{034F}a\u{17B4}\u{17B5}n\u{180B}\u{180F}k\u{2065}\u{206A}\u{206F}\u{FFF0}\u{FFF9}\u{FFFB}\u{1D173}\u{1D17A}\u{13430}\u{1BCA0}\u{0600}\u{06DD}\u{2800}"),
            "Bank"
        );
        for c in ['\u{034F}', '\u{17B4}', '\u{180D}', '\u{2065}', '\u{206D}', '\u{FFF8}', '\u{FFFA}', '\u{1D179}', '\u{1343F}', '\u{1BCA3}', '\u{2800}', '\u{E0FFF}'] {
            assert!(title_ignorable(c), "{:04X}", c as u32);
        }
        // Kaithi's number signs (Cf, outside the Basic Multilingual Plane: the audit's mutant H2).
        assert_eq!(window_title("K\u{110BD}ai\u{110CD}thi"), "Kaithi");
        assert!(title_ignorable('\u{110BD}') && title_ignorable('\u{110CD}'));
        assert!(!title_ignorable('\u{110BC}') && !title_ignorable('\u{110CE}'));
        for c in ['a', ' ', '\u{200C}', '\u{200D}', '\u{0645}', '\u{2764}', '\u{2801}'] {
            assert!(!title_ignorable(c), "{:04X}", c as u32);
        }
        assert_eq!(window_title("\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467} \u{0645}\u{06CC}\u{200C}\u{062E}\u{0648}\u{0627}\u{0647}\u{0645}").chars().count(), 14);
    }

    /// The host's own view of the user's gestures (whatever a page made of the bridge): one window a gesture, and the
    /// clipboard read only for the paste keys themselves, once.
    #[test]
    fn the_hosts_gestures_are_taken_once() {
        crate::scripts::note_user_activation();
        assert!(crate::scripts::user_activation_fresh());
        assert!(crate::scripts::take_user_activation());
        assert!(!crate::scripts::take_user_activation());
        assert!(!crate::scripts::take_paste_gesture());
        crate::scripts::note_paste_gesture();
        assert!(crate::scripts::take_paste_gesture());
        assert!(!crate::scripts::take_paste_gesture());
    }

    #[test]
    fn the_overlay_leaves_the_title_bar_area_beside_the_buttons_and_draws_them_in_the_frames_colour() {
        let mut w = AppWindow::new(AppManifest { display_override: vec!["window-controls-overlay".into()], ..Default::default() });
        assert_eq!(w.display_mode(), "window-controls-overlay");
        let c = Controls::platform();
        if !c.drawn {
            return;
        }
        let area = w.titlebar_rect(800.0).unwrap();
        assert_eq!((area.x, area.w, area.h), (0.0, 800.0 - c.right, c.height));
        assert_eq!(w.window_json(800.0), format!("{{\"displayMode\":\"window-controls-overlay\",\"wco\":{{\"visible\":true,\"rect\":[0,0,{},{}]}}}}", 800.0 - c.right, c.height));
        let buttons = w.buttons(800.0);
        assert_eq!(buttons.iter().map(|b| b.0).collect::<Vec<_>>(), [MINIMIZE, MAXIMIZE, CLOSE]);
        assert_eq!(buttons[2].1.right(), 800.0);
        // A dark theme colour: white symbols; a light one, black.
        w.theme_color = Some(0x1F1F_1FFF);
        assert_eq!(contrasting(w.frame_rgba()), 0xFFFF_FFFF);
        w.theme_color = Some(0xF3F3_F3FF);
        assert_eq!(contrasting(w.frame_rgba()), 0x0000_00FF);
        let mut list = DrawList::new();
        w.hovered = CLOSE;
        w.draw(&mut list, 800.0);
        assert!(list.items.len() >= 6, "{}", list.items.len());
        // Without the overlay (a standalone app), nothing is drawn and the page has no title bar area.
        let plain = AppWindow::new(AppManifest { display: Some("standalone".into()), ..Default::default() });
        assert!(plain.titlebar_area().is_none() && plain.buttons(800.0).is_empty());
        assert_eq!(plain.window_json(800.0), "{\"displayMode\":\"standalone\",\"wco\":{\"visible\":false}}");
    }

    /// An app's own title bar options (an Electron window's): its page sees the overlay only when they say so, in
    /// Chromium's browser mode otherwise, and the overlay's colours are the app's over the page's theme colour.
    #[test]
    fn an_apps_title_bar_options_say_what_its_page_sees_and_the_overlays_colours() {
        let wco = AppManifest { display_override: vec!["window-controls-overlay".into()], ..Default::default() };
        let mut w = AppWindow::new(wco.clone());
        w.options = Some(TitleBarOptions { page_overlay: false, system_buttons: true, ..Default::default() });
        assert!(w.controls.is_some(), "the window still has no title bar of the system's");
        assert_eq!(w.display_mode(), "browser");
        assert!(w.titlebar_area().is_none() && w.titlebar_rect(800.0).is_none());
        assert_eq!(w.window_json(800.0), "{\"displayMode\":\"browser\",\"wco\":{\"visible\":false}}");
        // With titleBarOverlay: as an installed app's.
        w.options = Some(TitleBarOptions { page_overlay: true, ..Default::default() });
        assert_eq!(w.display_mode(), "window-controls-overlay");
        assert!(w.titlebar_area().is_some() && w.window_json(800.0).contains("\"visible\":true"));
        // Without the overlay (an engine that cannot): the page sees none either way.
        w.controls = None;
        assert_eq!((w.display_mode(), w.titlebar_area().is_none()), ("browser", true));

        // The app's colours over the page's theme colour and the contrasting ink.
        let mut w = AppWindow::new(wco);
        w.controls = Some(Controls { button_width: 46.0, height: 29.0, left: 0.0, right: 138.0, drawn: true });
        w.theme_color = Some(0xF3F3_F3FF);
        assert_eq!(w.frame_rgba(), 0xF3F3_F3FF);
        w.options = Some(TitleBarOptions { page_overlay: true, color: css_color("#1f1f1f"), symbol_color: css_color(" White "), ..Default::default() });
        assert_eq!(w.frame_rgba(), 0x1F1F_1FFF);
        let mut list = DrawList::new();
        w.draw(&mut list, 800.0);
        assert!(!list.items.is_empty());
        assert_eq!((css_color("rgb(255, 0, 0)"), css_color("nonsense")), (Some(0xFF00_00FF), None));
    }

    /// The app's overlay colour with its alpha (Electron's titleBarOverlay `color`): transparent, nothing is drawn under
    /// the buttons and the page shows through, their symbols standing out on the page's theme colour as it changes;
    /// partly transparent, blended; without one, Chromium's opaque band. The red close and the buttons' places stay.
    #[test]
    fn a_transparent_overlay_lets_the_page_show_under_the_buttons() {
        let mut w = AppWindow::new(AppManifest { display_override: vec!["window-controls-overlay".into()], ..Default::default() });
        w.controls = Some(Controls { button_width: 46.0, height: 29.0, left: 0.0, right: 138.0, drawn: true });
        w.dark = true;
        let band = Rect::new(662.0, 0.0, 138.0, 29.0);
        let drawn = |w: &AppWindow| {
            let mut list = DrawList::new();
            w.draw(&mut list, 800.0);
            let rects = |keep: &dyn Fn(Rect) -> bool| list.items.iter().filter(|i| matches!(i.kind, crate::draw::ItemKind::Rect) && keep(i.rect)).map(|i| i.rgba).collect::<Vec<_>>();
            // The band under all three, the minimise bar (the symbols' ink), the grounds of the close button.
            (rects(&|r| r == band), rects(&|r| r.w == 10.0 && r.h == 1.0)[0], rects(&|r| r == Rect::new(754.0, 0.0, 46.0, 29.0)))
        };
        // The default: the system's frame, then the page's theme colour, opaque.
        assert_eq!(drawn(&w).0, [DARK_FRAME]);
        w.theme_color = Some(0x1C1F_2600);
        assert_eq!(drawn(&w).0, [0x1C1F_26FF], "a theme colour is opaque");
        let places = w.buttons(800.0);

        // Transparent: no band; white symbols on the dark theme, black on the light one.
        w.options = Some(TitleBarOptions { page_overlay: true, system_buttons: true, color: css_color("#00000000"), ..Default::default() });
        assert_eq!(drawn(&w), (vec![], 0xFFFF_FFFF, vec![]));
        assert_eq!(w.frame_rgba(), 0x1C1F_26FF, "what is seen there: the page's theme colour");
        w.theme_color = Some(0xFFFF_FFFF);
        assert_eq!(drawn(&w), (vec![], 0x0000_00FF, vec![]));
        w.hovered = CLOSE;
        assert_eq!(drawn(&w).2, [0xC42B_1CFF], "the close button still red under the pointer");
        w.hovered = MINIMIZE;
        assert_eq!(drawn(&w).0, [], "a hovered button's own ground only");
        w.hovered = 0;
        assert_eq!(w.buttons(800.0), places, "the buttons (and the regions hit-tested) where they were");
        assert_eq!(w.display_mode(), "window-controls-overlay");

        // Partly transparent: drawn as given, seen blended over the theme colour.
        w.options = Some(TitleBarOptions { page_overlay: true, system_buttons: true, color: css_color("#00000080"), ..Default::default() });
        assert_eq!(drawn(&w).0, [0x0000_0080]);
        assert_eq!(w.frame_rgba(), 0x7F7F_7FFF);
        // The app's symbol colour over the contrasting ink.
        w.options = Some(TitleBarOptions { symbol_color: css_color("#8b919c"), ..w.options.unwrap() });
        assert_eq!(drawn(&w).1, 0x8B91_9CFF);
        // Opaque, as before: the app's colour.
        w.options = Some(TitleBarOptions { page_overlay: true, system_buttons: true, color: css_color("#1f1f1f"), ..Default::default() });
        assert_eq!((drawn(&w).0, w.frame_rgba()), (vec![0x1F1F_1FFF], 0x1F1F_1FFF));
    }

    /// Without a theme colour, the frame is the system theme's (not a white frame beside a dark page until its scripts
    /// give one): it follows the scheme as it changes, and a theme colour, the page's or the manifest's, is over it.
    #[test]
    fn without_a_theme_colour_the_frame_follows_the_systems_scheme() {
        let manifest = AppManifest { display_override: vec!["window-controls-overlay".into()], ..Default::default() };
        let mut w = AppWindow::new(manifest.clone());
        assert_eq!(w.dark, lilyframe_compiler::site::platform_dark(), "the system's scheme at first");
        w.dark = true;
        assert_eq!(w.frame_rgba(), DARK_FRAME);
        assert_eq!(contrasting(w.frame_rgba()), 0xFFFF_FFFF, "light symbols on it");
        w.dark = false;
        assert_eq!(w.frame_rgba(), LIGHT_FRAME);
        assert_eq!(contrasting(w.frame_rgba()), 0x0000_00FF);
        w.dark = true;
        w.theme_color = Some(0xF3F3_F3FF);
        assert_eq!(w.frame_rgba(), 0xF3F3_F3FF, "the page's colour over the scheme's");
        let mut m = AppWindow::new(AppManifest { theme_color: Some(0x0078_D400), ..manifest });
        m.dark = true;
        assert_eq!(m.frame_rgba(), 0x0078_D4FF, "the manifest's too");
    }

    /// The document's title as its markup gives it: the first `<title>` of the document's own, its white space
    /// collapsed and what a title must not carry taken out; an SVG's and a template's are not the document's.
    #[test]
    fn the_documents_title_is_read_from_its_markup() {
        let title = |page: &str| document_title_of(&lilyframe_compiler::html::parse(page, false));
        assert_eq!(title("<!doctype html><html><head><title>  Scalpel \n v4 </title></head><body></body></html>").as_deref(), Some("Scalpel v4"));
        assert_eq!(title("<html><head><title>First</title><title>Second</title></head></html>").as_deref(), Some("First"));
        assert_eq!(title("<html><head></head><body><p>no title</p></body></html>"), None);
        assert_eq!(title("<html><head><title> \n </title></head></html>"), None, "a title that says nothing");
        let shapes = "<html><head></head><body><template><title>In a template</title></template>\
            <svg><title>A shape</title><circle r=\"4\"/></svg></body></html>";
        assert_eq!(title(shapes), None, "neither a template's nor an SVG's");
        assert_eq!(title("<html><head><title>photo\u{202E}gpj.exe</title></head></html>").as_deref(), Some("photogpj.exe"));
    }

    /// The theme colour as Chromium takes it: the first `<meta name="theme-color">` in document order whose media the
    /// window answers and whose content is a colour; one taken out of the document is not.
    #[test]
    fn the_theme_colour_is_the_first_meta_in_document_order_whose_media_matches() {
        let (light, dark) = (viewport_media(800.0, 600.0, false), viewport_media(800.0, 600.0, true));
        let page = r##"<!doctype html><html><head>
            <meta name="theme-color" content="not a colour">
            <meta name="Theme-Color" media="(prefers-color-scheme: dark)" content="#111111">
            <meta name="theme-color" media="(min-width: 1000px)" content="#222222">
            <meta name="theme-color" media="(prefers-color-scheme: light)" content="#eeeeee">
            <meta name="theme-color" content="#333333">
            </head><body></body></html>"##;
        let dom = lilyframe_compiler::html::parse(page, false);
        assert_eq!(theme_color_of(&dom, light), Some(0xEEEE_EEFF));
        assert_eq!(theme_color_of(&dom, dark), Some(0x1111_11FF));
        assert_eq!(theme_color_of(&dom, viewport_media(1200.0, 600.0, false)), Some(0x2222_22FF), "a wider window");
        // The dark one taken out of the document: the next that matches.
        let mut dom = dom;
        let dark_meta = (0..dom.nodes.len()).find(|&i| dom[i].attr("content") == Some("#111111")).unwrap();
        dom.detach(dark_meta);
        assert_eq!(theme_color_of(&dom, dark), Some(0x3333_33FF));
        // One added before the others (as a script prepends it): document order, not the order they were made in.
        let head = (0..dom.nodes.len()).find(|&i| dom[i].tag == "head").unwrap();
        let first = dom.nodes[head].children[0];
        let mut added = lilyframe_compiler::html::Element::new("meta");
        added.set_attr("name", "theme-color".into());
        added.set_attr("content", "rgb(1, 2, 3)".into());
        dom.nodes.push(added);
        let id = dom.nodes.len() - 1;
        dom.insert_before(head, id, Some(first));
        assert_eq!(theme_color_of(&dom, light), Some(0x0102_03FF));
    }

    /// The window bar a page's code asks for: the first `<meta name="scrollbar">` whose media the window answers and
    /// whose content names a look; none asked, the host's own.
    #[test]
    fn the_page_chooses_its_window_bar_with_a_meta() {
        use crate::scrollbar::ScrollbarStyle;
        let (narrow, wide) = (viewport_media(400.0, 800.0, false), viewport_media(1200.0, 800.0, false));
        let page = r#"<!doctype html><html><head>
            <meta name="scrollbar" content="not a look">
            <meta name="Scrollbar" media="(max-width: 600px)" content="mobile">
            <meta name="scrollbar" content="win10">
            </head><body></body></html>"#;
        let dom = lilyframe_compiler::html::parse(page, false);
        assert_eq!(scrollbar_of(&dom, narrow), Some(ScrollbarStyle::mobile()));
        assert_eq!(scrollbar_of(&dom, wide), Some(ScrollbarStyle::windows10()));
        let none = lilyframe_compiler::html::parse(r#"<html><head><meta name="scrollbar" content="none"></head></html>"#, false);
        assert_eq!(scrollbar_of(&none, wide), Some(ScrollbarStyle::hidden()));
        let silent = lilyframe_compiler::html::parse("<html><head><title>t</title></head></html>", false);
        assert_eq!(scrollbar_of(&silent, wide), None);
    }

    /// The system bars a page's code asks for: the first `<meta name="system-bars">` whose media the window answers and
    /// whose content names a mode; none asked, None (the host keeps them).
    #[test]
    fn the_page_hides_the_system_bars_with_a_meta() {
        let (portrait, landscape) = (viewport_media(400.0, 800.0, false), viewport_media(800.0, 400.0, false));
        let page = r#"<!doctype html><html><head>
            <meta name="system-bars" content="sideways">
            <meta name="System-Bars" media="(orientation: landscape)" content=" ALL ">
            <meta name="system-bars" content="navigation">
            </head><body></body></html>"#;
        let dom = lilyframe_compiler::html::parse(page, false);
        assert_eq!(system_bars_of(&dom, portrait), Some(SystemBars::NavigationHidden));
        assert_eq!(system_bars_of(&dom, landscape), Some(SystemBars::AllHidden));
        let shown = lilyframe_compiler::html::parse(r#"<html><head><meta name="system-bars" content="shown"></head></html>"#, false);
        assert_eq!(system_bars_of(&shown, portrait), Some(SystemBars::Shown));
        let silent = lilyframe_compiler::html::parse("<html><head><title>t</title></head></html>", false);
        assert_eq!(system_bars_of(&silent, portrait), None);
        assert_eq!(SystemBars::parse("hidden"), Some(SystemBars::AllHidden));
        assert_eq!(SystemBars::parse("navigationx"), None);
        assert_eq!([SystemBars::Shown.code(), SystemBars::NavigationHidden.code(), SystemBars::AllHidden.code()], [0, 1, 2]);
    }

    #[test]
    fn a_manifest_says_what_opens_the_inspector() {
        let read = |text: &str| AppManifest::parse(&format!("{{\"name\":\"A\"{text}}}")).unwrap().inspector.map(|j| crate::json::stringify(&j));
        assert_eq!(read(""), None, "not said: the host's choice");
        assert_eq!(read(",\"inspector\":true").as_deref(), Some("true"));
        assert_eq!(read(",\"inspector\":\"program\"").as_deref(), Some("\"program\""));
    }

    /// A manifest's `fullscreen`, through `display_override` as Chrome on Android reads it: the first mode a phone
    /// knows decides, `display` only without one.
    #[test]
    fn a_manifest_asks_for_the_whole_screen() {
        let fullscreen = |text: &str| AppManifest::parse(text).unwrap().fullscreen();
        assert!(fullscreen(r#"{"display":"fullscreen"}"#));
        assert!(!fullscreen(r#"{"display":"standalone"}"#));
        assert!(!fullscreen("{}"));
        assert!(fullscreen(r#"{"display":"standalone","display_override":["tabbed","fullscreen"]}"#));
        assert!(!fullscreen(r#"{"display":"fullscreen","display_override":["minimal-ui","fullscreen"]}"#));
    }
}
