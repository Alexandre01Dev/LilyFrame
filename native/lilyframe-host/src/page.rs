//! A page as a host shows it: the tree the core lays out, each node with the core's style and what the host draws or
//! does beside it (the C# host's `LilyNode`), read from a bundle; and its CSS states, applied from the deltas the bundle
//! computed in advance.

use crate::bundle::{Bundle, Reader};
use crate::live::Moment;
use crate::style::{SharedStyle, Style, field};
use lilyframe_compiler::node::{Always, Apart, Look, Looks, OrNone, SharedLook, shared_name};
use std::rc::Rc;

/// How a text leaf looks (the C# host's `LilyTextStyle`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TextStyle {
    /// In CSS pixels, fractional as CSS computes it (13.333px).
    pub font_size: f64,
    pub rgba: u32,
    pub line_height: f64,
    pub letter_spacing: f64,
    pub underline: bool,
    /// A line over each text line (text-decoration: overline), and one through it (line-through), drawn by the host.
    pub overline: bool,
    pub line_through: bool,
    /// Drawn without the system's font smoothing (-webkit-font-smoothing: antialiased).
    pub unsmoothed: bool,
    /// Its letters are never drawn joined in one glyph (font-variant-ligatures: none).
    pub unligated: bool,
    /// The lines' colour (the decorating box's text-decoration-color, bundle prop DECORATION_RGBA), 0 for the text's own.
    pub decoration_rgba: u32,
    /// Its text-shadow (bundle prop TEXT_SHADOW): text shadow steps, the first on top; None for none.
    pub shadow: Option<lilyframe_compiler::filter::NodeFilter>,
    /// The lines' style (bundle prop DECORATION_STYLE): text_lines::SOLID, DOUBLE, DOTTED, DASHED or WAVY.
    pub decoration_style: u8,
    /// How far under the baseline its underline is drawn (bundle prop UNDERLINE_OFFSET, CSS pixels), None for auto.
    pub underline_offset: Option<f32>,
    /// Its lines' thickness (bundle prop DECORATION_THICKNESS, CSS pixels), None for auto.
    pub decoration_thickness: Option<f32>,
    /// Its emphasis marks (bundle prop EMPHASIS), drawn by the host; None for none.
    pub emphasis: Option<Box<lilyframe_compiler::node::Emphasis>>,
    /// What its lines lose at their ends (bundle prop TEXT_INSET); None for nothing.
    pub inset: Option<Box<lilyframe_compiler::node::TextInset>>,
    /// The line along its glyphs' outlines (bundle prop TEXT_STROKE); None for none.
    pub stroke: Option<Box<lilyframe_compiler::node::TextStroke>>,
    /// What its lines broken at a soft hyphen end with (bundle prop HYPHEN); None for the font's hyphen.
    pub hyphen: Option<Box<str>>,
    /// The face, as the page's face resolver names it; empty for the page's own font.
    pub face: String,
}

/// A text's look, shared by the nodes that have the same.
pub type SharedText = SharedLook<TextStyle>;

impl TextStyle {
    /// Every member at its first value: a box's.
    pub const PLAIN: TextStyle = TextStyle {
        font_size: 0.0,
        rgba: 0,
        line_height: 0.0,
        letter_spacing: 0.0,
        underline: false,
        overline: false,
        line_through: false,
        unsmoothed: false,
        unligated: false,
        decoration_rgba: 0,
        shadow: None,
        decoration_style: 0,
        underline_offset: None,
        decoration_thickness: None,
        emphasis: None,
        inset: None,
        stroke: None,
        hyphen: None,
        face: String::new(),
    };
}

impl OrNone for TextStyle {
    fn none() -> &'static TextStyle {
        // SAFETY: every member is empty, a number or a flag.
        static PLAIN: Always<TextStyle> = unsafe { Always::new(TextStyle::PLAIN) };
        PLAIN.get()
    }
}

thread_local! {
    static TEXTS: std::cell::RefCell<Looks<TextStyle>> = std::cell::RefCell::default();
}

impl Look for TextStyle {
    fn quick_hash(&self) -> u64 {
        let mut h: u64 = 0;
        let mut add = |w: u64| h = (h.rotate_left(5) ^ w).wrapping_mul(0x51_7c_c1_b7_27_22_0a_95);
        add(self.font_size.to_bits());
        add(self.line_height.to_bits());
        add(self.letter_spacing.to_bits());
        add(u64::from(self.rgba) << 32 | u64::from(self.decoration_rgba));
        add(u64::from(self.underline) | u64::from(self.overline) << 1 | u64::from(self.line_through) << 2 | u64::from(self.unsmoothed) << 3 | u64::from(self.unligated) << 4);
        if let Some(marks) = &self.emphasis {
            add(marks.mark as u64 | u64::from(marks.under) << 32);
        }
        for chunk in self.face.as_bytes().chunks(8) {
            let mut w = [0u8; 8];
            w[..chunk.len()].copy_from_slice(chunk);
            add(u64::from_le_bytes(w));
        }
        h
    }

    fn with_table<R>(f: impl FnOnce(&mut Looks<Self>) -> R) -> R {
        TEXTS.with_borrow_mut(f)
    }
}

/// Lets go of the looks and names no node of this thread has any more.
pub fn prune_shared() {
    TEXTS.with_borrow_mut(Looks::prune);
    lilyframe_compiler::node::prune_shared();
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[repr(u8)]
pub enum BorderLine {
    #[default]
    Solid = 0,
    Dashed = 1,
    Dotted = 2,
    Double = 3,
    TwoTone = 4,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct BorderSide {
    pub line: BorderLine,
    pub rgba: u32,
    pub inner_rgba: u32,
}

/// Top, right, bottom, left.
pub type BorderSides = [BorderSide; 4];

#[derive(Debug, Clone, PartialEq)]
pub struct Outline {
    pub width: f64,
    pub offset: f64,
    pub rgba: u32,
    pub auto: bool,
    pub line: BorderLine,
    pub sides: Option<BorderSides>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Image {
    pub address: String,
    pub is_background: bool,
    pub size: String,
    pub position: String,
    pub repeat: String,
    pub alpha: f64,
    /// A background layer's origin box (0 border box, 1 padding box, 2 content box): the node's `background_boxes` put
    /// it here when its layers are painted; 1 as read.
    pub origin: u8,
    /// The background layer under this one (bundle format 13; CSS Backgrounds 3 §2.2: the first listed is on top).
    pub under: Option<Box<Image>>,
}

impl Image {
    /// This layer and those under it, the lowest first (the order they are painted in).
    pub fn layers(&self) -> Vec<&Image> {
        let mut layers = vec![self];
        while let Some(under) = layers.last().and_then(|l| l.under.as_deref()) {
            layers.push(under);
        }
        layers.reverse();
        layers
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct CursorImage {
    pub address: String,
    pub hotspot: Option<(f64, f64)>,
}

/// CSS `cursor`: the keyword as LilyFrame numbers it (0 auto … 35 zoom-out, LF_UI_CURSOR_* less one) and its images.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Cursor {
    pub keyword: u8,
    pub images: Vec<CursorImage>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[repr(u8)]
pub enum Control {
    #[default]
    None = 0,
    TextField = 1,
    TextArea = 2,
    Button = 3,
    /// A checkbox, a radio button: drawn as Edge draws them (`svg::styled_toggle_svg`), `checked` and `disabled` from their
    /// choice (bundle format 9).
    Checkbox = 4,
    Radio = 5,
    /// A drop-down list. The scripted host opens its menu and supplies the selected caption.
    Select = 6,
    /// A list box (select multiple, or a size over one): its options in rows.
    ListBox = 7,
    /// An option of a list box: `checked` when chosen.
    ListOption = 8,
    /// A slider, a colour well, a progress bar, a meter: drawn from their `gauge`.
    Range = 9,
    ColorWell = 10,
    Progress = 11,
    Meter = 12,
}

/// An `<iframe>`: the page it shows and how (bundle format 7, the C# `LilyIframe` less its site and options).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Iframe {
    /// The `src` attribute as written (trimmed).
    pub source: Option<String>,
    /// The file `source` names in the site (absolute).
    pub file: Option<String>,
    /// The http or https address `source` names (a web view loads it).
    pub url: Option<String>,
    /// The `srcdoc` attribute: the page itself, which wins over `source`.
    pub srcdoc: Option<String>,
    pub name: Option<String>,
    pub title: Option<String>,
    /// Whether its scripts may run (not in a `sandbox` without `allow-scripts`).
    pub scripts: bool,
    /// `scrolling="no"`: its page does not scroll.
    pub no_scrolling: bool,
    /// `loading="lazy"`: loaded once it comes near the view.
    pub lazy: bool,
    /// `data-lily-webview`: shown by the platform's web view (the web view module), not by LilyFrame.
    pub webview: bool,
    /// A web view's delays when hidden, in seconds (None: the module's defaults), and never suspended nor unloaded.
    pub suspend_after: Option<f64>,
    pub unload_after: Option<f64>,
    pub keep_alive: bool,
    /// Whether its page's origin is opaque: a `sandbox` attribute without `allow-same-origin` (the record's flag 64,
    /// read only with flag 32, which a compiler that writes it always sets). None for an older record, which does not
    /// say: its frame is then told nothing of the page around it, as an opaque one is (an opaque origin learns nothing
    /// of the page that embeds it).
    pub opaque: Option<bool>,
    /// What its document's request says of the page it is in, when the page says (`REFERRER_POLICIES`, from 1; else 0).
    pub referrer_policy: u8,
    /// What its `sandbox` keeps its page from (`lilyframe_compiler::node::Sandbox::kept`).
    pub kept: u8,
}

/// A slider's, progress bar's or meter's value, its range and a meter's regions; a colour well's colour in `rgba`
/// (the C# `LilyGauge`). A slider's `low` and `high` are its step (0 for any value) and where its steps start from.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Gauge {
    pub value: f64,
    pub min: f64,
    pub max: f64,
    pub low: f64,
    pub high: f64,
    pub optimum: f64,
    pub indeterminate: bool,
    pub rgba: u32,
    /// The user moved it: `value` is no more the page's.
    pub moved: bool,
}

impl Gauge {
    /// A slider's record given again: where the user moved it, in the range it now has.
    fn kept(&mut self, before: &Gauge) {
        if before.moved {
            let slider = lilyframe_compiler::slider::Slider { min: self.min, max: self.max, step: self.low, base: self.high };
            (self.value, self.moved) = (slider.clamp(before.value), true);
        }
    }

    /// Where the value is in the range, 0 to 1.
    pub fn fraction(&self) -> f64 {
        if self.max > self.min { ((self.value - self.min) / (self.max - self.min)).clamp(0.0, 1.0) } else { 0.0 }
    }

    /// A meter's region for its value (HTML's meter algorithm): 0 optimum, 1 suboptimal, 2 even less good.
    pub fn region(&self) -> u32 {
        if self.optimum < self.low {
            if self.value < self.low { 0 } else if self.value <= self.high { 1 } else { 2 }
        } else if self.optimum > self.high {
            if self.value > self.high { 0 } else if self.value >= self.low { 1 } else { 2 }
        } else if self.value >= self.low && self.value <= self.high {
            0
        } else {
            1
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum FieldKind {
    Text = 0,
    Password = 1,
    Email = 2,
    Search = 3,
    Url = 4,
    Tel = 5,
    Number = 6,
    TextArea = 7,
}

/// A form field as compiled (its editing state lives in `field::Field`).
#[derive(Debug, Clone, PartialEq)]
pub struct FieldSpec {
    pub kind: FieldKind,
    pub value: String,
    pub placeholder: String,
    pub name: String,
    pub read_only: bool,
    pub disabled: bool,
    pub native_look: bool,
    pub spelling_off: bool,
    pub max_length: i32,
    pub value_rgba: u32,
    pub placeholder_rgba: u32,
    pub caret_rgba: u32,
    /// The look under :focus when the page has no states of its own: background, border, text, a ring.
    pub focus: Option<(Option<u32>, Option<u32>, Option<u32>, bool)>,
    /// The text leaf that shows its value or placeholder.
    pub leaf: Option<usize>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Counter {
    pub label: Option<usize>,
    pub one: String,
    pub many: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct GridLine {
    pub kind: u32,
    pub integer: i32,
    pub name: String,
}

/// `Node::app_region`: a press on the box drags the window (an app drawing its own title bar).
pub const APP_REGION_DRAG: u8 = 1;
/// `Node::app_region`: it does not, inside a drag region.
pub const APP_REGION_NO_DRAG: u8 = 2;

/// One node of the page. What few nodes have is apart (`Rare`, read and written through the node as its own members), as
/// in the compiler's: a page of 21,000 nodes held 14 MB of 672-byte nodes.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Node {
    pub parent: Option<usize>,
    pub children: Vec<usize>,
    /// Shared with the nodes of the same style.
    pub style: SharedStyle,
    pub text: Option<String>,
    pub text_style: SharedText,
    pub strut: Option<SharedText>,
    pub cursor: Cursor,
    pub name: Option<Rc<str>>,
    pub tag: Option<Rc<str>>,
    pub selection_rgba: u32,
    pub selection_text_rgba: u32,
    /// Its visibility as drawn, then as computed (VISIBILITY; `lilyframe_compiler::node::VISIBLE`, `HIDDEN`,
    /// `COLLAPSE`), both visible when the record gives none: an element's differ while a transition of its visibility
    /// runs (the compiler holds what was drawn; the host runs the transition, `Page::animate_visibility`). Its colours are
    /// those drawn already (faded out when not visible).
    pub visibility: [u8; 2],
    pub control: Control,
    pub line_break: bool,
    /// A text leaf whose line height is a length: it keeps its pixels while its size moves (bundle format 12).
    pub line_height_fixed: bool,
    pub selectable: bool,
    pub fixed: bool,
    /// Its style is of document ABI 45 or later: its compiler marks the stacking contexts the core does not see
    /// (`Style::stacking_context`), so a box without the marker is none (`paint_order`).
    pub contexts_marked: bool,
    pub click: bool,
    /// Never the pointer's target (`pointer-events: none`, `visibility: hidden`): the core's hit test passes through it.
    pub no_pointer: bool,
    /// Of an inline svg: nor is anything it draws, whatever that says.
    pub buried: bool,
    /// What few nodes have; none, as every member at its first value.
    pub rare: Apart<Rare>,
}

/// What few nodes have (`Node`'s other members, reached through it).
#[derive(Debug, Clone, PartialEq)]
pub struct Rare {
    /// A form control the page draws (`appearance: none`): its own frame, no arrow (FLAGS bit 32).
    pub page_look: bool,
    pub control_accent: Option<u32>,
    pub control_dark: bool,
    pub mixed: bool,
    /// CSS `app-region`: [`APP_REGION_DRAG`] (FLAGS bit 128), [`APP_REGION_NO_DRAG`] (bit 256) or 0.
    pub app_region: u8,
    pub field: Option<Box<FieldSpec>>,
    pub tab_index: Option<i32>,
    pub outline: Option<Box<Outline>>,
    /// Columns, rows, areas, auto columns, auto rows.
    pub grid: Option<Box<[String; 5]>>,
    /// Row start, row end, column start, column end.
    pub grid_placement: Option<Box<[GridLine; 4]>>,
    pub border_sides: Option<Box<BorderSides>>,
    /// Its border-image (BORDER_IMAGE), drawn in place of its border's colours and styles.
    pub border_image: Option<Box<lilyframe_compiler::node::BorderImage>>,
    pub corner_radius: f32,
    pub image: Option<Box<Image>>,
    pub background: Option<Box<Image>>,
    /// The corners' radii's percentages of the border box's side (RADII_PERCENT): None when none has one (boxed, as
    /// the rare members below: a node of a page of 57,000 was 808 bytes).
    pub radii_percent: Option<Box<[f64; 4]>>,
    /// The radii that are the least or the most of a percentage and a length (`RadiiMath`).
    pub radii_math: Option<Box<RadiiMath>>,
    /// The corners' vertical radii's percentages of the border box's height (document ABI 45, RADII_Y_PERCENT, bundle
    /// format 14): written beside RADII_PERCENT whenever the box has a percentage on either axis, absent otherwise (and
    /// in older bundles). A corner's vertical radius is `radii_y`'s px, or its horizontal px when `radii_y` is 0 and its
    /// vertical percentage is its horizontal one (a circular corner), plus this percentage of the height.
    pub radii_y_percent: Option<Box<[f64; 4]>>,
    pub hover_rgba: u32,
    pub pressed_rgba: u32,
    pub counter: Option<Box<Counter>>,
    pub label: Option<String>,
    pub href: Option<String>,
    pub z_index: Option<i32>,
    /// A video or audio element (bundle prop MEDIA).
    pub media: Option<Box<MediaSpec>>,
    /// A replaced element's natural size (bundle format 5): the core measures its leaf by it.
    pub natural: Option<Box<(f64, f64)>>,
    /// A slider's, progress bar's or meter's value and range, a colour well's colour (bundle format 6).
    pub gauge: Option<Box<Gauge>>,
    /// A list box's or option's choice: chosen, disabled, multiple, and the list's text colour (bundle format 6); a
    /// checkbox's, radio button's or drop-down list's (format 9).
    pub checked: bool,
    pub disabled: bool,
    pub multiple: bool,
    pub list_text_rgba: u32,
    /// An iframe's page and how it is shown (bundle format 7).
    pub iframe: Option<Box<Iframe>>,
    /// A radio button's group and a label's for (bundle format 9).
    pub form: Option<Box<FormLink>>,
    /// Its transitions and animations, the opacity an animation moves (bundle format 10).
    pub motion: Option<Box<lilyframe_compiler::node::NodeMotion>>,
    /// Its transformation's functions (TRANSFORM_SOURCE), when it draws one: what a transition of it interpolates.
    pub transform_source: Option<Box<lilyframe_compiler::compiler::transform::TransformSource>>,
    /// Its transformation as it is drawn now, when it leaves the box's plane: its functions' map, or a moment's of its
    /// animation.
    pub factors: Option<Box<lilyframe_compiler::compiler::transform::Factors>>,
    /// What it is to the depth of those it holds, and its back (DEPTH).
    pub depth: Option<Box<lilyframe_compiler::node::Depth>>,
    /// How it snaps what it scrolls, or is snapped to (SCROLL_SNAP).
    pub snap: Option<Box<lilyframe_compiler::node::ScrollSnap>>,
    /// An element drawn as one picture faded as a whole (its opacity under 1, or moved): its opacity, everything inside
    /// it compiled unfaded (bundle format 12, the C# `LilyNode.GroupOpacity`); a stacking context drawn as a layer.
    pub group_opacity: Option<f64>,
    /// Its filter (the C# `LilyNode.Filter`, a FrogUI UIFilter): its colour matrix (FILTER), or its steps in order
    /// (FILTER_STEPS: colour matrices, blurs, drop shadows); drawn as a layer through it, a stacking context; its opacity()
    /// is in `group_opacity`.
    pub filter: Option<lilyframe_compiler::filter::NodeFilter>,
    /// Its mask (MASK, CSS mask-image's first layer): its background shows only through the picture's alpha.
    pub mask: Option<Box<Image>>,
    /// Its mask's layers' origin and clip boxes and how each is put with the ones under it, the top one first
    /// (MASK_LAYERS); empty: each from and in the border box, added.
    pub mask_layers: Vec<[u8; 3]>,
    /// Its clip-path shape (CLIP_PATH): drawn, with all it holds, as one picture through the shape's coverage in its
    /// border box; a stacking context (the C# `LilyNode.ClipPath`).
    pub clip_path: Option<Box<lilyframe_compiler::clip_path::ClipPath>>,
    /// Its border-shape (BORDER_SHAPE, CSS Borders 4 §7): drawn, with all it holds, as one picture through the shape and
    /// its stroke (unless a clip-path's shape cuts it), its border the shape's stroke; a stacking context.
    pub border_shape: Option<Box<lilyframe_compiler::clip_path::BorderShape>>,
    /// The rules in its gaps (GAP_RULES), drawn over its background.
    pub gap_rules: Option<Box<lilyframe_compiler::gap_rules::GapRules>>,
    /// Its anchor positioning (ANCHOR): the view resolves its rules into its insets and sizes once laid out.
    pub anchor: Option<Box<lilyframe_compiler::anchor::AnchorSpec>>,
    /// Its backdrop-filter (BACKDROP): what is under its border box, filtered, the first thing in its layer; a stacking
    /// context (the C# `LilyNode.Backdrop`).
    pub backdrop: Option<Box<lilyframe_compiler::node::Backdrop>>,
    /// Its mix-blend-mode (BLEND: 1 multiply … 15 luminosity; 0 normal): drawn, with all it holds, as one picture blended
    /// with what is under it; a stacking context (the C# `LilyNode.Blend`).
    pub blend: u8,
    /// Its own bars, a scrolling box's (SCROLLBAR): none drawn (`scrollbar-width: none`, `::-webkit-scrollbar` not
    /// drawn), thin, `scrollbar-color`'s or `::-webkit-scrollbar`'s colours; None for the window's look.
    pub scrollbar: Option<Box<lilyframe_compiler::computed::CompiledScrollbar>>,
    /// text-overflow: ellipsis on a block container that clips its overflow (TEXT_OVERFLOW): its lines that pass its
    /// content edge end in an ellipsis (the C# `LilyNode.TextOverflowEllipsis`).
    pub text_overflow: bool,
    /// How far its background reaches (BACKGROUND_CLIP): 0 its border box, 1 inside its border, 2 inside its padding.
    pub background_clip: u8,
    /// Its background layers' origin and clip boxes, the top one first (BACKGROUND_BOXES; 0 border box, 1 padding box,
    /// 2 content box): empty when every layer starts at its padding box and is clipped as `background_clip` says.
    pub background_boxes: Vec<[u8; 2]>,
    /// Whether a view transition of the page draws it apart (`View::draw_apart`).
    pub apart: bool,
    /// Whether what blends in it blends with what it holds alone (`View::isolate_blends`).
    pub isolated: bool,
    /// A MathML box's layout (MATH, document ABI 42): its kind, flags and parameters in points, which the core lays it
    /// out by; None for any other node.
    pub math: Option<Box<crate::core::Math>>,
    /// Its columns (MULTICOL, document ABI 44): a multi-column container's count, width, fill and rule, or a child's
    /// breaks, sent with `LF_UI_EXTRA_MULTICOL`; None for a box without (or a record out of the core's domain).
    pub multicol: Option<Box<crate::core::Multicol>>,
    /// The shape the lines beside a float keep to (SHAPE_OUTSIDE, document ABI 52), as the core reads it.
    pub shape: Option<Box<str>>,
    /// A date or time input's fields as Chromium edits them (bundle prop DATE_INPUT 44), their boxes found when the page
    /// is put together (the edit area's fields, in order).
    pub date_input: Option<Box<lilyframe_compiler::dates::DateInput>>,
    /// Its box-shadow (BOX_SHADOW), the first on top, colours resolved: outer ones drawn under its background, inset ones
    /// over it inside its padding box (the C# `LilyNode.Shadows`, `LilyShadowPainter`).
    pub shadows: Option<Box<Vec<lilyframe_compiler::node::Shadow>>>,
}

impl Rare {
    /// Every member at its first value: a node with none of them.
    pub const NONE: Rare = Rare {
        page_look: false,
        control_accent: None,
        control_dark: false,
        mixed: false,
        app_region: 0,
        field: None,
        tab_index: None,
        outline: None,
        grid: None,
        grid_placement: None,
        border_sides: None,
        border_image: None,
        corner_radius: 0.0,
        image: None,
        background: None,
        radii_percent: None,
        radii_math: None,
        radii_y_percent: None,
        hover_rgba: 0,
        pressed_rgba: 0,
        counter: None,
        label: None,
        href: None,
        z_index: None,
        media: None,
        natural: None,
        gauge: None,
        checked: false,
        disabled: false,
        multiple: false,
        list_text_rgba: 0,
        iframe: None,
        form: None,
        motion: None,
        transform_source: None,
        factors: None,
        depth: None,
        snap: None,
        group_opacity: None,
        filter: None,
        mask: None,
        mask_layers: Vec::new(),
        clip_path: None,
        border_shape: None,
        gap_rules: None,
        anchor: None,
        backdrop: None,
        blend: 0,
        scrollbar: None,
        text_overflow: false,
        background_clip: 0,
        background_boxes: Vec::new(),
        apart: false,
        isolated: false,
        math: None,
        multicol: None,
        shape: None,
        date_input: None,
        shadows: None,
    };
}

impl OrNone for Rare {
    fn none() -> &'static Rare {
        // SAFETY: every member is empty, a number or a flag.
        static NONE: Always<Rare> = unsafe { Always::new(Rare::NONE) };
        NONE.get()
    }
}

impl std::ops::Deref for Node {
    type Target = Rare;
    fn deref(&self) -> &Rare {
        self.rare.get()
    }
}

impl std::ops::DerefMut for Node {
    /// (A box made for a node without one: ask whether a member is there before asking for it to write.)
    fn deref_mut(&mut self) -> &mut Rare {
        self.rare.get_mut()
    }
}

/// A `<video>`'s media (MEDIA: its address, then a byte of flags, then since `lily/host-paint` a second one): what
/// the host's player plays, and how its box and controls are drawn (the C# `LilyMedia`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MediaSpec {
    /// What it plays (a file path or a web address); empty when it names nothing the host can play.
    pub address: String,
    pub controls: bool,
    pub autoplay: bool,
    pub looping: bool,
    pub muted: bool,
    /// Its width is the video's own (no CSS width, no width attribute): 300 px until its metadata is in.
    pub auto_width: bool,
    /// Its height is the video's own: 150 px (or half its width) until its metadata is in.
    pub auto_height: bool,
    /// controlslist="nofullscreen": no full screen button.
    pub no_fullscreen: bool,
    /// controlslist="noplaybackrate": no speed in the menu (and no menu button when that leaves it empty).
    pub no_playback_rate: bool,
    pub no_picture_in_picture: bool,
    /// An address of the web asked for only once it is to play (`preload="none"`): pressing it starts it.
    pub on_play: bool,
    /// Its picture's `object-fit` and `object-position`, when they are not contain and the middle.
    pub fit: Option<(String, String)>,
}

/// What ties a form control to others: a radio button's group (its name: checking it unchecks the others of the group),
/// a label's `for` (a click on it clicks that control).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct FormLink {
    pub radio: Option<String>,
    pub label_for: Option<String>,
}

/// The properties a bundle record carries, by tag: the compiler's, which writes them (`lilyframe_compiler::record::prop`).
pub use lilyframe_compiler::record::prop;

/// A filter's steps (FILTER_STEPS, BACKDROP): a byte, how many, then each, a byte its kind and its numbers.
fn filter_steps(r: &mut Reader) -> Option<lilyframe_compiler::filter::NodeFilter> {
    use lilyframe_compiler::filter::{FilterOp, NodeFilter};
    let count = r.u8()?;
    let mut ops = Vec::with_capacity(count as usize);
    for _ in 0..count {
        ops.push(match r.u8()? {
            1 => FilterOp::colors(matrix(r)?),
            2 => FilterOp::blur(r.f32()?),
            3 => {
                let (dx, dy, sigma) = (r.f32()?, r.f32()?, r.f32()?);
                FilterOp::drop_shadow(dx, dy, sigma, r.u32()?)
            }
            5 => {
                let (dx, dy) = (r.f32()?, r.f32()?);
                FilterOp { rgba: r.u32()?, ..FilterOp::depth(dx, dy, 1.0, 1.0) }
            }
            6 => FilterOp::apart(r.u32()?),
            _ => return None,
        });
    }
    Some(NodeFilter { ops })
}

/// A timing function as the bundle writes it: 0 linear (its points), 1 cubic-bezier, 2 steps.
/// A shadow as BOX_SHADOW and ANIMATION_SHADOWS lay it out.
fn shadow(r: &mut Reader) -> Option<lilyframe_compiler::node::Shadow> {
    let (x, y, blur, spread) = (r.f64()?, r.f64()?, r.f64()?, r.f64()?);
    let (rgba, inset) = (r.u32()?, r.u8()? != 0);
    Some(lilyframe_compiler::node::Shadow { x, y, blur, spread, rgba: Some(rgba), inset })
}

/// ANIMATION_CUSTOM's body: each animation's custom properties and their keys (None: a record that does not read whole).
fn animation_custom(r: &mut Reader) -> Option<Vec<Vec<lilyframe_compiler::motion::Discrete>>> {
    let count = |r: &mut Reader, most: i32| r.i32().filter(|n| (0..=most).contains(n));
    let mut all = Vec::new();
    for _ in 0..count(r, 64)? {
        let mut discrete = Vec::new();
        for _ in 0..count(r, 1024)? {
            let property = r.str()?;
            let (mut keys, mut own) = (Vec::new(), None);
            for _ in 0..count(r, 1024)? {
                let (offset, easing) = (r.f64()?, easing(r)?);
                let value = match r.u8()? {
                    0 => None,
                    2 => {
                        own = Some(r.str()?);
                        None
                    }
                    _ => Some(r.str()?),
                };
                keys.push((offset, easing, value));
            }
            discrete.push(lilyframe_compiler::motion::Discrete { property, keys, own });
        }
        all.push(discrete);
    }
    Some(all)
}

fn easing(r: &mut Reader) -> Option<lilyframe_compiler::motion::Easing> {
    use lilyframe_compiler::motion::{Easing, StepPosition};
    Some(match r.u8()? {
        1 => Easing::CubicBezier(r.f64()?, r.f64()?, r.f64()?, r.f64()?),
        2 => {
            let count = r.i32()?;
            let position = match r.u8()? {
                0 => StepPosition::JumpStart,
                2 => StepPosition::JumpNone,
                3 => StepPosition::JumpBoth,
                _ => StepPosition::JumpEnd,
            };
            Easing::Steps(count.max(1), position)
        }
        _ => {
            let n = r.i32()?.max(0) as usize;
            let mut points = Vec::with_capacity(n.min(64));
            for _ in 0..n {
                points.push((r.f64()?, r.f64()?));
            }
            Easing::Linear(points)
        }
    })
}

fn text_style(r: &mut Reader) -> Option<TextStyle> {
    let (font_size, rgba, line_height, letter_spacing) = (r.f64()?, r.u32()?, r.f64()?, r.f64()?);
    // Its lines (format 13: 1 under, 2 over, 4 through; an older bundle wrote 1 for the underline alone), and 8 when it is
    // drawn without the system's font smoothing, 16 when its letters are never joined.
    let lines = r.u8()?;
    Some(TextStyle {
        font_size,
        rgba,
        line_height,
        letter_spacing,
        underline: lines & 1 != 0,
        overline: lines & 2 != 0,
        line_through: lines & 4 != 0,
        unsmoothed: lines & 8 != 0,
        unligated: lines & 16 != 0,
        decoration_rgba: 0,
        shadow: None,
        decoration_style: 0,
        underline_offset: None,
        decoration_thickness: None,
        emphasis: None,
        inset: None,
        stroke: None,
        hyphen: None,
        face: r.str()?,
    })
}

fn sides(r: &mut Reader) -> Option<BorderSides> {
    let mut out = [BorderSide::default(); 4];
    for side in out.iter_mut() {
        let line = match r.u8()? {
            1 => BorderLine::Dashed,
            2 => BorderLine::Dotted,
            3 => BorderLine::Double,
            4 => BorderLine::TwoTone,
            _ => BorderLine::Solid,
        };
        *side = BorderSide { line, rgba: r.u32()?, inner_rgba: r.u32()? };
    }
    Some(out)
}

/// A colour matrix's twelve floats (FILTER, a FILTER_STEPS matrix step).
fn matrix(r: &mut Reader) -> Option<lilyframe_compiler::filter::ColorMatrix> {
    let mut m = [0f32; 12];
    for v in &mut m {
        *v = r.f32()?;
    }
    Some(lilyframe_compiler::filter::ColorMatrix(m))
}

/// A border-image's record (BORDER_IMAGE).
fn border_image(r: &mut Reader) -> Option<lilyframe_compiler::node::BorderImage> {
    use lilyframe_compiler::node::BorderImageLength::{self, Auto, Number, Percent, Px};
    let picture = image(r)?;
    let mut sides = || -> Option<[BorderImageLength; 4]> {
        let mut out = [Auto; 4];
        for side in &mut out {
            let unit = r.u8()?;
            // (A record is not trusted: a length that is no number, or below zero, counts for nothing.)
            let value = Some(r.f32()?).filter(|v| v.is_finite() && *v >= 0.0).unwrap_or(0.0);
            *side = match unit {
                1 => Number(value),
                2 => Px(value),
                3 => Percent(value),
                _ => Auto,
            };
        }
        Some(out)
    };
    let (slice, width, outset) = (sides()?, sides()?, sides()?);
    let mut image = lilyframe_compiler::node::Image::new(&picture.address);
    image.alpha = picture.alpha;
    Some(lilyframe_compiler::node::BorderImage { image, slice, width, outset, fill: r.u8()? != 0, repeat: [r.u8()?, r.u8()?] })
}

fn image(r: &mut Reader) -> Option<Image> {
    let mut image = Image {
        address: r.str()?,
        is_background: r.u8()? != 0,
        size: r.str()?,
        position: r.str()?,
        repeat: r.str()?,
        alpha: r.f64()?,
        origin: 1,
        under: None,
    };
    // Format 13: a byte saying whether the layer under it follows, then it (a record of 12 ends here).
    if !r.at_end() && r.u8()? != 0 {
        image.under = Some(Box::new(self::image(r)?));
    }
    Some(image)
}

/// A record's properties: (tag, bytes), in the order written.
pub fn props(record: &[u8]) -> Option<Vec<(u16, &[u8])>> {
    let mut r = Reader::new(record);
    let count = r.u16()? as usize;
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        let tag = r.u16()?;
        let len = r.u32()? as usize;
        out.push((tag, r.bytes(len)?));
    }
    Some(out)
}

impl Node {
    /// A node from its bundle record (unknown properties are skipped).
    pub fn from_record(record: &[u8]) -> Option<Node> {
        Node::from_record_in(record, None)
    }

    /// The same, its style shared with the nodes `styles` gave it to (a page of 27,000 nodes has a few hundred styles).
    fn from_record_in(record: &[u8], mut styles: Option<&mut crate::style::StyleTable>) -> Option<Node> {
        let mut node = Node { selectable: true, ..Node::default() };
        for (tag, bytes) in props(record)? {
            match styles.as_mut() {
                Some(styles) if tag == prop::STYLE => node.set_style(bytes, |style| styles.of(style))?,
                _ => node.set_prop(tag, bytes)?,
            }
        }
        node.text_style.share();
        node.rare.tidy();
        Some(node)
    }

    fn set_style(&mut self, bytes: &[u8], shared: impl FnOnce(Style) -> SharedStyle) -> Option<()> {
        self.style = shared(Style::from_bytes(bytes)?);
        // A style of document ABI 45 or later (976 bytes): its compiler marks the stacking contexts the core does not see.
        self.contexts_marked = bytes.len() >= crate::style::STYLE_SIZE;
        Some(())
    }

    fn set_prop(&mut self, tag: u16, bytes: &[u8]) -> Option<()> {
        let mut r = Reader::new(bytes);
        let text = || std::str::from_utf8(bytes).ok().map(str::to_owned);
        match tag {
            prop::STYLE => self.set_style(bytes, SharedStyle::from)?,
            prop::TEXT => self.text = Some(text()?),
            prop::TEXT_STYLE => self.text_style = text_style(&mut r)?.into(),
            prop::STRUT => self.strut = Some(text_style(&mut r)?.into()),
            prop::FLAGS => {
                let flags = r.u32()?;
                self.line_break = flags & 1 != 0;
                self.selectable = flags & 2 != 0;
                self.fixed = flags & 4 != 0;
                self.click = flags & 8 != 0;
                self.line_height_fixed = flags & 16 != 0;
                self.no_pointer = flags & 32 != 0;
                self.buried = flags & 512 != 0;
                self.page_look = flags & 64 != 0;
                self.app_region = if flags & 128 != 0 { APP_REGION_DRAG } else if flags & 256 != 0 { APP_REGION_NO_DRAG } else { 0 };
            }
            prop::CURSOR => {
                let keyword = r.u8()?;
                let n = r.i32()?.max(0) as usize;
                let mut images = Vec::with_capacity(n);
                for _ in 0..n {
                    let address = r.str()?;
                    let (x, y) = (r.f64()?, r.f64()?);
                    images.push(CursorImage {
                        address,
                        hotspot: (x.is_finite() || y.is_finite()).then(|| (x.max(0.0), y.max(0.0))),
                    });
                }
                self.cursor = Cursor { keyword, images };
            }
            prop::FIELD => {
                let kind = match r.u8()? {
                    1 => FieldKind::Password,
                    2 => FieldKind::Email,
                    3 => FieldKind::Search,
                    4 => FieldKind::Url,
                    5 => FieldKind::Tel,
                    6 => FieldKind::Number,
                    7 => FieldKind::TextArea,
                    _ => FieldKind::Text,
                };
                let value = r.str()?;
                let placeholder = r.str()?;
                let name = r.str()?;
                let flags = r.u8()?;
                let max_length = r.i32()?;
                let (value_rgba, placeholder_rgba, caret_rgba) = (r.u32()?, r.u32()?, r.u32()?);
                let focus_flags = r.u8()?;
                let (bg, border, text_rgba) = (r.u32()?, r.u32()?, r.u32()?);
                let leaf = r.i32()?;
                self.field = Some(Box::new(FieldSpec {
                    kind,
                    value,
                    placeholder,
                    name,
                    read_only: flags & 1 != 0,
                    disabled: flags & 2 != 0,
                    native_look: flags & 4 != 0,
                    spelling_off: flags & 8 != 0,
                    max_length,
                    value_rgba,
                    placeholder_rgba,
                    caret_rgba,
                    focus: (focus_flags & 1 != 0).then_some((
                        (focus_flags & 2 != 0).then_some(bg),
                        (focus_flags & 4 != 0).then_some(border),
                        (focus_flags & 8 != 0).then_some(text_rgba),
                        focus_flags & 16 != 0,
                    )),
                    leaf: (leaf >= 0).then_some(leaf as usize),
                }));
            }
            prop::CONTROL_PALETTE => {
                let flags = r.u8()?;
                self.control_dark = flags & 1 != 0;
                self.mixed = flags & 2 != 0;
                self.control_accent = if r.done() { None } else { Some(r.u32()?) };
                if !r.done() { return None; }
            }
            prop::CONTROL => {
                self.control = match r.u8()? {
                    1 => Control::TextField,
                    2 => Control::TextArea,
                    3 => Control::Button,
                    4 => Control::Checkbox,
                    5 => Control::Radio,
                    6 => Control::Select,
                    7 => Control::ListBox,
                    8 => Control::ListOption,
                    9 => Control::Range,
                    10 => Control::ColorWell,
                    11 => Control::Progress,
                    12 => Control::Meter,
                    _ => Control::None,
                }
            }
            prop::TAB_INDEX => self.tab_index = Some(r.i32()?),
            prop::OUTLINE => {
                let width = r.f64()?;
                let offset = r.f64()?;
                let rgba = r.u32()?;
                let auto = r.u8()? != 0;
                let line = match r.u8()? {
                    1 => BorderLine::Dashed,
                    2 => BorderLine::Dotted,
                    3 => BorderLine::Double,
                    4 => BorderLine::TwoTone,
                    _ => BorderLine::Solid,
                };
                let sides = if r.u8()? != 0 { Some(sides(&mut r)?) } else { None };
                self.outline = Some(Box::new(Outline { width, offset, rgba, auto, line, sides }));
            }
            prop::GRID => self.grid = Some(Box::new([r.str()?, r.str()?, r.str()?, r.str()?, r.str()?])),
            prop::GRID_PLACEMENT => {
                let mut line = || Some(GridLine { kind: r.u32()?, integer: r.i32()?, name: r.str()? });
                self.grid_placement = Some(Box::new([line()?, line()?, line()?, line()?]));
            }
            prop::BORDER_SIDES => self.border_sides = Some(Box::new(sides(&mut r)?)),
            prop::BORDER_IMAGE => self.border_image = Some(Box::new(border_image(&mut r)?)),
            prop::CORNER_RADIUS => self.corner_radius = r.f32()?,
            prop::IMAGE => self.image = Some(Box::new(image(&mut r)?)),
            prop::BACKGROUND => self.background = Some(Box::new(image(&mut r)?)),
            prop::RADII_PERCENT => {
                let pct = [r.f64()?, r.f64()?, r.f64()?, r.f64()?];
                self.radii_percent = (pct != [0.0; 4]).then(|| Box::new(pct));
            }
            prop::RADII_MATH => {
                let mut text: [String; 8] = Default::default();
                for one in &mut text {
                    *one = r.str()?;
                }
                self.radii_math = Some(Box::new(RadiiMath { text, last: Default::default() }));
            }
            prop::RADII_Y_PERCENT => self.radii_y_percent = Some(Box::new([r.f64()?, r.f64()?, r.f64()?, r.f64()?])),
            prop::HOVER => self.hover_rgba = r.u32()?,
            prop::PRESSED => self.pressed_rgba = r.u32()?,
            prop::COUNTER => {
                let label = r.i32()?;
                self.counter =
                    Some(Box::new(Counter { label: (label >= 0).then_some(label as usize), one: r.str()?, many: r.str()? }));
            }
            prop::NAME => self.name = Some(shared_name(std::str::from_utf8(bytes).ok()?)),
            prop::TAG => self.tag = Some(shared_name(std::str::from_utf8(bytes).ok()?)),
            prop::LABEL => self.label = Some(text()?),
            prop::HREF => self.href = Some(text()?),
            prop::Z_INDEX => self.z_index = Some(r.i32()?),
            prop::SELECTION => {
                self.selection_rgba = r.u32()?;
                self.selection_text_rgba = r.u32()?;
            }
            prop::MEDIA => {
                let (address, flags) = (r.str()?, r.u8()?);
                // The second byte, when the writer gave one.
                let more = r.u8().unwrap_or(0);
                self.media = Some(Box::new(MediaSpec {
                    address,
                    controls: flags & 1 != 0,
                    autoplay: flags & 2 != 0,
                    looping: flags & 4 != 0,
                    muted: flags & 8 != 0,
                    auto_width: more & 1 != 0,
                    auto_height: more & 2 != 0,
                    no_fullscreen: more & 4 != 0,
                    no_playback_rate: more & 8 != 0,
                    no_picture_in_picture: more & 16 != 0,
                    on_play: more & 32 != 0,
                    fit: r.str().zip(r.str()),
                }));
            }
            prop::NATURAL => self.natural = Some(Box::new((r.f64()?, r.f64()?))),
            prop::GAUGE => {
                let (value, min, max, low, high, optimum) = (r.f64()?, r.f64()?, r.f64()?, r.f64()?, r.f64()?, r.f64()?);
                self.gauge = Some(Box::new(Gauge { value, min, max, low, high, optimum, indeterminate: r.u8()? != 0, rgba: r.u32()?, moved: false }));
            }
            prop::CHOICE => {
                let flags = r.u8()?;
                (self.checked, self.disabled, self.multiple) = (flags & 1 != 0, flags & 2 != 0, flags & 4 != 0);
                self.list_text_rgba = r.u32()?;
            }
            prop::IFRAME => {
                let (present, flags) = (r.u8()?, r.u8()?);
                let mut strings: [Option<String>; 6] = Default::default();
                for (i, s) in strings.iter_mut().enumerate() {
                    if present & (1 << i) != 0 {
                        *s = Some(r.str()?);
                    }
                }
                let suspend_after = if present & 64 != 0 { Some(r.f64()?) } else { None };
                let unload_after = if present & 128 != 0 { Some(r.f64()?) } else { None };
                let last = if flags & 128 != 0 { r.u8()? } else { 0 };
                let [source, file, url, srcdoc, name, title] = strings;
                self.iframe = Some(Box::new(Iframe {
                    source,
                    file,
                    url,
                    srcdoc,
                    name,
                    title,
                    scripts: flags & 1 != 0,
                    no_scrolling: flags & 2 != 0,
                    lazy: flags & 4 != 0,
                    webview: flags & 8 != 0,
                    keep_alive: flags & 16 != 0,
                    suspend_after,
                    unload_after,
                    opaque: (flags & 32 != 0).then_some(flags & 64 != 0),
                    referrer_policy: last & 15,
                    kept: last >> 4,
                }));
            }
            prop::TRANSITIONS => {
                let count = r.i32()?.max(0) as usize;
                let mut specs = Vec::with_capacity(count.min(64));
                for _ in 0..count {
                    let property = r.str()?;
                    let (duration, delay) = (r.f64()?, r.f64()?);
                    let easing = easing(&mut r)?;
                    specs.push(lilyframe_compiler::motion::TransitionSpec { property, duration, delay, easing });
                }
                self.motion.get_or_insert_with(Default::default).transitions = Some(specs);
            }
            prop::ANIMATIONS => {
                // Format 11 gives an animation's lengths, format 10 none: read as 11, else as 10 (the record read whole).
                // Format 12 gives an animation's lengths and its keyframes' fonts, 11 its lengths (their kinds 4 less), 10
                // neither: read as 12, else as 11, else as 10 (the record read whole).
                let (animations, animated_opacity) =
                    animations(bytes, 12).or_else(|| animations(bytes, 11)).or_else(|| animations(bytes, 10))?;
                let motion = self.motion.get_or_insert_with(Default::default);
                (motion.animations, motion.animated_opacity) = (Some(animations), animated_opacity);
            }
            prop::VISIBILITY => {
                let (drawn, computed) = (r.u8()?, r.u8()?);
                if drawn > 2 || computed > 2 {
                    return None;
                }
                self.visibility = [drawn, computed];
            }
            prop::TRANSFORM_SOURCE => {
                use lilyframe_compiler::compiler::motion_path::MOST_NUMBERS;
                let n = r.i32()?;
                if !(1..=MOST_NUMBERS).contains(&n) {
                    return None;
                }
                let mut numbers = Vec::with_capacity(n.min(4096) as usize);
                for _ in 0..n {
                    numbers.push(r.f64()?);
                }
                let source = lilyframe_compiler::compiler::transform::TransformSource::decode(&numbers)?;
                self.factors = source.factors().map(Box::new);
                self.transform_source = Some(Box::new(source));
            }
            prop::ANIMATION_TRANSFORMS => {
                // Read whole first (a record that does not is refused); given to the keyframes of the animations read
                // before it when they are as many.
                use lilyframe_compiler::compiler::{motion_path::MOST_NUMBERS, transform::TransformSource};
                let count = r.i32()?;
                if !(0..=64).contains(&count) {
                    return None;
                }
                let mut all: Vec<Vec<Option<Box<TransformSource>>>> = Vec::with_capacity(count as usize);
                for _ in 0..count {
                    let frames = r.i32()?;
                    if !(0..=1024).contains(&frames) {
                        return None;
                    }
                    let mut sources = Vec::with_capacity(frames as usize);
                    for _ in 0..frames {
                        let n = r.i32()?;
                        if !(0..=MOST_NUMBERS).contains(&n) {
                            return None;
                        }
                        let mut numbers = Vec::with_capacity(n.min(4096) as usize);
                        for _ in 0..n {
                            numbers.push(r.f64()?);
                        }
                        sources.push(if n == 0 { None } else { Some(Box::new(TransformSource::decode(&numbers)?)) });
                    }
                    all.push(sources);
                }
                if let Some(animations) = self.motion.as_mut().and_then(|m| m.animations.as_mut())
                    && animations.len() == all.len()
                    && animations.iter().zip(&all).all(|(a, s)| a.frames.len() == s.len())
                {
                    for (a, sources) in animations.iter_mut().zip(all) {
                        for (k, source) in a.frames.iter_mut().zip(sources) {
                            k.transform_source = source;
                        }
                    }
                }
            }
            prop::ANIMATION_SHADOWS => {
                // Read whole first (a record that does not is refused); given to the keyframes of the animations read
                // before it when they are as many.
                type Shadows = Option<Vec<lilyframe_compiler::node::Shadow>>;
                let count = r.i32()?;
                if !(0..=64).contains(&count) {
                    return None;
                }
                let mut all: Vec<Vec<Shadows>> = Vec::with_capacity(count as usize);
                for _ in 0..count {
                    let frames = r.i32()?;
                    if !(0..=1024).contains(&frames) {
                        return None;
                    }
                    let mut lists = Vec::with_capacity(frames as usize);
                    for _ in 0..frames {
                        let n = r.i32()?;
                        if !(-1..=255).contains(&n) {
                            return None;
                        }
                        let mut list = (n >= 0).then(|| Vec::with_capacity(n as usize));
                        for _ in 0..n.max(0) {
                            list.as_mut()?.push(shadow(&mut r)?);
                        }
                        lists.push(list);
                    }
                    all.push(lists);
                }
                if let Some(animations) = self.motion.as_mut().and_then(|m| m.animations.as_mut())
                    && animations.len() == all.len()
                    && animations.iter().zip(&all).all(|(a, l)| a.frames.len() == l.len())
                {
                    for (a, lists) in animations.iter_mut().zip(all) {
                        for (k, list) in a.frames.iter_mut().zip(lists) {
                            k.shadows = list;
                        }
                    }
                }
            }
            prop::DEPTH => {
                use lilyframe_compiler::compiler::transform::Length;
                let flags = r.u8()?;
                let half = Length { points: 0.0, fraction: 0.5 };
                let (mut perspective, mut origin) = (None, (half, half));
                if flags & 4 != 0 {
                    let mut v = [0.0; 5];
                    for v in &mut v {
                        *v = r.f64()?;
                    }
                    if v.iter().any(|v| !v.is_finite()) || v[0] < 0.0 {
                        return None;
                    }
                    (perspective, origin) = (Some(v[0]), (Length { points: v[1], fraction: v[2] }, Length { points: v[3], fraction: v[4] }));
                }
                self.depth = Some(Box::new(lilyframe_compiler::node::Depth { preserves: flags & 1 != 0, hides_back: flags & 2 != 0, perspective, origin }));
            }
            prop::ANIMATION_VISIBILITY => {
                // Read whole first (a record that does not is refused); given to the keyframes of the animations read
                // before it when they are as many.
                let count = r.i32()?;
                if !(0..=64).contains(&count) {
                    return None;
                }
                let mut all: Vec<Vec<u8>> = Vec::with_capacity(count as usize);
                for _ in 0..count {
                    let frames = r.i32()?;
                    if !(0..=1024).contains(&frames) {
                        return None;
                    }
                    let mut codes = Vec::with_capacity(frames as usize);
                    for _ in 0..frames {
                        let code = r.u8()?;
                        if code > lilyframe_compiler::node::COLLAPSE {
                            return None;
                        }
                        codes.push(code);
                    }
                    all.push(codes);
                }
                if let Some(animations) = self.motion.as_mut().and_then(|m| m.animations.as_mut())
                    && animations.len() == all.len()
                    && animations.iter().zip(&all).all(|(a, c)| a.frames.len() == c.len())
                {
                    for (a, codes) in animations.iter_mut().zip(all) {
                        for (k, code) in a.frames.iter_mut().zip(codes) {
                            k.visibility = code;
                        }
                    }
                }
            }
            prop::SCROLL_SNAP => {
                use lilyframe_compiler::node::{ScrollSnap, SnapAlign};
                let flags = r.u8()?;
                let mut snap = ScrollSnap { axes: [flags & 1 != 0, flags & 2 != 0], mandatory: flags & 4 != 0, always: flags & 8 != 0, ..ScrollSnap::default() };
                for align in &mut snap.align {
                    *align = match r.u8()? {
                        0 => SnapAlign::None,
                        1 => SnapAlign::Start,
                        2 => SnapAlign::End,
                        3 => SnapAlign::Center,
                        _ => return None,
                    };
                }
                for v in snap.padding.iter_mut().flatten().chain(&mut snap.margin) {
                    *v = r.f64().filter(|v| v.is_finite())?;
                }
                self.snap = Some(Box::new(snap));
            }
            prop::ANIMATION_CUSTOM => {
                let all = animation_custom(&mut r)?;
                if let Some(animations) = self.motion.as_mut().and_then(|m| m.animations.as_mut())
                    && animations.len() == all.len()
                {
                    for (a, discrete) in animations.iter_mut().zip(all) {
                        a.discrete = discrete;
                    }
                }
            }
            prop::ANIMATION_GAPS => {
                // Read whole first (a record that does not is refused); given to the animations read before it when they are
                // as many, each with as many keyframes.
                let mut all: Vec<Vec<lilyframe_compiler::motion::Gap>> = Vec::new();
                for _ in 0..r.i32().filter(|&count| count >= 0)? {
                    let frames = r.i32().filter(|&count| count >= 0)?;
                    all.push((0..frames).map(|_| Some(lilyframe_compiler::motion::Gap { skipped: r.u64()?, neutral: r.u64()? })).collect::<Option<_>>()?);
                }
                if let Some(animations) = self.motion.as_mut().and_then(|m| m.animations.as_mut())
                    && animations.len() == all.len()
                {
                    for (a, gaps) in animations.iter_mut().zip(all).filter(|(a, gaps)| a.frames.len() == gaps.len()) {
                        a.gaps = gaps;
                    }
                }
            }
            prop::ANIMATION_ALONG => {
                let mut all: Vec<Option<Box<lilyframe_compiler::motion::Along>>> = Vec::new();
                for _ in 0..r.i32().filter(|&count| count >= 0)? {
                    all.push(if r.u8()? == 0 { None } else { Some(Box::new(lilyframe_compiler::motion::Along { timeline: r.str()?, from: r.str()?, to: r.str()? })) });
                }
                if let Some(animations) = self.motion.as_mut().and_then(|m| m.animations.as_mut())
                    && animations.len() == all.len()
                {
                    animations.iter_mut().zip(all).for_each(|(a, along)| a.along = along);
                }
            }
            prop::GROUP_OPACITY => self.group_opacity = Some(r.f64()?),
            prop::FILTER => {
                // Its colour matrix, unless its steps were read (FILTER_STEPS comes after it and wins).
                let matrix = matrix(&mut r)?;
                if self.filter.as_ref().is_none_or(|f| f.is_color_only()) {
                    self.filter = Some(lilyframe_compiler::filter::NodeFilter { ops: vec![lilyframe_compiler::filter::FilterOp::colors(matrix)] });
                }
            }
            prop::FILTER_STEPS => self.filter = Some(filter_steps(&mut r)?),
            prop::MASK => self.mask = Some(Box::new(image(&mut r)?)),
            prop::MASK_LAYERS => {
                let count = r.u8()? as usize;
                self.mask_layers = (0..count).map(|_| Some([r.u8()?, r.u8()?, r.u8()?])).collect::<Option<_>>()?;
            }
            prop::CLIP_PATH => {
                use lilyframe_compiler::clip_path::{ClipLength, ClipPath, PATH, SHAPE};
                let (kind, even_odd, count) = (r.u8()?, r.u8()? == 1, r.u16()? as usize);
                let mut values = Vec::with_capacity(count);
                for _ in 0..count {
                    values.push(ClipLength::new(f64::from(r.f32()?), f64::from(r.f32()?)));
                }
                // A path's data, or shape()'s commands: the rest of the record.
                let path = (kind == PATH || kind == SHAPE).then(|| String::from_utf8_lossy(bytes.get(4 + 8 * count..).unwrap_or(&[])).into_owned());
                self.clip_path = Some(Box::new(ClipPath { kind, even_odd, values, path }));
            }
            prop::BORDER_SHAPE => self.border_shape = Some(Box::new(border_shape_of(bytes)?)),
            prop::GAP_RULES => self.gap_rules = Some(Box::new(lilyframe_compiler::gap_rules::GapRules::from_bytes(bytes)?)),
            prop::ANCHOR => self.anchor = Some(Box::new(lilyframe_compiler::anchor::AnchorSpec::from_bytes(bytes)?)),
            prop::BACKDROP => {
                let opacity = f64::from(r.f32()?);
                let filter = filter_steps(&mut r)?;
                self.backdrop = Some(Box::new(lilyframe_compiler::node::Backdrop { filter, opacity }));
            }
            prop::BLEND => self.blend = r.u8()?,
            prop::SCROLLBAR => {
                use lilyframe_compiler::record::scrollbar_flag::*;
                let flags = r.u8()?;
                let mut colour = |flag: u8| -> Option<Option<u32>> { Some(if flags & flag != 0 { Some(r.u32()?) } else { None }) };
                let (thumb, track, thumb_hover, thumb_active) = (colour(THUMB)?, colour(TRACK)?, colour(THUMB_HOVER)?, colour(THUMB_ACTIVE)?);
                let (thumb_radius, thumb_inset) = (f64::from(r.f32()?), f64::from(r.f32()?));
                self.scrollbar = Some(Box::new(lilyframe_compiler::computed::CompiledScrollbar {
                    thumb,
                    track,
                    thumb_radius,
                    thumb_inset,
                    webkit: flags & WEBKIT != 0,
                    thin: flags & THIN != 0,
                    thumb_hover,
                    thumb_active,
                    hidden: flags & HIDDEN != 0,
                }));
            }
            prop::TEXT_OVERFLOW => self.text_overflow = true,
            prop::BACKGROUND_CLIP => self.background_clip = r.u8()?,
            prop::BACKGROUND_BOXES => {
                let count = r.u8()? as usize;
                let mut boxes = Vec::with_capacity(count);
                for _ in 0..count {
                    boxes.push([r.u8()?, r.u8()?]);
                }
                self.background_boxes = boxes;
            }
            prop::MATH => {
                let (kind, flags) = (r.u8()? as u32, r.u16()? as u32);
                let mut params = [0f32; 14];
                for value in &mut params {
                    *value = r.f32()?;
                }
                self.math = Some(Box::new(crate::core::Math { kind, flags, params }));
            }
            prop::SHAPE_OUTSIDE => self.shape = Some(r.str()?.into()),
            prop::MULTICOL => {
                let m = crate::core::Multicol {
                    column_count: r.u32()?,
                    flags: r.u32()?,
                    column_width: r.f64()?,
                    rule_width: r.f64()?,
                    rule_rgba: r.u32()?,
                    rule_style: r.u32()?,
                    // Document ABI 50: after the 32 bytes before it when the box has one, else auto.
                    column_height: if bytes.len() >= 40 { r.f64()? } else { 0.0 },
                };
                // A record the core would refuse (the whole batch with it) is left out: the box laid out without columns.
                self.multicol = m.valid().then(|| Box::new(m));
            }
            // After TEXT_STYLE: its lines' colour, part of the text style (compared and copied with it).
            prop::DECORATION_RGBA => self.text_style.decoration_rgba = r.u32()?,
            prop::TEXT_SHADOW => {
                let count = r.u8()?;
                let mut ops = Vec::with_capacity(count as usize);
                for _ in 0..count {
                    let (dx, dy, sigma) = (r.f32()?, r.f32()?, r.f32()?);
                    ops.push(lilyframe_compiler::filter::FilterOp::text_shadow(dx, dy, sigma, r.u32()?));
                }
                self.text_style.shadow = Some(lilyframe_compiler::filter::NodeFilter { ops });
            }
            // After TEXT_STYLE too: its lines' style.
            prop::DECORATION_STYLE => self.text_style.decoration_style = r.u8()?,
            // After TEXT_STYLE too: where its underline goes.
            prop::UNDERLINE_OFFSET => self.text_style.underline_offset = Some(r.f32()?),
            prop::DECORATION_THICKNESS => self.text_style.decoration_thickness = Some(r.f32()?),
            prop::TEXT_INSET => {
                let mut inset = lilyframe_compiler::node::TextInset::default();
                for part in inset.cut.iter_mut().flatten().flatten() {
                    *part = r.f32()?;
                }
                (inset.up, inset.each) = (r.u8()?, r.u8()? != 0);
                self.text_style.inset = Some(Box::new(inset));
            }
            prop::TEXT_STROKE => {
                let (width, rgba, under) = (r.f32()?, r.u32()?, r.u8()? & 1 != 0);
                self.text_style.stroke = Some(Box::new(lilyframe_compiler::node::TextStroke { width, rgba, under }));
            }
            prop::HYPHEN => self.text_style.hyphen = Some(r.str()?.into()),
            prop::EMPHASIS => {
                let flags = r.u8()?;
                let mark = char::from_u32(r.u32()?)?;
                let (rgba, clear) = (r.u32()?, f64::from(r.f32()?));
                let clear = (flags & 2 != 0).then_some(clear);
                let face = Some(r.str()?).filter(|face| !face.is_empty());
                let marks = Some(Box::new(lilyframe_compiler::node::Emphasis { mark, under: flags & 1 != 0, rgba, face, clear }));
                match &mut self.strut {
                    Some(strut) if self.text.is_none() => strut.emphasis = marks,
                    _ => self.text_style.emphasis = marks,
                }
            }
            prop::RADIO => self.form.get_or_insert_with(Default::default).radio = Some(text()?),
            prop::LABEL_FOR => self.form.get_or_insert_with(Default::default).label_for = Some(text()?),
            prop::DATE_INPUT => {
                use lilyframe_compiler::dates::{date_kind_of, date_type_of, DateField, DateInput};
                let ty = date_type_of(r.u8()?).to_string();
                let read_only = r.u8()? != 0;
                let value = r.str()?;
                let count = r.i32()?.max(0) as usize;
                let mut fields = Vec::with_capacity(count.min(16));
                for _ in 0..count {
                    let kind = date_kind_of(r.u8()?);
                    let (minimum, maximum, step, step_base) = (r.i32()?, r.i32()?, r.i32()?, r.i32()?);
                    let has = r.u8()? != 0;
                    let v = r.i32()?;
                    let placeholder = r.str()?;
                    let symbol_count = r.i32()?.max(0) as usize;
                    let mut symbols = Vec::with_capacity(symbol_count.min(16));
                    for _ in 0..symbol_count {
                        symbols.push(r.str()?);
                    }
                    fields.push(DateField {
                        kind,
                        minimum,
                        maximum,
                        step,
                        step_base,
                        placeholder,
                        symbols: (symbol_count > 0).then_some(symbols),
                        value: has.then_some(v),
                        node: None,
                    });
                }
                self.date_input = Some(Box::new(DateInput { ty, read_only, value, fields }));
            }
            prop::BOX_SHADOW => {
                let count = r.u8()?;
                let mut shadows = Vec::with_capacity(count as usize);
                for _ in 0..count {
                    shadows.push(shadow(&mut r)?);
                }
                self.shadows = (!shadows.is_empty()).then(|| Box::new(shadows));
            }
            _ => {}
        }
        Some(())
    }
}

/// An element's animations from their record (ANIMATIONS), with their lengths (format 11) or without (format 10); None
/// unless the record reads whole so.
#[allow(clippy::type_complexity)]
fn animations(bytes: &[u8], format: u32) -> Option<(Vec<lilyframe_compiler::motion::Animation>, Option<f64>)> {
    use lilyframe_compiler::motion::{Animation, Direction, Fill, Keyframe, KeyframeFont};
    let lengths = format >= 11;
    // Format 11 numbered the lengths from 4 (before the font kinds came between).
    let shift = if format == 11 { 4 } else { 0 };
    use lilyframe_compiler::ui::{UiLength, UiLengthUnit};
    let mut r = Reader::new(bytes);
    let animated_opacity = if r.u8()? != 0 { Some(r.f64()?) } else { None };
    let count = r.i32()?.max(0) as usize;
    let mut animations = Vec::with_capacity(count.min(64));
    for _ in 0..count {
        let name = r.str()?;
        let (duration, delay, iterations) = (r.f64()?, r.f64()?, r.f64()?);
        let direction = match r.u8()? {
            1 => Direction::Reverse,
            2 => Direction::Alternate,
            3 => Direction::AlternateReverse,
            _ => Direction::Normal,
        };
        let fill = match r.u8()? {
            1 => Fill::Forwards,
            2 => Fill::Backwards,
            3 => Fill::Both,
            _ => Fill::None,
        };
        let paused = r.u8()? != 0;
        let fields = r.u32()?;
        let mut kinds = None;
        if lengths {
            let n = r.i32()?;
            if !(0..=64).contains(&n) {
                return None;
            }
            let mut list = Vec::with_capacity(n as usize);
            for _ in 0..n {
                list.push(r.u8()?.checked_add(shift)?);
            }
            kinds = (!list.is_empty()).then_some(list);
        }
        let frames_count = r.i32()?.max(0) as usize;
        let mut frames = Vec::with_capacity(frames_count.min(64));
        for _ in 0..frames_count {
            let offset = r.f64()?;
            let (rgba, border_rgba, text_rgba) = (r.u32()?, r.u32()?, r.u32()?);
            let mut m = [0f64; 10];
            for v in m.iter_mut() {
                *v = r.f64()?;
            }
            let transform = lilyframe_compiler::ui::UiTransform::new(m[0], m[1], m[2], m[3], m[4], m[5], m[6], m[7], m[8], m[9]);
            let opacity = r.f64()?;
            let easing = easing(&mut r)?;
            let mut values = None;
            if lengths {
                let n = r.i32()?;
                if !(0..=64).contains(&n) {
                    return None;
                }
                let mut list = Vec::with_capacity(n as usize);
                for _ in 0..n {
                    let unit = r.u32()?;
                    let reserved = if unit & lilyframe_compiler::record::LENGTH_WHOLE != 0 { r.u32()? } else { 0 };
                    list.push(UiLength { unit: UiLengthUnit(unit & !lilyframe_compiler::record::LENGTH_WHOLE), reserved, value: r.f64()? });
                }
                values = (!list.is_empty()).then_some(list);
            }
            let mut font = None;
            if format >= 12 && r.u8()? != 0 {
                font = Some(KeyframeFont { size: r.f64()?, line_height: r.f64()?, letter_spacing: r.f64()? });
            }
            frames.push(Keyframe {
                offset,
                rgba,
                border_rgba,
                text_rgba,
                transform,
                opacity,
                easing,
                lengths: values,
                font,
                transform_source: None,
                visibility: lilyframe_compiler::node::VISIBLE,
                shadows: None,
            });
        }
        if frames.is_empty() {
            continue;
        }
        animations.push(Animation {
            name,
            frames,
            duration,
            delay,
            iterations,
            direction,
            fill,
            paused,
            fields,
            lengths: kinds,
            iteration_start: 0.0,
            end_delay: 0.0,
            easing: lilyframe_compiler::motion::Easing::linear(),
            discrete: Vec::new(),
            gaps: Vec::new(),
            along: None,
        });
    }
    r.at_end().then_some((animations, animated_opacity))
}

impl Node {

    /// Copies one property (by tag) from another node.
    fn copy_prop(&mut self, from: &Node, tag: u16) {
        match tag {
            prop::STYLE => self.style = from.style.clone(),
            prop::TEXT => self.text = from.text.clone(),
            prop::TEXT_STYLE => self.text_style = from.text_style.clone(),
            prop::STRUT => self.strut = from.strut.clone(),
            prop::FLAGS => {
                self.line_break = from.line_break;
                self.selectable = from.selectable;
                self.fixed = from.fixed;
                self.click = from.click;
                self.line_height_fixed = from.line_height_fixed;
                self.no_pointer = from.no_pointer;
                self.buried = from.buried;
                self.page_look = from.page_look;
            }
            prop::CURSOR => self.cursor = from.cursor.clone(),
            prop::FIELD => self.field = from.field.clone(),
            prop::CONTROL => self.control = from.control,
            prop::CONTROL_PALETTE => {
                self.control_accent = from.control_accent;
                self.control_dark = from.control_dark;
                self.mixed = from.mixed;
            }
            prop::TAB_INDEX => self.tab_index = from.tab_index,
            prop::OUTLINE => self.outline = from.outline.clone(),
            prop::GRID => self.grid = from.grid.clone(),
            prop::GRID_PLACEMENT => self.grid_placement = from.grid_placement.clone(),
            prop::BORDER_SIDES => self.border_sides = from.border_sides.clone(),
            prop::BORDER_IMAGE => self.border_image = from.border_image.clone(),
            prop::CORNER_RADIUS => self.corner_radius = from.corner_radius,
            prop::IMAGE => self.image = from.image.clone(),
            prop::BACKGROUND => self.background = from.background.clone(),
            prop::MASK => self.mask = from.mask.clone(),
            prop::MASK_LAYERS => self.mask_layers = from.mask_layers.clone(),
            prop::CLIP_PATH => self.clip_path = from.clip_path.clone(),
            prop::BORDER_SHAPE => self.border_shape = from.border_shape.clone(),
            prop::GAP_RULES => self.gap_rules = from.gap_rules.clone(),
            prop::ANCHOR => self.anchor = from.anchor.clone(),
            prop::BACKDROP => self.backdrop = from.backdrop.clone(),
            prop::BLEND => self.blend = from.blend,
            prop::SCROLLBAR => self.scrollbar = from.scrollbar.clone(),
            prop::TEXT_OVERFLOW => self.text_overflow = from.text_overflow,
            prop::RADII_PERCENT => self.radii_percent = from.radii_percent.clone(),
            prop::RADII_MATH => self.radii_math = from.radii_math.clone(),
            prop::RADII_Y_PERCENT => self.radii_y_percent = from.radii_y_percent.clone(),
            prop::HOVER => self.hover_rgba = from.hover_rgba,
            prop::PRESSED => self.pressed_rgba = from.pressed_rgba,
            prop::COUNTER => self.counter = from.counter.clone(),
            prop::NAME => self.name = from.name.clone(),
            prop::TAG => self.tag = from.tag.clone(),
            prop::LABEL => self.label = from.label.clone(),
            prop::HREF => self.href = from.href.clone(),
            prop::Z_INDEX => self.z_index = from.z_index,
            prop::SELECTION => {
                self.selection_rgba = from.selection_rgba;
                self.selection_text_rgba = from.selection_text_rgba;
            }
            prop::MEDIA => self.media = from.media.clone(),
            prop::NATURAL => self.natural = from.natural.clone(),
            prop::GAUGE => self.gauge = from.gauge.clone(),
            prop::CHOICE => {
                (self.checked, self.disabled, self.multiple, self.list_text_rgba) =
                    (from.checked, from.disabled, from.multiple, from.list_text_rgba);
            }
            prop::IFRAME => self.iframe = from.iframe.clone(),
            prop::RADIO | prop::LABEL_FOR => self.form = from.form.clone(),
            prop::TRANSITIONS | prop::ANIMATIONS | prop::ANIMATION_TRANSFORMS | prop::ANIMATION_VISIBILITY | prop::ANIMATION_SHADOWS | prop::ANIMATION_CUSTOM | prop::ANIMATION_GAPS | prop::ANIMATION_ALONG => {
                self.motion = from.motion.clone()
            }
            prop::TRANSFORM_SOURCE => (self.transform_source, self.factors) = (from.transform_source.clone(), from.factors.clone()),
            prop::DEPTH => self.depth = from.depth.clone(),
            prop::SCROLL_SNAP => self.snap = from.snap.clone(),
            prop::VISIBILITY => self.visibility = from.visibility,
            prop::GROUP_OPACITY => self.group_opacity = from.group_opacity,
            prop::FILTER | prop::FILTER_STEPS => self.filter = from.filter.clone(),
            prop::BACKGROUND_CLIP => self.background_clip = from.background_clip,
            prop::BACKGROUND_BOXES => self.background_boxes = from.background_boxes.clone(),
            prop::BOX_SHADOW => self.shadows = from.shadows.clone(),
            prop::MATH => self.math = from.math.clone(),
            prop::MULTICOL => self.multicol = from.multicol.clone(),
            prop::SHAPE_OUTSIDE => self.shape = from.shape.clone(),
            _ => {}
        }
    }

    /// The tags whose value differs between two nodes (STYLE included when any member does).
    fn differing(&self, other: &Node) -> Vec<u16> {
        let mut out = Vec::new();
        let mut check = |tag: u16, same: bool| {
            if !same {
                out.push(tag)
            }
        };
        check(prop::STYLE, self.style == other.style);
        check(prop::TEXT, self.text == other.text);
        check(prop::TEXT_STYLE, self.text_style == other.text_style);
        check(prop::STRUT, self.strut == other.strut);
        check(
            prop::FLAGS,
            (self.line_break, self.selectable, self.fixed, self.click, self.line_height_fixed, (self.no_pointer, self.buried), self.page_look)
                == (other.line_break, other.selectable, other.fixed, other.click, other.line_height_fixed, (other.no_pointer, other.buried), other.page_look),
        );
        check(prop::CURSOR, self.cursor == other.cursor);
        check(prop::FIELD, self.field == other.field);
        check(prop::CONTROL, self.control == other.control);
        check(prop::CONTROL_PALETTE, self.control_accent == other.control_accent && self.control_dark == other.control_dark && self.mixed == other.mixed);
        check(prop::TAB_INDEX, self.tab_index == other.tab_index);
        check(prop::OUTLINE, self.outline == other.outline);
        check(prop::GRID, self.grid == other.grid);
        check(prop::GRID_PLACEMENT, self.grid_placement == other.grid_placement);
        check(prop::BORDER_SIDES, self.border_sides == other.border_sides);
        check(prop::BORDER_IMAGE, self.border_image == other.border_image);
        check(prop::CORNER_RADIUS, self.corner_radius == other.corner_radius);
        check(prop::IMAGE, self.image == other.image);
        check(prop::BACKGROUND, self.background == other.background);
        check(prop::MASK, self.mask == other.mask);
        check(prop::MASK_LAYERS, self.mask_layers == other.mask_layers);
        check(prop::RADII_PERCENT, self.radii_percent == other.radii_percent);
        check(prop::RADII_MATH, self.radii_math == other.radii_math);
        check(prop::RADII_Y_PERCENT, self.radii_y_percent == other.radii_y_percent);
        check(prop::HOVER, self.hover_rgba == other.hover_rgba);
        check(prop::PRESSED, self.pressed_rgba == other.pressed_rgba);
        check(prop::COUNTER, self.counter == other.counter);
        check(prop::NAME, self.name == other.name);
        check(prop::TAG, self.tag == other.tag);
        check(prop::LABEL, self.label == other.label);
        check(prop::HREF, self.href == other.href);
        check(prop::Z_INDEX, self.z_index == other.z_index);
        check(
            prop::SELECTION,
            (self.selection_rgba, self.selection_text_rgba) == (other.selection_rgba, other.selection_text_rgba),
        );
        check(prop::MEDIA, self.media == other.media);
        check(prop::NATURAL, self.natural == other.natural);
        check(prop::GAUGE, self.gauge == other.gauge);
        check(
            prop::CHOICE,
            (self.checked, self.disabled, self.multiple, self.list_text_rgba)
                == (other.checked, other.disabled, other.multiple, other.list_text_rgba),
        );
        check(prop::IFRAME, self.iframe == other.iframe);
        check(prop::RADIO, self.form == other.form);
        check(prop::TRANSITIONS, self.motion == other.motion);
        check(prop::TRANSFORM_SOURCE, self.transform_source == other.transform_source);
        check(prop::DEPTH, self.depth == other.depth);
        check(prop::SCROLL_SNAP, self.snap == other.snap);
        check(prop::VISIBILITY, self.visibility == other.visibility);
        check(prop::GROUP_OPACITY, self.group_opacity == other.group_opacity);
        check(prop::FILTER, self.filter == other.filter);
        check(prop::BACKGROUND_CLIP, self.background_clip == other.background_clip);
        check(prop::BACKGROUND_BOXES, self.background_boxes == other.background_boxes);
        check(prop::CLIP_PATH, self.clip_path == other.clip_path);
        check(prop::BORDER_SHAPE, self.border_shape == other.border_shape);
        check(prop::GAP_RULES, self.gap_rules == other.gap_rules);
        check(prop::ANCHOR, self.anchor == other.anchor);
        check(prop::BACKDROP, self.backdrop == other.backdrop);
        check(prop::BLEND, self.blend == other.blend);
        check(prop::SCROLLBAR, self.scrollbar == other.scrollbar);
        check(prop::TEXT_OVERFLOW, self.text_overflow == other.text_overflow);
        check(prop::BOX_SHADOW, self.shadows == other.shadows);
        check(prop::MATH, self.math == other.math);
        check(prop::MULTICOL, self.multicol == other.multicol);
        check(prop::SHAPE_OUTSIDE, self.shape == other.shape);
        out
    }

    /// Whether it is drawn as one picture (its group opacity, its filter, its clip-path, its backdrop-filter or its blend
    /// mode): a stacking context (the C# `LilyNode.IsLayer`).
    pub fn is_layer(&self) -> bool {
        self.apart || self.isolated || self.has_effects()
    }

    /// Whether something of its style has it drawn as one picture.
    pub(crate) fn has_effects(&self) -> bool {
        self.group_opacity.is_some()
            || self.filter.is_some()
            || self.clip_path.is_some()
            || self.border_shape.as_deref().is_some_and(|shape| !shape.is_corners())
            || self.backdrop.is_some()
            || self.blend != 0
            || self.masks_all()
    }

    /// Whether its mask covers more than its own background and picture (which are drawn through it by themselves, an
    /// icon's): what it holds, its text, its border, its shadows or its control. One picture then, seen through its mask.
    pub fn masks_all(&self) -> bool {
        self.mask.is_some()
            && (!self.children.is_empty()
                || self.text.is_some()
                || self.control != Control::None
                || self.shadows.is_some()
                || self.border_image.is_some()
                || (self.style.border().iter().any(|&w| w > 0.0) && (self.border_sides.is_some() || self.style.border_rgba() & 0xFF != 0)))
    }

    pub fn is_clickable(&self) -> bool {
        self.click || self.counter.is_some() || self.href.is_some()
    }

    pub(crate) fn audio_controls(&self) -> bool {
        self.tag.as_deref() == Some("audio") && self.media.as_deref().is_some_and(|m| m.controls)
    }

    pub(crate) fn video_controls(&self) -> bool {
        self.tag.as_deref() == Some("video") && self.media.as_deref().is_some_and(|m| m.controls)
    }

    /// (A disabled control is not, whatever it is.)
    pub fn is_focusable(&self) -> bool {
        !self.disabled
            && (self.is_clickable()
                || self.audio_controls()
                || self.video_controls()
                || self.field.as_ref().is_some_and(|f| !f.disabled)
                || self.control == Control::Button
                || self.tab_index.is_some())
    }

    pub fn is_interactive(&self) -> bool {
        self.hover_rgba != 0
            || self.audio_controls()
            || self.video_controls()
            || self.media.as_deref().is_some_and(|m| m.on_play)
            || self.pressed_rgba != 0
            || self.is_clickable()
            || self.field.is_some()
            || self.control != Control::None
            || self.tag.as_deref() == Some("label")
    }

    pub fn is_toggle(&self) -> bool {
        matches!(self.control, Control::Checkbox | Control::Radio)
    }

    /// Whether a corner may have a radius, in pixels or in percentages: a box without any is cut and drawn square.
    pub fn has_radii(&self) -> bool {
        self.radii_have_percent() || self.style.radii().iter().any(|&r| r != 0.0) || self.style.radii_y_raw().iter().any(|&r| r != 0.0)
    }

    /// Whether a corner's radius has a percentage, across (`radii_percent`) or down (`radii_y_percent`): the host
    /// resolves such a box's corners in its border box (`radii_in`, `radii_xy`).
    pub fn radii_have_percent(&self) -> bool {
        self.radii_percent.is_some() || self.radii_math.is_some() || self.radii_y_percent.as_deref().is_some_and(|p| *p != [0.0; 4])
    }

    /// The radii drawn in a border box of this size: its own and its percentages, scaled down together where they overlap.
    pub fn radii_in(&self, width: f64, height: f64) -> [f64; 4] {
        let side = width.min(height);
        let px = self.style.radii();
        let pct = self.radii_percent.as_deref().copied().unwrap_or_default();
        let math = self.radii_math.as_ref().map(|math| math.of(width, height)).unwrap_or_default();
        let r: Vec<f64> = (0..4).map(|i| math[i].unwrap_or(px[i] + pct[i] / 100.0 * side)).collect();
        let mut f = 1.0f64;
        for (length, sum) in [(width, r[0] + r[1]), (width, r[3] + r[2]), (height, r[0] + r[3]), (height, r[1] + r[2])] {
            if sum > 0.0 {
                f = f.min(length / sum);
            }
        }
        [r[0] * f, r[1] * f, r[2] * f, r[3] * f]
    }

    /// Its transformation takes it out of the plane it is laid out in.
    pub fn leaves_plane(&self) -> bool {
        self.factors.is_some()
    }

    /// Its `transform-style: preserve-3d` holds: not that of a box drawn as one picture (by a group opacity an animation
    /// sets too).
    pub fn preserves_depth(&self) -> bool {
        self.depth.as_deref().is_some_and(|d| d.preserves) && !self.is_layer()
    }

    /// What it is to depth, as the core reads it (`LF_UI_EXTRA_DEPTH`): empty for a flat box.
    pub fn depth_text(&self) -> String {
        use std::fmt::Write;
        let mut out = String::new();
        let depth = self.depth.as_deref();
        let eye = depth.and_then(|d| Some((d.perspective?, d.origin)));
        let through = self.is_between();
        let flags = depth.map_or(0, |d| u32::from(self.preserves_depth()) | u32::from(d.hides_back) << 1) | u32::from(eye.is_some()) << 2 | u32::from(through) << 3;
        if flags == 0 && self.factors.is_none() {
            return out;
        }
        // (Writing to a string does not fail.)
        let _ = write!(out, "{flags}");
        if let Some((distance, (x, y))) = eye {
            let _ = write!(out, " {distance} {} {} {} {}", x.points, x.fraction, y.points, y.fraction);
        }
        for number in self.factors.iter().flat_map(|f| f.0.iter()).flat_map(|f| f.numbers()) {
            let _ = write!(out, " {number}");
        }
        out
    }

    /// A box no element made (named so) between an element's and those of the elements in it.
    fn is_between(&self) -> bool {
        self.text.is_none() && !self.children.is_empty() && self.name.as_deref().is_some_and(|name| name.starts_with('#'))
    }

    /// Whether it is on an offset path of its containing block's box, which no animation of its own moves it along.
    pub fn on_containing_path(&self) -> bool {
        self.transform_source.as_ref().and_then(|t| t.offset.as_ref()).is_some_and(|o| o.contained.is_some())
            && !self.motion.as_ref().and_then(|m| m.animations.as_ref()).is_some_and(|a| {
                a.iter().any(|a| a.fields & lilyframe_compiler::motion::field::TRANSFORM != 0)
            })
    }

    /// Its corners' horizontal and vertical radii in a border box of this size, as CSS has them (Backgrounds 3 §5.3: a
    /// percentage is of the box's width for a corner's horizontal radius and of its height for its vertical one, so that
    /// `border-radius: 50%` makes an ellipse of a box that is not square), scaled down together so that no two meet on a
    /// side (§5.5). `radii_in` is their circular stand-in, for what draws circles only.
    ///
    /// A corner's vertical radius (document ABI 45, bundle format 14): the style's `radii_y` px plus the bundle's
    /// vertical percentage (`radii_y_percent`, prop 52) of the height. A `radii_y` of 0 with the same percentage both
    /// ways is a corner written with one radius, whose vertical px is its horizontal one (`10px`, `calc(10px + 5%)`);
    /// with another percentage it is none (`10px / 50%`: 10 across, half the height down). A bundle without prop 52
    /// wrote one percentage a corner: it is taken both ways. A corner with no radius one way is square.
    pub fn radii_xy(&self, width: f64, height: f64) -> ([f64; 4], [f64; 4]) {
        let (px, raw) = (self.style.radii(), self.style.radii_y_raw());
        let pct = self.radii_percent.as_deref().copied().unwrap_or_default();
        let pct_y = self.radii_y_percent.as_deref().copied().unwrap_or(pct);
        let mut rx: [f64; 4] = std::array::from_fn(|i| px[i] + pct[i] / 100.0 * width);
        let mut ry: [f64; 4] = std::array::from_fn(|i| (if raw[i] == 0.0 && pct_y[i] == pct[i] { px[i] } else { raw[i] }) + pct_y[i] / 100.0 * height);
        let math = self.radii_math.as_ref().map(|math| math.of(width, height)).unwrap_or_default();
        for i in 0..4 {
            (rx[i], ry[i]) = (math[i].unwrap_or(rx[i]), math[i + 4].unwrap_or(ry[i]));
            if !(rx[i] > 0.0 && ry[i] > 0.0) {
                (rx[i], ry[i]) = (0.0, 0.0);
            }
        }
        let mut f = 1.0f64;
        for (length, sum) in [(width, rx[0] + rx[1]), (width, rx[3] + rx[2]), (height, ry[0] + ry[3]), (height, ry[1] + ry[2])] {
            if sum > 0.0 {
                f = f.min(length / sum);
            }
        }
        (rx.map(|r| r * f), ry.map(|r| r * f))
    }
}

/// A corner's radii in the last box asked, and that box's size.
type LastRadii = std::cell::Cell<Option<([f64; 2], [Option<f64>; 8])>>;

/// A box's radii that its size alone says (`border-radius: min(10%, 20px)`), as written: the four across from the top
/// left, clockwise, then the four down; empty for a corner its style has.
#[derive(Debug, Clone, Default)]
pub struct RadiiMath {
    text: [String; 8],
    last: LastRadii,
}

impl PartialEq for RadiiMath {
    fn eq(&self, other: &Self) -> bool {
        self.text == other.text
    }
}

impl RadiiMath {
    /// Those in a border box of this size (drawn at each frame, laid out seldom: the last are kept).
    fn of(&self, width: f64, height: f64) -> [Option<f64>; 8] {
        if let Some((size, radii)) = self.last.get()
            && size == [width, height]
        {
            return radii;
        }
        let radii = std::array::from_fn(|i| {
            let text = Some(&self.text[i]).filter(|text| !text.is_empty())?;
            lilyframe_compiler::compiler::radius_of(text, if i < 4 { width } else { height })
        });
        self.last.set(Some(([width, height], radii)));
        radii
    }
}

/// What one entry of a state delta changes on one node.
#[derive(Debug, Clone)]
pub struct DeltaEntry {
    pub node: usize,
    pub value: Node,
    /// The properties that differ from rest (STYLE: only `style_fields`/`style_semantics` of it).
    pub props: Vec<u16>,
    pub style_fields: u32,
    pub style_semantics: u32,
}

/// A precomputed state: what hovering, pressing or focusing an element (or a range of window widths) patches.
#[derive(Debug, Clone, Default)]
pub struct Delta {
    pub entries: Vec<DeltaEntry>,
}

/// A delta's entries decoded against the nodes at rest: what each changes.
fn decode<'a, 'b>(
    rest_of: &dyn Fn(usize) -> Option<&'b Node>,
    raw: impl Iterator<Item = (usize, &'a [u8])>,
) -> Result<Delta, String> {
    let mut entries = Vec::new();
    for (n, record) in raw {
        let rest = rest_of(n).ok_or_else(|| format!("node {n} out of range"))?;
        let mut value = Node::from_record(record).ok_or("a malformed record")?;
        value.parent = rest.parent;
        value.children = rest.children.clone();
        let props = rest.differing(&value);
        let (style_fields, style_semantics) = rest.style.changes(&value.style);
        entries.push(DeltaEntry { node: n, value, props, style_fields, style_semantics });
    }
    Ok(Delta { entries })
}

/// The states a page is shown in now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct StateKey {
    pub hover: Option<usize>,
    pub active: Option<usize>,
    pub focus: Option<(usize, bool)>,
    pub media: Option<usize>,
    /// The elements an inline svg draws that are hovered and pressed (its own node is `hover`'s, `active`'s).
    pub drawn: [Option<lilyframe_compiler::html::ElementId>; 2],
}

/// The page: its nodes as shown now, the same nodes at rest, and the deltas of its states.
pub struct Page {
    pub nodes: Vec<Node>,
    /// The nodes some state patches, as they are at rest.
    rest: std::collections::HashMap<usize, Node>,
    deltas: Vec<Delta>,
    hover: Vec<i32>,
    active: Vec<i32>,
    focus_visible: Vec<i32>,
    focus_hidden: Vec<i32>,
    /// Width ranges [from, to) with their patches, packed until a window that wide needs them.
    media: Vec<(f64, f64, Vec<u8>)>,
    /// The width ranges unpacked lately: (range, the slot of `deltas` it is in), most recent last.
    media_slots: Vec<(usize, usize)>,
    key: StateKey,
    applied: Vec<usize>,
    /// Whether the page has states at all (the bundle's `states` flag).
    pub has_states: bool,
    /// The root's `overscroll-behavior-y` is none (the bundle's `overscroll-y`): the window's page stops at its ends,
    /// with no elastic band.
    pub overscroll_none: bool,
    /// A page compiled in the process: its compilation, which restyles it for each state and window size (none for a
    /// bundle's page, whose states are its deltas).
    live: Option<crate::live::LiveStates>,
    /// A live page's new tree, when its last restyle added or took out boxes (`take_tree_change`, `View::rebase`).
    tree_change: Option<crate::live::TreeChange>,
    /// Why the page is shown no more: a restyle, or its scripts' changes, gave an element past the core's depth what
    /// flattening would lose (the audit's counter-check of 2026-11-25, M-1: the image before stayed shown).
    refusal: Option<String>,
    /// One copy of each style of the nodes a restructure brings (`rebase`).
    styles: crate::style::StyleTable,
}

/// What a change of states did to one node.
#[derive(Debug, Clone, PartialEq)]
pub struct Changed {
    pub node: usize,
    pub fields: u32,
    pub semantics: u32,
    /// A property the core does not hold changed (an outline, an image…): drawn again, nothing laid out.
    pub host: bool,
    /// The text or its look changed: the text leaf is sent again.
    pub text: bool,
    /// Only the text's colour changed (and perhaps its underline, which the host draws): its colour sent alone.
    pub recoloured: bool,
    /// Its outline changed (the outlined nodes are gathered again).
    pub outline: bool,
    /// Its paint flags changed (it gained or lost an outline, a stacking context): the core's commands are others.
    pub paint_flags: bool,
    /// Its colours, transformation and lengths before the change: what a transition starts from.
    pub before: crate::motion::Values,
    /// Its transformation's functions before the change (None: none, or not known): what a transition of it starts
    /// from.
    pub before_source: Option<Box<lilyframe_compiler::compiler::transform::TransformSource>>,
    /// Its visibility before the change, as drawn and as computed (`Node::visibility`).
    pub before_visibility: [u8; 2],
    /// Its box-shadow before the change (as drawn: a transition's of that moment): what a transition of it starts from.
    pub before_shadows: Option<Box<Vec<lilyframe_compiler::node::Shadow>>>,
    /// Its outline's colour before the change (as drawn; None: no outline): what a transition of it starts from.
    pub before_outline: Option<u32>,
    /// Its track lists before the change (`grid-template-columns`, `-rows` as drawn: a transition's of that moment;
    /// none for a box that was no grid), when its grid changed: what a transition of them starts from.
    pub before_grid: Option<Box<[String; 2]>>,
    /// Its animations changed (a state gave it some, took them away or changed them): started or stopped.
    pub animations: bool,
    /// Its group opacity changed (a state fading it): what it was (None: none).
    pub opacity: Option<Option<f64>>,
    /// It gained or lost a filter (a state: img:hover { filter: none }): a stacking context more or less.
    pub filter_layer: bool,
}

impl Page {
    pub fn from_bundle(bundle: &Bundle) -> Result<Page, String> {
        let mut nodes: Vec<Node> = Vec::with_capacity(bundle.nodes.len());
        // One copy of each distinct style: the nodes share it until one changes its own.
        let mut styles = crate::style::StyleTable::default();
        for (i, (parent, record)) in bundle.nodes.iter().enumerate() {
            let mut node = Node::from_record_in(record, Some(&mut styles)).ok_or_else(|| format!("node {i}: a malformed record"))?;
            node.parent = (*parent >= 0).then_some(*parent as usize);
            if let Some(p) = node.parent {
                if p >= i {
                    return Err(format!("node {i}: its parent {p} is not before it"));
                }
            }
            nodes.push(node);
        }
        for i in 0..nodes.len() {
            if let Some(p) = nodes[i].parent {
                nodes[p].children.push(i);
            }
        }
        // A date or time input's fields: the boxes of its edit area (its first child) named as fields, in order.
        for i in 0..nodes.len() {
            if nodes[i].date_input.is_none() {
                continue;
            }
            let boxes: Vec<usize> = nodes[i]
                .children
                .first()
                .map(|&edit| {
                    nodes[edit].children.iter().copied().filter(|&c| nodes[c].name.as_deref() == Some("::-webkit-datetime-edit-field")).collect()
                })
                .unwrap_or_default();
            if nodes[i].date_input.is_some()
                && let Some(date) = nodes[i].date_input.as_deref_mut()
            {
                for (field, b) in date.fields.iter_mut().zip(boxes) {
                    field.node = Some(b);
                }
            }
        }
        drop(styles);
        // (Child lists no larger than their children.)
        for node in &mut nodes {
            node.children.shrink_to_fit();
        }
        let mut deltas = Vec::with_capacity(bundle.deltas.len());
        for (d, raw) in bundle.deltas.iter().enumerate() {
            deltas.push(
                decode(&|n| nodes.get(n), raw.iter().map(|(n, r)| (*n as usize, r.as_slice())))
                    .map_err(|e| format!("state {d}: {e}"))?,
            );
        }
        let count = nodes.len();
        let map = |m: &Vec<i32>| -> Vec<i32> {
            let mut v = m.clone();
            v.resize(count, -1);
            v
        };
        Ok(Page {
            rest: deltas
                .iter()
                .flat_map(|d: &Delta| d.entries.iter().map(|e| e.node))
                .collect::<std::collections::HashSet<usize>>()
                .into_iter()
                .map(|n| (n, nodes[n].clone()))
                .collect(),
            nodes,
            deltas,
            hover: map(&bundle.state_maps[0]),
            active: map(&bundle.state_maps[1]),
            focus_visible: map(&bundle.state_maps[2]),
            focus_hidden: map(&bundle.state_maps[3]),
            media: bundle.media.clone(),
            media_slots: Vec::new(),
            key: StateKey::default(),
            applied: Vec::new(),
            has_states: bundle.meta.get("states").is_some_and(|v| v == "1"),
            overscroll_none: bundle.meta.get("overscroll-y").is_some_and(|v| v == "none"),
            live: None,
            tree_change: None,
            refusal: None,
            styles: crate::style::StyleTable::default(),
        })
    }

    /// The page with its compilation's states (a page compiled in the process): they restyle it in place, as the C#
    /// host's `LilyPageStates` does a page it compiled, rather than through a bundle's deltas and width ranges.
    pub fn with_live(mut self, live: Option<crate::live::LiveStates>) -> Page {
        if live.is_some() {
            self.has_states = true;
        }
        self.live = live;
        self
    }

    /// Why a page compiled in the process is refused after it was shown (`LiveStates::refused`): the view draws nothing
    /// of it after.
    pub fn refused(&self) -> Option<String> {
        self.live.as_ref().and_then(|l| l.refused())
    }

    /// Whether the page's states come from its compilation (it then follows the window's size itself).
    pub fn is_live(&self) -> bool {
        self.live.is_some()
    }

    /// A page compiled in the process, for a window of this size: what its media queries and viewport units restyle.
    pub fn resize(&mut self, width: f64, height: f64) -> Vec<Changed> {
        let Some(live) = self.live.as_mut() else { return Vec::new() };
        let restyled = live.resize(width, height);
        self.take_restyled(restyled)
    }

    /// A page compiled in the process: what its containers hold, styled for the sizes they were laid out at
    /// (`LiveStates::restyle_contained`).
    pub(crate) fn restyle_contained(&mut self, first: bool) -> Vec<Changed> {
        let Some(live) = self.live.as_mut() else { return Vec::new() };
        let restyled = live.restyle_contained(first);
        self.take_restyled(restyled)
    }

    /// A page compiled in the process, for a screen of another density: what that restyles.
    pub fn set_pixel_ratio(&mut self, ratio: f64) -> Vec<Changed> {
        let Some(live) = self.live.as_mut() else { return Vec::new() };
        let restyled = live.set_pixel_ratio(ratio);
        self.take_restyled(restyled)
    }

    /// A page compiled in the process, for a user who asked for less motion or no longer does: what that restyles.
    pub fn set_less_motion(&mut self, less: bool) -> Vec<Changed> {
        let Some(live) = self.live.as_mut() else { return Vec::new() };
        let restyled = live.set_less_motion(less);
        self.take_restyled(restyled)
    }

    /// A page compiled in the process, for another colour scheme: what its `prefers-color-scheme` queries restyle.
    pub fn set_dark(&mut self, dark: bool) -> Vec<Changed> {
        let Some(live) = self.live.as_mut() else { return Vec::new() };
        let restyled = live.set_dark(dark);
        self.take_restyled(restyled)
    }

    /// The root element's window border preference for a live page.
    pub fn window_border(&self) -> Option<lilyframe_compiler::compiler::WindowBorder> {
        self.live.as_ref().map(|l| l.window_border())
    }

    /// A page compiled in the process: an element's visibility (`node`, its node) drawn as `drawn`, or as it computes it
    /// (None), where a transition of it or an animation has it at this moment (`CompiledPage::animate_visibility`); what
    /// that restyled. A bundle's page has no compilation: its visibility changes at once.
    pub fn animate_visibility(&mut self, node: usize, drawn: Option<u8>, animation: bool) -> Vec<Changed> {
        let Some(live) = self.live.as_mut() else { return Vec::new() };
        let restyled = live.animate_visibility(node, drawn, animation);
        self.take_restyled(restyled)
    }

    /// A page compiled in the process: the declarations its animations give elements (`Moment`, by node) for the
    /// properties the runner does not interpolate, at this moment (`CompiledPage::animate_declarations`); what that
    /// restyled. A bundle's page has no compilation: nothing.
    ///
    /// `transitions`: those its transitions give it, over all of its own.
    pub fn animate_declarations(&mut self, moments: Vec<Moment>) -> Vec<Changed> {
        let Some(live) = self.live.as_mut() else { return Vec::new() };
        let restyled = live.animate_declarations(moments);
        self.take_restyled(restyled)
    }

    /// What the page's changes since the last call gave the properties a transition moves by declarations
    /// (`CompiledPage::take_changes`): by node, the property, its value before and after.
    pub fn take_changes(&mut self) -> Vec<(usize, String, String, String)> {
        // (Its new tree not taken yet: its nodes are not those the view knows.)
        if self.tree_change.is_some() {
            return Vec::new();
        }
        self.live.as_mut().map(|live| live.take_changes()).unwrap_or_default()
    }

    /// A page compiled in the process: a script's keyframes (`Element.animate`) compiled for an element (`node`, its
    /// node) as its `@keyframes` would be (`CompiledPage::script_effect`). A bundle's page has no compilation: Err.
    pub fn script_effect(
        &mut self,
        node: usize,
        keyframes: &[lilyframe_compiler::motion::ScriptKeyframe],
        timing: &lilyframe_compiler::motion::ScriptTiming,
    ) -> Result<lilyframe_compiler::motion::ScriptEffect, String> {
        let Some(live) = self.live.as_mut() else { return Err("the page is not compiled in the process".into()) };
        live.script_effect(node, keyframes, timing)
    }

    /// A live restyle's records assigned, or its new tree kept for the view (`take_tree_change`).
    fn take_restyled(&mut self, restyled: crate::live::Restyled) -> Vec<Changed> {
        match restyled {
            crate::live::Restyled::Records(records) => self.assign_records(records),
            crate::live::Restyled::Tree(change) => {
                self.tree_change = Some(change);
                Vec::new()
            }
            crate::live::Restyled::Refused(why) => {
                self.refuse(why);
                Vec::new()
            }
        }
    }

    /// The page shown no more, and why (`View::frame` draws nothing then): failing closed, not on the image before.
    pub fn refuse(&mut self, why: String) {
        if self.refusal.is_none() {
            self.refusal = Some(why);
        }
    }

    /// Why the page is shown no more (`refuse`).
    pub fn refusal(&self) -> Option<&str> {
        self.refusal.as_deref()
    }

    /// A live page's new tree, when its last restyle added or took out boxes: the view shows it (`View::rebase`).
    pub fn take_tree_change(&mut self) -> Option<crate::live::TreeChange> {
        self.tree_change.take()
    }

    /// A page compiled in the process: its compilation (its scripts' changes are compiled into it).
    pub fn live_mut(&mut self) -> Option<&mut crate::live::LiveStates> {
        self.live.as_mut()
    }

    pub fn live(&self) -> Option<&crate::live::LiveStates> {
        self.live.as_ref()
    }

    pub(crate) fn trim_styles(&mut self) {
        self.styles.prune();
        if let Some(live) = self.live_mut() {
            live.trim_styles();
        }
        lilyframe_compiler::node::prune_shared();
        if self.nodes.capacity() > self.nodes.len() + 64 {
            self.nodes.shrink_to_fit();
        }
    }

    /// The page's nodes after its tree changed (its scripts' changes compiled into it, `LiveStates::restructure`), in
    /// their new places (pre-order): the runs of places taken out dropped and the new nodes, made from their records,
    /// put there (`TreeChange::splices`); the kept nodes' parents and children numbered again where places moved (those
    /// before the first splice keep theirs, but for its ancestors' children); a kept node whose content changed made
    /// again from its record, with what the host keeps in it (a field's typed text).
    pub fn rebase(&mut self, change: &crate::live::TreeChange) -> Result<(), String> {
        let Some(live) = self.live.take() else { return Err("the page is not compiled in the process".into()) };
        let rebased = self.rebase_with(change, &|n| live.record_of(n));
        self.live = Some(live);
        rebased
    }

    /// `rebase`, the records made by `record_of` (the compilation's node's record as the page is now), one at a time as
    /// the nodes are made: none held past its node.
    pub(crate) fn rebase_with(&mut self, change: &crate::live::TreeChange, record_of: &dyn Fn(lilyframe_compiler::node::NodeId) -> Vec<u8>) -> Result<(), String> {
        if change.old_count != self.nodes.len() {
            return Err(format!("a change of {} places for a page of {}", change.old_count, self.nodes.len()));
        }
        if let Some((p, _)) = change.inserted().zip(&change.inserted_parents).find(|&(p, &parent)| parent >= p) {
            return Err(format!("node {p}: its parent is not before it"));
        }
        // The nodes before the first splice whose children reach past it: the ancestors of the node there.
        let first = change.splices.first().map_or(self.nodes.len(), |s| s.at);
        let mut ancestors = Vec::new();
        let mut up = self.nodes.get(first).and_then(|n| n.parent);
        while let Some(a) = up {
            ancestors.push(a);
            up = self.nodes[a].parent;
        }
        // The new nodes made from their records as the splice puts them in (not all made first: a script's first build
        // of 57,000 nodes held them twice, 37 MB made and 37 MB spliced). The first one that cannot be made is said.
        let mut failed: Option<String> = None;
        let styles = &mut self.styles;
        let fresh = change.inserted().zip(&change.inserted_parents).map(|(p, &parent)| {
            if failed.is_some() {
                return Node::default();
            }
            let Some(record) = change.recorded(p).map(record_of) else {
                failed = Some(format!("node {p}: neither kept nor recorded"));
                return Node::default();
            };
            let Some(mut node) = Node::from_record(&record) else {
                failed = Some(format!("node {p}: a malformed record"));
                return Node::default();
            };
            (node.parent, node.children) = (Some(parent), Vec::new());
            node.style = styles.intern(&node.style);
            node
        });
        crate::live::splice_all(&mut self.nodes, &change.splices, fresh);
        if let Some(why) = failed {
            return Err(why);
        }
        if self.nodes.len() != change.count {
            return Err(format!("{} places spliced for {}", self.nodes.len(), change.count));
        }
        let place = |o: usize| change.place(o);
        let renumber = |children: &mut Vec<usize>| {
            children.retain_mut(|c| match place(*c) {
                Some(m) => {
                    *c = m;
                    true
                }
                None => false,
            })
        };
        for &a in &ancestors {
            renumber(&mut self.nodes[a].children);
        }
        for (i, s) in change.splices.iter().enumerate() {
            let upto = change.splices.get(i + 1).map_or(change.count, |t| t.to);
            for p in s.to + s.inserted..upto {
                let node = &mut self.nodes[p];
                if let Some(q) = node.parent.filter(|&q| q >= first) {
                    node.parent = Some(place(q).ok_or_else(|| format!("node {p}: kept under node {q} taken out"))?);
                }
                renumber(&mut node.children);
            }
        }
        // The new nodes under their parents, after the kept siblings before them.
        for p in change.inserted() {
            let q = self.nodes[p].parent.unwrap_or_default();
            let siblings = &mut self.nodes[q].children;
            match siblings.last() {
                Some(&last) if last > p => {
                    let at = siblings.partition_point(|&c| c < p);
                    siblings.insert(at, p);
                }
                _ => siblings.push(p),
            }
        }
        // The kept nodes whose content changed, made again from their records (in order: a parent before its children).
        for &(p, n) in &change.records {
            if change.is_new(p) {
                continue;
            }
            let mut fresh = Node::from_record(&record_of(n)).ok_or_else(|| format!("node {p}: a malformed record"))?;
            let kept = &self.nodes[p];
            // What the host keeps for itself: a field's text as typed, and its colour (`View::rebase` shows them in the
            // field's new colours); its font as restyled.
            if kept.text.is_some() && kept.parent.is_some_and(|q| self.nodes[q].field.is_some()) {
                (fresh.text, fresh.text_style.rgba) = (kept.text.clone(), kept.text_style.rgba);
            }
            if let (Some(gauge), Some(before)) = (&mut fresh.gauge, &kept.gauge) {
                gauge.kept(before);
            }
            fresh.parent = kept.parent;
            fresh.style = if *fresh.style == *kept.style { kept.style.clone() } else { self.styles.intern(&fresh.style) };
            fresh.children = std::mem::take(&mut self.nodes[p].children);
            self.nodes[p] = fresh;
        }
        self.rest = std::mem::take(&mut self.rest).into_iter().filter_map(|(n, v)| place(n).map(|m| (m, v))).collect();
        self.key = StateKey {
            hover: self.key.hover.and_then(place),
            active: self.key.active.and_then(place),
            focus: self.key.focus.and_then(|(n, v)| place(n).map(|m| (m, v))),
            media: self.key.media,
            drawn: self.key.drawn,
        };
        // A bundle's states by node (a live page has none): as many places as nodes.
        for map in [&mut self.hover, &mut self.active, &mut self.focus_visible, &mut self.focus_hidden] {
            map.clear();
            map.resize(change.count, -1);
        }
        // The room a splice of many nodes left past the end given back (Vec::splice grows as push does: a script that
        // built 57,000 nodes left a block of 77,000, 16 MB of 808-byte nodes never used); a little left as it is.
        if self.nodes.capacity() > self.nodes.len() + self.nodes.len() / 8 + 64 {
            self.nodes.shrink_to_fit();
        }
        Ok(())
    }

    /// The boxes the compilation's states and resizes should have added or removed, which are not.
    pub fn unapplied(&self) -> u32 {
        self.live.as_ref().map_or(0, |l| l.unapplied())
    }

    /// Nodes as their compilation patched them (their records).
    pub(crate) fn patch_records(&mut self, records: Vec<(usize, lilyframe_compiler::node::NodeId)>) -> Vec<Changed> {
        self.assign_records(records)
    }

    /// The patched nodes' records, each made from the compilation's tree, read and assigned before the next is made: one
    /// record alive at a time, not the whole restyle's.
    fn assign_records(&mut self, records: Vec<(usize, lilyframe_compiler::node::NodeId)>) -> Vec<Changed> {
        let mut changes = Vec::new();
        for (n, id) in records {
            if n >= self.nodes.len() {
                continue;
            }
            let Some(live) = self.live.as_ref() else { break };
            if let Some(light) = live.light_of(id) {
                // (Its children are its own: `assign` leaves them.)
                let children = std::mem::take(&mut self.nodes[n].children);
                let mut value = self.nodes[n].clone();
                self.nodes[n].children = children;
                value.style.set_transform(&light.transform);
                if value.transform_source.as_deref() != light.source {
                    value.factors = light.source.and_then(|source| source.factors()).map(Box::new);
                    value.transform_source = light.source.cloned().map(Box::new);
                }
                if value.group_opacity != light.group_opacity {
                    value.group_opacity = light.group_opacity;
                }
                if let (Some(image), Some(address)) = (value.image.as_deref_mut(), light.picture)
                    && image.address != address
                {
                    address.clone_into(&mut image.address);
                }
                #[cfg(debug_assertions)]
                if let Some(whole) = Node::from_record(&live.record_of(id)) {
                    let other = value.differing(&whole);
                    assert!(other.is_empty(), "a box moved so is what its record says: {other:?}");
                }
                changes.extend(self.assign(n, value));
                continue;
            }
            let record = live.record_of(id);
            if let Some(value) = Node::from_record(&record) {
                drop(record);
                changes.extend(self.assign(n, value));
            }
        }
        if let Some(live) = self.live.as_mut() {
            live.light_shown();
        }
        changes
    }

    /// The slot of `deltas` a width range is unpacked in (four kept; a slot in use is never given up).
    fn media_slot(&mut self, m: usize) -> Option<usize> {
        if let Some(i) = self.media_slots.iter().position(|s| s.0 == m) {
            let entry = self.media_slots.remove(i);
            self.media_slots.push(entry);
            return Some(entry.1);
        }
        let packed = &self.media.get(m)?.2;
        let bytes = crate::inflate::zlib(packed, packed.len() * 8).ok()?;
        let mut r = crate::bundle::Reader::new(&bytes);
        let count = r.i32()?.max(0) as usize;
        let mut raw = Vec::with_capacity(count);
        for _ in 0..count {
            let n = r.i32()?;
            raw.push((n.max(0) as usize, r.record()?));
        }
        let lookup = |n: usize| self.rest.get(&n).or(self.nodes.get(n));
        let delta = decode(&lookup, raw.iter().map(|(n, rec)| (*n, *rec))).ok()?;
        // Its nodes at rest, for the ones no state touched before (they are at rest now).
        for e in &delta.entries {
            if !self.rest.contains_key(&e.node) {
                self.rest.insert(e.node, self.nodes[e.node].clone());
            }
        }
        let slot = if self.media_slots.len() >= 4
            && let Some(i) = self.media_slots.iter().position(|s| !self.applied.contains(&s.1))
        {
            let (_, slot) = self.media_slots.remove(i);
            self.deltas[slot] = delta;
            slot
        } else {
            self.deltas.push(delta);
            self.deltas.len() - 1
        };
        self.media_slots.push((m, slot));
        Some(slot)
    }

    pub fn root(&self) -> usize {
        0
    }

    /// A node at rest (its current value when no state touches it).
    pub fn rest(&self, node: usize) -> &Node {
        self.rest.get(&node).unwrap_or(&self.nodes[node])
    }

    /// The text a leaf shows on the first line of its block (`Style::first_line`), where another style draws it: the leaf
    /// beside it that has it on the other lines. None for any other node.
    pub fn stands_for(&self, leaf: usize) -> Option<usize> {
        let node = &self.nodes[leaf];
        let (there, run) = if node.style.first_line() {
            (leaf, None)
        } else {
            let around = node.parent.filter(|&p| self.nodes[p].style.first_line())?;
            (around, self.nodes[around].children.iter().position(|&n| n == leaf))
        };
        let siblings = &self.nodes[self.nodes[there].parent?].children;
        let text = siblings[siblings.iter().position(|&n| n == there)?.checked_sub(1)?];
        // (Cut in runs for the fonts that draw it: in the same ones.)
        let runs = &self.nodes[text].children;
        match run {
            None => self.nodes[text].text.is_some().then_some(text),
            Some(at) if runs.len() == self.nodes[there].children.len() => runs.get(at).copied(),
            Some(_) => None,
        }
    }

    /// The node a state is looked up by: a text leaf stands for its element (its parent), as the compiler maps it.
    fn element(&self, node: usize) -> usize {
        if self.nodes[node].text.is_some() { self.nodes[node].parent.unwrap_or(node) } else { node }
    }

    /// The media variant for a window this wide, if the page has one there.
    pub fn media_for(&self, width: f64) -> Option<usize> {
        if self.live.is_some() {
            return None;
        }
        self.media.iter().position(|(from, to, _)| width >= *from && width < *to)
    }

    pub(crate) fn cursor_in_svg(&mut self, element: lilyframe_compiler::html::ElementId) -> u8 {
        self.live.as_mut().map_or(0, |live| live.cursor_in_svg(element))
    }

    /// The elements the picture of the inline svg `node` draws; none for a page no compiler is behind.
    pub(crate) fn drawn_in_svg(&mut self, node: usize) -> Vec<lilyframe_compiler::html::ElementId> {
        self.live.as_mut().map_or_else(Vec::new, |live| live.drawn_in_svg(node))
    }

    pub fn state(&self) -> StateKey {
        self.key
    }

    /// Shows the page in these states: each node gets its rest value, then the media variant's, the hover's, the
    /// press's and the focus's patches over it (later ones winning a property both change). Returns what changed.
    pub fn set_state(&mut self, key: StateKey) -> Vec<Changed> {
        if key == self.key {
            return Vec::new();
        }
        if let Some(live) = self.live.as_mut() {
            self.key = key;
            let restyled = live.apply_drawn(key.hover, key.active, key.focus, key.drawn);
            return self.take_restyled(restyled);
        }
        let media = key.media.and_then(|m| self.media_slot(m));
        let lookup = |map: &Vec<i32>, node: Option<usize>| -> Option<usize> {
            let node = node?;
            let d = *map.get(node)?;
            (d >= 0).then_some(d as usize)
        };
        let mut next = Vec::new();
        next.extend(media);
        next.extend(lookup(&self.hover, key.hover.map(|n| self.element(n))));
        next.extend(lookup(&self.active, key.active.map(|n| self.element(n))));
        if let Some((f, visible)) = key.focus {
            next.extend(lookup(if visible { &self.focus_visible } else { &self.focus_hidden }, Some(self.element(f))));
        }
        self.key = key;
        if next == self.applied {
            return Vec::new();
        }
        // Every node the old or the new deltas touch, built again from rest.
        let mut touched: Vec<usize> =
            self.applied.iter().chain(next.iter()).flat_map(|&d| self.deltas[d].entries.iter().map(|e| e.node)).collect();
        touched.sort_unstable();
        touched.dedup();
        let mut changes = Vec::new();
        for n in touched {
            let mut value = self.rest[&n].clone();
            for &d in &next {
                if let Some(entry) = self.deltas[d].entries.iter().find(|e| e.node == n) {
                    for &tag in &entry.props {
                        if tag == prop::STYLE {
                            value.style.copy_fields(&entry.value.style, entry.style_fields, entry.style_semantics);
                        } else {
                            value.copy_prop(&entry.value, tag);
                        }
                    }
                }
            }
            changes.extend(self.assign(n, value));
        }
        self.applied = next;
        changes
    }

    /// Node `n` given `value` (its children and parent kept): what changed, if anything.
    fn assign(&mut self, n: usize, mut value: Node) -> Option<Changed> {
        {
            let current = &self.nodes[n];
            // What the host keeps for itself (a field's text as typed) is not the state's.
            let in_field = current.parent.is_some_and(|p| self.nodes[p].field.is_some()) && current.text.is_some();
            // A date input's fields as the user changed them, and their texts (the host's too).
            let in_date_field = current.text.is_some()
                && current.parent.is_some_and(|p| self.nodes[p].name.as_deref() == Some("::-webkit-datetime-edit-field"));
            if in_date_field {
                value.text = current.text.clone();
                value.text_style = current.text_style.clone();
            } else if in_field {
                // Its font as restyled; its text and colour the field's (`View::restyled` shows them in the field's new
                // colours: a field shown again by a state or a width shows its placeholder as the page compiled there).
                value.text = current.text.clone();
                value.text_style.rgba = current.text_style.rgba;
            }
            if current.date_input.is_some() {
                value.date_input = current.date_input.clone();
            }
            if let (Some(gauge), Some(before)) = (&mut value.gauge, &current.gauge) {
                gauge.kept(before);
            }
            let differing = current.differing(&value);
            if differing.is_empty() {
                return None;
            }
            let mut before = crate::motion::Values::of(&current.style, current.text_style.rgba);
            before.font = crate::motion::font_of(&current.text_style);
            let before_source = current.transform_source.clone();
            let before_visibility = current.visibility;
            let before_shadows = current.shadows.clone();
            let before_outline = current.outline.as_ref().map(|o| o.rgba);
            let before_grid = differing.contains(&prop::GRID).then(|| {
                let lists = current.grid.as_deref();
                Box::new([0, 1].map(|axis| lists.map_or(String::new(), |g| g[axis].clone())))
            });
            let animations = !lilyframe_compiler::motion::same_animations(
                current.motion.as_ref().and_then(|m| m.animations.as_deref()),
                value.motion.as_ref().and_then(|m| m.animations.as_deref()),
            );
            let opacity = (current.group_opacity != value.group_opacity).then_some(current.group_opacity);
            let filter_layer = current.filter.is_some() != value.filter.is_some()
                || current.group_opacity.is_some() != value.group_opacity.is_some()
                || current.clip_path.is_some() != value.clip_path.is_some()
                || current.masks_all() != value.masks_all()
                || current.border_shape.is_some() != value.border_shape.is_some()
                || current.backdrop.is_some() != value.backdrop.is_some()
                || current.blend != value.blend
                || current.z_index != value.z_index
                || current.fixed != value.fixed
                || current.contexts_marked != value.contexts_marked
                || current.style.stacking_context() != value.style.stacking_context();
            let (fields, semantics) = current.style.changes(&value.style);
            let paint_flags = current.style.u32_at(684) != value.style.u32_at(684);
            // The core's pointer values (its cursor, its cursor image, user-select, editable, pointer-events: the
            // POINTER group, `Document::style_of`) are written from the node's own, not from its style: told when one of
            // them changed, or the core went on answering the cursor the node had (`View::cursor_for`) and hitting it as
            // before. Blink's LayoutObject::StyleDidChange schedules a cursor update when the cursors differ.
            let pointer = differing.contains(&prop::CURSOR)
                || differing.contains(&prop::FIELD)
                || current.selectable != value.selectable
                || current.no_pointer != value.no_pointer;
            let semantics = if pointer { semantics | crate::style::semantic::POINTER } else { semantics };
            let marks = differing.contains(&prop::EMPHASIS);
            let text = differing.iter().any(|&t| t == prop::TEXT || t == prop::TEXT_STYLE) || marks && value.text.is_some();
            // Only its colour or its underline (a hover's): the core measures nothing again (the underline is the host's).
            let colour_only = text
                && !differing.contains(&prop::TEXT)
                && TextStyle {
                    rgba: current.text_style.rgba,
                    underline: current.text_style.underline,
                    overline: current.text_style.overline,
                    line_through: current.text_style.line_through,
                    decoration_rgba: current.text_style.decoration_rgba,
                    shadow: current.text_style.shadow.clone(),
                    stroke: current.text_style.stroke.clone(),
                    inset: current.text_style.inset.clone(),
                    underline_offset: current.text_style.underline_offset,
                    decoration_thickness: current.text_style.decoration_thickness,
                    ..(*value.text_style).clone()
                }
                    == *current.text_style;
            // A new shadow or line colour (a hover's) is drawn by the host alone: told as recoloured, the page drawn again.
            let recoloured = colour_only
                && (value.text_style.rgba != current.text_style.rgba
                    || value.text_style.shadow != current.text_style.shadow
                    || value.text_style.stroke != current.text_style.stroke
                    || value.text_style.inset != current.text_style.inset
                    || value.text_style.decoration_rgba != current.text_style.decoration_rgba);
            let text = text && !colour_only;
            let host = differing.iter().any(|&t| t != prop::STYLE && t != prop::TEXT && t != prop::TEXT_STYLE);
            let strut = differing.contains(&prop::STRUT) || marks && value.text.is_none();
            // Its grid, or its columns (sent with the display patch, document ABI 44).
            let grid = differing.contains(&prop::GRID) || differing.contains(&prop::GRID_PLACEMENT) || differing.contains(&prop::MULTICOL) || differing.contains(&prop::SHAPE_OUTSIDE);
            // A replaced element's natural size (a picture come, or another one a script gave it) is what the core
            // measures it by, and in no field of its style. (Before, `img.src = …` drew the new picture in the old one's
            // box, and one a script added stayed 0 wide once it had come.)
            let natural = differing.contains(&prop::NATURAL);
            let mut fields = fields;
            if strut || natural {
                fields |= field::CONTENT;
            }
            if grid {
                fields |= field::DISPLAY;
            }
            // (What it is to depth goes with its transformation.)
            if differing.contains(&prop::DEPTH) || current.factors != value.factors {
                fields |= field::POSITION;
            }
            let children = std::mem::take(&mut self.nodes[n].children);
            let parent = self.nodes[n].parent;
            self.nodes[n] = value;
            self.nodes[n].children = children;
            self.nodes[n].parent = parent;
            let outline = differing.contains(&prop::OUTLINE);
            Some(Changed {
                node: n,
                fields,
                semantics,
                host,
                text,
                recoloured,
                outline,
                paint_flags,
                before,
                before_source,
                before_visibility,
                before_shadows,
                before_outline,
                before_grid,
                animations,
                opacity,
                filter_layer,
            })
        }
    }

    /// The nodes in pre-order (the core's insertion order): parents first, children in order.
    pub fn preorder(&self) -> Vec<usize> {
        // Records are written in pre-order already.
        (0..self.nodes.len()).collect()
    }

    /// Whether `node` is `ancestor` or lies under it.
    pub fn is_within(&self, node: usize, ancestor: usize) -> bool {
        let mut at = Some(node);
        while let Some(n) = at {
            if n == ancestor {
                return true;
            }
            at = self.nodes[n].parent;
        }
        false
    }

    /// The last node of `node`'s subtree in pre-order.
    /// Whether a box is on a plane of its own by its `backface-visibility: hidden` alone: in one whose
    /// `transform-style: preserve-3d` holds.
    pub fn is_own_side(&self, n: usize) -> bool {
        if !self.nodes[n].depth.as_deref().is_some_and(|d| d.hides_back) {
            return false;
        }
        let above = std::iter::successors(self.nodes[n].parent, |&p| self.nodes[p].parent).find(|&p| !self.nodes[p].is_between());
        above.is_some_and(|p| self.nodes[p].preserves_depth())
    }

    pub fn subtree_end(&self, node: usize) -> usize {
        let mut last = node;
        while let Some(&child) = self.nodes[last].children.last() {
            last = child;
        }
        last
    }
}

#[cfg(test)]
mod border_shape_record_tests {
    use super::Node;
    use lilyframe_compiler::clip_path::{BorderShape, ClipLength, ClipPath, ROUND_POLYGON};
    use lilyframe_compiler::node::{Node as CompiledNode, Tree};
    use lilyframe_compiler::ui::UiStyle;

    #[test]
    fn a_border_shape_record_reads_as_written_and_makes_a_layer() {
        let values = vec![ClipLength::new(16.0, 0.0), ClipLength::new(0.0, 0.0), ClipLength::new(22.5, 0.0), ClipLength::new(0.0, 100.0), ClipLength::new(0.0, 0.0), ClipLength::new(0.0, 100.0), ClipLength::new(0.0, 100.0)];
        let inner = ClipPath { kind: ROUND_POLYGON, even_odd: true, values: values.clone(), path: None };
        let shape = BorderShape { shape: ClipPath { kind: ROUND_POLYGON, even_odd: false, values, path: None }, inner: Some(inner), boxes: [1, 2], borders: [2.0, 3.0, 4.0, 5.0], width: 2.0, rgba: 0x3B5B_DBFF };
        let mut tree = Tree::default();
        let mut node = CompiledNode::new(UiStyle::initial());
        node.border_shape = Some(Box::new(shape.clone()));
        let id = tree.add_node(node);
        let index = std::collections::HashMap::from([(id, 0)]);
        let bytes = lilyframe_compiler::record::record(&tree, id, &index);
        let read = Node::from_record(&bytes).expect("the record reads");
        assert_eq!(read.border_shape.as_deref(), Some(&shape));
        assert!(read.is_layer());
    }

    #[test]
    fn a_shape_clip_path_and_corner_shapes_read_with_their_commands() {
        let clip = ClipPath::parse("shape(from 0 0, line to 100% 0, arc by 0 30% of 15% cw, close)", None).expect("shape()");
        let corners = lilyframe_compiler::clip_path::corner_shape_path(
            [ClipLength::new(20.0, 0.0); 4],
            [ClipLength::new(20.0, 0.0); 4],
            [0.0, -1.0, f64::INFINITY, f64::NEG_INFINITY],
        );
        let shape = BorderShape { shape: corners, inner: Some(clip.clone()), boxes: [1, 2], width: 4.0, ..Default::default() };
        let mut tree = Tree::default();
        let mut node = CompiledNode::new(UiStyle::initial());
        node.clip_path = Some(Box::new(clip.clone()));
        node.border_shape = Some(Box::new(shape.clone()));
        let id = tree.add_node(node);
        let index = std::collections::HashMap::from([(id, 0)]);
        let read = Node::from_record(&lilyframe_compiler::record::record(&tree, id, &index)).expect("the record reads");
        assert_eq!(read.clip_path.as_deref(), Some(&clip));
        assert_eq!(read.border_shape.as_deref(), Some(&shape));
    }
}

#[cfg(test)]
mod iframe_record_tests {
    use super::Node;
    use lilyframe_compiler::node::{Iframe, Node as CompiledNode, Tree};
    use lilyframe_compiler::ui::UiStyle;

    fn round_trip(iframe: Iframe) -> super::Iframe {
        let mut tree = Tree::default();
        let mut node = CompiledNode::new(UiStyle::initial());
        node.iframe = Some(Box::new(iframe));
        let id = tree.add_node(node);
        let index = std::collections::HashMap::from([(id, 0)]);
        let bytes = lilyframe_compiler::record::record(&tree, id, &index);
        *Node::from_record(&bytes).expect("the record reads").iframe.clone().expect("an iframe")
    }

    #[test]
    fn an_iframe_record_reads_as_written() {
        let f = round_trip(Iframe {
            source: Some("frame.html".into()),
            file: Some("C:\\site\\frame.html".into()),
            url: None,
            srcdoc: Some("<p>Hello</p>".into()),
            name: None,
            title: Some("A frame".into()),
            scripts: true,
            no_scrolling: true,
            lazy: false,
            webview: true,
            suspend_after: Some(2.5),
            unload_after: None,
            keep_alive: false,
            sandbox_known: false,
            opaque_origin: false,
            referrer_policy: 5,
            kept: 14,
        });
        assert_eq!((f.referrer_policy, f.kept), (5, 14));
        assert_eq!(f.source.as_deref(), Some("frame.html"));
        assert_eq!(f.file.as_deref(), Some("C:\\site\\frame.html"));
        assert_eq!((f.url.as_deref(), f.name.as_deref()), (None, None));
        assert_eq!(f.srcdoc.as_deref(), Some("<p>Hello</p>"));
        assert_eq!(f.title.as_deref(), Some("A frame"));
        assert_eq!((f.scripts, f.no_scrolling, f.lazy, f.webview, f.keep_alive), (true, true, false, true, false));
        assert_eq!((f.suspend_after, f.unload_after, f.referrer_policy), (Some(2.5), None, 5));
    }

    #[test]
    fn a_web_address_iframe_with_nothing_else() {
        let f = round_trip(Iframe { url: Some("https://example.com/".into()), lazy: true, ..Default::default() });
        assert_eq!(f.url.as_deref(), Some("https://example.com/"));
        assert!(f.source.is_none() && f.srcdoc.is_none() && f.lazy && !f.scripts);
    }

    #[test]
    fn an_iframe_record_says_whether_its_origin_is_opaque() {
        // Flag 32 (the compiler read its sandbox) and 64 (an opaque origin); without 32, an older record: not known, and
        // so its frame is told nothing of the page around it (frames.rs `withholds`).
        let origin = |sandbox_known, opaque_origin| round_trip(Iframe { srcdoc: Some("<p>x".into()), sandbox_known, opaque_origin, ..Default::default() }).opaque;
        assert_eq!(origin(true, false), Some(false));
        assert_eq!(origin(true, true), Some(true));
        assert_eq!(origin(false, false), None);
        assert_eq!(origin(false, true), None);
    }
}

#[cfg(test)]
mod animation_record_tests {
    use super::Node;
    use lilyframe_compiler::motion::{length, Animation, Direction, Easing, Fill, Keyframe};
    use lilyframe_compiler::node::{Node as CompiledNode, NodeMotion, Tree};
    use lilyframe_compiler::ui::{UiLength, UiStyle, UiTransform};

    fn keyframe(offset: f64, width: f64) -> Keyframe {
        let mut lengths = vec![UiLength::default(); length::COUNT];
        lengths[0] = UiLength::Points(width);
        Keyframe {
            offset,
            rgba: 0x3366_CCFF,
            border_rgba: 0,
            text_rgba: 0,
            transform: UiTransform::default(),
            opacity: 1.0,
            easing: Easing::linear(),
            lengths: Some(lengths),
            font: Some(lilyframe_compiler::motion::KeyframeFont { size: 16.0, line_height: 1.25, letter_spacing: 0.5 }),
            transform_source: None,
            visibility: lilyframe_compiler::node::VISIBLE,
            shadows: None,
        }
    }

    fn animation() -> Animation {
        Animation {
            name: "w".into(),
            frames: vec![keyframe(0.0, 100.0), keyframe(1.0, 300.0)],
            duration: 1000.0,
            delay: -500.0,
            iterations: 1.0,
            direction: Direction::Normal,
            fill: Fill::None,
            paused: true,
            fields: lilyframe_compiler::motion::field::LENGTH,
            lengths: Some(vec![length::WIDTH]),
            iteration_start: 0.0,
            end_delay: 0.0,
            easing: lilyframe_compiler::motion::Easing::linear(),
            discrete: Vec::new(),
            gaps: Vec::new(),
            along: None,
        }
    }

    /// The ANIMATIONS property of a node with `animation`, as the compiler writes it (format 12).
    fn record(animation: Animation) -> Vec<u8> {
        let mut tree = Tree::default();
        let mut node = CompiledNode::new(UiStyle::initial());
        node.motion = Some(Box::new(NodeMotion { transitions: None, animations: Some(vec![animation]), animated_opacity: None }));
        let id = tree.add_node(node);
        let index = std::collections::HashMap::from([(id, 0)]);
        lilyframe_compiler::record::record(&tree, id, &index)
    }

    #[test]
    fn an_animation_with_lengths_reads_as_written() {
        let read = Node::from_record(&record(animation())).expect("the record reads");
        let animations = read.motion.clone().and_then(|m| m.animations).expect("its animations");
        assert_eq!(animations, vec![animation()]);
    }

    #[test]
    fn a_keyframe_s_sum_of_pixels_and_a_percentage_reads_as_written() {
        // `width: calc(10px + 10%)` in a keyframe lost its percentage on the way to the host.
        let mut sums = animation();
        for (k, sum) in sums.frames.iter_mut().zip([UiLength::Calc(10.0, 10.0), UiLength::Calc(20.0, 50.0)]) {
            if let Some(list) = &mut k.lengths {
                list[0] = sum;
            }
        }
        let read = Node::from_record(&record(sums.clone())).expect("the record reads");
        let animations = read.motion.clone().and_then(|m| m.animations).expect("its animations");
        assert_eq!(animations, vec![sums]);
        assert_eq!(animations[0].at(0.5).lengths.map(|l| l[0]), Some(UiLength::Calc(15.0, 30.0)));
    }

    #[test]
    fn keyframe_transform_functions_read_as_written() {
        // A spinner's keyframes (none, rotate(360deg)): the host interpolates their functions, not their matrices
        // (two identities), so it needs them back from the record.
        use lilyframe_compiler::compiler::transform::{compiled_length, TransformSource};
        let source = |value: Option<&str>| TransformSource::of(value, None, None, None, None, &compiled_length).map(Box::new);
        let spin = Animation {
            frames: vec![
                Keyframe { transform_source: source(None), ..keyframe(0.0, 100.0) },
                Keyframe { transform: UiTransform::IDENTITY, transform_source: source(Some("rotate(360deg)")), ..keyframe(1.0, 300.0) },
            ],
            fields: lilyframe_compiler::motion::field::LENGTH | lilyframe_compiler::motion::field::TRANSFORM,
            ..animation()
        };
        let read = Node::from_record(&record(spin.clone())).expect("the record reads");
        let animations = read.motion.clone().and_then(|m| m.animations).expect("its animations");
        assert_eq!(animations, vec![spin.clone()]);
        // A quarter of the way, a quarter turn (about the centre).
        let quarter = animations[0].at(0.25).transform;
        assert!(quarter.a.abs() < 1e-9 && (quarter.b - 1.0).abs() < 1e-9, "{quarter:?}");
        // An unknown function refuses the node, as any malformed property does: the first keyframe's first number (its
        // translate's kind, after the animations', the frames' and its numbers' counts) made 42.
        let mut bytes = record(spin);
        let at = {
            let props = super::props(&bytes).expect("its properties");
            let (_, body) = props.iter().find(|(tag, _)| *tag == super::prop::ANIMATION_TRANSFORMS).copied().expect("ANIMATION_TRANSFORMS");
            body.as_ptr() as usize - bytes.as_ptr() as usize + 12
        };
        bytes[at..at + 8].copy_from_slice(&42f64.to_le_bytes());
        assert!(Node::from_record(&bytes).is_none());
    }

    #[test]
    fn a_transformation_s_functions_read_as_written() {
        use lilyframe_compiler::compiler::transform::{compiled_length, TransformSource};
        let source = TransformSource::of(Some("translate(10px) rotate(180deg)"), None, None, None, Some("left 20%"), &compiled_length).unwrap();
        let mut style = UiStyle::initial();
        style.transform = source.matrix().unwrap().to_ui();
        let mut node = CompiledNode::new(style);
        node.transform_source = Some(Box::new(source.clone()));
        let mut tree = Tree::default();
        let id = tree.add_node(node);
        let bytes = lilyframe_compiler::record::record(&tree, id, &std::collections::HashMap::from([(id, 0)]));
        let read = Node::from_record(&bytes).expect("the record reads");
        assert_eq!(read.transform_source.as_deref(), Some(&source));
        // A node whose functions alone changed (rotate(0) to rotate(360deg)) differs: a transition can start.
        let mut other = read.clone();
        other.transform_source = Some(Box::new(TransformSource::of(Some("translate(10px) rotate(540deg)"), None, None, None, Some("left 20%"), &compiled_length).unwrap()));
        assert_eq!(read.differing(&other), vec![super::prop::TRANSFORM_SOURCE]);
    }

    #[test]
    fn a_format_10_animation_reads_without_lengths() {
        // Format 10's layout: the format 12 record without its kinds' count, its keyframes' lengths and fonts.
        let a = Animation {
            lengths: None,
            frames: animation().frames.into_iter().map(|k| Keyframe { lengths: None, font: None, ..k }).collect(),
            ..animation()
        };
        let bytes = record(a.clone());
        let props = super::props(&bytes).expect("its properties");
        let (_, body) = props.iter().find(|(tag, _)| *tag == super::prop::ANIMATIONS).copied().expect("ANIMATIONS");
        let mut old = body.to_vec();
        // The trailing i32 0 and byte 0 of each keyframe (its lengths' count, no font), then the i32 0 after the fields
        // (the kinds' count).
        let frame = 8 + 12 + 80 + 8 + 1 + 4;
        let frames_at = old.len() - 2 * (frame + 5) - 4;
        for k in (0..2).rev() {
            let end = frames_at + 4 + (k + 1) * (frame + 5);
            old.drain(end - 5..end);
        }
        old.drain(frames_at - 4..frames_at);
        let (animations, opacity) = super::animations(&old, 12).or_else(|| super::animations(&old, 11)).or_else(|| super::animations(&old, 10)).expect("format 10 reads");
        assert_eq!((animations, opacity), (vec![a], None));
    }
}

/// A clip-path's body (CLIP_PATH's layout: kind, fill rule, lengths, a path's data to the end of `bytes`).
fn clip_body(bytes: &[u8]) -> Option<lilyframe_compiler::clip_path::ClipPath> {
    use lilyframe_compiler::clip_path::{ClipLength, ClipPath, PATH, SHAPE};
    let f32_at = |at: usize| bytes.get(at..at + 4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    let (kind, even_odd) = (*bytes.first()?, *bytes.get(1)? == 1);
    let count = u16::from_le_bytes([*bytes.get(2)?, *bytes.get(3)?]) as usize;
    let mut values = Vec::with_capacity(count.min(4096));
    for k in 0..count {
        let at = 4 + 8 * k;
        values.push(ClipLength::new(f64::from(f32_at(at)?), f64::from(f32_at(at + 4)?)));
    }
    let path = (kind == PATH || kind == SHAPE).then(|| String::from_utf8_lossy(bytes.get(4 + 8 * count..).unwrap_or(&[])).into_owned());
    Some(ClipPath { kind, even_odd, values, path })
}

/// BORDER_SHAPE's body (`lilyframe_compiler::record::prop::BORDER_SHAPE`).
fn border_shape_of(bytes: &[u8]) -> Option<lilyframe_compiler::clip_path::BorderShape> {
    let u32_at = |at: usize| bytes.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    let f32_at = |at: usize| u32_at(at).map(f32::from_bits);
    let (width, rgba) = (f64::from(f32_at(0)?), u32_at(4)?);
    let boxes = [*bytes.get(8)?, *bytes.get(9)?];
    let borders = [f64::from(f32_at(10)?), f64::from(f32_at(14)?), f64::from(f32_at(18)?), f64::from(f32_at(22)?)];
    if !width.is_finite() || borders.iter().any(|b| !b.is_finite()) || boxes.iter().any(|&b| b > lilyframe_compiler::clip_path::shape_box::CORNERS) {
        return None;
    }
    let (inner, outer_at) = if *bytes.get(26)? == 1 {
        let length = u32_at(27)? as usize;
        let end = 31usize.checked_add(length)?;
        (Some(clip_body(bytes.get(31..end)?)?), end)
    } else {
        (None, 27)
    };
    let shape = clip_body(bytes.get(outer_at..)?)?;
    Some(lilyframe_compiler::clip_path::BorderShape { shape, inner, boxes, borders, width, rgba })
}

#[cfg(test)]
mod node_size_tests {
    use super::*;

    /// A page has tens of thousands of nodes, twice (the compiler's and this one's): what few have goes in `Rare`.
    #[test]
    fn a_node_stays_small() {
        assert!(size_of::<Node>() <= 200, "{} bytes", size_of::<Node>());
        assert!(size_of::<lilyframe_compiler::node::Node>() <= 200, "{} bytes", size_of::<lilyframe_compiler::node::Node>());
    }

    #[test]
    fn a_rare_member_reads_as_unset_until_written_and_an_empty_box_is_let_go() {
        let mut node = Node::default();
        assert!(node.image.is_none() && node.z_index.is_none() && !node.rare.is_apart(), "reading makes nothing");
        node.z_index = Some(3);
        assert!(node.rare.is_apart());
        assert_ne!(node, Node::default());
        node.z_index = None;
        assert_eq!(node, Node::default(), "a box that says nothing is no difference");
        node.rare.tidy();
        assert!(!node.rare.is_apart());
    }

    #[test]
    fn nodes_of_one_look_share_it_until_one_changes() {
        let look = TextStyle { font_size: 13.333, face: "Inter".into(), ..Default::default() };
        let (mut a, b): (SharedText, SharedText) = (look.clone().into(), look.clone().into());
        assert!(std::ptr::eq(&*a, &*b), "one copy");
        a.rgba = 0xFF00_00FF;
        assert_eq!((a.rgba, b.rgba), (0xFF00_00FF, 0));
        assert_ne!(a, b);
        a.rgba = 0;
        assert_eq!(a, b);
        a.share();
        assert!(std::ptr::eq(&*a, &*b), "shared again");
        assert_eq!(*SharedText::default(), TextStyle::default(), "a box holds none");
    }

    /// The steps a page's file has are those its writer knows (`record::steps`): the numbers it gives them, one of each.
    #[test]
    fn each_step_of_a_filter_is_read_back() {
        use lilyframe_compiler::filter::{FilterOp, FilterOpKind};
        let mut bytes = vec![4u8, FilterOpKind::Blur as u8];
        bytes.extend(3.0f32.to_le_bytes());
        bytes.push(FilterOpKind::DropShadow as u8);
        [1.0f32, 2.0, 3.0].iter().for_each(|v| bytes.extend(v.to_le_bytes()));
        bytes.extend(0x1122_33FFu32.to_le_bytes());
        bytes.push(FilterOpKind::Depth as u8);
        [4.0f32, 5.0].iter().for_each(|v| bytes.extend(v.to_le_bytes()));
        bytes.extend(0x8080_80FFu32.to_le_bytes());
        bytes.push(FilterOpKind::Apart as u8);
        bytes.extend(12u32.to_le_bytes());
        let read = filter_steps(&mut Reader::new(&bytes)).unwrap();
        let depth = FilterOp { rgba: 0x8080_80FF, ..FilterOp::depth(4.0, 5.0, 1.0, 1.0) };
        assert_eq!(read.ops, [FilterOp::blur(3.0), FilterOp::drop_shadow(1.0, 2.0, 3.0, 0x1122_33FF), depth, FilterOp::apart(12)]);
    }

    /// Corners given a shape are read back with their boxes: a page with one opens.
    #[test]
    fn the_corners_of_a_box_are_read_back() {
        use lilyframe_compiler::clip_path::{shape_box, BorderShape, ClipLength, ClipPath, CORNERS};
        let shape = ClipPath { kind: CORNERS, even_odd: false, values: vec![ClipLength::new(26.0, 0.0); 12], path: None };
        let corners = BorderShape { shape, inner: None, boxes: [shape_box::CORNERS, shape_box::BORDER], borders: [8.0; 4], width: 0.0, rgba: 0x1122_33FF };
        let mut node = lilyframe_compiler::node::Node::new(lilyframe_compiler::ui::UiStyle::initial());
        node.border_shape = Some(Box::new(corners.clone()));
        let mut tree = lilyframe_compiler::node::Tree::default();
        let id = tree.add_node(node);
        let read = Node::from_record(&lilyframe_compiler::record::node_records(&tree, id)[0].1).expect("a record");
        assert_eq!(read.border_shape.as_deref(), Some(&corners));
    }

}
