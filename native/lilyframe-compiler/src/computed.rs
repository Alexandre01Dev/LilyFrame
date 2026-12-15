//! An element's computed values, ported from the C# `HtmlCssCompiler.Computed`: the core's style, and what decides
//! it (display, position, borders…), the inherited text properties, the paint.

use crate::atom::Atom;
use crate::node::{Cursor, GridLine, Shadow, SharedStyle};
use crate::ui::{UiCorners, UiGridFlow, UiStyle, UiTextFlags};
use std::collections::BTreeMap;
use std::rc::Rc;

pub const BLACK: u32 = 0x000000FF;

/// CanvasText (CSS Color 4 §6.2, `color`'s initial value) in a light colour scheme and in a dark one, as Chromium's.
pub fn canvas_text(dark: bool) -> u32 {
    if dark { 0xFFFF_FFFF } else { BLACK }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LineHeightKind {
    #[default]
    Normal,
    Number,
    Length,
}

/// The scrollbar a box's styles give it (`CompiledScrollbar`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CompiledScrollbar {
    pub thumb: Option<u32>,
    pub track: Option<u32>,
    pub thumb_radius: f64,
    pub thumb_inset: f64,
    pub webkit: bool,
    pub thin: bool,
    pub thumb_hover: Option<u32>,
    pub thumb_active: Option<u32>,
    /// None drawn: `scrollbar-width: none`, or `::-webkit-scrollbar` 0 wide or not displayed (the box still scrolls).
    pub hidden: bool,
}

/// An element's custom properties (`--name: value`): what it declares itself over what it inherits, the inherited ones
/// shared rather than copied. VS Code's workbench declares some 700 `--vscode-*` colours on one element; copied into
/// every element under it that declares one more, and compared value by value at each restyle, they took a third of a
/// click's time.
#[derive(Clone, Debug, Default)]
pub struct CustomProperties {
    /// The element's own declarations: a value, or None where it made the property invalid (`initial`, or `inherit`
    /// of a property its parent does not have).
    own: BTreeMap<String, Option<String>>,
    inherited: Option<Rc<CustomProperties>>,
    /// How many layers there are under this one.
    depth: u16,
}

impl CustomProperties {
    /// A property's value: the nearest layer that declares it.
    pub fn get(&self, name: &str) -> Option<&str> {
        let mut layer = self;
        loop {
            if let Some(v) = layer.own.get(name) {
                return v.as_deref();
            }
            layer = layer.inherited.as_deref()?;
        }
    }

    /// The properties `own` declares over `inherited` (a chain deeper than 16 is flattened into one layer).
    pub fn over(inherited: &Rc<CustomProperties>, own: BTreeMap<String, Option<String>>) -> CustomProperties {
        if inherited.is_empty() {
            return CustomProperties { own, inherited: None, depth: 0 };
        }
        if inherited.depth < 16 {
            return CustomProperties { own, inherited: Some(inherited.clone()), depth: inherited.depth + 1 };
        }
        let mut flat = inherited.flattened();
        flat.extend(own);
        CustomProperties { own: flat, inherited: None, depth: 0 }
    }

    pub fn is_empty(&self) -> bool {
        self.own.is_empty() && self.inherited.is_none()
    }

    /// Every layer's declarations in one, the nearest winning.
    fn flattened(&self) -> BTreeMap<String, Option<String>> {
        let mut out = self.inherited.as_ref().map(|i| i.flattened()).unwrap_or_default();
        out.extend(self.own.iter().map(|(k, v)| (k.clone(), v.clone())));
        out
    }

    /// The layer's own declarations and the layer it is over (for interning: `Compilation::custom_layer`).
    pub fn own(&self) -> &BTreeMap<String, Option<String>> {
        &self.own
    }

    pub fn inherited(&self) -> Option<&Rc<CustomProperties>> {
        self.inherited.as_ref()
    }
}

/// Layer by layer: two chains of the same declarations over the same layers are equal (a chain of another shape that
/// holds the same values may compare unequal: what inherits from it is restyled, no more).
impl PartialEq for CustomProperties {
    fn eq(&self, other: &Self) -> bool {
        self.own == other.own
            && match (&self.inherited, &other.inherited) {
                (None, None) => true,
                (Some(a), Some(b)) => a == b,
                _ => false,
            }
    }
}

impl Eq for CustomProperties {}

/// transform, translate, rotate, scale, transform-origin as computed (folded in finish), the animation-* lists (None:
/// none) and the transition-* lists (None: initial), apart: most elements have none of them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ComputedMotion {
    pub transform: Option<String>,
    pub translate: Option<String>,
    pub rotate: Option<String>,
    pub scale: Option<String>,
    pub transform_origin: Option<String>,
    pub animations: Option<crate::motion::AnimationLists>,
    pub transition_properties: Option<Vec<String>>,
    pub transition_durations: Option<Vec<String>>,
    pub transition_easings: Option<Vec<String>>,
    pub transition_delays: Option<Vec<String>>,
}

/// `Computed::context_reasons`: what makes a box a stacking context that the core does not see (document ABI 45,
/// `LF_UI_PAINT_FLAG_STACKING_CONTEXT`) and that no other computed value keeps. Blink 158's
/// `ComputedStyle::CalculateIsStackingContextWithoutContainment` and `LayoutObject::IsStackingContext`
/// (computed_style.cc, layout_object.h @158.0.8127.100; read, not copied).
pub mod context {
    /// isolation: isolate.
    pub const ISOLATION: u16 = 1;
    /// clip-path other than none, whether it is drawn or reported (url(), shape()).
    pub const CLIP_PATH: u16 = 1 << 1;
    /// perspective other than none.
    pub const PERSPECTIVE: u16 = 1 << 2;
    /// transform-style: preserve-3d (Blink forces a context for it even where it flattens).
    pub const PRESERVE_3D: u16 = 1 << 3;
    /// view-transition-name other than none.
    pub const VIEW_TRANSITION: u16 = 1 << 4;
    /// will-change naming a property that makes one (opacity, transform, filter, isolation...).
    pub const WILL_CHANGE: u16 = 1 << 5;
    /// will-change naming z-index: a context where z-index applies (a positioned box, a flex or grid item).
    pub const WILL_CHANGE_Z_INDEX: u16 = 1 << 6;
    /// contain: layout (content, strict), or paint (paint_contained): on a box eligible for it.
    pub const CONTAIN_LAYOUT: u16 = 1 << 7;
    /// content-visibility other than visible (layout and paint containment): on a box eligible for it.
    pub const CONTENT_VISIBILITY: u16 = 1 << 8;
}

#[derive(Clone, Debug, PartialEq)]
pub struct Computed {
    /// Shared with the element's node and the elements of the same style once a page kept for its states is interned.
    pub style: SharedStyle,
    pub display: Atom,
    pub position: Atom,
    pub border_left: f64,
    pub border_top: f64,
    pub border_right: f64,
    pub border_bottom: f64,
    pub styled_left: bool,
    pub styled_top: bool,
    pub styled_right: bool,
    pub styled_bottom: bool,
    pub overflow_x: Atom,
    pub overflow_y: Atom,
    pub scrollbar_keyword: Atom,
    pub logical: i32,
    // Inherited.
    pub font_size: f64,
    /// How the font size was given (a keyword 1 to 8, else absolute or relative), inherited with it.
    pub font_size_keyword: i32,
    pub font_size_absolute: bool,
    /// MathML Core §4 (inherited): math-depth (a script level), math-style compact (else normal: display style),
    /// math-shift compact (cramped superscripts).
    pub math_depth: i32,
    pub math_compact: bool,
    pub math_shift_compact: bool,
    /// The display of the element whose box this one's is laid out in: its parent's, past display: contents.
    pub parent_display: Option<Atom>,
    pub counter_reset: Option<String>,
    pub counter_increment: Option<String>,
    pub counter_set: Option<String>,
    pub line_height: f64,
    pub line_height_kind: LineHeightKind,
    pub font_family: Atom,
    /// The element's language (its lang attribute, else its parent's): CSS's generic families and the fallback font of
    /// Han are chosen by it, as Edge chooses them.
    pub lang: Option<Atom>,
    pub font_weight: i32,
    pub font_style: Atom,
    pub letter_spacing: f64,
    pub text_align: Atom,
    pub direction: Atom,
    pub writing_mode: Atom,
    pub white_space: Atom,
    pub text_other: Rc<BTreeMap<String, String>>,
    pub custom: Rc<CustomProperties>,
    // Paint.
    pub color: u32,
    pub background: Option<u32>,
    pub border_color_top: Option<u32>,
    pub border_color_right: Option<u32>,
    pub border_color_bottom: Option<u32>,
    pub border_color_left: Option<u32>,
    pub radii: UiCorners,
    pub radii_percent: UiCorners,
    /// The corners' vertical radii (document ABI 45), px and percentages of the border box's height, as written: equal to
    /// the horizontal ones for a circular corner; a corner zero on either axis is zero on both.
    pub radii_y: UiCorners,
    pub radii_y_percent: UiCorners,
    pub underline_own: bool,
    pub underline_inherited: bool,
    /// Overline and line-through, as underline: the element's own, and its ancestors' (they propagate to its text).
    pub overline_own: bool,
    pub overline_inherited: bool,
    pub line_through_own: bool,
    pub line_through_inherited: bool,
    /// text-decoration-color (not inherited; None: currentcolor), and the colour of the lines its ancestors give its
    /// text (the box that decorates paints them in its colour, CSS Text Decoration 3 §2).
    pub decoration_color: Option<u32>,
    pub decoration_inherited_rgba: u32,
    /// text-decoration-style the same way (not inherited; None: solid), and the style of the lines its ancestors give.
    pub decoration_style: Option<String>,
    pub decoration_inherited_style: Option<String>,
    pub opacity: f64,
    pub inherited_opacity: f64,
    pub visible: bool,
    /// `pointer-events: none` (inherited): never the target of the pointer.
    pub pointer_none: bool,
    /// `app-region` (not inherited): `node::APP_REGION_DRAG`, `APP_REGION_NO_DRAG` or 0 (none).
    pub app_region: u8,
    pub list_markers: bool,
    /// list-style-type (a counter style's name, or a quoted string) and list-style-position: inside (inherited).
    pub list_style_type: Atom,
    pub list_inside: bool,
    pub background_image: bool,
    pub scrollbar_thumb: Option<u32>,
    pub scrollbar_track: Option<u32>,
    pub z_index: Option<i32>,
    /// Transforms, animations and transitions (none for most elements).
    pub motion: Option<Box<ComputedMotion>>,
    pub selectable: bool,
    pub cursor: Option<Cursor>,
    pub selection_background: Option<u32>,
    pub selection_text: Option<u32>,
    pub scrollbar: Option<CompiledScrollbar>,
    pub is_fixed: bool,
    /// contain: paint (or content, strict): its content clipped to its padding box (see finish).
    pub paint_contained: bool,
    /// The reasons for a stacking context the core does not see that nothing else here keeps (document ABI 45,
    /// `CONTEXT_*`; not inherited): isolation, a clip-path of any value, perspective, transform-style: preserve-3d,
    /// view-transition-name, will-change, contain: layout, content-visibility.
    pub context_reasons: u16,
    /// orphans and widows (inherited; 0 is their initial 2): the fewest lines of a block a column break leaves before
    /// and after it (document ABI 45).
    pub orphans: u16,
    pub widows: u16,
    /// `visibility: collapse` (inherited, with `visible` false): a table track takes no room (document ABI 48,
    /// `LF_UI_TABLE_TRACK_COLLAPSED`); on any other box it is `hidden`.
    pub collapsed: bool,
    /// CSS `safe` on `align-items`, `align-self`, `align-content`, `justify-content` (not inherited; `SAFE_*`, document
    /// ABI 48 `LF_UI_ALIGN_SAFE`).
    pub safe: u8,
    /// `flex-line-count` (not inherited; 0 is its initial 1, and 1 is written so; document ABI 48).
    pub flex_line_count: u16,
    /// `initial-letter` (not inherited): its size in 64ths of a line and its sink, None for `normal` (document ABI 48).
    pub initial_letter: Option<(u16, u8)>,
    /// display: -webkit-box or -webkit-inline-box, -webkit-box-orient: vertical, -webkit-line-clamp: N (not inherited):
    /// with all three, Edge 158 lays the box out as a block flow root whose lines stop after the Nth (document ABI 32).
    pub webkit_box: Option<String>,
    pub box_vertical: bool,
    pub line_clamp: u32,
    pub background_url: Option<String>,
    pub background_size: Atom,
    pub background_position: Atom,
    pub background_repeat: Atom,
    /// Every background layer's image (url(), a gradient, none; as written), size, position and repeat, the first on
    /// top (the C# `BackgroundLayers`…).
    pub background_layers: Option<Vec<String>>,
    pub background_sizes: Option<Vec<String>>,
    pub background_positions: Option<Vec<String>>,
    pub background_repeats: Option<Vec<String>>,
    /// Every background layer's origin and clip box (border-box, padding-box, content-box, text; the first on top), as the
    /// shorthand or the longhands give them; None: padding-box and border-box for every layer.
    pub background_origins: Option<Vec<String>>,
    pub background_clips: Option<Vec<String>>,
    /// background-clip's bottom layer (None: border-box).
    pub background_clip: Option<String>,
    pub appearance: Atom,
    pub outline_style: Atom,
    pub outline_width: f64,
    pub outline_offset: f64,
    /// object-fit and object-position (CSS Images 3 §5.5, §5.6): a replaced element's picture in its content box.
    pub object_fit: Atom,
    pub object_position: Atom,
    pub outline_color: Option<u32>,
    pub box_shadows: Option<Vec<Shadow>>,
    /// text-shadow (inherited): its shadows, a None colour its text's (currentcolor); None for none.
    pub text_shadows: Option<std::rc::Rc<Vec<Shadow>>>,
    /// Its filter (not inherited): drawn as a layer through its colour matrix, its opacity() its group opacity.
    pub filter: Option<std::rc::Rc<crate::filter::Filter>>,
    /// Its backdrop-filter (not inherited): what is under its border box drawn through it, under the element.
    pub backdrop_filter: Option<std::rc::Rc<crate::filter::Filter>>,
    /// Its mix-blend-mode (not inherited): 0 normal, else the bundle's BLEND byte (1 multiply … 15 luminosity).
    pub mix_blend: u8,
    /// text-overflow: ellipsis (not inherited).
    pub text_overflow_ellipsis: bool,
    /// unicode-bidi (not inherited): its `text_flags` bits 4 to 6, sent on an inline box (document ABI 41).
    pub unicode_bidi: UiTextFlags,
    /// Multi-column layout (document ABI 44), none of it inherited: `column-count` (0 auto, at most 65535),
    /// `column-width` in px (0 auto), the `LF_UI_MULTICOL_*` bits its properties set (`column-fill`, `column-span`,
    /// `break-*`), the rule's width (medium, 3 px, at first), style (`LF_UI_RULE_*`) and colour (None: currentcolor).
    pub column_count: u32,
    pub column_width: f64,
    pub multicol_flags: u32,
    pub column_rule_width: f64,
    pub column_rule_style: u32,
    pub column_rule_color: Option<u32>,
    /// `column-gap: normal` (or none given): 1em in a multi-column container (Chromium), the core's normal elsewhere.
    pub column_gap_normal: bool,
    /// Another clip-path shape than one that leaves nothing (not inherited): drawn as a layer through its coverage.
    pub clip_path: Option<std::rc::Rc<crate::clip_path::ClipPath>>,
    /// A border-shape of one shape (not inherited): its background, border and content drawn through it (CSS Borders 4 §7).
    pub border_shape: Option<std::rc::Rc<crate::clip_path::BorderShape>>,
    /// corner-shape (not inherited): each corner's superellipse parameter K, top-left first, clockwise (CSS Borders 4
    /// §6; 1 is round, the initial value).
    pub corner_shape: [f64; 4],
    /// container-type (not inherited, CSS Conditional 5 §2): 0 normal, 1 inline-size, 2 size.
    pub container_type: u8,
    /// color-scheme (inherited, CSS Color Adjust 1 §2): bit 1 light, 2 dark, 4 only; 0 normal.
    pub color_scheme: u8,
    /// `color` is CanvasText, its initial value (inherited with it): resolved against each element's used colour
    /// scheme, black for light and white for dark, as Chromium's; false once a rule gives a colour.
    pub color_canvas_text: bool,
    /// Its anchor positioning (`anchor-name`, `position-anchor`, insets and sizes read from an anchor); not inherited.
    pub anchor: Option<Rc<crate::anchor::AnchorSpec>>,
    /// container-name (not inherited): its names, None for none.
    pub container_names: Option<Rc<[String]>>,
    pub border_style_top: Atom,
    pub border_style_right: Atom,
    pub border_style_bottom: Atom,
    pub border_style_left: Atom,
    // Tables (inherited).
    pub border_collapse: bool,
    pub border_spacing_x: f64,
    pub border_spacing_y: f64,
    pub caption_bottom: bool,
    // Grid (not inherited).
    pub grid_columns: Option<String>,
    pub grid_rows: Option<String>,
    pub grid_areas: Option<String>,
    pub grid_auto_columns: Option<String>,
    pub grid_auto_rows: Option<String>,
    pub grid_flow: UiGridFlow,
    pub grid_row_start: GridLine,
    pub grid_row_end: GridLine,
    pub grid_column_start: GridLine,
    pub grid_column_end: GridLine,
    pub justify_keyword: Option<String>,
    /// justify-items' and justify-self's physical keyword (left, right): resolved against the direction
    /// (`logical_alignment`).
    pub justify_items_side: Option<&'static str>,
    pub justify_self_side: Option<&'static str>,
    pub caret_color: Option<u32>,
    /// None for auto, Some(None) for currentColor, otherwise the specified RGBA.
    pub accent_color: Option<Option<u32>>,
    pub clip_empty: bool,
    /// A clip-path that leaves nothing of the box (inset(50%), the visually hidden pattern; a polygon of no area).
    pub clip_path_empty: bool,
    /// list-style-image's address as the page wrote it (inherited; None: none).
    pub list_style_image: Option<String>,
    /// mask-image's first layer as written, and its size, position and repeat (not inherited; None: none, initial).
    pub mask_image: Option<String>,
    pub mask_size: Option<String>,
    pub mask_position: Option<String>,
    pub mask_repeat: Option<String>,
    /// -webkit-text-fill-color (inherited; None: the text's colour).
    pub text_fill_color: Option<u32>,
    /// Inside an element whose background is clipped to its text (background-clip: text, its own or an ancestor's): its
    /// transparent text still goes to the core, which paints no transparent text, as the mask.
    pub in_text_clip: bool,
}

pub const LOGICAL_JUSTIFY: i32 = 1;
pub const LOGICAL_ITEMS: i32 = 2;
pub const LOGICAL_SELF: i32 = 4;
pub const LOGICAL_CONTENT: i32 = 8;

/// `Computed::safe` bits: which alignment has CSS `safe`.
pub const SAFE_ITEMS: u8 = 1;
pub const SAFE_SELF: u8 = 2;
pub const SAFE_CONTENT: u8 = 4;
pub const SAFE_JUSTIFY: u8 = 8;

impl Computed {
    /// The element's opacity with its ancestors'.
    pub fn group_opacity(&self) -> f64 {
        if self.clipped_away() || self.clip_path_empty { 0.0 } else { self.opacity * self.inherited_opacity }
    }

    /// clip: rect() of no area on an absolutely positioned box (CSS 2 §11.1.2; Bootstrap's visually hidden text).
    pub fn clipped_away(&self) -> bool {
        self.clip_empty && (self.position == "absolute" || self.position == "fixed")
    }

    pub fn has(&self, flag: i32) -> bool {
        self.logical & flag != 0
    }

    pub fn set_logical(&mut self, flag: i32, on: bool) {
        self.logical = if on { self.logical | flag } else { self.logical & !flag };
    }

    /// CSS's initial values (the browser's defaults: Times New Roman at 16 px).
    pub fn initial() -> Computed {
        Computed {
            // align-items' initial value is normal (document ABI 24), not stretch.
            // Gaps normal (the core's auto, document ABI 31), so that a subgrid with none takes its parent's.
            style: UiStyle {
                align_items: crate::ui::UiAlign::Normal,
                row_gap: crate::ui::UiLength::Auto,
                column_gap: crate::ui::UiLength::Auto,
                ..UiStyle::initial()
            }
            .into(),
            display: "inline".into(),
            position: "static".into(),
            border_left: 3.0,
            border_top: 3.0,
            border_right: 3.0,
            border_bottom: 3.0,
            styled_left: false,
            styled_top: false,
            styled_right: false,
            styled_bottom: false,
            overflow_x: "visible".into(),
            overflow_y: "visible".into(),
            scrollbar_keyword: "auto".into(),
            logical: 0,
            font_size: 16.0,
            font_size_keyword: 4,
            font_size_absolute: false,
            math_depth: 0,
            math_compact: false,
            math_shift_compact: false,
            parent_display: None,
            counter_reset: None,
            counter_increment: None,
            counter_set: None,
            line_height: 0.0,
            line_height_kind: LineHeightKind::Normal,
            font_family: "times new roman".into(),
            lang: None,
            font_weight: 400,
            font_style: "normal".into(),
            letter_spacing: 0.0,
            text_align: "start".into(),
            direction: "ltr".into(),
            writing_mode: "horizontal-tb".into(),
            white_space: "normal".into(),
            text_other: Rc::new(BTreeMap::new()),
            custom: Rc::new(CustomProperties::default()),
            color: BLACK,
            background: Some(0),
            border_color_top: None,
            border_color_right: None,
            border_color_bottom: None,
            border_color_left: None,
            radii: UiCorners::default(),
            radii_percent: UiCorners::default(),
            radii_y: UiCorners::default(),
            radii_y_percent: UiCorners::default(),
            underline_own: false,
            underline_inherited: false,
            overline_own: false,
            overline_inherited: false,
            line_through_own: false,
            line_through_inherited: false,
            decoration_color: None,
            decoration_inherited_rgba: 0,
            decoration_style: None,
            decoration_inherited_style: None,
            opacity: 1.0,
            inherited_opacity: 1.0,
            visible: true,
            pointer_none: false,
            app_region: 0,
            list_markers: true,
            list_style_type: "disc".into(),
            list_inside: false,
            background_image: false,
            scrollbar_thumb: None,
            scrollbar_track: None,
            z_index: None,
            motion: None,
            selectable: true,
            cursor: None,
            selection_background: None,
            selection_text: None,
            scrollbar: None,
            is_fixed: false,
            paint_contained: false,
            context_reasons: 0,
            orphans: 0,
            widows: 0,
            collapsed: false,
            safe: 0,
            flex_line_count: 0,
            initial_letter: None,
            webkit_box: None,
            box_vertical: false,
            line_clamp: 0,
            background_url: None,
            background_size: "auto".into(),
            background_position: "0% 0%".into(),
            background_repeat: "repeat".into(),
            background_layers: None,
            background_sizes: None,
            background_positions: None,
            background_repeats: None,
            background_origins: None,
            background_clips: None,
            background_clip: None,
            appearance: "none".into(),
            outline_style: "none".into(),
            outline_width: 3.0,
            outline_offset: 0.0,
            object_fit: "fill".into(),
            object_position: "50% 50%".into(),
            outline_color: None,
            box_shadows: None,
            text_shadows: None,
            filter: None,
            border_style_top: "none".into(),
            border_style_right: "none".into(),
            border_style_bottom: "none".into(),
            border_style_left: "none".into(),
            border_collapse: false,
            border_spacing_x: 0.0,
            border_spacing_y: 0.0,
            caption_bottom: false,
            grid_columns: None,
            grid_rows: None,
            grid_areas: None,
            grid_auto_columns: None,
            grid_auto_rows: None,
            grid_flow: UiGridFlow::Row,
            grid_row_start: GridLine::default(),
            grid_row_end: GridLine::default(),
            grid_column_start: GridLine::default(),
            grid_column_end: GridLine::default(),
            justify_keyword: None,
            justify_items_side: None,
            justify_self_side: None,
            caret_color: None,
            accent_color: None,
            clip_empty: false,
            clip_path_empty: false,
            clip_path: None,
            border_shape: None,
            corner_shape: [1.0; 4],
            container_type: 0,
            color_scheme: 0,
            color_canvas_text: true,
            anchor: None,
            container_names: None,
            backdrop_filter: None,
            mix_blend: 0,
            text_overflow_ellipsis: false,
            unicode_bidi: UiTextFlags::None,
            column_count: 0,
            column_width: 0.0,
            multicol_flags: 0,
            column_rule_width: 3.0,
            column_rule_style: 0,
            column_rule_color: None,
            column_gap_normal: true,
            list_style_image: None,
            mask_image: None,
            mask_size: None,
            mask_position: None,
            mask_repeat: None,
            text_fill_color: None,
            in_text_clip: false,
        }
    }

    /// Changes its transforms, animations or transitions (none again when nothing is left).
    pub fn with_motion(&mut self, f: impl FnOnce(&mut ComputedMotion)) {
        let mut m = self.motion.take().unwrap_or_default();
        f(&mut m);
        if *m != ComputedMotion::default() {
            self.motion = Some(m);
        }
    }

    /// The initial values, with the inherited ones (and custom properties) taken from `parent`.
    pub fn inherit(parent: &Computed) -> Computed {
        let mut c = Computed::initial();
        c.font_size = parent.font_size;
        c.font_size_keyword = parent.font_size_keyword;
        c.font_size_absolute = parent.font_size_absolute;
        (c.math_depth, c.math_compact, c.math_shift_compact) = (parent.math_depth, parent.math_compact, parent.math_shift_compact);
        c.parent_display = Some(if parent.display == "contents" {
            parent.parent_display.clone().unwrap_or_else(|| "block".into())
        } else {
            parent.display.clone()
        });
        c.line_height = parent.line_height;
        c.line_height_kind = parent.line_height_kind;
        c.font_family = parent.font_family.clone();
        c.lang = parent.lang.clone();
        c.font_weight = parent.font_weight;
        c.font_style = parent.font_style.clone();
        c.letter_spacing = parent.letter_spacing;
        c.text_align = parent.text_align.clone();
        c.direction = parent.direction.clone();
        c.writing_mode = parent.writing_mode.clone();
        c.color_scheme = parent.color_scheme;
        c.white_space = parent.white_space.clone();
        c.text_other = parent.text_other.clone();
        c.custom = parent.custom.clone();
        c.color = parent.color;
        c.color_canvas_text = parent.color_canvas_text;
        c.visible = parent.visible;
        c.collapsed = parent.collapsed;
        c.pointer_none = parent.pointer_none;
        c.list_markers = parent.list_markers;
        c.list_style_type = parent.list_style_type.clone();
        c.list_inside = parent.list_inside;
        c.list_style_image = parent.list_style_image.clone();
        c.text_fill_color = parent.text_fill_color;
        c.in_text_clip = parent.in_text_clip || parent.background_clip.as_deref() == Some("text");
        c.scrollbar_thumb = parent.scrollbar_thumb;
        c.scrollbar_track = parent.scrollbar_track;
        c.selectable = parent.selectable;
        c.selection_background = parent.selection_background;
        c.selection_text = parent.selection_text;
        c.cursor = parent.cursor.clone();
        c.underline_inherited = parent.underline_inherited || parent.underline_own;
        c.overline_inherited = parent.overline_inherited || parent.overline_own;
        c.line_through_inherited = parent.line_through_inherited || parent.line_through_own;
        c.text_shadows = parent.text_shadows.clone();
        c.decoration_inherited_rgba = if parent.underline_own || parent.overline_own || parent.line_through_own {
            parent.decoration_color.unwrap_or(parent.color)
        } else {
            parent.decoration_inherited_rgba
        };
        c.decoration_inherited_style = if parent.underline_own || parent.overline_own || parent.line_through_own {
            parent.decoration_style.clone()
        } else {
            parent.decoration_inherited_style.clone()
        };
        c.inherited_opacity = parent.group_opacity();
        c.caret_color = parent.caret_color;
        c.accent_color = parent.accent_color;
        c.border_collapse = parent.border_collapse;
        c.border_spacing_x = parent.border_spacing_x;
        c.border_spacing_y = parent.border_spacing_y;
        c.caption_bottom = parent.caption_bottom;
        (c.orphans, c.widows) = (parent.orphans, parent.widows);
        c
    }
}
