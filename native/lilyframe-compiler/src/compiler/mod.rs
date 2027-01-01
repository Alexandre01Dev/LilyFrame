//! The compiler, ported from the C# `HtmlCssCompiler.cs` and its partial files: a page and its style sheets to the
//! core's node tree. Each C# partial is a module here, each adding to `Compilation`'s `impl`.

mod apply;
mod base_select;
mod between;
mod changes;
pub use between::{between, between_in_svg, place_in};
pub use told::offset_of;
pub(crate) use resolved::words;
pub use paint::radius_of;
pub(crate) use build::{is_list_box, line_width, selected_option};
pub(crate) use between::between_registered;
pub(crate) use changes::{is_movable, movable, Movable, PageMoves};
pub use changes::{covers, Change};
mod border_image;
pub(crate) use build::indent_words;
pub(crate) use text_stroke::line_color as text_stroke_color;
pub(crate) use apply::{chooses_or_calls, computed_where_declared, has_substitution, siblings_counted};
pub use apply::{MAX_SUBSTITUTED_BYTES, MAX_VARIABLE_BYTES};
mod build;
mod combine;
mod conditional;
pub(crate) use conditional::{style_holds, Function, Functions};
mod compute;
pub use compute::svg_values;
mod containers;
#[doc(hidden)]
pub use compute::{matched_hits, set_matched_cache};
pub(crate) mod counter_styles;
mod density;
pub mod emphasis;
mod text_stroke;
mod facts;
mod finish;
mod first_line;
pub(crate) mod grid;
mod hints;
mod joins;
mod lazy_images;
mod light;
pub mod motion_path;
pub(crate) mod mathml;
pub use mathml::MathBudget;
mod moments;
pub use moments::Moment;
pub use moments::longhands;
pub(crate) mod paint;
pub(crate) mod pseudo;
pub(crate) mod resolved;
pub(crate) use resolved::shadows_text;
mod ruby;
pub(crate) mod scroll_parts;
mod small_caps;
mod snap;
pub mod spatial;
mod states;
mod structure;
mod taken;
mod tracks;
mod told;
mod text_case;
mod text_items;

pub use containers::CONTAINER_ROUNDS;
pub use compute::escape_data_string;
pub mod written;
mod written_values;
pub use tracks::LaidTracks;
pub use resolved::UsedBox;
pub use lazy_images::LazyImages;
pub use structure::{DomChanges, Restructured, ASLEEP, DEFINED, REFUSED};
pub mod transform;
mod unread;
pub mod view_transition;

/// A CSS colour as straight 0xRRGGBBAA (the C# `HtmlCssCompiler.ParseColor`): what an SVG image's paints are read with.
pub use paint::parse_color;

use crate::by_element::{ByElement, NumberOf};
use crate::casing::InvariantCase;
use crate::cascade::{Cascade, CascadeSeed, Loader, Media, Origin, SheetInput, Trees};
use std::cell::RefCell;
use crate::computed::{CompiledScrollbar, Computed};
use crate::html::{self, Dom, ElementId, DOCUMENT};
use crate::node::{NodeId, Tree};
use crate::site::AskedAs;
use crate::ui::{lot48, UiOverflow, UiTextDirection, UiWritingMode};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

pub type ImageSizeFn = Rc<dyn Fn(&str) -> Option<(f64, f64)>>;
/// What the picture an address names covers above an alpha (`shape-image-threshold`), None for one the page may not read
/// (CSS Shapes 1 §3.2: another origin's without CORS) or that is not there.
pub type ImageRowsFn = Rc<dyn Fn(&str, f64) -> Option<crate::clip_path::ImageRows>>;
pub type FontMetricsFn = Rc<dyn Fn(&str, f64) -> Option<(f64, f64)>>;
pub type TextWidthFn = Rc<dyn Fn(&str, f64, &str) -> Option<f64>>;
pub type FontAscentFn = Rc<dyn Fn(&str, f64) -> Option<f64>>;
pub type ResolveFn = Rc<dyn Fn(&str) -> Option<String>>;
pub type MathFontFn = Rc<dyn Fn(&str) -> Option<std::sync::Arc<crate::math_font::MathFont>>>;

/// The platform a page is compiled for (`LilyPlatform`): its attributes on the root element.
#[derive(Clone, Debug, Default)]
pub struct Platform {
    pub platforms: String,
    pub target: String,
}

pub const PLATFORM_ATTRIBUTE: &str = "data-lily-platform";
pub const TARGET_ATTRIBUTE: &str = "data-lily-target";

/// How a family's face is picked for a weight among the weights it has (the C# `LilyWeightMatching`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WeightMatching {
    /// CSS Fonts 4 §5.2: between 400 and 500, up to 500 then down then up; below 400, down then up; above 500, up then
    /// down.
    Css,
    /// DirectWrite's, as Edge 158 draws installed fonts on Windows (measured on Segoe UI: 500 is Semibold, 750 Bold, where
    /// CSS takes Regular and Black): the nearest weight, on a tie the lighter below 400 (325 is Light) and the heavier
    /// from it (650 is Bold, 800 Black).
    DirectWrite,
}

/// The title bar area a Window Controls Overlay leaves to the page, in CSS pixels: from `x` (the window's own buttons
/// on the left, if any) to `right` short of the viewport's right edge (the buttons on the right), `y` down, `height`
/// tall. Its width follows the viewport's (`env(titlebar-area-width)`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TitlebarArea {
    pub x: f64,
    pub y: f64,
    pub right: f64,
    pub height: f64,
}

/// `CompileOptions`.
#[derive(Clone)]
pub struct CompileOptions {
    pub stylesheets: Vec<String>,
    pub load_stylesheet: Option<Loader>,
    pub viewport_width: f64,
    pub viewport_height: f64,
    /// The small and the large viewport (CSS Values 4 §6.1.2): the window with its dynamic parts shown (a phone's
    /// address bar, an on-screen keyboard) and hidden, each width and height. None: the viewport (a desktop window has
    /// none). sv* units are of the small one, lv* and the UA-default v* of the large one, dv* of the viewport as it is.
    pub small_viewport: Option<(f64, f64)>,
    pub large_viewport: Option<(f64, f64)>,
    /// The colour scheme `prefers-color-scheme` is answered with: Some(true) dark, Some(false) light, None the
    /// platform's (as Edge follows the system's theme: `site::platform_dark`).
    pub color_scheme_dark: Option<bool>,
    /// The density of the screen it is compiled for; None: the device's (`device::set_pixel_ratio`).
    pub pixel_ratio: Option<f64>,
    /// `prefers-reduced-motion` it is compiled for; None: the user's (`motion_preference::reduced_motion`).
    pub less_motion: Option<bool>,
    /// The title bar area of a window with a Window Controls Overlay (an installed app drawing its own title bar):
    /// `env(titlebar-area-*)` then answer it; None (a browser's tab, a window with its system title bar): they are
    /// undefined and their fallbacks are used.
    pub titlebar_area: Option<TitlebarArea>,
    /// Shown as a browser running its scripts shows it (Edge; the default): a noscript is not rendered, its content
    /// raw text as the HTML parser reads it then.
    pub scripting: bool,
    pub root_id: Option<String>,
    pub standards_mode: Option<bool>,
    pub xhtml: bool,
    pub scrollbar_width: f64,
    pub thin_scrollbar_width: f64,
    pub font_faces: Option<HashSet<String>>,
    pub installed_families: Option<HashSet<String>>,
    pub best_effort: bool,
    pub states: bool,
    pub platform: Option<Platform>,
    pub image_size: Option<ImageSizeFn>,
    /// For a float's `shape-outside` of an image; None: the lines keep to its margin box.
    pub image_rows: Option<ImageRowsFn>,
    pub font_metrics: Option<FontMetricsFn>,
    pub text_width: Option<TextWidthFn>,
    /// Font fallback by character (`crate::fallback`; `fallback::platform` asks the engine, as Edge 158 picks fonts on
    /// Windows): a text whose face lacks some of its characters is split into runs, each with the family that draws it,
    /// and becomes leaves of their own in an anonymous inline box. None: a text is in its face only.
    pub font_fallback: Option<crate::fallback::FontFallbackFn>,
    /// A face's ascent at a size, rounded as Blink rounds it (its FontMetrics' ascent): where a list item's disc, circle
    /// or square goes and how big it is; None when the face is not known (0.9 em is taken then).
    pub font_ascent: Option<FontAscentFn>,
    pub resolve_image: Option<ResolveFn>,
    /// The address a page of the web reads its own from when its `<base href>` says another than its own; the compilation's
    /// to find (`Compilation::new`).
    pub base: Option<Rc<str>>,
    /// A face's OpenType MATH table, by face name (`cambria math`): MathML boxes take their distances from it. None, or
    /// None for a face: MathML Core's fallbacks (no MATH table).
    pub math_font: Option<MathFontFn>,
    /// The assembly glyphs the page shares with its frames, and this document's key in it (`MathBudget::key`); None:
    /// the document's own budget (`mathml::MAX_PAGE_ASSEMBLY_GLYPHS`).
    pub math_budget: Option<(Rc<mathml::MathBudget>, u64)>,
    /// The static site the page belongs to (its folder, the page's folder): an iframe's `src` names a file of it.
    /// None: only `srcdoc` iframes have a page.
    pub site: Option<(String, String)>,
    /// Whether iframes' scripts may run; true by default.
    pub iframe_scripts: bool,
    /// How an installed family's weights are matched: as DirectWrite does on Windows, where Edge leaves the choice to it,
    /// as CSS Fonts 4 says elsewhere.
    pub weight_matching: WeightMatching,
    /// The page's stylesheets as its last compilation parsed them (a live page compiled again after its scripts changed
    /// its DOM): the same ones are not parsed again. None: each compilation parses them.
    pub cascade_seed: Option<Rc<RefCell<CascadeSeed>>>,
    /// The compilation kept with the page even without states (a page whose scripts change it: its DOM's changes are
    /// compiled into its tree, `CompiledPage::restructure`).
    pub keep_compilation: bool,
    /// What is under an element with `display: none` makes no node (`Compilation::makes_no_node`), as it makes no box in a
    /// browser: its values are computed when they are asked for (`resolved`), its nodes made when it is shown. A page
    /// of YouTube holds two elements of three so. False: a node for each of them, hidden.
    pub sparse_hidden: bool,
    /// The page's matching over its compilations and restyles (`selector::MatchWindow`): a live page compiled again
    /// after its scripts changed it goes on in its second, and stays refused once refused. None: the compilation's own.
    pub match_window: Option<crate::selector::PageWindow>,
    /// The pictures of its lazy images are asked for once the host says that they are near the window
    /// (`CompiledPage::images_near`), and what the page asked for of them over its compilations. None: with the others.
    pub lazy_images: Option<Rc<LazyImages>>,
}

impl Default for CompileOptions {
    fn default() -> Self {
        CompileOptions {
            stylesheets: Vec::new(),
            load_stylesheet: None,
            viewport_width: 1000.0,
            viewport_height: 1000.0,
            small_viewport: None,
            large_viewport: None,
            color_scheme_dark: None,
            pixel_ratio: None,
            less_motion: None,
            titlebar_area: None,
            scripting: true,
            root_id: None,
            standards_mode: None,
            xhtml: false,
            scrollbar_width: 15.0,
            thin_scrollbar_width: 10.0,
            font_faces: None,
            installed_families: None,
            best_effort: false,
            states: true,
            platform: None,
            image_size: None,
            image_rows: None,
            font_metrics: None,
            text_width: None,
            font_fallback: None,
            font_ascent: None,
            resolve_image: None,
            base: None,
            math_font: None,
            math_budget: None,
            site: None,
            iframe_scripts: true,
            weight_matching: if cfg!(windows) { WeightMatching::DirectWrite } else { WeightMatching::Css },
            cascade_seed: None,
            keep_compilation: false,
            sparse_hidden: false,
            match_window: None,
            lazy_images: None,
        }
    }
}

/// An element's node, what it alone cannot be compiled with, and what of its paint is not drawn.
#[derive(Clone, Debug)]
pub struct CompiledElement {
    pub(crate) element: ElementId,
    pub tag: String,
    pub node: NodeId,
    pub unsupported: Vec<String>,
    pub not_drawn: Vec<String>,
}

/// The viewport's overflow, scrollbar width, canvas colour, scrollbar style, window border preference, and
/// what it does past its vertical ends (`overscroll_y`).
#[derive(Clone, Debug, Default)]
pub struct CompiledViewport {
    pub overflow: UiOverflow,
    /// The principal writing mode and direction (CSS Writing Modes 3 §8), which the window takes from its page: a page
    /// written from right to left starts at the window's right, whatever its width, and so do the boxes fixed in it.
    pub writing_mode: UiWritingMode,
    pub text_direction: UiTextDirection,
    pub scrollbar_width: f64,
    pub canvas_rgba: u32,
    pub scrollbar: Option<CompiledScrollbar>,
    pub overscroll_y: Overscroll,
    pub window_border: WindowBorder,
    /// The root element's used colour scheme is dark (CSS Color Adjust 1 §2.1): a window's canvas left to the host is
    /// then Canvas's dark colour, as Chromium's, not white (`site::viewport_root_in`).
    pub dark: bool,
    /// The colour the host puts under a page that paints no canvas (`site::viewport_root_in`'s `canvas`: white for a
    /// window, transparent for an iframe), kept so that a script's change of the canvas paints the viewport's node as
    /// that function did (`CompiledPage::restructure`); 0 until the page is given its viewport's node.
    pub host_canvas: u32,
    /// The host lets this page scroll by nothing (`site::viewport_root_in`: an iframe with `scrolling=no`), whatever its
    /// `overflow`.
    pub no_scrolling: bool,
}

impl CompiledViewport {
    /// The viewport's node's overflow: the window's, its scrollbar on the right though its lines run right to left.
    pub fn shown_overflow(&self) -> UiOverflow {
        let to_the_left = self.text_direction == UiTextDirection::Rtl && self.writing_mode == UiWritingMode::HorizontalTb;
        if to_the_left { UiOverflow(self.overflow.0 | lot48::OVERFLOW_BAR_ON_RIGHT) } else { self.overflow }
    }

    /// The colour the viewport's node paints: the page's canvas; else the host's, Canvas's dark colour for a window's page
    /// of a dark used scheme (as Chromium's).
    pub fn shown_canvas(&self) -> u32 {
        match self.canvas_rgba {
            0 if self.dark && self.host_canvas == 0xFFFF_FFFF => crate::site::CANVAS_DARK,
            0 => self.host_canvas,
            page => page,
        }
    }
}

/// Optional host window frame chrome hints read from the root element (`window-border`, `window-border-inactive`,
/// `window-radius`, or exported MOSS tokens `--lf-window-border*` / `--lf-window-radius`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WindowBorder {
    pub active: Option<u32>,
    pub inactive: Option<u32>,
    pub radius: Option<f32>,
}

/// `overscroll-behavior` on one axis (CSS Overscroll Behavior 1 §3). Only the root element's reaches the viewport: unlike
/// `overflow`, the body's is not propagated (§3, note). `Contain` keeps the viewport's own effect (the elastic band) and
/// stops what would chain past it (a system's navigation gesture); `None` stops the effect too.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Overscroll {
    #[default]
    Auto,
    Contain,
    None,
}

impl Overscroll {
    /// The y axis of an `overscroll-behavior` shorthand's value (`x [y]`, one value both), or of a longhand's; None when
    /// it is no such value. A CSS-wide keyword is the initial value (the property is not inherited, and the root's parent
    /// has the initial value).
    pub fn parse_y(value: &str, shorthand: bool) -> Option<Overscroll> {
        let words: Vec<String> = value.split_ascii_whitespace().map(lower_invariant).collect();
        let word = match (words.len(), shorthand) {
            (1, _) => &words[0],
            (2, true) => &words[1],
            _ => return None,
        };
        match word.as_str() {
            "auto" | "initial" | "unset" | "inherit" | "revert" | "revert-layer" => Some(Overscroll::Auto),
            "contain" => Some(Overscroll::Contain),
            "none" => Some(Overscroll::None),
            _ => None,
        }
    }

    /// Its name, as a bundle's `overscroll-y` carries it.
    pub fn name(self) -> &'static str {
        match self {
            Overscroll::Auto => "auto",
            Overscroll::Contain => "contain",
            Overscroll::None => "none",
        }
    }
}

/// `CompiledPage`: the root node (None when the page is not compiled), the elements, what was reported.
#[derive(Default)]
pub struct CompiledPage {
    pub root: Option<NodeId>,
    pub tree: Tree,
    pub elements: Vec<CompiledElement>,
    pub unsupported: Vec<String>,
    pub warnings: Vec<String>,
    pub viewport: Option<CompiledViewport>,
    pub not_drawn: Vec<String>,
    /// The document it was compiled from (what scripts change, and what is compiled again).
    pub dom: Dom,
    /// The node each element became when the page was built.
    pub built: NumberOf<NodeId>,
    /// What the page's states (`:hover`, `:focus`, media queries…) restyle from: None when it has none.
    pub(crate) compilation: Option<Box<Compilation>>,
}

impl CompiledPage {
    /// A prepared host may defer building this page's live compilation until
    /// the first viewport, theme or DOM change. Check the actual cascade,
    /// including linked sheets and selectors nested in functional pseudos.
    pub fn can_defer_styles(&mut self) -> bool {
        self.root.is_some() && self.unsupported.is_empty() && self.compilation.as_mut().is_some_and(|c| {
            !c.cascade.has_states() && !c.cascade.has_container_queries() && c.container_units.is_empty() && !c.cascade.has_starting_style()
                && c.cascade.keyframes.is_empty() && c.cascade.font_faces.is_empty()
                && c.cascade.registered.is_empty() && c.cascade.unsupported.is_empty()
        })
    }

    /// The rules that match `element` of its DOM, as an inspector shows them (`Cascade::matched_rules`): none without
    /// a kept compilation (`CompileOptions::keep_compilation`).
    pub fn matched_rules(&mut self, element: crate::html::ElementId) -> Vec<crate::cascade::MatchedRule> {
        let Some(compilation) = self.compilation.as_deref_mut() else { return Vec::new() };
        let Some(e) = self.dom.nodes.get(element) else { return Vec::new() };
        let inline = e.attr("style").map(str::to_string);
        compilation.cascade.matched_rules(&self.dom, element, inline.as_deref())
    }

    /// The page refused (the matching past its budget, `selector::MAX_MATCH_STEPS`): nothing of it drawn, its reason
    /// first among what it could not compile, in place of the rules the matching gave up on past it.
    pub(crate) fn refuse(&mut self, why: String) {
        self.root = None;
        let past = crate::selector::past_budget();
        self.unsupported.retain(|u| !u.starts_with(&past));
        self.unsupported.insert(0, why);
    }
}

/// Properties that do not move a box: paint, interaction, and what only other layout modes read.
pub const IGNORED: &[&str] = &["background", "background-color", "background-image", "background-position", "background-size", "background-repeat", "background-clip", "background-origin", "background-attachment", "background-blend-mode", "color", "border-color", "border-left-color", "border-top-color", "border-right-color", "border-bottom-color", "border-inline-color", "border-block-color", "border-radius", "border-top-left-radius", "border-top-right-radius", "border-bottom-left-radius", "border-bottom-right-radius", "border-image", "border-image-source", "border-image-slice", "border-image-width", "border-image-outset", "border-image-repeat", "outline", "outline-color", "outline-style", "outline-width", "outline-offset", "cursor", "box-shadow", "text-shadow", "text-decoration", "text-decoration-line", "text-decoration-color", "text-decoration-style", "-webkit-text-decoration", "-webkit-text-decoration-line", "-webkit-text-decoration-color", "-webkit-text-decoration-style", "opacity", "z-index", "filter", "backdrop-filter", "mix-blend-mode", "isolation", "visibility", "pointer-events", "user-select", "-webkit-user-select", "will-change", "caret-color", "accent-color", "appearance", "-webkit-appearance", "list-style", "list-style-type", "list-style-image", "counter-reset", "counter-increment", "counter-set", "font-variant", "font-feature-settings", "font-variant-ligatures", "font-variant-numeric", "-moz-osx-font-smoothing", "text-rendering", "image-rendering", "object-fit", "object-position", "resize", "scroll-behavior", "scrollbar-color", "overscroll-behavior", "touch-action", "mask", "mask-image", "clip-path", "print-color-adjust", "-webkit-print-color-adjust", "color-scheme", "forced-color-adjust", "unicode-bidi", "content", "overflow-clip-margin", "-webkit-tap-highlight-color", "orphans", "widows", "page-break-before", "page-break-after", "page-break-inside", "break-before", "break-after", "break-inside", "speak", "fill", "stroke", "stroke-width", "font-palette", "text-size-adjust", "-webkit-text-size-adjust", "-webkit-text-fill-color", "empty-cells", "column-rule", "column-fill", "overflow-anchor", "overscroll-behavior-x", "overscroll-behavior-y", "overscroll-behavior-block", "overscroll-behavior-inline", "text-anchor", "text-underline-position", "font-variant-alternates", "text-decoration-skip-ink", "column-span", "-webkit-box-lines", "-webkit-box-flex-group"];

/// Inherited properties the compiler reads (`user-select` included because `ComputedStyle::inherit_from` propagates `selectable`).
pub const INHERITED: &[&str] = &["font-size", "line-height", "font-family", "font-weight", "font-style", "text-align", "text-align-last", "text-combine-upright", "text-justify", "text-autospace", "text-fit", "direction", "white-space", "letter-spacing", "word-spacing", "writing-mode", "text-transform", "text-indent", "word-break", "overflow-wrap", "word-wrap", "line-break", "text-orientation", "hyphens", "text-wrap", "text-wrap-mode", "text-wrap-style", "white-space-collapse", "font-stretch", "font-kerning", "math-depth", "math-style", "math-shift", "user-select", "-webkit-user-select", "text-underline-offset", "ruby-align", "ruby-position", "ruby-overhang", "text-emphasis-style", "text-emphasis-color", "text-emphasis-position", "-webkit-text-stroke-width", "-webkit-text-stroke-color", "font-optical-sizing", "font-variation-settings", "font-size-adjust", "font-synthesis", "font-synthesis-weight", "font-synthesis-style", "font-synthesis-small-caps", "quotes", "tab-size", "hyphenate-limit-chars", "hyphenate-character", "-webkit-font-smoothing", "image-orientation"];
pub const INVALID_PREFIX: &str = "ignored, invalid CSS: ";

/// Compiles the page `html` with `options`.
pub fn compile(html: &str, options: CompileOptions) -> CompiledPage {
    compile_dom(html::parse_with(html, options.xhtml, options.scripting), options)
}

/// Keep the same host attributes when restoring a prepared page.
pub fn mark_platform(dom: &mut Dom, options: &CompileOptions) {
    if let Some(platform) = &options.platform {
        if let Some(h) = dom.find(DOCUMENT, "html") {
            dom[h].try_add_attr(PLATFORM_ATTRIBUTE, platform.platforms.clone());
            dom[h].try_add_attr(TARGET_ATTRIBUTE, platform.target.clone());
        }
    }
}

/// Compiles a document already read (or changed since: scripts change it, and it is compiled again).
pub fn compile_dom(mut dom: Dom, options: CompileOptions) -> CompiledPage {
    let _measured = options.pixel_ratio.map(crate::device::Measured::at);
    mark_platform(&mut dom, &options);
    // An HTML page's declarative shadow roots (`<template shadowrootmode>`): compiled as its flat tree, as its scripts
    // give it once they attached them (a host that gives the scripts the page's DOM keeps the one it read: `html::flat_tree`).
    if !options.xhtml
        && let Some(flat) = html::flat_tree(&dom)
    {
        dom = flat;
    }
    let root = match &options.root_id {
        None => dom.find(DOCUMENT, "html"),
        Some(id) => dom.find_by_id(DOCUMENT, id),
    };
    let Some(root) = root else {
        let why = match &options.root_id {
            None => "no html element".to_string(),
            Some(id) => format!("no element with id '{id}'"),
        };
        return CompiledPage {
            root: None,
            tree: Tree::default(),
            elements: Vec::new(),
            unsupported: vec![why],
            warnings: Vec::new(),
            viewport: None,
            not_drawn: Vec::new(),
            dom,
            built: Default::default(),
            compilation: None,
        };
    };
    let mut compilation = Compilation::new(options, dom);
    crate::site::mark(|| "page's rules ready".into());
    let mut page = compilation.run(root);
    crate::site::mark(|| format!("page built ({:.1} ms for its fonts)", f64::from(crate::site::fonts_waited()) / 1000.0));
    // What it holds of the budget it shares (with its page, or its frames).
    compilation.settle_math_budget(false);
    if let Some(seed) = &compilation.options.cascade_seed {
        compilation.cascade.keep_indexes(seed);
    }
    page.tree.share_equal_styles();
    // The compilation stays with the page when it has states, with only what they read kept.
    if page.root.is_some()
        && compilation.options.states
        && (compilation.options.keep_compilation
            || compilation.cascade.has_states()
            || compilation.cascade.has_conditions()
            || !compilation.viewport_elements.is_empty())
    {
        std::mem::swap(&mut compilation.dom, &mut page.dom);
        compilation.trim();
        std::mem::swap(&mut compilation.dom, &mut page.dom);
        // One copy of each style for the nodes and the computed values kept.
        let mut styles = crate::node::Styles::default();
        page.tree.intern_styles(&mut styles);
        // Room for a restyling pass's nodes (a hover builds a few, dropped once it is patched): without it the first
        // pass copied the whole tree into one twice as large (15 MB more on big-wikipedia-earth, all of it touched).
        // As many as the page has, up to 4,096: room never used is never touched, but on Windows a block that large is
        // committed whole, private bytes for as long as the page (4,096 nodes for a page of 60: 2.9 MB of a tool
        // window's 40). A small page's pass that builds more grows a small array.
        let room = structure::pass_room(page.tree.nodes.len());
        page.tree.nodes.reserve_exact(room);
        // (Values shared by several elements, as the pass's cache gave them, stay shared: interned once, by the copy they
        // share; the copies replaced are held until the end, so that no address is taken again by another.)
        let mut interned: HashMap<*const Computed, (Rc<Computed>, Rc<Computed>)> = HashMap::new();
        for c in compilation.computed.values_mut() {
            let at = Rc::as_ptr(c);
            if let Some((_, done)) = interned.get(&at) {
                *c = Rc::clone(done);
                continue;
            }
            let mut own = Computed::clone(c);
            own.style = own.style.interned(&mut styles);
            let own = Rc::new(own);
            interned.insert(at, (std::mem::replace(c, Rc::clone(&own)), own));
        }
        drop(interned);
        compilation.root_parent.style = compilation.root_parent.style.interned(&mut styles);
        page.compilation = Some(Box::new(compilation));
    }
    page
}

/// `Compilation::counters_at`'s place for an element, or for its ::after.
pub(crate) fn noted_place(element: ElementId, after: bool) -> usize {
    2 * element + after as usize
}

/// The character before the text to come, in the inline boxes around it.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Said {
    /// None: a line starts, or a box that is no text is there.
    Nothing,
    One(char),
    /// What the page's boxes have before this one, which is built again.
    Before(NodeId),
}

/// One page being compiled: its cascade, and what it found.
pub struct Compilation {
    pub(crate) options: CompileOptions,
    pub(crate) dom: Dom,
    pub(crate) cascade: Cascade,
    pub(crate) unsupported: HashSet<String>,
    pub(crate) warnings: HashSet<String>,
    pub(crate) not_drawn: HashSet<String>,
    pub(crate) computed: ByElement<Rc<Computed>>,
    /// The font list and the language of the elements whose values are not kept (`trim`), when they are not their
    /// parent's: which of them a new font draws (`drawn_in`).
    pub(super) own_fonts: HashMap<ElementId, (crate::atom::Atom, Option<crate::atom::Atom>)>,
    /// Of the elements whose computed values are let go (`trim`), those that say of their picture what its address does not
    /// (`light::apart`).
    pictures_apart: HashSet<ElementId>,
    pub(crate) root_font_size: f64,
    /// What the viewport's permanent scrollbars take of its width and height, which its units are less of
    /// (`Compilation::permanent_bars`).
    pub(crate) viewport_bars: (f64, f64),
    /// The root element's values, for the units of its font and line height (`rlh`, `rex`, `rch`, `rcap`, `ric`).
    pub(super) root_text: Option<Rc<Computed>>,
    pub(crate) tree: Tree,
    // PseudoElements.
    pub(crate) pseudo_of: HashMap<ElementId, crate::cascade::OfPseudo>,
    pub(crate) pending_after: Option<(NodeId, Computed, Option<String>)>,
    /// How deep `build` is in the element tree (`build::MAX_BUILD_DEPTH`).
    pub(crate) build_depth: usize,
    // States.
    pub(crate) root_element: Option<ElementId>,
    /// The document is in quirks mode; its lines are as high as what they hold (`html::has_line_quirk`).
    pub(crate) quirks: bool,
    pub(crate) line_quirk: bool,
    /// What the page's requests say of it, by the place of the element that asks.
    pub(crate) referrer: PageReferrer,
    /// The body's colour, which the tables of a page in quirks mode take (`quirks::BODY_COLOR`), whether one took it, and
    /// whether it changed after: the page is then compiled again.
    pub(super) body_color: Option<(u32, bool)>,
    pub(super) body_color_taken: bool,
    pub(super) body_recoloured: bool,
    pub(crate) root_parent: Computed,
    pub(crate) node_of: NumberOf<NodeId>,
    pub(crate) element_of: NumberOf<ElementId>,
    pub(crate) hidden_elements: HashSet<ElementId>,
    pub(crate) moved_to_viewport: HashMap<NodeId, (bool, bool)>,
    /// What the viewport was made from: the html element's and the body's overflow and background before it took them,
    /// their colour as the last change of the DOM left it (`structure.rs`, `keep_viewport_inputs`).
    pub(crate) viewport_inputs: HashMap<NodeId, (crate::ui::UiOverflow, u32, Option<Box<crate::node::Image>>, (UiWritingMode, UiTextDirection))>,
    /// The viewport's overflow and the canvas's colour a restyle took again (`Compilation::take_viewport_again`), for the
    /// page to put on its viewport (`CompiledPage::viewport_restyled`).
    pub(crate) viewport_taken: (Option<crate::ui::UiOverflow>, Option<u32>),
    /// The root element's `overscroll-behavior` on the y axis, the viewport's (`CompiledViewport::overscroll_y`).
    pub(crate) root_overscroll_y: Overscroll,
    /// The root element's window border/radius preference (`CompiledViewport::window_border`).
    pub(crate) root_window_border: WindowBorder,
    /// The root element's used colour scheme is dark (`CompiledViewport::dark`).
    pub(crate) root_dark: bool,
    /// `apply_declarations`' first pass: each declaration applied to the element's values in place, not to a copy kept
    /// only when it applies (`apply`); and whether one did not, the pass then made again from the values it started
    /// with, each on a copy.
    pub(crate) apply_in_place: bool,
    pub(crate) apply_refused: bool,
    /// The value applied has its units resolved (`apply`): its lengths in px are already in the element's zoom, not
    /// to be scaled again by `resolve_units`.
    pub(crate) units_resolved: bool,
    pub(crate) pass: Option<states::RestylePass>,
    pub(crate) state_rules: HashMap<ElementId, Vec<usize>>,
    pub(crate) page_state: states::PageState,
    /// Each `font-family` list as the page wrote it, by the lower-case one kept computed (`resolved_style`).
    pub(crate) family_names: HashMap<Box<str>, String>,
    /// What each of `page_state`'s states (the pointer's, the press's, the focus's) is on as the page was last built.
    pub(crate) state_chains: [states::StateChain; 3],
    pub(crate) conditions_of: HashMap<ElementId, Vec<Rc<[String]>>>,
    pub(crate) unapplied: u32,
    /// How many times a change took a box out of the layout (`states::withdraw`, the C# Withdrawn).
    pub(crate) withdrawn: u32,
    /// Whether a change that gives an element other boxes adds the new ones and takes the old ones out of the tree (the
    /// C# Restructures, true there: its view takes the tree as it is then). False by default here: the bundle writer's
    /// tree is the compiled page's, and the host's live states patch its nodes by their places (a resize that leaves
    /// boxes unapplied compiles the page again).
    pub(crate) restructures: bool,
    /// The elements whose visibility is drawn otherwise than they compute it while a transition or an animation of it
    /// runs (Blink's `CSSVisibilityInterpolationType`: between visible and not, every point inside the interval is
    /// visible): `states::compute_visibility`. Held by a change only where `holds_visibility` (a live page's host runs
    /// the transitions; a bundle's states are compiled in no time), moved by the host (`CompiledPage::animate_visibility`).
    pub(crate) visibility_held: HashMap<ElementId, states::HeldVisibility>,
    /// The elements the host just gave a visibility, or gave theirs back: their next compute takes that as it is.
    pub(crate) visibility_set: HashSet<ElementId>,
    /// The declarations the host's animations give an element at this moment, for properties its runner does not
    /// interpolate (a script animation's discrete ones): the cascade's animations origin, applied by `compute` over the
    /// element's normal declarations and under its important ones (`CompiledPage::animate_declarations`).
    pub(crate) animated: HashMap<moments::Moved, Vec<crate::css_parser::Declaration>>,
    /// The animations that give declarations of the moment, by whose they are, as they were last compiled: a restyle
    /// for another moment of them (`moment`: the elements it is for) compiles none of their keyframes again. With each,
    /// whether its keyframes read the viewport's size.
    pub(crate) moving: HashMap<moments::Moved, (Vec<crate::motion::Animation>, bool)>,
    pub(crate) moment: HashSet<ElementId>,
    /// The keyframe's declarations whose computed values are being read (`moving_values`), over its element's own.
    pub(crate) keyframe: Option<Vec<Rc<crate::css_parser::Declaration>>>,
    /// The declarations the host's transitions give an element at this moment: the cascade's transitions origin, over
    /// all others (CSS Cascade 5 §6.1).
    pub(crate) moving_over: HashMap<moments::Moved, Vec<crate::css_parser::Declaration>>,
    /// The declarations each element had, when it was last computed, of what a transition may move by such ones
    /// (`changes.rs`); those of the element being computed.
    pub(crate) movable_of: HashMap<moments::Moved, Movable>,
    pub(crate) movable_now: Option<Movable>,
    /// What the elements whose transitions are of `display` computed last (`hold_display`), and the registered custom
    /// properties of those whose transitions are of them (`registered_changed`).
    pub(crate) displayed: HashMap<ElementId, crate::atom::Atom>,
    pub(crate) registered_was: HashMap<moments::Moved, Vec<(String, String)>>,
    /// The elements a script moves (`light.rs`).
    moved_by_script: light::Moving,
    /// The drop-down lists their page draws (`base_select.rs`).
    pub(crate) base_selects: HashSet<ElementId>,
    /// Whether the page has colours that are not of the old notations (`Computed::wide`), and how many elements a change
    /// of the page has given others to by declarations.
    pub(crate) wide_page: bool,
    /// The page's sheets have a transition that flips (`changes::brings_flips`): all that its elements declare is kept.
    pub(crate) flips_page: bool,
    /// Of each element an inline svg draws that has transitions: what they move as it was last drawn, and the transitions.
    pub(crate) drawn_by_svg: HashMap<ElementId, (Vec<(String, String)>, Vec<crate::motion::TransitionSpec>)>,
    /// Those of an svg that a transition gives something at this moment (`moving_over`), by the svg.
    pub(crate) moved_in_svg: HashMap<ElementId, Vec<ElementId>>,
    /// Whether it may move sizes between a keyword and a length (`interpolate-size`, `calc-size()`).
    pub(crate) sizes_page: bool,
    pub(crate) colours_declared: usize,
    /// The elements whose `::before` or `::after` has transitions: their values are kept for it (`trim`).
    pub(crate) pseudo_moves: HashSet<moments::Moved>,
    /// What the changes since the host last asked gave them, before and after (`CompiledPage::take_changes`).
    pub(crate) changes: Vec<(moments::Moved, String, String, String)>,
    /// Whether what is built again is for another moment of the host's animations and transitions: no change of the
    /// page.
    pub(crate) momentary: bool,
    /// The declaration of an element whose computed value is being read as if it won over all of its own.
    pub(crate) last_word: Option<(moments::Moved, Rc<crate::css_parser::Declaration>)>,
    /// The text's colour of the elements with transitions that hold nothing, whose values are not kept (`trim`), for a
    /// transition of it to start from (`drawn_colour`).
    pub(crate) untold_colours: HashMap<ElementId, u32>,
    /// All an element declared before a change, while its values of then are read (`changes::flipped`).
    pub(crate) listed: Option<(moments::Moved, Movable)>,
    pub(crate) holds_visibility: bool,
    /// How many changes added or took out boxes.
    pub(crate) restructured: u32,
    /// The kept nodes whose child list a change made another since the host last took them (`take_reparented`): a
    /// node reconciled with other children (`structure::reconcile`) or rearranged by a restyle (`states::rearrange`). The
    /// host's places follow the tree from these alone (`LiveStates::retree`), rather than walking all of it. Some may
    /// be listed more than once, or have the children they had; none whose list changed is left out. Meaningless once
    /// the tree is compacted (its ids are others then): the host walks it whole.
    pub(crate) reparented: Vec<NodeId>,
    /// The counters where the page's build met each element (true: its ::after), once it uses counters (the C#
    /// countersAt): a change builds an element again from its own.
    /// (`noted_place`.)
    pub(crate) counters_at: ByElement<Rc<pseudo::CountersNoted>>,
    /// The counters noted at each element's end (what is in it and its ::after counted): what a change goes on from
    /// after an element it keeps (`Compilation::counts_otherwise`).
    pub(crate) counters_end: ByElement<Rc<pseudo::CountersNoted>>,
    /// The elements whose marker, or first letter, was looked a place for in their first line when they were last built,
    /// in whatever box of theirs holds it (`Compilation::line_owner`).
    pub(crate) line_starts: std::collections::HashSet<ElementId>,
    /// The elements whose lines hold rubies (`ruby.rs`), and while they are built, the annotations that wait for their
    /// column, and the columns that wait for their block's end.
    pub(crate) rubies: std::collections::HashSet<ElementId>,
    /// A text of the page has Arabic letters (`join_texts`).
    pub(crate) arabic: bool,
    /// What was last written on the line being built, for the next text's `text-transform: capitalize`.
    pub(crate) said: Said,
    pub(crate) annotations: HashMap<NodeId, ruby::Annotation>,
    pub(crate) columns: HashMap<NodeId, ruby::Column>,
    /// The elements whose first line had a style when they were last built, and what those being built hold for it
    /// (`first_line.rs`).
    pub(crate) first_lined: std::collections::HashSet<ElementId>,
    pub(crate) first_lines: first_line::FirstLines,
    pub(crate) taken: taken::Taken,
    /// Whether the boxes asked about have a line in them (`Compilation::has_line`), while elements are built: a box built
    /// keeps what it holds until they are.
    pub(crate) lines: std::cell::RefCell<Option<HashMap<NodeId, bool>>>,
    /// The elements whose boxes hold the absolute boxes in them, and whether the fixed ones too (`finish::holds`).
    pub(crate) holders: std::collections::HashMap<ElementId, bool>,
    /// The elements being built, where a rule styles the parts of a scroll container (`scroll_parts`); the boxes to put
    /// beside a node just built; the elements that have such boxes.
    pub(crate) scroll_scopes: Vec<scroll_parts::Scope>,
    pub(crate) beside: HashMap<NodeId, scroll_parts::Beside>,
    pub(crate) beside_of: std::collections::HashSet<ElementId>,
    /// The elements built without a picture of theirs, asked and to come, with its address (their ::before's and ::after's,
    /// a background, a mask: each its own): built again once it has come (`CompiledPage::pictures_come`).
    pub(crate) coming: HashMap<ElementId, Vec<String>>,
    /// The boxes that wait for a font in their strut, by its addresses, and whether it is the face their text would have
    /// (`leaf_face`; else `box_face`): one that waits for nothing else is as it was once it comes, but for that
    /// (`struts_again`).
    pub(crate) coming_struts: HashMap<ElementId, (Vec<String>, bool)>,
    /// The lazy images built without theirs, not asked for (`lazy_images.rs`), and how many joined them.
    pub(crate) waiting_images: std::collections::HashSet<ElementId>,
    pub(crate) waiting_revision: u64,
    /// The addresses of the style sheets scripts added that are to come (`CompiledPage::sheet_come`).
    pub(crate) coming_sheets: Vec<String>,
    /// The counters last noted, and as they were (`pseudo::CountersNoted::after` compares with them).
    pub(crate) last_note: Rc<pseudo::CountersNoted>,
    pub(crate) last_counters: Vec<pseudo::Counter>,
    pub(crate) counters_used: bool,
    /// Whether the page's picture shows a counter's value: a `counter()` or `counters()` in a `content`, a marker that
    /// writes its item's number (`pseudo.rs`: `counter_read`). Until one does, where an element is among the others
    /// changes no number that is seen, and a change of children restyles what it reaches only (`structure.rs`). A list
    /// alone does not count: each `ul` has its list-item counter (VS Code's action bars, whose items show no number).
    pub(crate) counters_read: bool,
    /// Where the page's build met each element, counted in the order it builds them (the document's), once it uses
    /// counters; and how far it had counted (`counters_at_place`).
    pub(crate) order_of: NumberOf<u32>,
    pub(crate) counter_seq: u32,
    /// Where the page's build first had a counter (as `order_of`): the elements before had none.
    pub(crate) counters_from: Option<u32>,
    /// For each counter's name, the furthest place (as `order_of`) where its value is shown (u32::MAX: one a change
    /// showed, or an ::after's after the elements in it, place unknown).
    pub(crate) last_read: HashMap<String, u32>,
    /// The counters a change left with other values than noted after some place (nothing then showed them there): from
    /// that place on, showing one fails the change (the page compiled again).
    pub(crate) counters_stale: HashMap<String, u32>,
    /// While an ::after's content is made after the elements in it (its place: after theirs).
    pub(crate) reading_late: bool,
    pub(crate) viewport_width: f64,
    pub(crate) viewport_height: f64,
    pub(crate) viewport_elements: HashSet<ElementId>,
    /// The elements sized in container query units: styled again as their containers are laid out at other sizes.
    pub(crate) container_units: HashSet<ElementId>,
    /// What is applied is a pseudo-element's of `current_element`, which may be its container (`query_size`).
    pub(crate) of_pseudo: bool,
    /// The elements whose values read `sibling-index()` or `sibling-count()`: styled again as their siblings come and go.
    pub(crate) sibling_readers: HashSet<ElementId>,
    /// The children the change under way moved among those of their element that stay (`structure.rs`).
    pub(crate) moved: HashSet<ElementId>,
    /// Those of a change that had a box and get another elsewhere (moved within their parent or into another), with all
    /// that is under them: as put in anew, no transition starts from what they were (Chromium 152).
    pub(crate) placed_anew: HashSet<ElementId>,
    /// The containers the layouts measured (`containers`).
    pub(crate) measured: HashMap<ElementId, containers::Measured>,
    /// Those of them the last layout gave another size than what they hold is styled for, first those no layout before
    /// it measured; each with whether an @container condition then answers otherwise.
    pub(crate) moved_containers: [HashMap<ElementId, bool>; 2],
    pub(crate) counters: Vec<pseudo::Counter>,
    pub(crate) elements_by_id: Option<HashMap<String, ElementId>>,
    pub(crate) uses_viewport: bool,
    /// The element being computed (`compute`): where a container query unit looks for its container.
    pub(crate) current_element: Option<ElementId>,
    /// Whether what is being computed read an attribute (`attr()`) or the element's place among its siblings: not another
    /// element's then.
    pub(crate) reads_attributes: bool,
    /// The font size, out of its zoom, that an `em` in an `if()` or in a function's argument is of: the element's whose value
    /// is being read.
    pub(crate) font_now: f64,
    /// The last `content` declared to what declarations were just applied to.
    pub(crate) content_declared: Option<Rc<crate::css_parser::Declaration>>,
    /// The colour schemes the page supports, what `color-scheme: normal` is (CSS Color Adjust 1 §2.2): its
    /// `<meta name=color-scheme>`'s, as `Computed::color_scheme` keeps them.
    pub(crate) page_scheme: u8,
    /// The elements whose color-scheme offers both light and dark (`follow_scheme`): restyled as the preference changes.
    pub(crate) scheme_elements: HashSet<ElementId>,
    /// The declarations with a var() of each animated element of a page that registers custom properties: what an
    /// animated registered property moves (`keyframe_of`).
    pub(crate) var_dependents: HashMap<ElementId, Rc<Vec<crate::css_parser::Declaration>>>,
    /// The natural size of the replaced element being built (`Node::natural`), None for any other.
    pub(crate) natural: Option<(f64, f64)>,
    /// The last image address asked for its file's natural size, and the answer (`size_of_file`).
    pub(crate) file_size: Option<(String, Option<(f64, f64)>, f64)>,
    /// The node each element became when the page was built (not by a restyling pass).
    pub(crate) built: NumberOf<NodeId>,
    /// The custom properties' layers made (`custom_layer`), by their declarations and the layer they are over.
    pub(crate) custom_layers: HashMap<u64, Vec<Rc<crate::computed::CustomProperties>>>,
    /// The computed values of the pass under way by what was matched and the parent's values (`compute::MatchedCache`,
    /// Chromium's MatchedPropertiesCache): None outside a page's build or a restyle.
    pub(crate) matched: Option<compute::MatchedCache>,
    /// What each MathML element built: its node, its computed values, its display and layout (for its parent's).
    pub(crate) math_built: HashMap<ElementId, mathml::MathBuilt>,
    /// What `mathml`'s core_operator found for each MathML element it was asked of, once its subtree was built (the
    /// audit's counter-check of 2026-11-25, N5); an element built again forgets its own and its ancestors' (`math_forget`).
    pub(crate) math_core: RefCell<HashMap<ElementId, Option<ElementId>>>,
    /// Likewise what `mathml`'s space_like found.
    pub(crate) math_space_like: RefCell<HashMap<ElementId, bool>>,
    /// The vertical extent each MathML element's box takes (its ascent and descent), for its parent's stretchy operators.
    pub(crate) math_metrics: HashMap<ElementId, (f64, f64)>,
    /// The width each MathML element's box takes (its border box, when known here), for its under or over operators that
    /// stretch along the inline axis.
    pub(crate) math_widths: HashMap<ElementId, f64>,
    /// The assembly glyphs the document may hold (its own budget, or what its page and frames leave it, read again at
    /// each restyling pass), and those it holds, by the element whose layout stretched them, with their sum (security
    /// audit R1-b: an element built again gives its own back first, those of the elements a pass does not build again
    /// stay theirs).
    pub(crate) math_budget_limit: u32,
    pub(crate) math_glyphs_held: HashMap<ElementId, u32>,
    pub(crate) math_glyphs_total: u32,
    /// In a pass that keeps the old boxes (patched, not restructured), what the elements built again held before it
    /// (their parts still in the tree).
    pub(crate) math_glyphs_kept: HashMap<ElementId, u32>,
    pub(crate) math_pass_keeps_boxes: bool,
    /// The cascades the page had before its style sheets last changed, the latest last (at most `KEPT_CASCADES`), each
    /// with what its seed said of it: a change back to the same sheets takes one again with its rule indexes and
    /// invalidation sets (`reload_sheets`). VS Code adds a style sheet with each submenu and takes it out with it.
    pub(crate) set_aside: Vec<(crate::cascade::SeedSnapshot, Cascade)>,
    /// The pictures `image-set()`s gave that are of another density than 1, by address (`pick_image_sets`).
    pub(crate) densities: HashMap<String, f64>,
    /// What the seed said of the page's own cascade when that one was made from it (None without a seed): what is
    /// kept with the cascade when it is set aside. The seed itself may say something else by then, another compilation
    /// having started from it.
    pub(crate) seed_then: Option<crate::cascade::SeedSnapshot>,
    /// How many times one was taken again.
    pub(crate) taken_again: u32,
    /// The linked style sheets the document has, read, by address: each read once while a link to it stays in the
    /// document, as a browser fetches them (one whose last link left is forgotten, and read again if linked again).
    pub(crate) linked_sheets: HashMap<String, Rc<str>>,
    /// The shadow trees' lists of style sheets (`Trees::sheets`), as `sheet_inputs` last put them.
    pub(crate) shadow_sheets: Vec<u64>,
    /// The page's matching over its passes (`selector::MAX_MATCH_STEPS_PER_SECOND`), shared with the host that compiles
    /// it again (`CompileOptions::match_window`).
    pub(crate) match_window: crate::selector::PageWindow,
    /// The elements `:has()` was asked of when they were last built, and how (`selector::HAS_BELOW`, `HAS_AFTER`,
    /// `HAS_WIDE`): a change of the DOM they look at builds them again (`has_reach`).
    pub(crate) has_asked: HashMap<ElementId, u8>,
    /// What those asked from another compound than their rule's subject were answered then: a change they look at that
    /// leaves the answers what they were builds nothing again.
    pub(crate) has_answers: HashMap<ElementId, Vec<crate::selector::HasAnswer>>,
    /// The elements around the one `prune_counters` was last asked of, by element: marked with that call's number
    /// (`around_mark`), so that each call marks them anew without clearing (or hashing) anything.
    pub(crate) around: Vec<u32>,
    pub(crate) around_mark: u32,
    /// The faces `face_of` found, by family list, then language, weight and slant; for the site's faces and the
    /// installed families as they were counted (both only grow: once either has, the memo starts again); with each, the
    /// place of its @font-face rule in the cascade's when that has settings of its own (`face_settings`).
    pub(crate) face_memo: FaceMemo,
    /// What was asked for beside a family's first file (`ask_parts`), until a font comes.
    pub(crate) parts_asked: RefCell<Vec<PartsAsked>>,
    /// Whether a text's list began with a family without the space, passed over for its first font (`family_of`).
    pub(crate) spaceless: std::cell::Cell<bool>,
    /// Whether a text's face came of an @font-face rule with settings of its own (`face_settings`).
    pub(crate) rules_set: std::cell::Cell<bool>,
    /// By a platform face: the characters past ASCII known to stay in it (`engine_runs`).
    pub(crate) own_characters: std::cell::RefCell<HashMap<String, HashSet<char>>>,
    /// How many nodes the tree's top reaches, when known: kept by `structure::rebuild_reconciling`, forgotten by a
    /// restyle that adds or takes out boxes (`states::rebuild`).
    pub(crate) live_nodes: Option<usize>,
}

/// A text's face, and the place in the cascade of the @font-face rule it came of when that has settings of its own.
pub(crate) type FoundFace = (String, Option<usize>);

/// `Compilation::face_memo`.
pub(crate) type FaceMemo = RefCell<((usize, usize), HashMap<String, Vec<(Option<String>, i32, (bool, bool, bool), FoundFace)>>)>;

/// The characters whose files were asked for beside their family's first (`Compilation::ask_parts`), for the texts of one
/// family list, weight and slant.
pub(crate) struct PartsAsked {
    of: (crate::atom::Atom, i32, bool),
    /// The page's faces they may be set in, each with its rules' files; none when no rule is for some characters only.
    faces: Vec<(String, Option<std::sync::Arc<Vec<crate::site::FaceSegment>>>)>,
    /// The faces whose file is to come.
    to_come: HashSet<String>,
    ascii: u128,
    others: HashSet<char>,
}

/// How many cascades a compilation keeps beside its own (`Compilation::set_aside`).
pub(crate) const KEPT_CASCADES: usize = 4;

/// The source of the browser's own rules.
pub(super) const DEFAULTS: &str = "the browser's defaults";

impl Compilation {
    pub fn new(options: CompileOptions, dom: Dom) -> Compilation {
        apply::start_substitutions();
        let (mut options, mut dom) = (options, dom);
        read_from_base(&mut options, &dom);
        dom.match_in_any_case(in_quirks_mode(&options, &dom));
        let dark = options.color_scheme_dark.unwrap_or_else(crate::site::platform_dark);
        let media = Media { width: options.viewport_width, height: options.viewport_height, dark, scripting: options.scripting };
        let mut cascade = Cascade::new(media, options.load_stylesheet.clone());
        cascade.any_case = dom.matches_in_any_case();
        if let Some(less) = options.less_motion {
            cascade.set_less_motion(less);
        }
        if let Some(ratio) = options.pixel_ratio {
            cascade.set_ratio(ratio);
        }
        let mut linked_sheets = HashMap::new();
        let mut shadow_sheets = Vec::new();
        // (Its scripts, once they run, say it themselves: what they put in the page is asked for as it says then.)
        let opened = options.cascade_seed.as_ref().is_none_or(|seed| seed.borrow().is_new());
        let referrer = if opened { PageReferrer::of(&dom) } else { PageReferrer::default() };
        referrer.last().into_iter().for_each(crate::site::page_says);
        files_ahead(&options, &dom, &linked_sheets, options.scripting, &referrer);
        let started = std::time::Instant::now();
        let (inputs, unsupported, trees) = sheet_inputs(&options, &dom, &mut linked_sheets, None, &mut shadow_sheets);
        let read = started.elapsed();
        crate::site::mark(|| "page's sheets there".into());
        let sizes_page = inputs.iter().any(|i| compute::moves_sizes(&i.css));
        let wide_page = inputs.iter().any(|i| crate::css_color::is_wide(&i.css));
        let flips_page = inputs.iter().any(|i| changes::brings_flips(&i.css));
        cascade.add_all(inputs, options.cascade_seed.as_deref());
        crate::sheets_ahead::end();
        // LF_TRACE_SHEETS=1: how long a page's sheets took as it opened (those of a change: `reload_sheets`).
        if std::env::var_os("LF_TRACE_SHEETS").is_some() {
            let ms = |d: std::time::Duration| d.as_secs_f64() * 1000.0;
            eprintln!("trace: sheets: opened: {} read in {:.1} ms, added in {:.1} ms", linked_sheets.len(), ms(read), ms(started.elapsed() - read));
        }
        cascade.trees = Rc::new(trees);
        let seed_then = options.cascade_seed.as_ref().map(|s| s.borrow().snapshot());
        add_site_faces(&mut options, &cascade, false);
        // What the document may take of the assembly glyphs: its own budget, or what its page and frames leave it.
        let start = options.math_budget.as_ref().map_or(mathml::MAX_PAGE_ASSEMBLY_GLYPHS, |(budget, key)| budget.left(*key));
        let options_window = options.match_window.clone().unwrap_or_default();
        let quirks = in_quirks_mode(&options, &dom);
        let line_quirk = quirks || options.standards_mode.is_none() && !options.xhtml && html::has_line_quirk(&dom);
        Compilation {
            referrer,
            quirks,
            line_quirk,
            viewport_width: options.viewport_width,
            viewport_height: options.viewport_height,
            options,
            dom,
            cascade,
            unsupported,
            warnings: HashSet::new(),
            not_drawn: HashSet::new(),
            computed: Default::default(),
            own_fonts: Default::default(),
            pictures_apart: Default::default(),
            root_font_size: 16.0,
            viewport_bars: (0.0, 0.0),
            root_text: None,
            body_color: None,
            body_color_taken: false,
            body_recoloured: false,
            tree: Tree::default(),
            pseudo_of: HashMap::new(),
            pending_after: None,
            build_depth: 0,
            root_element: None,
            root_parent: Computed::initial(),
            node_of: Default::default(),
            element_of: Default::default(),
            hidden_elements: HashSet::new(),
            moved_to_viewport: HashMap::new(),
            viewport_inputs: HashMap::new(),
            viewport_taken: (None, None),
            root_overscroll_y: Overscroll::Auto,
            root_window_border: WindowBorder::default(),
            root_dark: false,
            apply_in_place: false,
            apply_refused: false,
            units_resolved: false,
            pass: None,
            state_rules: HashMap::new(),
            page_state: (None, None, None, false),
            family_names: HashMap::new(),
            state_chains: Default::default(),
            conditions_of: HashMap::new(),
            unapplied: 0,
            withdrawn: 0,
            restructures: false,
            visibility_held: HashMap::new(),
            visibility_set: HashSet::new(),
            animated: HashMap::new(),
            moving: HashMap::new(),
            moment: HashSet::new(),
            keyframe: None,
            moving_over: HashMap::new(),
            movable_of: HashMap::new(),
            movable_now: None,
            base_selects: HashSet::new(),
            displayed: HashMap::new(),
            registered_was: HashMap::new(),
            moved_by_script: light::Moving::default(),
            wide_page,
            flips_page,
            drawn_by_svg: HashMap::new(),
            moved_in_svg: HashMap::new(),
            sizes_page,
            colours_declared: 0,
            pseudo_moves: HashSet::new(),
            changes: Vec::new(),
            momentary: false,
            last_word: None,
            listed: None,
            untold_colours: HashMap::new(),
            holds_visibility: false,
            restructured: 0,
            reparented: Vec::new(),
            counters_at: Default::default(),
            counters_end: Default::default(),
            line_starts: Default::default(),
            rubies: Default::default(),
            arabic: false,
            said: Said::Nothing,
            annotations: Default::default(),
            columns: Default::default(),
            first_lined: Default::default(),
            first_lines: Default::default(),
            taken: Default::default(),
            lines: Default::default(),
            holders: Default::default(),
            scroll_scopes: Vec::new(),
            beside: HashMap::new(),
            beside_of: Default::default(),
            coming: HashMap::new(),
            coming_struts: HashMap::new(),
            waiting_images: Default::default(),
            waiting_revision: 0,
            coming_sheets: Vec::new(),
            last_note: Rc::new(pseudo::CountersNoted::empty()),
            last_counters: Vec::new(),
            counters_used: false,
            counters_read: false,
            order_of: Default::default(),
            counter_seq: 0,
            counters_from: None,
            last_read: HashMap::new(),
            counters_stale: HashMap::new(),
            reading_late: false,
            viewport_elements: HashSet::new(),
            container_units: HashSet::new(),
            of_pseudo: false,
            sibling_readers: HashSet::new(),
            moved: HashSet::new(),
            placed_anew: HashSet::new(),
            measured: HashMap::new(),
            moved_containers: Default::default(),
            current_element: None,
            reads_attributes: false,
            font_now: 16.0,
            content_declared: None,
            page_scheme: 0,
            scheme_elements: HashSet::new(),
            var_dependents: HashMap::new(),
            counters: Vec::new(),
            elements_by_id: None,
            uses_viewport: false,
            natural: None,
            file_size: None,
            built: Default::default(),
            custom_layers: HashMap::new(),
            matched: None,
            math_built: HashMap::new(),
            math_core: RefCell::new(HashMap::new()),
            math_space_like: RefCell::new(HashMap::new()),
            math_metrics: HashMap::new(),
            math_widths: HashMap::new(),
            math_budget_limit: start,
            math_glyphs_held: HashMap::new(),
            math_glyphs_total: 0,
            math_glyphs_kept: HashMap::new(),
            math_pass_keeps_boxes: false,
            set_aside: Vec::new(),
            densities: HashMap::new(),
            seed_then,
            taken_again: 0,
            linked_sheets,
            shadow_sheets,
            match_window: options_window,
            has_asked: HashMap::new(),
            has_answers: HashMap::new(),
            around: Vec::new(),
            around_mark: 0,
            face_memo: Default::default(),
            parts_asked: Default::default(),
            spaceless: Default::default(),
            rules_set: Default::default(),
            own_characters: Default::default(),
            live_nodes: None,
        }
    }

    pub fn run(&mut self, root: ElementId) -> CompiledPage {
        // The matching's budget for the compilation, counted in the page's second: past it, the page is refused (the
        // audit of 2026-11-25, N-4), whatever `best_effort` says.
        let pass = self.match_pass("compile");
        self.cascade.start_kept(&self.dom, crate::cascade::kept::take());
        let checking = crate::site::checking();
        let mut page = self.run_page(root);
        drop(checking);
        self.cascade.end_kept(pass.refused().is_none());
        self.note_has_asked(&pass);
        if let Some(why) = pass.refused() {
            page.refuse(why);
        }
        page
    }

    /// The matching's budget of a pass (a compilation, a restyle), from the page's window: held to its end.
    pub(crate) fn match_pass(&self, kind: &'static str) -> crate::selector::MatchPass {
        crate::selector::start_match_pass(&self.match_window, kind)
    }

    /// Keeps the elements `:has()` was asked of in the pass, with those of the passes before.
    pub(crate) fn note_has_asked(&mut self, pass: &crate::selector::MatchPass) {
        for (element, how) in pass.take_has_asked() {
            *self.has_asked.entry(element).or_insert(0) |= how;
        }
        for (element, answers) in pass.take_has_answers() {
            let all = self.has_answers.entry(element).or_default();
            for answer in answers {
                match all.iter_mut().find(|a| a.same_question(&answer)) {
                    Some(before) => *before = answer,
                    None => all.push(answer),
                }
            }
        }
    }

    /// Why the page is refused: a pass of it went past the matching's budget.
    pub(crate) fn refused(&self) -> Option<String> {
        self.match_window.borrow().refused.clone()
    }

    /// The first `<meta name=color-scheme>` of the head whose content is a color-scheme (HTML §4.2.5.1); normal without.
    fn meta_color_scheme(&self) -> u8 {
        let child = |of: ElementId, tag: &'static str| self.dom.elements(of).filter(move |&e| self.dom[e].tag == tag);
        let head = child(html::DOCUMENT, "html").next().and_then(|html| child(html, "head").next());
        head.into_iter()
            .flat_map(|head| child(head, "meta"))
            .filter(|&e| self.dom[e].attr("name").is_some_and(|name| name.trim().eq_ignore_ascii_case("color-scheme")))
            .find_map(|e| apply::color_scheme_of(&lower_invariant(self.dom[e].attr("content")?.trim()), &Computed::initial(), 0))
            .unwrap_or(0)
    }

    fn run_page(&mut self, root: ElementId) -> CompiledPage {
        // Every ancestor's computed values first: the root inherits from them, and is placed by them.
        let mut chain = Vec::new();
        let mut e = self.dom[root].parent;
        while let Some(x) = e.filter(|&x| self.dom[x].tag != "#document") {
            chain.insert(0, x);
            e = self.dom[x].parent;
        }
        self.page_scheme = self.meta_color_scheme();
        let mut parent = Computed { color_scheme: self.page_scheme, ..Computed::initial() };
        for ancestor in chain {
            parent = self.compute(ancestor, &parent, &mut HashSet::new(), &mut HashSet::new());
        }
        self.root_element = Some(root);
        self.root_parent = parent.clone();
        if let Some(wrapper) = self.dom[root].parent {
            let tag = &self.dom[wrapper].tag;
            if tag != "body" && tag != "html" && tag != "#document" {
                self.unsupported.insert(format!("the root element inside a <{tag}> (only the root’s subtree is compiled)"));
            }
        }
        let standards = self.options.standards_mode.unwrap_or(self.options.xhtml || !html::is_quirks_mode(&self.dom));
        if !standards {
            self.unsupported.insert("quirks mode (a page without a standards doctype such as <!DOCTYPE html>)".into());
        }
        let mut elements = Vec::new();
        self.ask_images_ahead(&[root]);
        let held = self.start_matched();
        // (Not waiting for its pictures when they can be brought in later: its compilation is kept.)
        let late = crate::site::LatePictures::during(self.options.states && self.options.keep_compilation);
        crate::site::wait_for_fonts_a_little();
        let node = self.build(root, &parent, true, false, &mut elements);
        drop(late);
        self.end_matched(held, "build");
        let mut viewport = None;
        if self.dom[root].tag == "html" {
            // The root's scrollbar styles the window's, or else the body's.
            let body = self.dom.elements(root).find(|&e| self.dom[e].tag == "body");
            let of = |e: Option<ElementId>| e.and_then(|e| self.computed.get(&e)).and_then(|v| v.scrollbar.clone());
            let scrollbar = of(Some(root)).or_else(|| of(body));
            viewport = Some(self.viewport(&elements, scrollbar));
        }
        let cascade_unsupported: Vec<String> = self.cascade.unsupported.iter().cloned().collect();
        self.unsupported.extend(cascade_unsupported);
        let cascade_warnings: Vec<String> = self.cascade.warnings.clone();
        self.warnings.extend(cascade_warnings);
        let sorted = |set: &HashSet<String>| {
            let mut v: Vec<String> = set.iter().cloned().collect();
            v.sort_by(|a, b| ordinal(a, b));
            v
        };
        let compiled = self.unsupported.is_empty() || self.options.best_effort;
        CompiledPage {
            root: compiled.then_some(node),
            tree: std::mem::take(&mut self.tree),
            elements,
            unsupported: sorted(&self.unsupported),
            warnings: sorted(&self.warnings),
            viewport,
            not_drawn: sorted(&self.not_drawn),
            dom: std::mem::take(&mut self.dom),
            built: std::mem::take(&mut self.built),
            compilation: None,
        }
    }
}

/// The first `<base href>` of a page of the web, from which every address the page says is read (HTML §4.2.3): what the
/// loaders are asked from then on is an address made from it. Nothing for a page of no address (a site of the disk), nor for
/// one read already.
fn read_from_base(options: &mut CompileOptions, dom: &Dom) {
    if options.base.is_some() {
        return;
    }
    let Some(href) = dom.descendants_and_self(DOCUMENT).into_iter().find_map(|e| dom[e].attr("href").filter(|_| dom[e].tag == "base" && dom[e].tree == 0)) else {
        return;
    };
    let Some(own) = options.site.as_ref().and_then(|(_, directory)| crate::site::scheme_site_address(directory)) else { return };
    let own = format!("{}/", own.trim_end_matches('/'));
    let base = crate::site::join_address(&own, href);
    if base == own || !base.contains("://") {
        return;
    }
    let base: Rc<str> = Rc::from(base);
    let from = |loader: Option<ResolveFn>| {
        let base = base.clone();
        loader.map(|load| Rc::new(move |src: &str| load(&crate::site::join_address(&base, src))) as ResolveFn)
    };
    options.load_stylesheet = from(options.load_stylesheet.take());
    options.resolve_image = from(options.resolve_image.take());
    if let Some(size) = options.image_size.take() {
        let base = base.clone();
        options.image_size = Some(Rc::new(move |src: &str| size(&crate::site::join_address(&base, src))));
    }
    options.base = Some(base);
}

/// What an address a page says is, read from its `<base>` when it has one.
fn from_base<'a>(options: &CompileOptions, address: &'a str) -> std::borrow::Cow<'a, str> {
    options.base.as_ref().map_or(address.into(), |base| crate::site::join_address(base, address).into())
}

/// The address of the style sheet a `<link>` names; None for another link (an alternate one is not the page's).
fn sheet_link(e: &crate::html::Element) -> Option<&str> {
    let rel = e.attr("rel").filter(|_| e.tag == "link")?;
    let stylesheet = rel.split(' ').filter(|w| !w.is_empty()).any(|w| crate::selector::eq_ci(w, "stylesheet"));
    e.attr("href").filter(|_| stylesheet && !rel.to_ascii_lowercase().contains("alternate"))
}

/// Asks at once, of an authority that fetches them (`site::resolve_ahead`), the style sheets the page links that are
/// not read yet, then with `scripts` those its parser will run: `sheet_inputs` and the page's world take each answer in
/// turn, as a browser's preload scanner sends for them all. Before, each sheet waited for the one before it: Discord's
/// 275 took 28 s of a white window. Nothing for a site of this disk.
/// Whether a link asks a font ahead (`<link rel=preload as=font>`).
fn font_preload(e: &crate::html::Element) -> bool {
    e.attr("as").is_some_and(|a| a.trim().eq_ignore_ascii_case("font"))
        && e.attr("rel").is_some_and(|r| r.split_ascii_whitespace().any(|r| r.eq_ignore_ascii_case("preload")))
}

/// The policies a page's `<meta name=referrer>`s say of it as it is opened, each with its element: what each lets a request
/// say holds from where it is, to the next that says one (Chromium 152: what is before it is asked for by the one before).
/// Nothing for a page without any, and for one its scripts have changed: what they put in is asked for as the page says then
/// (`electron::set_page_policy`).
#[derive(Default)]
pub(crate) struct PageReferrer {
    said: Vec<(ElementId, u8)>,
    /// The first element that is not of the page as it was opened.
    end: ElementId,
}

impl PageReferrer {
    fn of(dom: &Dom) -> PageReferrer {
        let said = |id: ElementId| {
            let e = &dom[id];
            (e.tag == "meta" && e.tree == 0 && e.attr("name").is_some_and(|n| n.eq_ignore_ascii_case("referrer")))
                .then(|| (id, crate::node::meta_referrer_policy(e.attr("content").unwrap_or_default())))
                .filter(|said| said.1 != 0)
        };
        if !crate::site::asks_ahead() {
            return PageReferrer::default();
        }
        // (In the order they were read, which is their numbers': one a table does not take is put before it, and holds after
        // those of its cells before.)
        let mut said: Vec<(ElementId, u8)> = dom.descendants_and_self(DOCUMENT).into_iter().filter_map(said).collect();
        said.sort_unstable();
        PageReferrer { said, end: dom.nodes.len() }
    }

    /// The last one, the page's once it is read.
    fn last(&self) -> Option<u8> {
        self.said.last().map(|said| said.1)
    }

    /// What a request of `element`'s says for itself (`site::saying`): its `referrerpolicy`, else the page's where it is; None
    /// for what the page says as it is asked.
    pub(crate) fn of_element(&self, dom: &Dom, element: ElementId) -> Option<u8> {
        let e = &dom[element];
        let own = e.attr("referrerpolicy").map_or(0, |word| match &*e.tag {
            // (The words of older pages, in these two alone.)
            "img" | "iframe" => crate::node::meta_referrer_policy(word),
            _ => crate::node::referrer_policy(word),
        });
        if own != 0 {
            return Some(own);
        }
        if self.said.is_empty() || element >= self.end {
            return None;
        }
        let before = self.said.partition_point(|said| said.0 < element);
        Some(before.checked_sub(1).map_or(crate::node::ANSWERS_POLICY, |at| self.said[at].1))
    }
}

pub(crate) fn files_ahead(options: &CompileOptions, dom: &Dom, linked: &HashMap<String, Rc<str>>, scripts: bool, referrer: &PageReferrer) {
    let Some((root, directory)) = options.site.as_ref().filter(|_| crate::site::asks_ahead()) else { return };
    // (With the mark of a script's name; None for a font.)
    let mut later: Vec<(ElementId, &str, Option<&str>)> = Vec::new();
    for element in dom.descendants_and_self(DOCUMENT) {
        let e = &dom[element];
        if let Some(href) = sheet_link(e) {
            if !linked.contains_key(href) {
                crate::site::saying(referrer.of_element(dom, element), || crate::site::resolve_ahead(root, directory, &from_base(options, href), AskedAs::Style));
            }
        } else if e.tag == "link" && font_preload(e) {
            // (The fonts the page says it is about to draw with.)
            later.extend(e.attr("href").map(|href| (element, href, None)));
        } else if scripts && e.tag == "script" && e.tree == 0 && e.attr("nomodule").is_none() {
            let ty = e.attr("type").map_or(String::new(), |t| t.trim().lower_invariant());
            if matches!(ty.as_str(), "" | "text/javascript" | "application/javascript" | "module") {
                let cookies = e.attr("crossorigin").is_some_and(|c| c.trim().eq_ignore_ascii_case("use-credentials"));
                let mark = if ty != "module" && e.attr("crossorigin").is_none() { "" } else if cookies { "module+\n" } else { "module\n" };
                later.extend(e.attr("src").map(|src| (element, src, Some(mark))));
            }
        }
    }
    for (element, src, mark) in later {
        crate::site::saying(referrer.of_element(dom, element), || match mark {
            Some(mark) => crate::site::script_ahead(root, directory, &from_base(options, src), mark),
            None => crate::site::resolve_ahead(root, directory, &from_base(options, src), AskedAs::Font),
        });
    }
}

/// Whether a page is laid out in quirks mode: what the options say, else its doctype.
fn in_quirks_mode(options: &CompileOptions, dom: &Dom) -> bool {
    options.standards_mode.map_or_else(|| !options.xhtml && html::is_quirks_mode(dom), |standards| !standards)
}

/// The stylesheets a compilation adds, in order: the user agent's, the options', the page's (`<style>`, `<link
/// rel=stylesheet>`) in document order; and the links it cannot load.
/// `linked`: the linked sheets already read, by address (those read now are added; those the document links no more
/// are forgotten: a script linking `a.css?1`, `a.css?2`… in turn kept a copy of each for the page's life).
/// `coming`: where the addresses of the sheets still on their way go, the page made without them; None, each is waited for.
/// Then the shadow trees', each list of them once however many trees have it (`Trees`), in the order `known` has them,
/// those new to it after the others: the ones already read stay the same from the start, and are not read again.
pub(crate) fn sheet_inputs(
    options: &CompileOptions,
    dom: &Dom,
    linked: &mut HashMap<String, Rc<str>>,
    mut coming: Option<&mut Vec<String>>,
    known: &mut Vec<u64>,
) -> (Vec<SheetInput>, HashSet<String>, Trees) {
    /// A shadow tree's style sheet: its text (a `<style>`'s, or a linked one's with its address), its media, and the
    /// element it is in when that counts (`SheetInput::owner`).
    type InShadow<'a> = (Result<&'a str, (Rc<str>, String)>, Option<&'a str>, Option<ElementId>);
    /// The style sheets of `tree`, in the order the trees came.
    fn in_tree<'a, 'b>(all: &'b mut Vec<(i32, Vec<InShadow<'a>>)>, place: &mut HashMap<i32, usize>, tree: i32) -> &'b mut Vec<InShadow<'a>> {
        let at = *place.entry(tree).or_insert_with(|| {
            all.push((tree, Vec::new()));
            all.len() - 1
        });
        &mut all[at].1
    }
    let mut in_shadow: Vec<(i32, Vec<InShadow>)> = Vec::new();
    let mut place: HashMap<i32, usize> = HashMap::new();
    let mut trees = Trees::default();
    let mut still_linked: HashSet<String> = HashSet::new();
    // (Those of a page compiled again are its seed's, a changed one apart.)
    let ahead = options.cascade_seed.as_ref().is_none_or(|seed| seed.borrow().is_new());
    let input = |css: &str, origin: Origin, source: &str, media: Option<String>| {
        let css: Rc<str> = Rc::from(css);
        if ahead {
            crate::sheets_ahead::begin(&css);
        }
        SheetInput { css, origin, source: source.to_string(), media, sheets: 0, owner: None }
    };
    let mut inputs = vec![input(crate::ua::CSS, Origin::UserAgent, DEFAULTS, None)];
    if in_quirks_mode(options, dom) {
        inputs.push(input(crate::quirks::CSS, Origin::UserAgent, DEFAULTS, None));
    }
    // Chromium's sheet for Windows.
    if cfg!(windows) {
        inputs.push(input("textarea { font-family: Consolas, monospace; }", Origin::UserAgent, "the browser's defaults on Windows", None));
    }
    // A browser running scripts renders no noscript (Chromium's sheet for scripting).
    if options.scripting {
        inputs.push(input("noscript { display: none !important; }", Origin::UserAgent, "the browser's defaults with scripts", None));
    }
    for (i, sheet) in options.stylesheets.iter().enumerate() {
        inputs.push(input(sheet, Origin::Author, &format!("stylesheet {}", i + 1), None));
    }
    let mut unsupported = HashSet::new();
    for element in dom.descendants_and_self(DOCUMENT) {
        let e = &dom[element];
        if e.shadow != 0 {
            trees.hosts.insert(e.shadow, element);
        }
        // (At the top of a shadow tree: that tree's root, its host.)
        let owner = || crate::selector::parent_element(dom, element).filter(|&p| e.tree == 0 || dom[p].tree == e.tree);
        let owner_in_shadow = |css: &str| if crate::cascade::has_scope(css) { owner() } else { None };
        if e.tag == "style" {
            let ty = e.attr("type").map(|t| t.trim().lower_invariant());
            if ty.as_deref().is_none_or(|t| t.is_empty() || t == "text/css") {
                let text = e.text.as_deref().unwrap_or_default();
                if e.tree != 0 {
                    in_tree(&mut in_shadow, &mut place, e.tree).push((Ok(text), e.attr("media"), owner_in_shadow(text)));
                    continue;
                }
                inputs.push(SheetInput { owner: owner(), ..input(text, Origin::Author, "<style>", e.attr("media").map(str::to_string)) });
            }
        } else if let Some(href) = sheet_link(e).map(str::to_string) {
            // (One held to a hash is a sheet of its own: refused, it is not for another link of its address that says none.)
            let integrity = e.attr("integrity").filter(|i| crate::integrity::said(i).is_some());
            let key = integrity.map_or_else(|| href.clone(), |i| format!("{href}\n{} {i}", e.attr("crossorigin").is_some()));
            if let Some(coming) = coming.as_deref_mut().filter(|_| !linked.contains_key(&key))
                && let Some(address) = crate::site::sheet_coming(options.site.as_ref(), &from_base(options, &href))
            {
                coming.push(address);
                continue;
            }
            let css = match linked.get(&key) {
                Some(css) => Some(css.clone()),
                None => options.load_stylesheet.as_ref().and_then(|load| crate::integrity::held_to(integrity, e.attr("crossorigin").is_some(), || load(&href))).map(|css| {
                    let css: Rc<str> = Rc::from(css.as_str());
                    crate::sheets_ahead::begin(&css);
                    linked.insert(key.clone(), css.clone());
                    css
                }),
            };
            match css {
                Some(css) => {
                    if e.tree != 0 {
                        in_tree(&mut in_shadow, &mut place, e.tree).push((Err((css.clone(), href.clone())), e.attr("media"), owner_in_shadow(&css)));
                    } else {
                        inputs.push(SheetInput { css, origin: Origin::Author, source: href.clone(), media: e.attr("media").map(str::to_string), sheets: 0, owner: owner() });
                    }
                    still_linked.insert(key);
                }
                None => {
                    unsupported.insert(format!("a stylesheet the compiler cannot load ({href})"));
                }
            }
        }
    }
    linked.retain(|href, _| still_linked.contains(href));
    // The constructed sheets each tree adopted, after its elements' (CSSOM §6.2.4).
    for css in &dom[DOCUMENT].adopted {
        inputs.push(input(css, Origin::Author, "an adopted style sheet", None));
    }
    let mut hosts: Vec<(ElementId, i32)> = trees.hosts.iter().map(|(&tree, &host)| (host, tree)).filter(|&(host, _)| !dom[host].adopted.is_empty()).collect();
    hosts.sort_unstable();
    for (host, tree) in hosts {
        for css in &dom[host].adopted {
            in_tree(&mut in_shadow, &mut place, tree).push((Ok(css), None, None));
        }
    }
    // (A sheet every component of a page adopts is one text: hashed once.)
    let mut hashes: HashMap<(*const u8, usize), u64> = HashMap::new();
    let mut lists: HashMap<u64, usize> = HashMap::new();
    for (i, (tree, sheets)) in in_shadow.iter().enumerate() {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        for (sheet, media, owner) in sheets {
            owner.hash(&mut h);
            match sheet {
                Ok(text) => hashes.entry((text.as_ptr(), text.len())).or_insert_with(|| crate::woff::fnv1a(text.as_bytes())).hash(&mut h),
                Err((css, href)) => (css, href).hash(&mut h),
            }
            media.hash(&mut h);
        }
        let number = crate::cascade::sheets_number(h.finish());
        trees.sheets.insert(*tree, number);
        lists.entry(number).or_insert(i);
    }
    known.retain(|n| lists.contains_key(n));
    let mut new: Vec<(usize, u64)> = lists.iter().filter(|(n, _)| !known.contains(n)).map(|(&n, &i)| (i, n)).collect();
    new.sort_unstable();
    known.extend(new.into_iter().map(|(_, n)| n));
    for number in known.iter() {
        for (sheet, media, owner) in &in_shadow[lists[number]].1 {
            let (css, source) = match sheet {
                Ok(text) => (Rc::from(*text), "<style>".to_string()),
                Err((css, href)) => (css.clone(), href.clone()),
            };
            inputs.push(SheetInput { css, origin: Origin::Author, source, media: media.map(str::to_string), sheets: *number, owner: *owner });
        }
    }
    (inputs, unsupported, trees)
}

/// An @font-face rule's font, found the first time a face of it is drawn or measured (`site::FaceFile`).
struct RuleFont {
    root: String,
    directory: String,
    /// Where its rule says it is, given up once looked for (a data: address is the whole font).
    sources: std::sync::Mutex<Vec<String>>,
    metrics: crate::cascade::FaceMetrics,
    /// Whether its texts are not seen while it is to come (`FontFaceRule::hides`).
    hides: bool,
    /// The first sources of the rules a page that draws this one likely draws too (`beside`), asked with it.
    ahead: Vec<String>,
    /// Its sources were asked for ahead (`ask_ahead`).
    asked: std::sync::Once,
    /// Its file, and whether its weight varies.
    found: std::sync::OnceLock<Option<(String, bool)>>,
}

impl RuleFont {
    fn get(&self) -> Option<&(String, bool)> {
        if self.found.get().is_none() && !self.there() {
            return None;
        }
        let find = || {
            let sources = std::mem::take(&mut *self.sources.lock().unwrap_or_else(|e| e.into_inner()));
            self.ask_ahead(&sources);
            // The first source the host reads (a WOFF 2.0 that does not decode gives way to the next).
            let file = sources.iter().find_map(|address| crate::site::font_source(&self.root, &self.directory, address))?;
            // Its own measures over its file's: another file, of the same glyphs (one that cannot be made stays as it is).
            let file = crate::var_instance::with_metrics(&file, self.metrics).unwrap_or(file);
            let variable = std::fs::read(&file).ok().is_some_and(|f| crate::var_instance::weight_axis(&f).is_some());
            Some((file, variable))
        };
        self.found.get_or_init(find).as_ref()
    }

    /// Its first source asked for, and the ones a page set in it writes in too, once, before any is waited for.
    fn ask_ahead(&self, sources: &[String]) {
        self.asked.call_once(|| {
            for address in sources.first().into_iter().filter(|_| !self.ahead.is_empty()).chain(&self.ahead) {
                if !address.starts_with("local(") {
                    crate::site::resolve_ahead(&self.root, &self.directory, address, AskedAs::Font);
                }
            }
        });
    }

    /// Whether it can be looked for now: not while the first source that may be there is to come (`site::font_there`).
    fn there(&self) -> bool {
        let sources = self.sources.lock().unwrap_or_else(|e| e.into_inner());
        self.ask_ahead(&sources);
        sources.iter().find_map(|address| crate::site::font_there(&self.root, &self.directory, address, self.hides)).unwrap_or(true)
    }
}

/// The fonts of the rules read so far (`RuleFont`), by where they are looked for (`font_key`): a page whose sheets change keeps those
/// it has. A page compiled anew looks for its own again (a file of a site being written may have changed).
type RuleFonts = HashMap<(u64, u64), std::sync::Arc<RuleFont>>;
fn rule_fonts() -> &'static std::sync::Mutex<RuleFonts> {
    static FONTS: std::sync::OnceLock<std::sync::Mutex<RuleFonts>> = std::sync::OnceLock::new();
    FONTS.get_or_init(Default::default)
}

/// What tells a rule's font from another's: two hashes of where it is looked for and of the measures it is given.
fn font_key(root: &str, directory: &str, rule: &crate::cascade::FontFaceRule) -> (u64, u64) {
    use std::hash::{Hash, Hasher};
    let of = |first: u8| {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (first, root, directory, &rule.sources, format!("{:?}", rule.metrics)).hash(&mut h);
        h.finish()
    };
    (of(0), of(1))
}

/// The most fonts asked with the one a text needs (`beside`).
const FONTS_AHEAD: usize = 3;

/// The first sources of the rules of the same family, slant and characters as `rule`, of the weights a page writes in
/// (400 to 700): a page that draws one draws the others most often, and each waited for alone is a round trip to its
/// server before the first picture.
fn beside(rule: &crate::cascade::FontFaceRule, rules: &[crate::cascade::FontFaceRule]) -> Vec<String> {
    let mut sources: Vec<String> = Vec::new();
    for other in rules {
        let written = other.weight != crate::cascade::ANY_WEIGHT && other.weight.0 <= 700 && other.weight.1 >= 400;
        if written && other.family == rule.family && other.italic == rule.italic && other.ranges == rule.ranges
            && other.sources != rule.sources
            && let Some(first) = other.sources.first()
            && !sources.contains(first)
        {
            sources.push(first.clone());
        }
    }
    sources.truncate(FONTS_AHEAD);
    sources
}

/// What a face of a site is drawn with: a rule's font, at a weight when its weight varies.
#[derive(Clone)]
pub(crate) struct FaceSource {
    font: std::sync::Arc<RuleFont>,
    weight: i32,
    /// The face is one of a font of every weight, found under a rule that says none: none when it does not vary.
    varies: bool,
}

impl FaceSource {
    fn file(&self) -> Option<String> {
        let (file, variable) = self.font.get()?;
        match *variable {
            // A rule of one weight whose file is variable has the axis at that weight too: Google Fonts and next/font
            // name the same file in a rule for each weight, all of them drawn at the file's default before.
            true => crate::var_instance::instance_file(file, self.weight).or_else(|| Some(file.clone()).filter(|_| !self.varies)),
            false => Some(file.clone()).filter(|_| !self.varies),
        }
    }
}

/// The site's @font-face fonts (its own TrueType, OpenType or WOFF 1.0 files, a WOFF as its decoded sfnt) registered as
/// faces the host has: chosen by font-family as the platform's installed faces are, measured, loaded by the host. Their
/// files are looked for when a text is set in them. `again`: for a page already compiled, whose sheets changed.
pub(crate) fn add_site_faces(options: &mut CompileOptions, cascade: &Cascade, again: bool) {
    let mut families: Vec<String> = Vec::new();
    let mut own: HashSet<String> = HashSet::new();
    let mut fonts = rule_fonts().lock().unwrap_or_else(|e| e.into_inner());
    if !again {
        fonts.clear();
    }
    if let Some((root, directory)) = options.site.clone() {
        // Each face's rules, in the order declared: one per unicode-range subset (Google Fonts' families), or one; each
        // with the fonts it may be drawn with, the last declared first.
        let mut faces: Vec<(String, Vec<FaceRule>)> = Vec::new();
        let mut places: HashMap<String, usize> = HashMap::new();
        let mut add = |face: String, source: FaceSource, ranges: &Vec<(u32, u32)>| match places.get(&face) {
            // (The same characters declared again: the last rule's file is the one drawn, the one before it is only when
            // that one does not read.)
            Some(&at) => {
                let rules = &mut faces[at].1;
                let mut sources = vec![source];
                if let Some(same) = rules.iter().position(|(_, r)| r == ranges) {
                    sources.extend(rules.remove(same).0);
                }
                rules.push((sources, ranges.clone()));
            }
            None => {
                places.insert(face.clone(), faces.len());
                faces.push((face, vec![(vec![source], ranges.clone())]));
            }
        };
        for rule in cascade.font_faces.iter().filter(|r| !r.sources.is_empty()) {
            let font = fonts.entry(font_key(&root, &directory, rule)).or_insert_with(|| {
                std::sync::Arc::new(RuleFont {
                    root: root.clone(),
                    directory: directory.clone(),
                    sources: std::sync::Mutex::new(rule.sources.clone()),
                    metrics: rule.metrics,
                    hides: rule.hides,
                    ahead: if crate::site::asks_ahead() { beside(rule, &cascade.font_faces) } else { Vec::new() },
                    asked: std::sync::Once::new(),
                    found: std::sync::OnceLock::new(),
                })
            });
            // A variable font given a weight range (`font-weight: 100 900`): a face for each weight of the range,
            // `wght` set to it (`var_instance`), as a browser matches a weight inside the range and sets the axis.
            // Each is named for its weight: a family of one file a weight (300, 400, 500, 600...) has as many faces.
            // Before, they were its regular one or its bold one, and the last declared drew the others' texts: 400 at
            // 500, 600 at 800.
            let mut face = |(suffix, weight): (&str, i32), varies: bool| {
                let mut named = if suffix.is_empty() { rule.family.clone() } else { format!("{} {suffix}", rule.family) };
                // ("Lato" at 300 beside a family the page calls "Lato Light".)
                if !suffix.is_empty() && cascade.font_faces.iter().any(|o| o.family == named) {
                    named = format!("{} w{weight}", rule.family);
                }
                let name = format!("{named}{}", if rule.italic { " italic" } else { "" });
                crate::site::register_site_family(&name, &rule.family);
                families.push(rule.family.clone());
                let at = weight.clamp(rule.weight.0, rule.weight.1);
                add(name, FaceSource { font: font.clone(), weight: at, varies }, &rule.ranges);
            };
            let nearest = |weight: i32| WEIGHT_FACES.iter().min_by_key(|w| (w.1 - weight).abs()).copied().unwrap_or(("", 400));
            if rule.weight == crate::cascade::ANY_WEIGHT {
                // (A rule that declares no weight is matched as a normal one beside others of its family that do; alone,
                // it draws every weight its file has.)
                let beside = cascade.font_faces.iter().any(|o| o.family == rule.family && o.italic == rule.italic && o.weight != crate::cascade::ANY_WEIGHT);
                WEIGHT_FACES.iter().filter(|w| !beside || w.1 == 400).for_each(|&w| face(w, w.1 != 400));
                continue;
            }
            // (One file for all the weights it is declared for, when it does not vary.)
            let mut weights: Vec<(&str, i32)> = WEIGHT_FACES.iter().filter(|w| w.1 >= rule.weight.0 && w.1 <= rule.weight.1).copied().collect();
            if weights.is_empty() || rule.weight.0 == rule.weight.1 {
                weights = vec![nearest(rule.weight.0)];
            }
            weights.into_iter().for_each(|weight| face(weight, false));
        }
        for (face, rules) in faces {
            register_segmented_face(&face, &rules);
            own.insert(face);
        }
    }
    drop(fonts);
    // The faces are the process's: those another page (the one before it in the same window, a frame beside it) gave a
    // family of this page's own are not this page's, a weight it declares no rule for being drawn by the nearest it does.
    families.sort_unstable();
    families.dedup();
    let (faces, others): (Vec<_>, Vec<_>) =
        crate::site::site_faces().into_iter().partition(|f| own.contains(f) || !families.iter().any(|family| compute::is_weight_of(f, family)));
    if let Some(known) = options.font_faces.as_mut() {
        others.iter().for_each(|f| {
            known.remove(f);
        });
    }
    if faces.is_empty() {
        return;
    }
    if let Some(known) = options.font_faces.as_mut() {
        known.extend(faces.iter().cloned());
    }
    if let Some(installed) = options.installed_families.as_mut() {
        installed.extend(families);
        installed.extend(
            faces
                .iter()
                .filter(|f| !crate::site::is_subset_face(f))
                .map(|f| crate::site::site_family(f).unwrap_or_else(|| f.replace(" bold italic", "").replace(" bold", "").replace(" italic", ""))),
        );
    }
}

/// The faces a variable font's weight range gives, each a weight's name as the compiler matches weights
/// (`compute::WEIGHT_NAMES`) and its weight.
const WEIGHT_FACES: &[(&str, i32)] =
    &[("thin", 100), ("extralight", 200), ("light", 300), ("", 400), ("medium", 500), ("semibold", 600), ("bold", 700), ("extrabold", 800), ("black", 900)];

/// One of a face's @font-face rules (its unicode-range subsets): what it may be drawn with, the first that reads, and its
/// characters.
type FaceRule = (Vec<FaceSource>, Vec<(u32, u32)>);

/// A site's face from its @font-face rules (each its fonts and its unicode-range, in the order declared), as Chromium's
/// segmented font face reads them: the face's own name is the rule that draws Latin text (the last whose range holds
/// `a`, else the last without a range, else the first), what the compiler takes for its characters' face and the host
/// loads; each other rule is a face of its own (`site::subset_face`), which the characters of its range are drawn in
/// (`site::face_segments`, read by `fallback_runs`). Before, the first rule declared was the face's whole: Google Fonts'
/// cyrillic-ext subset of Inter, which has no Latin letter, and every text set in Inter was drawn as boxes.
fn register_segmented_face(face: &str, rules: &[FaceRule]) {
    if rules.is_empty() {
        return;
    }
    let primary = rules
        .iter()
        .rposition(|(_, r)| !r.is_empty() && crate::cascade::range_covers(r, 'a' as u32))
        .or_else(|| rules.iter().rposition(|(_, r)| r.is_empty()))
        .unwrap_or(0);
    let register = |name: &str, sources: &[FaceSource]| {
        let sources = sources.to_vec();
        let sources_vary = sources.iter().all(|s| s.varies);
        // (One to come is not passed over for the next.)
        let find = move || sources.iter().find_map(|s| s.file().map(Some).or_else(|| crate::site::font_is_late().then_some(None))).flatten();
        crate::site::register_site_face_later(name, sources_vary, find);
    };
    register(face, &rules[primary].0);
    if rules.len() == 1 && rules[0].1.is_empty() {
        crate::site::register_face_segments(face, Vec::new());
        return;
    }
    // The segments as a character's face is looked for: the last declared first (Chromium's CSSSegmentedFontFace).
    let mut segments = Vec::new();
    for (i, (sources, ranges)) in rules.iter().enumerate().rev() {
        let name = if i == primary { face.to_string() } else { crate::site::subset_face(face, i) };
        if i != primary {
            register(&name, sources);
        }
        segments.push((name, ranges.clone()));
    }
    crate::site::register_face_segments(face, segments);
}

/// `StringComparer.Ordinal`: UTF-16 code unit order.
pub fn ordinal(a: &str, b: &str) -> std::cmp::Ordering {
    a.encode_utf16().cmp(b.encode_utf16())
}

/// C#'s `Math.Round(double)`: halves to even.
pub fn round(v: f64) -> f64 {
    v.round_ties_even()
}

/// `ToUpperInvariant`.
pub fn upper_invariant(s: &str) -> String {
    crate::casing::InvariantCase::upper_invariant(s)
}

/// `ToLowerInvariant`.
pub fn lower_invariant(s: &str) -> String {
    crate::casing::InvariantCase::lower_invariant(s)
}
