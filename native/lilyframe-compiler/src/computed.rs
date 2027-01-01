//! An element's computed values, ported from the C# `HtmlCssCompiler.Computed`: the core's style, and what decides
//! it (display, position, borders…), the inherited text properties, the paint.

use crate::atom::Atom;
use crate::node::{Always, Apart, BorderImageLength, Cursor, GridLine, OrNone, Shadow, SharedStyle};
use crate::ui::{UiContain, UiCorners, UiGridFlow, UiGridLineKind, UiStyle, UiTextFlags};
use std::collections::BTreeMap;
use std::rc::Rc;

pub const BLACK: u32 = 0x000000FF;

/// CanvasText (CSS Color 4 §6.2, `color`'s initial value) in a light colour scheme and in a dark one, as Chromium's.
pub fn canvas_text(dark: bool) -> u32 {
    if dark { 0xFFFF_FFFF } else { BLACK }
}

/// border-image's five values (CSS Backgrounds 3 §6), its picture as the page wrote it.
#[derive(Clone, Debug, PartialEq)]
pub struct BorderImageValues {
    pub source: Option<String>,
    pub slice: [BorderImageLength; 4],
    pub fill: bool,
    pub width: [BorderImageLength; 4],
    pub outset: [BorderImageLength; 4],
    pub repeat: [u8; 2],
}

impl Default for BorderImageValues {
    fn default() -> BorderImageValues {
        BorderImageValues {
            source: None,
            slice: [BorderImageLength::Percent(100.0); 4],
            fill: false,
            width: [BorderImageLength::Number(1.0); 4],
            outset: [BorderImageLength::Number(0.0); 4],
            repeat: [crate::node::BORDER_IMAGE_STRETCH; 2],
        }
    }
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

/// What a value holds of the page's attributes (CSS Values 5, `attr()` security): an address made of one would let a
/// style sheet send a field's value to its server.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Taint {
    /// Nothing.
    #[default]
    Clean,
    /// An attribute's value, in no function that takes an address.
    Attribute,
    /// An attribute's value in a function that takes an address, or one that has such a function: only a custom property
    /// keeps it, invalid at computed-value time in any other.
    Address,
}

/// A custom property's value.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct CustomValue {
    pub text: Rc<str>,
    pub taint: Taint,
}

impl CustomValue {
    pub fn new(text: &str) -> CustomValue {
        CustomValue { text: text.into(), taint: Taint::Clean }
    }
}

/// What an element declares of them: a value, or None where it made the property invalid (`initial`, or `inherit` of a
/// property its parent does not have).
pub type CustomValues = BTreeMap<Rc<str>, Option<CustomValue>>;

/// The registered custom properties, by name (CSS Properties and Values API 1).
pub type RegisteredNames = Rc<[(Rc<str>, Rc<crate::registered::Registered>)]>;

/// An element's custom properties (`--name: value`): what it declares itself over what it inherits, the inherited ones
/// shared rather than copied. VS Code's workbench declares some 700 `--vscode-*` colours on one element; copied into
/// every element under it that declares one more, and compared value by value at each restyle, they took a third of a
/// click's time.
#[derive(Clone, Debug, Default)]
pub struct CustomProperties {
    /// The element's own declarations.
    own: CustomValues,
    inherited: Option<Rc<CustomProperties>>,
    /// How many layers there are under this one.
    depth: u16,
    /// The same declarations in fewer layers, once a layer was asked for over this one, the deepest a chain goes
    /// (`base`).
    flat: std::cell::OnceCell<Rc<CustomProperties>>,
    /// Of the registered properties, those an element over this layer writes when it does not declare them (`away`).
    away: std::cell::RefCell<Option<(RegisteredNames, Rc<[u32]>)>>,
}

impl Computed {
    /// The kind of query container it is, contained as that one is and no longer as the one before.
    pub(crate) fn set_container(&mut self, kind: u8) {
        let contained = |kind: u8| match kind {
            1 => UiContain::InlineSize,
            2 => UiContain::Size,
            _ => UiContain(0),
        };
        self.style.contain = UiContain(self.style.contain.0 & !contained(self.container_type).0 | contained(kind).0);
        self.container_type = kind;
    }

    /// Whether its text leans: `italic`, or an `oblique` of 14 degrees or more, what Blink slants a face from
    /// (`ItalicThreshold`).
    pub(crate) fn slanted(&self) -> bool {
        match self.font_style.strip_prefix("oblique ") {
            Some(angle) => crate::registered::angle(angle).is_some_and(|degrees| degrees >= 14.0),
            None => self.font_style != "normal",
        }
    }
}

impl CustomProperties {
    /// The names of those the element declares itself.
    pub fn declared(&self) -> impl Iterator<Item = &Rc<str>> {
        self.own.keys()
    }

    /// A property's value as it was declared: the nearest layer that declares it.
    pub fn get(&self, name: &str) -> Option<&str> {
        self.find(name).map(|(v, _)| &*v.text)
    }

    /// `get`, with what the value holds of the attributes.
    pub fn value(&self, name: &str) -> Option<&CustomValue> {
        self.find(name).map(|(v, _)| v)
    }

    /// `get`, with the layer that declares it: the `var()` of the value are that element's (CSS Variables 1 §3: a custom
    /// property inherits as computed, so `:root { --a: var(--b) }` keeps the root's `--b` under an element that
    /// declares its own).
    pub fn find(&self, name: &str) -> Option<(&CustomValue, &CustomProperties)> {
        let mut layer = self;
        loop {
            if let Some(v) = layer.own.get(name) {
                return v.as_ref().map(|v| (v, layer));
            }
            layer = layer.inherited.as_deref()?;
        }
    }

    /// The properties `own` declares over `inherited` (a chain deeper than 16 is folded: `base`).
    pub fn over(inherited: &Rc<CustomProperties>, own: CustomValues) -> CustomProperties {
        if inherited.is_empty() {
            return CustomProperties { own, ..CustomProperties::default() };
        }
        let base = CustomProperties::base(inherited);
        CustomProperties { own, inherited: Some(base.clone()), depth: base.depth + 1, ..CustomProperties::default() }
    }

    /// What a function of the page's own reads (CSS Mixins 1 §4): its own over those of the element that calls it.
    pub(crate) fn in_call(&self, own: CustomValues) -> CustomProperties {
        let caller = CustomProperties { own: self.own.clone(), inherited: self.inherited.clone(), depth: self.depth, ..CustomProperties::default() };
        CustomProperties { own, depth: self.depth + 1, inherited: Some(Rc::new(caller)), ..CustomProperties::default() }
    }

    /// The layer one over `inherited` is put on: itself, or past 16 layers its declarations in fewer, made once and shared
    /// by all that are over it. (Before, each took a copy of its own, which no later restyle knew again: at every frame
    /// that changed speedtest.net's number, a new copy of its hundreds of properties, kept in the table.)
    pub fn base(inherited: &Rc<CustomProperties>) -> &Rc<CustomProperties> {
        if inherited.depth < 16 {
            return inherited;
        }
        inherited.flat.get_or_init(|| Rc::new(inherited.folded()))
    }

    pub fn is_empty(&self) -> bool {
        self.own.is_empty() && self.inherited.is_none()
    }

    /// Whether more than `most` layers are under this one.
    pub(crate) fn is_deep(&self, most: u16) -> bool {
        self.depth > most
    }

    /// The names whose value is another than in `before`, where both are one element's: over the same layer. None where
    /// that is not known.
    pub(crate) fn changed_since(&self, before: &CustomProperties) -> Option<Vec<Rc<str>>> {
        let over = |layer: &CustomProperties| layer.inherited.as_ref().map(Rc::as_ptr);
        if over(self) != over(before) {
            return None;
        }
        let of = |a: &CustomValues, b: &CustomValues| a.iter().filter(|&(k, v)| b.get(k) != Some(v)).map(|(k, _)| k.clone()).collect::<Vec<_>>();
        let mut names = of(&self.own, &before.own);
        names.extend(of(&before.own, &self.own).into_iter().filter(|name| !self.own.contains_key(name)));
        Some(names)
    }

    /// This layer over the one that took the place of one under it (`now`, by the layer it was): itself when none did.
    pub(crate) fn over_another(self: &Rc<Self>, now: &mut std::collections::HashMap<*const CustomProperties, Rc<CustomProperties>>) -> Rc<CustomProperties> {
        if let Some(known) = now.get(&Rc::as_ptr(self)) {
            return known.clone();
        }
        let made = match self.inherited.as_ref().map(|under| (under, under.over_another(now))) {
            Some((under, other)) if !Rc::ptr_eq(under, &other) => Rc::new(CustomProperties::over(&other, self.own.clone())),
            _ => self.clone(),
        };
        now.insert(Rc::as_ptr(self), made.clone());
        made
    }

    /// The layers above its largest one made one, the nearest winning, each value computed where it is declared
    /// (`find`), over that one as it is: a theme's hundreds of properties, on the root, were copied at each chain's fold
    /// for the few that are declared above them.
    fn folded(&self) -> CustomProperties {
        let under: Vec<&Rc<CustomProperties>> = std::iter::successors(self.inherited.as_ref(), |l| l.inherited.as_ref()).collect();
        // (One of the eight lowest: a chain is folded at most every eighth layer.)
        let kept = under.iter().enumerate().rev().take(8).max_by_key(|(_, l)| l.own.len()).map(|(i, l)| (i, Rc::clone(l)));
        let mut own = CustomValues::new();
        let above = kept.as_ref().map_or(under.len(), |(i, _)| *i);
        for layer in under[..above].iter().rev().map(|l| &***l).chain([self]) {
            own.extend(layer.own.iter().map(|(k, v)| (k.clone(), v.as_ref().and_then(|v| crate::compiler::computed_where_declared(v, layer)))));
        }
        let depth = kept.as_ref().map_or(0, |(_, l)| l.depth + 1);
        CustomProperties { own, inherited: kept.map(|(_, l)| l), depth, ..CustomProperties::default() }
    }

    /// Of the registered properties, by their place in `all`, those an element that inherits this layer writes when it
    /// does not declare them: one that does not inherit where this layer does not have its initial value, one that does
    /// where nothing says it. Kept with the layer: a page of Tailwind's registers a hundred, and each element looked for
    /// each of them in every layer above it.
    pub fn away(&self, all: &RegisteredNames) -> Rc<[u32]> {
        if let Some((of, away)) = &*self.away.borrow()
            && Rc::ptr_eq(of, all)
        {
            return away.clone();
        }
        let needed = |(name, r): &(Rc<str>, Rc<crate::registered::Registered>)| {
            let value = self.value(name);
            if r.inherits { value.is_none() } else { value.map(|v| (&*v.text, v.taint)) != r.initial.as_deref().map(|i| (i, Taint::Clean)) }
        };
        let away: Rc<[u32]> = all.iter().enumerate().filter(|(_, r)| needed(r)).map(|(i, _)| i as u32).collect();
        *self.away.borrow_mut() = Some((all.clone(), away.clone()));
        away
    }

    /// The layer's own declarations and the layer it is over (for interning: `Compilation::custom_layer`).
    pub fn own(&self) -> &CustomValues {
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

/// `Computed::self_sides`' bits.
pub const ALIGN_SELF_SIDE: u8 = 1;
pub const JUSTIFY_SELF_SIDE: u8 = 2;
pub const ALIGN_ITEMS_SIDE: u8 = 4;
pub const JUSTIFY_ITEMS_SIDE: u8 = 8;
/// `align-self` or `justify-self` is `anchor-center` (CSS Anchor Positioning 1 §4.1), kept as `center` in the style:
/// centered on the box's default anchor where it has one (`finish::anchor_center`).
pub const ALIGN_ANCHOR_CENTER: u8 = 16;
pub const JUSTIFY_ANCHOR_CENTER: u8 = 32;

/// transform, translate, rotate, scale, transform-origin as computed (folded in finish), the animation-* lists (None:
/// none) and the transition-* lists (None: initial), apart: most elements have none of them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ComputedMotion {
    pub transform: Option<String>,
    pub translate: Option<String>,
    pub rotate: Option<String>,
    pub scale: Option<String>,
    pub transform_origin: Option<String>,
    /// transform-box: content-box or fill-box, its content box.
    pub transform_box_content: bool,
    /// The offset-* properties, once one of them is declared.
    pub offset: Option<Box<crate::compiler::motion_path::ComputedOffset>>,
    /// What the box is to the depth of those it holds, and its back, once one of them is not initial.
    pub depth: Option<Box<ComputedDepth>>,
    /// The scroll-snap-*, scroll-margin and scroll-padding properties, once one of them is not initial.
    pub snap: Option<Box<crate::node::ScrollSnap>>,
    /// Shared by the copies made of an element's values, one for each keyframe of each of its animations.
    pub animations: Option<std::rc::Rc<crate::motion::AnimationLists>>,
    pub transition_properties: Option<Vec<String>>,
    pub transition_durations: Option<Vec<String>>,
    pub transition_easings: Option<Vec<String>>,
    pub transition_delays: Option<Vec<String>>,
    /// Which of them are `allow-discrete`, in the order of the properties (repeated as the others are); None: none is.
    pub transition_discrete: Option<Vec<bool>>,
}

/// perspective, perspective-origin and backface-visibility (CSS Transforms 2).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ComputedDepth {
    /// The eye's distance in pixels, None: none.
    pub perspective: Option<f64>,
    pub origin: Option<String>,
    pub back_hidden: bool,
}

impl ComputedMotion {
    /// Changes its depth, kept only where it says something.
    pub fn with_depth(&mut self, f: impl FnOnce(&mut ComputedDepth)) {
        let mut d = self.depth.take().unwrap_or_default();
        f(&mut d);
        self.depth = (*d != ComputedDepth::default()).then_some(d);
    }
}

/// `Computed::context_reasons`: what makes a box a stacking context that the core does not see (document ABI 45,
/// `LF_UI_PAINT_FLAG_STACKING_CONTEXT`) and that no other computed value keeps. Blink 158's
/// `ComputedStyle::CalculateIsStackingContextWithoutContainment` and `LayoutObject::IsStackingContext`
/// (computed_style.cc, layout_object.h @158.0.8127.100; read, not copied).
pub mod context {
    /// isolation: isolate.
    pub const ISOLATION: u32 = 1;
    /// clip-path other than none, whether it is drawn or reported (url(), shape()).
    pub const CLIP_PATH: u32 = 1 << 1;
    /// perspective other than none.
    pub const PERSPECTIVE: u32 = 1 << 2;
    /// transform-style: preserve-3d (Blink forces a context for it even where it flattens).
    pub const PRESERVE_3D: u32 = 1 << 3;
    /// view-transition-name other than none.
    pub const VIEW_TRANSITION: u32 = 1 << 4;
    /// will-change naming a property that makes one (opacity, transform, filter, isolation...).
    pub const WILL_CHANGE: u32 = 1 << 5;
    /// will-change naming z-index: a context where z-index applies (a positioned box, a flex or grid item).
    pub const WILL_CHANGE_Z_INDEX: u32 = 1 << 6;
    /// contain: layout (content, strict), or paint (paint_contained): on a box eligible for it.
    pub const CONTAIN_LAYOUT: u32 = 1 << 7;
    /// content-visibility other than visible (layout and paint containment): on a box eligible for it.
    pub const CONTENT_VISIBILITY: u32 = 1 << 8;
    /// contain: style (content, strict): no stacking context, a scope of counters and quotations (`contains_style`).
    pub const CONTAIN_STYLE: u32 = 1 << 9;
    /// contain: layout (content, strict) itself: beside the rest of CONTAIN_LAYOUT, no baseline.
    pub const NO_BASELINE: u32 = 1 << 10;
    /// will-change naming a transformation or a filter, contain, or position: the containing block each makes.
    pub const WILL_CHANGE_TRANSFORM: u32 = 1 << 11;
    pub const WILL_CHANGE_FILTER: u32 = 1 << 12;
    pub const WILL_CHANGE_CONTAIN: u32 = 1 << 13;
    pub const WILL_CHANGE_POSITION: u32 = 1 << 14;
    /// content-visibility: hidden, beside CONTENT_VISIBILITY: on a box eligible for it (`finish` takes it off any other),
    /// its contents are skipped: laid out, neither painted nor reached, and it is sized as if it had none.
    pub const CONTENT_HIDDEN: u32 = 1 << 15;
    /// will-change naming a property that has a box's 3D contents flattened (CSS Transforms 2 §4.1's grouping ones).
    pub const WILL_CHANGE_GROUP: u32 = 1 << 16;
    /// will-change naming a transformation that has the box painted from a whole device pixel (`finish::held_by`).
    pub const WILL_CHANGE_SETTLES: u32 = 1 << 17;
    pub const WILL_CHANGE_ALL: u32 = WILL_CHANGE
        | WILL_CHANGE_Z_INDEX
        | WILL_CHANGE_TRANSFORM
        | WILL_CHANGE_FILTER
        | WILL_CHANGE_CONTAIN
        | WILL_CHANGE_POSITION
        | WILL_CHANGE_GROUP
        | WILL_CHANGE_SETTLES;
    /// will-change naming opacity, filter or backdrop-filter: what makes a context of an inline box too, which the other
    /// properties do not apply to (Edge 159).
    pub const WILL_CHANGE_PAINT: u32 = 1 << 18;
}

/// The computed values few elements have, apart (`Computed::rare`): 1.1 KB that each of a page's thousands of styles held
/// at its first values.
#[derive(Clone, Debug, PartialEq)]
pub struct RareComputed {
    pub counter_reset: Option<String>,
    pub counter_increment: Option<String>,
    pub counter_set: Option<String>,
    /// `display` with `list-item` beside an outer or an inner type of its own (`inline list-item`, `flow-root
    /// list-item`): the box is `display`'s, a list item too (`Computed::is_list_item`).
    pub list_item: bool,
    /// The address of the one image its `content` is: an element shows it in place of what it holds.
    pub content_image: Option<String>,
    pub radii: UiCorners,
    pub radii_percent: UiCorners,
    /// The corners' vertical radii (document ABI 45), px and percentages of the border box's height, as written: equal to
    /// the horizontal ones for a circular corner; a corner zero on either axis is zero on both.
    pub radii_y: UiCorners,
    pub radii_y_percent: UiCorners,
    /// The radii that are the least or the most of a percentage and a length, as written (`paint::radius_of`): the four
    /// across from the top left, clockwise, then the four down.
    pub radii_math: Option<Rc<[Option<Rc<str>>; 8]>>,
    /// text-decoration-style the same way (not inherited; None: solid), and the style of the lines its ancestors give.
    pub decoration_style: Option<String>,
    /// `app-region` (not inherited): `node::APP_REGION_DRAG`, `APP_REGION_NO_DRAG` or 0 (none).
    pub app_region: u8,
    /// `scroll-marker-group` (not inherited): 0 none, else `scroll_parts::GROUP_BEFORE` or `GROUP_AFTER`.
    pub scroll_marker_group: u8,
    /// `field-sizing: content` (not inherited): a control as large as what it shows (`compiler::build`, `size_field`).
    pub field_sizing: bool,
    /// Transforms, animations and transitions (none for most elements).
    pub motion: Option<Box<ComputedMotion>>,
    pub scrollbar: Option<CompiledScrollbar>,
    /// contain: paint (or content, strict): its content clipped to its padding box (see finish).
    pub paint_contained: bool,
    /// The reasons for a stacking context the core does not see that nothing else here keeps (document ABI 45,
    /// `CONTEXT_*`; not inherited): isolation, a clip-path of any value, perspective, transform-style: preserve-3d,
    /// view-transition-name, will-change, contain: layout, content-visibility.
    pub context_reasons: u32,
    /// CSS `safe` on `align-items`, `align-self`, `align-content`, `justify-content` (not inherited; `SAFE_*`, document
    /// ABI 48 `LF_UI_ALIGN_SAFE`).
    pub safe: u8,
    /// `flex-line-count` (not inherited; 0 is its initial 1, and 1 is written so; document ABI 48).
    pub flex_line_count: u16,
    /// `initial-letter` (not inherited): its size in 64ths of a line and its sink, None for `normal` (document ABI 48).
    pub initial_letter: Option<(u16, u8)>,
    /// The flexible boxes of 2009 (not inherited), None where nothing of them is set.
    pub legacy_box: Option<Box<LegacyBox>>,
    pub background_url: Option<String>,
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
    pub outline_offset: f64,
    pub outline_color: Option<u32>,
    pub box_shadows: Option<Vec<Shadow>>,
    /// Its filter (not inherited): drawn as a layer through its colour matrix, its opacity() its group opacity.
    pub filter: Option<std::rc::Rc<crate::filter::Filter>>,
    /// Its backdrop-filter (not inherited): what is under its border box drawn through it, under the element.
    pub backdrop_filter: Option<std::rc::Rc<crate::filter::Filter>>,
    /// Its mix-blend-mode (not inherited): 0 normal, else the bundle's BLEND byte (1 multiply … 15 luminosity).
    pub mix_blend: u8,
    /// What `display` makes of the box in ruby layout: 0, or `compiler::ruby`'s CONTAINER or TEXT.
    pub ruby: u8,
    /// Whether its children are in a ruby's lines, where a box is an inline one (`compiler::finish`).
    pub ruby_inside: bool,
    /// Whether an override sets its letters left to right whatever they are (`compiler::finish`): the right-to-left ones
    /// join the other way round.
    pub left_to_right_over: bool,
    /// unicode-bidi (not inherited): its `text_flags` bits 4 to 6, sent on an inline box (document ABI 41).
    pub unicode_bidi: UiTextFlags,
    /// Multi-column layout (document ABI 44), none of it inherited: `column-count` (0 auto, at most 65535),
    /// `column-width` in px (0 auto), the `LF_UI_MULTICOL_*` bits its properties set (`column-fill`, `column-span`,
    /// `break-*`, `column-wrap`), the rule's width (medium, 3 px, at first), style (`LF_UI_RULE_*`) and colour (None:
    /// currentcolor); `column-height` in px (0 auto).
    pub column_count: u32,
    pub column_width: f64,
    pub column_height: f64,
    pub multicol_flags: u32,
    pub column_rule_width: f64,
    pub column_rule_style: u32,
    pub column_rule_color: Option<u32>,
    /// Another clip-path shape than one that leaves nothing (not inherited): drawn as a layer through its coverage.
    pub clip_path: Option<std::rc::Rc<crate::clip_path::ClipPath>>,
    /// `object-view-box` (not inherited): its rectangle as an inset; None for none.
    pub object_view_box: Option<std::rc::Rc<crate::clip_path::ClipPath>>,
    /// `shape-outside` (None: none), `shape-margin` and `shape-image-threshold`.
    pub shape_outside: Option<std::rc::Rc<crate::clip_path::ShapeOutside>>,
    pub shape_margin: crate::clip_path::ClipLength,
    pub shape_threshold: f32,
    /// A border-shape of one shape (not inherited): its background, border and content drawn through it (CSS Borders 4 §7).
    pub border_shape: Option<std::rc::Rc<crate::clip_path::BorderShape>>,
    /// Whether something says of the rules in its gaps (`gap_rules`).
    pub gap_rules: bool,
    /// corner-shape (not inherited): each corner's superellipse parameter K, top-left first, clockwise (CSS Borders 4
    /// §6; 1 is round, the initial value).
    pub corner_shape: [f64; 4],
    /// container-type (not inherited, CSS Conditional 5 §2): 0 normal, 1 inline-size, 2 size.
    pub container_type: u8,
    /// Its anchor positioning (`anchor-name`, `position-anchor`, insets and sizes read from an anchor); not inherited.
    pub anchor: Option<Rc<crate::anchor::AnchorSpec>>,
    /// container-name (not inherited): its names, None for none.
    pub container_names: Option<Rc<[String]>>,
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
    /// `align-self` (`ALIGN_SELF_SIDE`) or `justify-self` (`JUSTIFY_SELF_SIDE`) is self-start or self-end: the box's own
    /// side, not its container's. The same of its `align-items` and `justify-items` (`ALIGN_ITEMS_SIDE`,
    /// `JUSTIFY_ITEMS_SIDE`): each item's own side. Or `align-self` or `justify-self` is `anchor-center`
    /// (`ALIGN_ANCHOR_CENTER`, `JUSTIFY_ANCHOR_CENTER`).
    pub self_sides: u8,
    pub clip_empty: bool,
    /// clip: rect() of some area, as the clip-path rect() of its edges (not inherited): drawn on an absolutely
    /// positioned box (`positioned_clip`).
    pub clip_rect: Option<std::rc::Rc<crate::clip_path::ClipPath>>,
    /// A clip-path that leaves nothing of the box (inset(50%), the visually hidden pattern; a polygon of no area).
    pub clip_path_empty: bool,
    /// mask-image's layers as written (commas between them), and each other mask property's list (not inherited; None:
    /// none, initial).
    pub mask_image: Option<String>,
    pub mask_size: Option<String>,
    pub mask_position: Option<String>,
    pub mask_repeat: Option<String>,
    pub mask_origin: Option<String>,
    pub mask_clip: Option<String>,
    pub mask_composite: Option<String>,
    /// `mask-mode`, when a layer of it is of its light.
    pub mask_mode: Option<String>,
    /// border-image's five values (not inherited; None: all initial).
    pub border_image: Option<Rc<BorderImageValues>>,
}

/// The flexible boxes of CSS's draft of 2009, as Chromium still lays them out (`Computed::legacy_box`): `-webkit-box-*`
/// and `-webkit-line-clamp`, read by a `display: -webkit-box` and its children alone.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LegacyBox {
    /// `display: -webkit-box` (false) or `-webkit-inline-box` (true).
    pub display: Option<bool>,
    pub vertical: bool,
    pub reverse: bool,
    pub pack: crate::ui::UiJustifyContent,
    pub align: crate::ui::UiAlign,
    pub flex: f64,
    pub group: i32,
    pub line_clamp: u32,
}

impl Default for LegacyBox {
    fn default() -> LegacyBox {
        LegacyBox {
            display: None,
            vertical: false,
            reverse: false,
            pack: crate::ui::UiJustifyContent::FlexStart,
            align: crate::ui::UiAlign::Stretch,
            flex: 0.0,
            group: 1,
            line_clamp: 0,
        }
    }
}

impl LegacyBox {
    /// Whether it is not a flexible box but a block whose lines stop after the `line_clamp`th (document ABI 32).
    pub fn clamps(&self) -> bool {
        self.display.is_some() && self.vertical && self.line_clamp > 0
    }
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
    /// `scrollbar-gutter`, as the overflow word has it (`lot48::OVERFLOW_GUTTER_STABLE`, `OVERFLOW_GUTTER_BOTH_EDGES`).
    pub scrollbar_gutter: u32,
    pub logical: i32,
    // Inherited.
    /// The effective zoom (CSS Viewport 1 §5, inherited): the product of the element's zoom and its ancestors'. The
    /// lengths here are computed in its multiples, as Chromium computes them (in a float, as Chromium keeps it).
    pub zoom: f32,
    pub font_size: f64,
    /// How the font size was given (a keyword 1 to 8, else absolute or relative), inherited with it.
    pub font_size_keyword: i32,
    pub font_size_absolute: bool,
    /// MathML Core §4 (inherited): math-depth (a script level), math-style compact (else normal: display style),
    /// math-shift compact (cramped superscripts).
    pub math_depth: i32,
    pub math_compact: bool,
    pub math_shift_compact: bool,
    /// The `anchor-scope`s it is in, its own last (`AnchorSpec::in_scopes`).
    pub anchor_scopes: Option<Rc<Vec<crate::anchor::AnchorScope>>>,
    /// The display of the element whose box this one's is laid out in: its parent's, past display: contents.
    pub parent_display: Option<Atom>,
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
    /// The direction of the table this box would be a row, row group, column or column group of: the nearest box's
    /// above that is none of them (the table's, or an anonymous table's parent's). Not a CSS property.
    pub table_direction: Atom,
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
    /// `text-decoration-inset` as written, of the lines it draws; None for none.
    pub decoration_inset: Option<Box<str>>,
    /// The style of the lines its ancestors give its text (`decoration_style`).
    pub decoration_inherited_style: Option<String>,
    pub opacity: f64,
    /// What a parent's opacity was before its group took it (`as_parent_computed`): only `opacity: inherit` asks.
    pub group_took: f64,
    pub inherited_opacity: f64,
    pub visible: bool,
    /// `pointer-events: none` (inherited): never the target of the pointer.
    pub pointer_none: bool,
    /// Under the `inert` attribute (inherited, but by a modal dialog): out of the pointer's, the selection's and Tab's reach.
    pub inert: bool,
    /// Under a box whose contents are skipped (`content-visibility: hidden`; inherited): never visible.
    pub skipped: bool,
    /// In a box cut to nothing (`cut_away`; inherited): the pointer finds nothing of it either.
    pub in_cut_away: bool,
    pub list_markers: bool,
    /// list-style-type (a counter style's name, or a quoted string) and list-style-position: inside (inherited).
    pub list_style_type: Atom,
    pub list_inside: bool,
    pub background_image: bool,
    pub scrollbar_thumb: Option<u32>,
    pub scrollbar_track: Option<u32>,
    pub z_index: Option<i32>,
    pub selectable: bool,
    pub cursor: Option<Cursor>,
    pub selection_background: Option<u32>,
    pub selection_text: Option<u32>,
    pub is_fixed: bool,
    /// orphans and widows (inherited; 0 is their initial 2): the fewest lines of a block a column break leaves before
    /// and after it (document ABI 45).
    pub orphans: u16,
    pub widows: u16,
    /// text-box-trim (its two bits) and text-box-edge (the others, inherited): `LF_UI_TEXT_BOX_*`, a byte lower.
    pub text_box: u8,
    /// `visibility: collapse` (inherited, with `visible` false): a table track takes no room (document ABI 48,
    /// `LF_UI_TABLE_TRACK_COLLAPSED`); on any other box it is `hidden`.
    pub collapsed: bool,
    pub background_size: Atom,
    pub background_position: Atom,
    pub background_repeat: Atom,
    pub appearance: Atom,
    pub outline_style: Atom,
    pub outline_width: f64,
    /// object-fit and object-position (CSS Images 3 §5.5, §5.6): a replaced element's picture in its content box.
    pub object_fit: Atom,
    pub object_position: Atom,
    /// text-shadow (inherited): its shadows, a None colour its text's (currentcolor); None for none.
    pub text_shadows: Option<std::rc::Rc<Vec<Shadow>>>,
    /// text-overflow: ellipsis (not inherited).
    pub text_overflow_ellipsis: bool,
    /// `column-gap: normal` (or none given): 1em in a multi-column container (Chromium), the core's normal elsewhere.
    pub column_gap_normal: bool,
    /// color-scheme (inherited, CSS Color Adjust 1 §2): bit 1 light, 2 dark, 4 only; 0 normal.
    pub color_scheme: u8,
    /// `color` is CanvasText, its initial value (inherited with it): resolved against the root's used colour scheme, black
    /// for light and white for dark, as Chromium's; false once a rule gives a colour.
    pub color_canvas_text: bool,
    /// What moves the colour it inherits, inherited with it: the transition of its parent's, or the one that moves that one. None
    /// once a rule gives a colour of its own, which changes at once.
    pub color_moves: Option<Rc<crate::motion::TransitionSpec>>,
    /// Which of its colours are not of the old notations (`wide`): what moves them mixes them in Oklab.
    pub wide: u8,
    pub border_style_top: Atom,
    pub border_style_right: Atom,
    pub border_style_bottom: Atom,
    pub border_style_left: Atom,
    // Tables (inherited).
    pub border_collapse: bool,
    pub border_spacing_x: f64,
    pub border_spacing_y: f64,
    pub caption_bottom: bool,
    pub caret_color: Option<u32>,
    /// None for auto, Some(None) for currentColor, otherwise the specified RGBA.
    pub accent_color: Option<Option<u32>>,
    /// list-style-image's address as the page wrote it (inherited; None: none).
    pub list_style_image: Option<String>,
    /// -webkit-text-fill-color (inherited; None: the text's colour).
    pub text_fill_color: Option<u32>,
    /// Inside an element whose background is clipped to its text (background-clip: text, its own or an ancestor's): its
    /// transparent text still goes to the core, which paints no transparent text, as the mask.
    pub in_text_clip: bool,
    /// It takes values of its parent's by name that are not inherited (`padding: inherit`, `Compilation::taken`).
    pub takes: bool,
    /// What few elements have (`RareComputed`; read as the style's own members).
    pub rare: Apart<RareComputed>,
}

pub const LOGICAL_JUSTIFY: i32 = 1;
pub const LOGICAL_ITEMS: i32 = 2;
pub const LOGICAL_SELF: i32 = 4;
pub const LOGICAL_CONTENT: i32 = 8;
/// The page gives `aspect-ratio`, `auto` even: not its attributes' (`hinted_ratio`).
pub const RATIO_GIVEN: i32 = 16;

/// `Computed::safe` bits: which alignment has CSS `safe`.
pub const SAFE_ITEMS: u8 = 1;
pub const SAFE_SELF: u8 = 2;
pub const SAFE_CONTENT: u8 = 4;
pub const SAFE_JUSTIFY: u8 = 8;
/// `align-self` has CSS `unsafe`, written.
pub const UNSAFE_SELF: u8 = 16;
/// So has `align-content`.
pub const UNSAFE_CONTENT: u8 = 32;

impl RareComputed {
    /// CSS's initial values.
    pub const NONE: RareComputed = {
        const NO_CORNERS: UiCorners = UiCorners { top_left: 0.0, top_right: 0.0, bottom_right: 0.0, bottom_left: 0.0 };
        const AUTO_LINE: GridLine = GridLine { kind: UiGridLineKind::Auto, integer: 0, name: None };
        RareComputed {
            counter_reset: None,
            counter_increment: None,
            counter_set: None,
            list_item: false,
            content_image: None,
            radii: NO_CORNERS,
            radii_percent: NO_CORNERS,
            radii_y: NO_CORNERS,
            radii_y_percent: NO_CORNERS,
            radii_math: None,
            decoration_style: None,
            app_region: 0,
            scroll_marker_group: 0,
            field_sizing: false,
            motion: None,
            scrollbar: None,
            paint_contained: false,
            context_reasons: 0,
            safe: 0,
            flex_line_count: 0,
            initial_letter: None,
            legacy_box: None,
            background_url: None,
            background_layers: None,
            background_sizes: None,
            background_positions: None,
            background_repeats: None,
            background_origins: None,
            background_clips: None,
            background_clip: None,
            outline_offset: 0.0,
            outline_color: None,
            box_shadows: None,
            filter: None,
            backdrop_filter: None,
            mix_blend: 0,
            ruby: 0,
            ruby_inside: false,
            left_to_right_over: false,
            unicode_bidi: UiTextFlags::None,
            column_count: 0,
            column_width: 0.0,
            column_height: 0.0,
            multicol_flags: 0,
            column_rule_width: 3.0,
            column_rule_style: 0,
            column_rule_color: None,
            clip_path: None,
            shape_outside: None,
            shape_margin: crate::clip_path::ClipLength::new(0.0, 0.0),
            shape_threshold: 0.0,
            object_view_box: None,
            border_shape: None,
            gap_rules: false,
            corner_shape: [1.0; 4],
            container_type: 0,
            anchor: None,
            container_names: None,
            grid_columns: None,
            grid_rows: None,
            grid_areas: None,
            grid_auto_columns: None,
            grid_auto_rows: None,
            grid_flow: UiGridFlow::Row,
            grid_row_start: AUTO_LINE,
            grid_row_end: AUTO_LINE,
            grid_column_start: AUTO_LINE,
            grid_column_end: AUTO_LINE,
            justify_keyword: None,
            justify_items_side: None,
            justify_self_side: None,
            self_sides: 0,
            clip_empty: false,
            clip_rect: None,
            clip_path_empty: false,
            mask_image: None,
            mask_size: None,
            mask_position: None,
            mask_repeat: None,
            mask_origin: None,
            mask_clip: None,
            mask_composite: None,
            mask_mode: None,
            border_image: None,
        }
    };
}

impl OrNone for RareComputed {
    fn none() -> &'static RareComputed {
        // SAFETY: every member is empty, a number or a flag.
        static NONE: Always<RareComputed> = unsafe { Always::new(RareComputed::NONE) };
        NONE.get()
    }
}

impl std::ops::Deref for Computed {
    type Target = RareComputed;
    fn deref(&self) -> &RareComputed {
        self.rare.get()
    }
}

impl std::ops::DerefMut for Computed {
    fn deref_mut(&mut self) -> &mut RareComputed {
        self.rare.get_mut()
    }
}

/// The inherited text properties kept as written (`text_other`) whose length in px Chromium scales (not tab-size's).
const ZOOMED_TEXT: [&str; 4] = ["word-spacing", "text-indent", "text-underline-offset", "text-decoration-thickness"];

impl Computed {
    /// Its letter spacing in pixels, the part given in percent of its own font size (CSS Text 4 §8.2: a percentage is
    /// inherited as one).
    pub fn letter_spacing(&self) -> f64 {
        let share = self.text_other.get("letter-spacing").and_then(|share| share.parse::<f64>().ok());
        self.letter_spacing + share.map_or(0.0, |share| share / 100.0 * self.font_size)
    }

    /// Its inherited lengths times `r`: what an element inherits from a parent of another zoom, in its own (CSS
    /// Viewport 1 §5; Chromium scales them so: a 12px line height inherited under zoom: 2 is 24px).
    pub fn rezoom_inherited(&mut self, r: f64) {
        self.font_size *= r;
        if self.line_height_kind == LineHeightKind::Length {
            self.line_height *= r;
        }
        self.letter_spacing *= r;
        (self.border_spacing_x, self.border_spacing_y) = (self.border_spacing_x * r, self.border_spacing_y * r);
        if let Some(shadows) = self.text_shadows.as_mut() {
            for s in Rc::make_mut(shadows) {
                (s.x, s.y, s.blur, s.spread) = (s.x * r, s.y * r, s.blur * r, s.spread * r);
            }
        }
        if ZOOMED_TEXT.iter().any(|n| self.text_other.contains_key(*n)) {
            let other = Rc::make_mut(&mut self.text_other);
            for name in ZOOMED_TEXT {
                if let Some(v) = other.get_mut(name) {
                    *v = crate::values::scale_px(v, r);
                }
            }
        }
    }

    /// Whether its box is a list item's (`list-item` alone, or beside an outer or inner display type).
    pub fn is_list_item(&self) -> bool {
        self.display == "list-item" || self.list_item
    }

    /// Whether its marker is inside its lines: an inline box has no outside (CSS Lists 3 §3.1).
    pub fn marker_inside(&self) -> bool {
        self.list_inside || self.list_item && self.display == "inline"
    }

    /// The initial values of an element of that zoom: its lengths in it (medium font and border widths).
    pub fn initial_in(zoom: f32) -> Computed {
        let mut c = Computed::initial();
        if zoom != 1.0 {
            let z = zoom as f64;
            c.font_size *= z;
            (c.border_left, c.border_top, c.border_right, c.border_bottom, c.outline_width) = (3.0 * z, 3.0 * z, 3.0 * z, 3.0 * z, 3.0 * z);
        }
        c
    }

    /// All its lengths in a box's geometry times `r`: what `inherit` copies to a child of another zoom (the column gap
    /// too, not the row gap nor `shape-outside`, which Chromium 152 copies as they are: WPT css-viewport `zoom/column-gap`,
    /// `zoom/row-gap`, `zoom/shape-outside-inset`).
    pub fn rezoomed(&self, r: f64) -> Computed {
        use crate::ui::{UiLength, UiLengthUnit};
        let mut c = self.clone();
        c.rezoom_inherited(r);
        let scale = |l: &mut UiLength| {
            if l.unit == UiLengthUnit::Points {
                l.value *= r;
            }
        };
        let s = &mut *c.style;
        for l in [&mut s.basis, &mut s.width, &mut s.height, &mut s.min_width, &mut s.min_height, &mut s.max_width, &mut s.max_height, &mut s.column_gap] {
            scale(l);
        }
        for e in [&mut s.padding, &mut s.margin, &mut s.inset] {
            for l in [&mut e.left, &mut e.top, &mut e.right, &mut e.bottom] {
                scale(l);
            }
        }
        (c.border_left, c.border_top, c.border_right, c.border_bottom) = (c.border_left * r, c.border_top * r, c.border_right * r, c.border_bottom * r);
        c.outline_width *= r;
        if c.column_width > 0.0 {
            c.column_width *= r;
        }
        if c.column_height > 0.0 {
            c.column_height *= r;
        }
        c.shape_margin.px *= r;
        if c.motion.as_ref().is_some_and(|m| m.snap.is_some()) {
            c.with_motion(|m| {
                if let Some(snap) = m.snap.as_deref_mut() {
                    snap.margin = snap.margin.map(|v| v * r);
                    snap.padding.iter_mut().for_each(|p| p[0] *= r);
                }
            });
        }
        if let Some(outside) = &c.shape_outside
            && let Some(shape) = &outside.shape
        {
            c.shape_outside = Some(Rc::new(crate::clip_path::ShapeOutside { within: outside.within, shape: Some(shape.scaled(r)), image: None }));
        }
        if let Some(clip) = &c.clip_path {
            c.clip_path = Some(Rc::new(clip.scaled(r)));
        }
        c
    }

    /// Its values with their lengths out of its zoom (CSS Viewport 1 §5), as `getComputedStyle` tells them.
    pub fn unzoomed(&self) -> Computed {
        use crate::values::scale_px;
        let r = 1.0 / f64::from(self.zoom);
        let mut c = Computed { zoom: 1.0, ..self.rezoomed(r) };
        // (What no child inherits, and `rezoomed` leaves as it is.)
        if c.style.row_gap.unit == crate::ui::UiLengthUnit::Points {
            c.style.row_gap.value *= r;
        }
        c.style.vertical_align_value *= if c.style.vertical_align == crate::ui::UiVerticalAlign::Length { r } else { 1.0 };
        let rare: &mut RareComputed = &mut c;
        for corners in [&mut rare.radii, &mut rare.radii_y] {
            for corner in [&mut corners.top_left, &mut corners.top_right, &mut corners.bottom_right, &mut corners.bottom_left] {
                *corner *= r;
            }
        }
        rare.outline_offset *= r;
        for s in rare.box_shadows.iter_mut().flatten() {
            (s.x, s.y, s.blur, s.spread) = (s.x * r, s.y * r, s.blur * r, s.spread * r);
        }
        for list in [&mut rare.background_sizes, &mut rare.background_positions] {
            list.iter_mut().flatten().for_each(|v| *v = scale_px(v, r));
        }
        for v in [&mut rare.mask_size, &mut rare.mask_position].into_iter().flatten() {
            *v = scale_px(v, r);
        }
        c.background_size = scale_px(&c.background_size, r).into();
        c.background_position = scale_px(&c.background_position, r).into();
        c.object_position = scale_px(&c.object_position, r).into();
        if c.motion.is_some() {
            c.with_motion(|m| {
                for v in [&mut m.translate, &mut m.transform_origin].into_iter().flatten() {
                    *v = scale_px(v, r);
                }
                if let Some(v) = &mut m.transform {
                    *v = crate::compiler::transform::zoomed(&scale_px(v, r), r);
                }
            });
        }
        c
    }

    /// The element's opacity with its ancestors'.
    pub fn group_opacity(&self) -> f64 {
        if self.cut_away() { 0.0 } else { self.opacity * self.inherited_opacity }
    }

    /// Whether a clip leaves nothing of the element, its own or that of a box it is in. Unlike an opacity of 0, a clip
    /// takes it from the pointer as well (CSS Masking 1 §4: google.com's « skip to the content » link, 110 pixels wide
    /// and cut to nothing, lay over the button that opens its side panel).
    pub fn cut_away(&self) -> bool {
        self.in_cut_away || self.clipped_away() || self.clip_path_empty
    }

    /// Whether the pointer finds nothing of the element itself.
    pub fn out_of_reach(&self) -> bool {
        self.pointer_none || self.out_of_reach_whole()
    }

    /// Whether it finds nothing of what an svg draws either, whatever `pointer-events` that has.
    pub fn out_of_reach_whole(&self) -> bool {
        self.inert || !self.visible || self.cut_away()
    }

    /// Whether what it holds, its own text and its picture too, is skipped (`content-visibility: hidden`).
    pub fn skips_contents(&self) -> bool {
        self.context_reasons & context::CONTENT_HIDDEN != 0
    }

    /// The lines (under, over, through) this element draws on the text in it: those its `text-decoration` names, none
    /// for a `display: contents` element, which has no box to draw them (Edge 159; those around it go on through it).
    pub fn own_lines(&self) -> [bool; 3] {
        if self.display == "contents" { [false; 3] } else { [self.underline_own, self.overline_own, self.line_through_own] }
    }

    /// The colour of the lines it draws: its `text-decoration-color`, else its text's, or its stroke's where it has one.
    pub fn line_rgba(&self) -> u32 {
        self.decoration_color.or_else(|| crate::compiler::text_stroke_color(self)).unwrap_or(self.color)
    }

    /// The lines on its text: its own, and those of the boxes around it.
    pub fn text_lines(&self) -> [bool; 3] {
        let [under, over, through] = self.own_lines();
        [under || self.underline_inherited, over || self.overline_inherited, through || self.line_through_inherited]
    }

    /// Whether what it holds itself is seen: its text, its picture.
    pub fn shows_contents(&self) -> bool {
        self.visible && !self.skips_contents()
    }

    /// clip: rect() of no area on an absolutely positioned box (CSS 2 §11.1.2; Bootstrap's visually hidden text).
    pub fn clipped_away(&self) -> bool {
        self.clip_empty && (self.position == "absolute" || self.position == "fixed")
    }

    /// clip: rect() of some area on an absolutely positioned box, as the clip-path it draws and hits as (CSS 2 §11.1.2;
    /// CSS Masking 1 §6.1: it applies to absolutely positioned boxes only); a clip-path of the box's own is what is drawn.
    pub fn positioned_clip(&self) -> Option<&crate::clip_path::ClipPath> {
        self.clip_rect.as_deref().filter(|_| self.position == "absolute" || self.position == "fixed")
    }

    pub fn has(&self, flag: i32) -> bool {
        self.logical & flag != 0
    }

    pub fn set_logical(&mut self, flag: i32, on: bool) {
        self.logical = if on { self.logical | flag } else { self.logical & !flag };
    }

    /// One of `self_sides`' bits.
    pub fn set_side(&mut self, side: u8, on: bool) {
        self.self_sides = if on { self.self_sides | side } else { self.self_sides & !side };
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
            scrollbar_gutter: 0,
            logical: 0,
            zoom: 1.0,
            font_size: 16.0,
            font_size_keyword: 4,
            font_size_absolute: false,
            math_depth: 0,
            math_compact: false,
            math_shift_compact: false,
            anchor_scopes: None,
            parent_display: None,
            line_height: 0.0,
            line_height_kind: LineHeightKind::Normal,
            font_family: "times new roman".into(),
            lang: None,
            font_weight: 400,
            font_style: "normal".into(),
            letter_spacing: 0.0,
            text_align: "start".into(),
            direction: "ltr".into(),
            table_direction: "ltr".into(),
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
            underline_own: false,
            underline_inherited: false,
            overline_own: false,
            overline_inherited: false,
            line_through_own: false,
            line_through_inherited: false,
            decoration_color: None,
            decoration_inherited_rgba: 0,
            decoration_inset: None,
            decoration_inherited_style: None,
            opacity: 1.0,
            group_took: 1.0,
            inherited_opacity: 1.0,
            visible: true,
            pointer_none: false,
            inert: false,
            skipped: false,
            in_cut_away: false,
            list_markers: true,
            list_style_type: "disc".into(),
            list_inside: false,
            background_image: false,
            scrollbar_thumb: None,
            scrollbar_track: None,
            z_index: None,
            selectable: true,
            cursor: None,
            selection_background: None,
            selection_text: None,
            is_fixed: false,
            orphans: 0,
            text_box: 0,
            widows: 0,
            collapsed: false,
            background_size: "auto".into(),
            background_position: "0% 0%".into(),
            background_repeat: "repeat".into(),
            appearance: "none".into(),
            outline_style: "none".into(),
            outline_width: 3.0,
            object_fit: "fill".into(),
            object_position: "50% 50%".into(),
            text_shadows: None,
            border_style_top: "none".into(),
            border_style_right: "none".into(),
            border_style_bottom: "none".into(),
            border_style_left: "none".into(),
            border_collapse: false,
            border_spacing_x: 0.0,
            border_spacing_y: 0.0,
            caption_bottom: false,
            caret_color: None,
            accent_color: None,
            color_scheme: 0,
            color_canvas_text: true,
            color_moves: None,
            wide: 0,
            text_overflow_ellipsis: false,
            column_gap_normal: true,
            list_style_image: None,
            text_fill_color: None,
            in_text_clip: false,
            takes: false,
            rare: Apart::default(),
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
    /// The transition that moves its colour: its own, or its parent's where it inherits it.
    pub fn color_moved_by(&self) -> Option<Rc<crate::motion::TransitionSpec>> {
        let timed = self.motion.as_deref().filter(|m| m.transition_durations.is_some() || m.transition_delays.is_some());
        let own = timed.and_then(|m| {
            let lists = [&m.transition_properties, &m.transition_durations, &m.transition_easings, &m.transition_delays].map(Option::as_deref);
            crate::motion::TransitionSpec::of(lists[0], lists[1], lists[2], lists[3])?.into_iter().rev().find(|s| s.covers("color"))
        });
        own.map(Rc::new).or_else(|| self.color_moves.clone())
    }

    pub fn inherit(parent: &Computed) -> Computed {
        let mut c = Computed::initial();
        c.zoom = parent.zoom;
        c.font_size = parent.font_size;
        c.font_size_keyword = parent.font_size_keyword;
        c.font_size_absolute = parent.font_size_absolute;
        c.anchor_scopes.clone_from(&parent.anchor_scopes);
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
        c.table_direction = parent.table_direction.clone();
        c.writing_mode = parent.writing_mode.clone();
        c.color_scheme = parent.color_scheme;
        c.white_space = parent.white_space.clone();
        c.text_other = parent.text_other.clone();
        c.custom = parent.custom.clone();
        c.color = parent.color;
        c.color_canvas_text = parent.color_canvas_text;
        c.color_moves = parent.color_moved_by();
        c.wide = parent.wide & wide::TEXT;
        c.visible = parent.visible;
        c.collapsed = parent.collapsed;
        c.pointer_none = parent.pointer_none;
        c.inert = parent.inert;
        c.skipped = parent.skipped || parent.skips_contents();
        c.visible &= !c.skipped;
        c.in_cut_away = parent.cut_away();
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
        let own = parent.own_lines();
        c.underline_inherited = parent.underline_inherited || own[0];
        c.overline_inherited = parent.overline_inherited || own[1];
        c.line_through_inherited = parent.line_through_inherited || own[2];
        c.text_shadows = parent.text_shadows.clone();
        c.decoration_inherited_rgba = if own != [false; 3] {
            parent.line_rgba()
        } else {
            parent.decoration_inherited_rgba
        };
        c.decoration_inherited_style = if own != [false; 3] {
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
        c.text_box = parent.text_box & !text_box::TRIM;
        c
    }
}

#[cfg(test)]
mod split_tests {
    use super::*;

    /// What few elements have takes no room in the others, and a style given back its first values is as one never given
    /// others.
    #[test]
    fn a_plain_style_holds_nothing_apart() {
        let size = (std::mem::size_of::<Computed>(), std::mem::size_of::<RareComputed>());
        assert!(size.0 <= 1000, "{size:?}");
        let mut c = Computed::inherit(&Computed::initial());
        assert!(!c.rare.is_apart() && c.column_rule_width == 3.0 && c.corner_shape == [1.0; 4]);
        let plain = c.clone();
        c.mix_blend = 3;
        assert!(c != plain && c.rare.is_apart());
        c.mix_blend = 0;
        assert!(c == plain);
        c.rare.tidy();
        assert!(!c.rare.is_apart());
    }
}

#[cfg(test)]
mod custom_tests {
    use super::*;

    fn own(n: usize) -> CustomValues {
        let value = CustomValue::new(&n.to_string());
        BTreeMap::from([(format!("--n{n}").into(), Some(value.clone())), ("--last".into(), Some(value))])
    }

    /// Past 16 layers, those over one layer share its declarations in fewer, and every property is still found.
    #[test]
    fn a_deep_chain_is_folded_once() {
        let mut top = Rc::new(CustomProperties::default());
        for n in 0..40 {
            top = Rc::new(CustomProperties::over(&top, own(n)));
            assert!(top.depth <= 16);
        }
        assert!((0..40).all(|n| top.get(&format!("--n{n}")) == Some(&*n.to_string())));
        assert_eq!(top.get("--last"), Some("39"));
        while top.depth < 16 {
            top = Rc::new(CustomProperties::over(&top, own(50)));
        }
        let (a, b) = (CustomProperties::over(&top, own(51)), CustomProperties::over(&top, own(52)));
        assert!(Rc::ptr_eq(a.inherited().unwrap(), b.inherited().unwrap()));
        assert!(a.depth <= 9 && a.get("--n0") == Some("0") && a.get("--last") == Some("51"));
        assert!(CustomProperties::over(&top, own(51)) == a && a != b);
    }

    /// The largest layer, a theme's, is not copied: the chain is folded over it, each value read where it is declared.
    #[test]
    fn a_deep_chain_is_folded_over_its_largest_layer() {
        let theme: CustomValues = (0..300).map(|n| (format!("--t{n}").into(), Some(CustomValue::new("theme")))).collect();
        let root = Rc::new(CustomProperties::over(&Rc::new(CustomProperties::over(&Rc::default(), own(0))), theme));
        let reads = CustomValues::from([("--t1".into(), Some(CustomValue::new("mine"))), ("--reads".into(), Some(CustomValue::new("var(--t1) var(--t2)")))]);
        let mut top = Rc::new(CustomProperties::over(&root, reads));
        for n in 1..40 {
            let mut layer = own(n);
            layer.insert("--t1".into(), Some(CustomValue::new("later")));
            layer.insert("--gone".into(), None);
            top = Rc::new(CustomProperties::over(&top, layer));
        }
        assert!(std::iter::successors(Some(&top), |l| l.inherited()).any(|l| Rc::ptr_eq(l, &root)));
        let read = |name| top.find(name).map(|(v, layer)| crate::compiler::computed_where_declared(v, layer).unwrap().text.to_string());
        assert_eq!(read("--reads").as_deref(), Some("mine theme"));
        assert_eq!((top.get("--t1"), top.get("--t299"), top.get("--n0"), top.get("--n39"), top.get("--gone")), (Some("later"), Some("theme"), Some("0"), Some("39"), None));
    }

    /// The registered properties an element writes over a layer: those of another value than their first that do not
    /// inherit, those that do and have none.
    #[test]
    fn a_layer_knows_the_registered_properties_it_is_away_from() {
        let registered = |name: &str, inherits: bool, initial: &str| {
            let pairs = [("syntax", "\"*\""), ("inherits", if inherits { "true" } else { "false" }), ("initial-value", initial)];
            let pairs: Vec<(String, String)> = pairs.iter().map(|(p, v)| (p.to_string(), v.to_string())).collect();
            let (name, r) = crate::registered::register(name, &pairs).unwrap();
            (Rc::<str>::from(name), Rc::new(r))
        };
        let all: RegisteredNames = [registered("--a", false, "0"), registered("--b", false, "0"), registered("--c", true, "0")].into();
        let root = Rc::new(CustomProperties::default());
        assert_eq!(*root.away(&all), [0, 1, 2]);
        let layer = |a: &str| CustomValues::from([("--a".into(), Some(CustomValue::new(a))), ("--b".into(), Some(CustomValue::new("0"))), ("--c".into(), Some(CustomValue::new("7")))]);
        let (away, at_first) = (CustomProperties::over(&root, layer("1")), CustomProperties::over(&root, layer("0")));
        assert_eq!((&*away.away(&all), &*at_first.away(&all)), (&[0][..], &[][..]));
        assert!(Rc::ptr_eq(&away.away(&all), &away.away(&all)));
        let fewer: RegisteredNames = [registered("--c", true, "0")].into();
        assert!(away.away(&fewer).is_empty(), "asked again for other properties");
    }
}

/// [`Computed::text_box`]'s bits.
pub mod text_box {
    pub const TRIM: u8 = 3;
    pub const TRIM_START: u8 = 1;
    pub const TRIM_END: u8 = 2;
    pub const EDGE: u8 = 28;
    pub const CAP: u8 = 4;
    pub const EX: u8 = 8;
    pub const ALPHABETIC: u8 = 16;
}

impl Computed {
    /// Which colours a declaration (lower case) gives in the new notations (`Computed::wide`).
    pub(crate) fn gives_wide(&mut self, parent: &Computed, property: &str, value: &str) {
        // (Asked of each declaration painted.)
        let bits = if matches!(property.as_bytes().first(), Some(b'c' | b'b')) { wide::of(property) } else { 0 };
        if bits == 0 {
            return;
        }
        let inherits = value == "inherit" || bits == wide::TEXT && matches!(value, "unset" | "currentcolor" | "revert" | "revert-layer");
        let now = if inherits {
            parent.wide & bits
        } else if property != "background" && crate::css_color::is_wide(value) {
            bits
        } else {
            0
        };
        self.wide = self.wide & !bits | now;
    }
}

/// The colours of `Computed::wide`: the text's, the background's, each side's of the border.
pub(crate) mod wide {
    pub const TEXT: u8 = 1;
    pub const FILL: u8 = 2;
    pub const TOP: u8 = 4;
    pub const RIGHT: u8 = 8;
    pub const BOTTOM: u8 = 16;
    pub const LEFT: u8 = 32;
    pub const SIDES: u8 = TOP | RIGHT | BOTTOM | LEFT;

    /// Those a property gives (a background's by its own token).
    pub fn of(property: &str) -> u8 {
        match property {
            "color" => TEXT,
            "background-color" | "background" => FILL,
            "border" | "border-color" => SIDES,
            "border-top" | "border-top-color" => TOP,
            "border-right" | "border-right-color" => RIGHT,
            "border-bottom" | "border-bottom-color" => BOTTOM,
            "border-left" | "border-left-color" => LEFT,
            _ => 0,
        }
    }
}
