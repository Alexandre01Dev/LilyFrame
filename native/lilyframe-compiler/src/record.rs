//! A node as the page bundle writes it (the C# `LilyBundle.Record`): the core's style record, then what the host
//! draws or does beside it, each property a tag and its bytes, little-endian as .NET's `BinaryWriter` writes them.

use crate::node::{BorderSides, Image, NodeId, TextStyle, Tree};
use std::collections::HashMap;

/// Each node's place in the pre-order a page is written in (None: not in it), as a record names the nodes it points
/// to (a field's text leaf, a counter's label) and `core_tree` its nodes' parents: a map, or a vector by node id whose
/// -1 is none (a live page's, `LiveStates`, kept as its tree changes).
pub trait Places {
    fn place_of(&self, n: NodeId) -> Option<i32>;
}

impl Places for HashMap<NodeId, i32> {
    fn place_of(&self, n: NodeId) -> Option<i32> {
        self.get(&n).copied()
    }
}

impl Places for [i32] {
    fn place_of(&self, n: NodeId) -> Option<i32> {
        self.get(n).copied().filter(|&p| p >= 0)
    }
}

impl Places for Vec<i32> {
    fn place_of(&self, n: NodeId) -> Option<i32> {
        self.as_slice().place_of(n)
    }
}

/// The bundle's property tags (`LilyBundle.Prop`).
pub mod prop {
    pub const STYLE: u16 = 1;
    pub const TEXT: u16 = 2;
    pub const TEXT_STYLE: u16 = 3;
    pub const STRUT: u16 = 4;
    pub const FLAGS: u16 = 5;
    pub const CURSOR: u16 = 6;
    pub const FIELD: u16 = 7;
    pub const CONTROL: u16 = 8;
    pub const TAB_INDEX: u16 = 9;
    pub const OUTLINE: u16 = 10;
    pub const GRID: u16 = 11;
    pub const GRID_PLACEMENT: u16 = 12;
    pub const BORDER_SIDES: u16 = 13;
    pub const CORNER_RADIUS: u16 = 14;
    pub const IMAGE: u16 = 15;
    pub const BACKGROUND: u16 = 16;
    pub const RADII_PERCENT: u16 = 17;
    /// The corners' vertical radii's percentages of the border box's height (document ABI 45; bundle format 14): four
    /// doubles, top-left, top-right, bottom-right, bottom-left; written whenever the box has a percentage on either axis
    /// (absent: none, so that a host can tell an older bundle's horizontal percentages, which it applies to both axes).
    pub const RADII_Y_PERCENT: u16 = 52;
    /// The corners' radii that are the least or the most of a percentage and a length, as written: eight strings, across
    /// from the top left, clockwise, then down; an empty one for a corner the others say.
    pub const RADII_MATH: u16 = 75;
    pub const HOVER: u16 = 18;
    pub const PRESSED: u16 = 19;
    pub const COUNTER: u16 = 20;
    pub const NAME: u16 = 21;
    pub const TAG: u16 = 22;
    pub const LABEL: u16 = 23;
    pub const HREF: u16 = 24;
    pub const Z_INDEX: u16 = 25;
    pub const SELECTION: u16 = 26;
    pub const MEDIA: u16 = 27;
    pub const NATURAL: u16 = 28;
    pub const GAUGE: u16 = 29;
    pub const CHOICE: u16 = 30;
    pub const IFRAME: u16 = 31;
    pub const RADIO: u16 = 32;
    pub const LABEL_FOR: u16 = 33;
    pub const TRANSITIONS: u16 = 34;
    pub const ANIMATIONS: u16 = 35;
    /// Each keyframe's transformation as its functions (`compiler::transform::TransformSource::encode`), written after
    /// ANIMATIONS when an animation moves a transformation (format 14 too: an older reader skips it and interpolates
    /// the keyframes' matrices): an i32, the animations' count, then for each its keyframes' count (i32) and for each
    /// keyframe the count of its numbers (i32, 0 for none) and the numbers (doubles).
    pub const ANIMATION_TRANSFORMS: u16 = 54;
    /// An element's transformation as its functions (`compiler::transform::TransformSource::encode`), when it draws
    /// one: an i32, the count of its numbers, then the numbers (doubles). A transition of it interpolates them (format
    /// 14 too: an older reader skips it and interpolates the matrices).
    pub const TRANSFORM_SOURCE: u16 = 55;
    /// A box's or a text leaf's visibility when it is not visible, drawn or computed (`Node::visibility`): two bytes,
    /// as drawn then as computed (0 visible, 1 hidden, 2 collapse). An element's differ while a transition of its
    /// visibility runs, which the host runs to its end (format 14 too: an older reader skips it, its colours faded as
    /// they are drawn).
    pub const VISIBILITY: u16 = 56;
    /// After ANIMATIONS, when one of them names visibility (`motion::field::VISIBILITY`): each keyframe's visibility
    /// (`Keyframe::visibility`), an i32, the animations' count, then for each its keyframes' count (i32) and a byte per
    /// keyframe (format 14 too: an older reader skips it, the element's visibility then not animated).
    pub const ANIMATION_VISIBILITY: u16 = 57;
    /// After ANIMATIONS, when one of them names box-shadow (`motion::field::SHADOW`): each keyframe's shadows
    /// (`Keyframe::shadows`), an i32, the animations' count, then for each its keyframes' count (i32) and for each
    /// keyframe the count of its shadows (i32, -1 for none known) and each shadow as BOX_SHADOW lays one out (format 14
    /// too: an older reader skips it, the shadows then not animated).
    pub const ANIMATION_SHADOWS: u16 = 58;
    /// After ANIMATIONS, when one of them gives custom properties something reads (`motion::Animation::discrete`): an
    /// i32, the animations' count, then for each its properties' count (i32) and for each its name, its keys' count
    /// (i32) and for each key its offset, its easing and its value (none: the element's own) (format 14 too: an older
    /// reader skips it, the custom properties then not animated).
    pub const ANIMATION_CUSTOM: u16 = 70;
    /// After ANIMATIONS, when a keyframe of one of them does not give all that it moves (`motion::Animation::gaps`): an i32,
    /// the animations' count, then for each the count of its keyframes (i32, 0 when each gives all of it) and for each
    /// keyframe two u64, what it skips and what it leaves neutral (`motion::Gap`) (format 14 too: an older reader skips it,
    /// the element's own values then where a keyframe gives none). 71 is SCROLL_SNAP.
    pub const ANIMATION_GAPS: u16 = 72;
    /// After ANIMATIONS, when one of them goes along something else than the clock (`motion::Animation::along`): an i32, the
    /// animations' count, then for each a byte, 1 when it does, and then its timeline and its range's start and end (an older
    /// reader skips it, and its page's scripts ask for them).
    pub const ANIMATION_ALONG: u16 = 79;
    /// How a box snaps what it scrolls, or is snapped to (`node::ScrollSnap`, CSS Scroll Snap 1): a byte (1 along x, 2
    /// along y, 4 mandatory, 8 scroll-snap-stop: always), its alignments along the block and the inline axis (a byte
    /// each: 0 none, 1 start, 2 end, 3 center), its scroll-padding (pixels and a percentage a side: left, top,
    /// right, bottom) and its scroll-margin (a side each), all doubles. An older reader skips it: nothing snaps.
    pub const SCROLL_SNAP: u16 = 71;
    /// An element's group opacity (format 12).
    pub const GROUP_OPACITY: u16 = 36;
    /// An element's filter's colour matrix (format 13 too: an older reader skips it).
    pub const FILTER: u16 = 37;
    /// How far an element's background reaches: a byte, 1 its padding box, 2 its content box (format 13 too).
    pub const BACKGROUND_CLIP: u16 = 38;
    /// Format 13 too: a text leaf's lines' colour when it is not its text's (four bytes), skipped by older readers.
    pub const DECORATION_RGBA: u16 = 39;
    /// Format 13 too: a filter with a blur or a drop shadow, its steps in order; FILTER still holds its colour matrices
    /// multiplied, for a reader that predates this one.
    pub const FILTER_STEPS: u16 = 40;
    /// Format 13 too: an element's clip-path shape, skipped by older readers (drawn unclipped).
    pub const CLIP_PATH: u16 = 44;
    /// Format 13 too: an element's backdrop-filter, skipped by older readers (not drawn).
    pub const BACKDROP: u16 = 45;
    /// Format 13 too: an element's mix-blend-mode, a byte, skipped by older readers (laid over as usual).
    pub const BLEND: u16 = 46;
    /// Format 13 too (47: 46 is BLEND): a block container whose lines end in an ellipsis (text-overflow: ellipsis), no
    /// payload; skipped by older readers (its text clipped without one).
    pub const TEXT_OVERFLOW: u16 = 47;
    /// Format 13 too: an element's mask (its picture as an image's record), skipped by older readers.
    pub const MASK: u16 = 41;
    /// Format 13 too: a text leaf's text-shadow, skipped by older readers (no shadow drawn).
    pub const TEXT_SHADOW: u16 = 42;
    /// Format 13 too: a text leaf's lines' style when not solid (a byte: 1 double, 2 dotted, 3 dashed, 4 wavy),
    /// skipped by older readers.
    pub const DECORATION_STYLE: u16 = 43;
    /// Format 13 too: a date or time input's fields as Chromium edits them (its type, read-only, value, then each field's
    /// kind, range, step, value, placeholder and symbols), skipped by older readers (not editable then).
    pub const DATE_INPUT: u16 = 48;
    /// Format 13 too (50: 49 is MATH): an element's box-shadow, skipped by older readers (no shadow drawn).
    pub const BOX_SHADOW: u16 = 50;
    /// Format 13 too: a MathML box's layout (see the node's `math`), skipped by older readers (laid out as a flex box).
    pub const MATH: u16 = 49;
    /// A box's columns (document ABI 44): the core's `lf_ui_multicol`, 32 bytes (see the node's `multicol`), skipped by
    /// older readers. 50 is BOX_SHADOW (H4.2).
    pub const MULTICOL: u16 = 51;
    /// A box that scrolls: the bars its style gives it (scrollbar-width, scrollbar-color, ::-webkit-scrollbar; see the
    /// node's `scrollbar`), skipped by older readers (the platform's bars drawn). 52 is RADII_Y_PERCENT.
    pub const SCROLLBAR: u16 = 53;
    /// Its background layers' origin and clip boxes (a u8 count, then an origin and a clip byte a layer, the top one
    /// first, BACKGROUND_CLIP_*), when a layer's origin is not its padding box or its clip not the element's
    /// (BACKGROUND_CLIP): `background: linear-gradient(...) padding-box, linear-gradient(...) border-box`, a gradient
    /// border. Skipped by older readers (every layer then from its padding box, clipped as the bottom one).
    pub const BACKGROUND_BOXES: u16 = 59;
    /// An element's border-shape (`clip_path::BorderShape`): its border's width (f32) and colour (RGBA, u32), its two
    /// shapes' boxes (two bytes), its four border widths (f32, top first), a byte (1: an inner shape follows, as a u32
    /// length and the shape as CLIP_PATH lays one out), then the shape as CLIP_PATH lays one out. Skipped by older
    /// readers (drawn as a box). 59 is BACKGROUND_BOXES.
    pub const BORDER_SHAPE: u16 = 60;
    /// An element's anchor positioning (`anchor::AnchorSpec::to_bytes`): the names it anchors by, its default anchor,
    /// its insets and sizes read from an anchor, its fallbacks (flips, and @position-try rules). Skipped by older readers (the insets' fallbacks
    /// stay).
    pub const ANCHOR: u16 = 61;
    pub const GAP_RULES: u16 = 76;
    /// A text leaf's underline offset (text-underline-offset) when not auto: how far under the baseline its underline
    /// is drawn, an f32 in CSS pixels. Skipped by older readers (the underline then where auto puts it).
    pub const UNDERLINE_OFFSET: u16 = 62;
    /// A text leaf's lines' thickness (text-decoration-thickness) when not auto, CSS pixels (f32).
    pub const DECORATION_THICKNESS: u16 = 63;
    /// Native control palette. Scheme and mixed state flags followed by optional RGBA. Older readers skip it.
    pub const CONTROL_PALETTE: u16 = 64;
    /// An element's border-image (see the node's `border_image`): its picture as an image's record, then its slices,
    /// widths and outsets (each four lengths, top first: a byte, 0 auto, 1 a number, 2 pixels, 3 a percentage, and an
    /// f32), a byte, 1 when its middle is drawn, and its two repeats (BORDER_IMAGE_*). Skipped by older readers (its
    /// border then drawn in its own colours and styles, as when its picture is missing).
    pub const BORDER_IMAGE: u16 = 65;
    /// Its mask's layers (a u8 count, then a layer's origin box, clip box (BACKGROUND_CLIP_*) and composite (MASK_*), a
    /// byte each, the top one first), when one of them is not from and in its border box, or not added to the ones under
    /// it. Skipped by older readers.
    pub const MASK_LAYERS: u16 = 66;
    /// A float's `shape-outside` (a string, `clip_path::ShapeOutside::text`), which the core reads (document ABI 52).
    /// Skipped by older readers.
    pub const SHAPE_OUTSIDE: u16 = 67;
    /// After TEXT_STYLE or STRUT: its text's emphasis marks (`node::Emphasis`): a byte (1: on the under side, 2: a ruby's
    /// column makes their room), the mark (u32), its colour (u32), how far past the em box it is (an f32, 0 when the lines
    /// leave its room), and its face. Skipped by older readers (no marks, and no room for them).
    pub const EMPHASIS: u16 = 68;
    /// What a box is to the depth of those it holds (`node::Depth`): a byte (1 its 3D rendering context holds them, 2 its
    /// back is not drawn, 4 the eye they are seen from follows): its distance, then its place across and down the border
    /// box, each a length and a fraction of the box's side (doubles). Its own functions are TRANSFORM_SOURCE's. Skipped by
    /// older readers (all then flat). 68 is EMPHASIS.
    pub const DEPTH: u16 = 69;
    /// After TEXT_STYLE: what its lines broken at a soft hyphen end with (`node::TextStyle::hyphen`), a string. Skipped by
    /// older readers (the font's hyphen then). 73 is left for another change under way.
    pub const HYPHEN: u16 = 74;
    /// After TEXT_STYLE: the line along its glyphs' outlines (`node::TextStroke`): its width (an f32), its colour (u32), a byte (1:
    /// under the glyphs). Skipped by older readers (none then).
    pub const TEXT_STROKE: u16 = 77;
    /// After TEXT_STYLE: what its decoration lines lose at their ends (`node::TextInset`): eight f32, two bytes. Skipped by older
    /// readers (nothing then).
    pub const TEXT_INSET: u16 = 78;
}

/// SCROLLBAR's flags: none drawn, thin, ::-webkit-scrollbar's, then which colours follow (thumb, track, the thumb
/// hovered, held).
pub mod scrollbar_flag {
    pub const HIDDEN: u8 = 1;
    pub const THIN: u8 = 2;
    pub const WEBKIT: u8 = 4;
    pub const THUMB: u8 = 8;
    pub const TRACK: u8 = 16;
    pub const THUMB_HOVER: u8 = 32;
    pub const THUMB_ACTIVE: u8 = 64;
}

/// A shadow as BOX_SHADOW and ANIMATION_SHADOWS lay it out: its offsets, blur and spread (doubles), its colour (u32)
/// and a byte, 1 for inset.
fn shadow(b: &mut Writer, s: &crate::node::Shadow) {
    b.f64(s.x);
    b.f64(s.y);
    b.f64(s.blur);
    b.f64(s.spread);
    b.u32(s.rgba.unwrap_or(0));
    b.u8(s.inset as u8);
}

/// .NET's `BinaryWriter`, little-endian.
#[derive(Default)]
pub struct Writer {
    pub bytes: Vec<u8>,
}

impl Writer {
    pub fn u8(&mut self, v: u8) {
        self.bytes.push(v);
    }
    pub fn u16(&mut self, v: u16) {
        self.bytes.extend_from_slice(&v.to_le_bytes());
    }
    pub fn i32(&mut self, v: i32) {
        self.bytes.extend_from_slice(&v.to_le_bytes());
    }
    pub fn u32(&mut self, v: u32) {
        self.bytes.extend_from_slice(&v.to_le_bytes());
    }
    pub fn f32(&mut self, v: f32) {
        self.bytes.extend_from_slice(&v.to_le_bytes());
    }
    pub fn f64(&mut self, v: f64) {
        self.bytes.extend_from_slice(&v.to_le_bytes());
    }
    pub fn raw(&mut self, v: &[u8]) {
        self.bytes.extend_from_slice(v);
    }
    /// `Str`: the UTF-8 bytes' count, then the bytes (null as empty).
    pub fn str(&mut self, s: Option<&str>) {
        let s = s.unwrap_or("");
        self.i32(s.len() as i32);
        self.raw(s.as_bytes());
    }
}

const FLAG_LINE_BREAK: u32 = 1;
const FLAG_SELECTABLE: u32 = 2;
const FLAG_FIXED: u32 = 4;
const FLAG_CLICK: u32 = 8;
/// A text leaf whose line height is a length (format 12).
const FLAG_LINE_HEIGHT_FIXED: u32 = 16;
/// Never the pointer's target (`pointer-events: none`, `visibility: hidden`); a reader without it ignores the bit.
const FLAG_NO_POINTER: u32 = 32;
/// A form control the page draws (`appearance: none`): its own frame, no arrow.
const FLAG_PAGE_LOOK: u32 = 64;
/// `app-region: drag`: a press on its box drags the window (an app drawing its own title bar); a reader without it
/// ignores the bit.
const FLAG_APP_REGION_DRAG: u32 = 128;
/// `app-region: no-drag`: a press on its box does not, inside a drag region.
const FLAG_APP_REGION_NO_DRAG: u32 = 256;
/// Of an inline svg the pointer does not reach, whatever what it draws says (`Node::buried`); a reader without it ignores the
/// bit.
const FLAG_BURIED: u32 = 512;

/// The node's record; `index` gives a node's place in the bundle's list (for a field's leaf, a counter's label).
pub fn record<P: Places + ?Sized>(tree: &Tree, id: NodeId, index: &P) -> Vec<u8> {
    let n = &tree[id];
    // Written in one buffer as they come: how many props (set at the end), then each one's tag, length (set once it is
    // written) and body. (A buffer per prop gathered and copied made a page's first build of 57,000 nodes allocate a
    // quarter of a gigabyte of them.) Room for a whole style and a short text.
    let mut w = Writer { bytes: Vec::with_capacity(std::mem::size_of::<crate::ui::UiStyle>() + 256) };
    w.u16(0);
    let mut count: u16 = 0;
    let mut add = |tag: u16, body: &dyn Fn(&mut Writer)| {
        w.u16(tag);
        let at = w.bytes.len();
        w.i32(0);
        body(&mut w);
        let length = (w.bytes.len() - at - 4) as i32;
        w.bytes[at..at + 4].copy_from_slice(&length.to_le_bytes());
        count += 1;
    };
    // Past the core's depth, under an element display: none flattening goes beside: display: none too (`core_hidden`).
    if core_hidden(tree, id) {
        let mut hidden = *n.style;
        hidden.display = crate::ui::UiDisplay::None;
        add(prop::STYLE, &|b| b.raw(hidden.as_bytes()));
    } else {
        add(prop::STYLE, &|b| b.raw(n.style.as_bytes()));
    }
    if let Some(text) = &n.text {
        add(prop::TEXT, &|b| b.raw(text.as_bytes()));
        add(prop::TEXT_STYLE, &|b| text_style(b, &n.text_style));
        if n.text_style.decoration_rgba != 0 {
            add(prop::DECORATION_RGBA, &|b| b.u32(n.text_style.decoration_rgba));
        }
        // TEXT_SHADOW (42): a byte, how many shadows, then each, the first on top: its offset x and y and its standard
        // deviation (half its blur radius), floats in CSS pixels, then its colour, a u32 (straight 0xRRGGBBAA, currentcolor
        // resolved, faded as the text is).
        if let Some(shadow) = n.text_style.shadow.as_ref() {
            add(prop::TEXT_SHADOW, &|b| write_text_shadow(b, shadow));
        }
        // DECORATION_STYLE (43), after TEXT_SHADOW as the C# writes them.
        if n.text_style.decoration_style != 0 {
            add(prop::DECORATION_STYLE, &|b| b.u8(n.text_style.decoration_style));
        }
        if let Some(offset) = n.text_style.underline_offset {
            add(prop::UNDERLINE_OFFSET, &|b| b.f32(offset as f32));
        }
        if let Some(thickness) = n.text_style.decoration_thickness {
            add(prop::DECORATION_THICKNESS, &|b| b.f32(thickness as f32));
        }
        if let Some(inset) = n.text_style.inset.as_deref() {
            add(prop::TEXT_INSET, &|b| {
                inset.cut.iter().flatten().flatten().for_each(|part| b.f32(*part));
                b.u8(inset.up);
                b.u8(u8::from(inset.each));
            });
        }
        if let Some(stroke) = n.text_style.stroke.as_deref() {
            add(prop::TEXT_STROKE, &|b| {
                b.f32(stroke.width);
                b.u32(stroke.rgba);
                b.u8(u8::from(stroke.under));
            });
        }
        if let Some(hyphen) = n.text_style.hyphen.as_deref() {
            add(prop::HYPHEN, &|b| b.str(Some(hyphen)));
        }
    }
    if let Some(strut) = &n.strut {
        add(prop::STRUT, &|b| text_style(b, strut));
    }
    let marked = if n.text.is_some() { Some(&n.text_style) } else { n.strut.as_ref() };
    if let Some(emphasis) = marked.and_then(|look| look.emphasis.as_deref()) {
        add(prop::EMPHASIS, &|b| {
            b.u8(u8::from(emphasis.under) | u8::from(emphasis.clear.is_some()) << 1);
            b.u32(emphasis.mark as u32);
            b.u32(emphasis.rgba);
            b.f32(emphasis.clear.unwrap_or(0.0) as f32);
            b.str(emphasis.face.as_deref());
        });
    }
    add(prop::FLAGS, &|b| b.u32(flags_of(n)));
    if n.cursor.keyword != crate::node::CursorKind::Auto || !n.cursor.images.is_empty() {
        add(prop::CURSOR, &|b| write_cursor(b, &n.cursor));
    }
    if let Some(field) = &n.field {
        add(prop::FIELD, &|b| write_field(b, field, index));
    }
    if n.control != crate::node::Control::None {
        add(prop::CONTROL, &|b| b.u8(n.control as u8));
    }
    if n.control_dark || n.mixed || n.control_accent.is_some() {
        add(prop::CONTROL_PALETTE, &|b| {
            b.u8((n.control_dark as u8) | ((n.mixed as u8) << 1));
            if let Some(rgba) = n.control_accent {
                b.u32(rgba);
            }
        });
    }
    if let Some(tab) = n.tab_index {
        add(prop::TAB_INDEX, &|b| b.i32(tab));
    }
    if let Some(outline) = &n.outline {
        add(prop::OUTLINE, &|b| write_outline(b, outline));
    }
    if let Some(grid) = &n.grid {
        add(prop::GRID, &|b| write_grid(b, grid));
    }
    if let Some(place) = &n.grid_placement {
        add(prop::GRID_PLACEMENT, &|b| write_grid_placement(b, place));
    }
    if let Some(sides) = &n.border_sides {
        add(prop::BORDER_SIDES, &|b| sides_of(b, sides));
    }
    if let Some(picture) = &n.border_image {
        add(prop::BORDER_IMAGE, &|b| border_image(b, picture));
    }
    if n.corner_radius != 0.0 {
        add(prop::CORNER_RADIUS, &|b| b.f32(n.corner_radius));
    }
    if let Some(picture) = &n.image {
        add(prop::IMAGE, &|b| image(b, picture));
    }
    if let Some(background) = &n.background {
        add(prop::BACKGROUND, &|b| image(b, background));
        let mut layers = vec![background.as_ref()];
        while let Some(under) = layers.last().and_then(|l| l.under.as_deref()) {
            layers.push(under);
        }
        let plain = |l: &&Image| l.origin == crate::node::BACKGROUND_CLIP_PADDING_BOX && l.clip == n.background_clip;
        if !layers.iter().all(plain) && layers.len() < 256 {
            add(prop::BACKGROUND_BOXES, &|b| {
                b.u8(layers.len() as u8);
                for l in &layers {
                    b.u8(l.origin);
                    b.u8(l.clip);
                }
            });
        }
    }
    // Its mask (MASK, 41): its picture as an image's record.
    if let Some(mask) = &n.mask {
        add(prop::MASK, &|b| image(b, mask));
        let mut layers = vec![mask.as_ref()];
        while let Some(under) = layers.last().and_then(|l| l.under.as_deref()) {
            layers.push(under);
        }
        let of = |l: &&Image| [l.origin, l.clip, l.composite];
        if !layers.iter().all(|l| of(l) == [crate::node::BACKGROUND_CLIP_BORDER_BOX, crate::node::BACKGROUND_CLIP_BORDER_BOX, crate::node::MASK_ADD]) && layers.len() < 256 {
            add(prop::MASK_LAYERS, &|b| {
                b.u8(layers.len() as u8);
                layers.iter().flat_map(of).for_each(|v| b.u8(v));
            });
        }
    }
    if n.radii_percent != Default::default() {
        add(prop::RADII_PERCENT, &|b| write_corners(b, &crate::node::corners_of(&n.radii_percent)));
    }
    if n.radii_y_percent != Default::default() || n.radii_percent != Default::default() {
        add(prop::RADII_Y_PERCENT, &|b| write_corners(b, &crate::node::corners_of(&n.radii_y_percent)));
    }
    if let Some(math) = &n.radii_math {
        add(prop::RADII_MATH, &|b| math.iter().for_each(|one| b.str(one.as_deref())));
    }
    if n.hover_rgba != 0 {
        add(prop::HOVER, &|b| b.u32(n.hover_rgba));
    }
    if n.pressed_rgba != 0 {
        add(prop::PRESSED, &|b| b.u32(n.pressed_rgba));
    }
    if let Some(counter) = &n.counter {
        add(prop::COUNTER, &|b| {
            b.i32(index.place_of(counter.label).unwrap_or(-1));
            b.str(Some(&counter.one));
            b.str(Some(&counter.many));
        });
    }
    for (tag, value) in [(prop::NAME, n.name.as_deref()), (prop::TAG, n.tag.as_deref()), (prop::LABEL, n.label.as_deref()), (prop::HREF, n.href.as_deref())] {
        if let Some(v) = value {
            add(tag, &|b| b.raw(v.as_bytes()));
        }
    }
    if let Some(z) = n.z_index {
        add(prop::Z_INDEX, &|b| b.i32(z));
    }
    if n.selection_rgba != 0 || n.selection_text_rgba != 0 {
        add(prop::SELECTION, &|b| {
            b.u32(n.selection_rgba);
            b.u32(n.selection_text_rgba);
        });
    }
    if let Some(video) = &n.media {
        add(prop::MEDIA, &|b| write_media(b, video));
    }
    // A replaced element's natural size: the host measures its leaf by it.
    if let Some(&(width, height)) = n.natural.as_deref() {
        add(prop::NATURAL, &|b| {
            b.f64(width);
            b.f64(height);
        });
    }
    // A slider's, progress bar's or meter's value and range, a colour well's colour.
    if let Some(g) = &n.gauge {
        add(prop::GAUGE, &|b| write_gauge(b, g));
    }
    // A list box's, option's, checkbox's, radio button's or drop-down list's choice: chosen (checked), disabled, multiple, and the list's
    // text colour (format 9 for the toggles); any other disabled control's, its frame drawn at 0.3 opacity.
    if has_choice(n) {
        add(prop::CHOICE, &|b| {
            b.u8((n.checked as u8) | (n.disabled as u8) << 1 | (n.multiple as u8) << 2);
            b.u32(n.list_text_rgba);
        });
    }
    // An iframe's page and how it is shown (format 7): which strings and delays follow, its flags, then them.
    if let Some(f) = n.iframe.as_deref() {
        add(prop::IFRAME, &|b| write_iframe(b, f));
    }
    // A radio button's group (format 9: checking it unchecks the others of the group), a label's for (a click on it
    // clicks that control).
    if n.control == crate::node::Control::Radio
        && let Some(group) = &n.radio_name
    {
        add(prop::RADIO, &|b| b.raw(group.as_bytes()));
    }
    if let Some(label_for) = &n.label_for {
        add(prop::LABEL_FOR, &|b| b.raw(label_for.as_bytes()));
    }
    // Its transitions (format 10): each a property, a duration and a delay in milliseconds, a timing function.
    if let Some(transitions) = n.motion.as_ref().and_then(|m| m.transitions.as_ref()).filter(|t| !t.is_empty()) {
        add(prop::TRANSITIONS, &|b| write_transitions(b, transitions));
    }
    // Its transformation's functions, which a transition of it interpolates.
    if let Some(source) = n.transform_source.as_deref() {
        add(prop::TRANSFORM_SOURCE, &|b| write_numbers(b, &source.encode()));
    }
    if let Some(d) = n.depth.as_deref() {
        add(prop::DEPTH, &|b| {
            b.u8(d.preserves as u8 | (d.hides_back as u8) << 1 | (d.perspective.is_some() as u8) << 2);
            if let Some(eye) = d.perspective {
                for v in [eye, d.origin.0.points, d.origin.0.fraction, d.origin.1.points, d.origin.1.fraction] {
                    b.f64(v);
                }
            }
        });
    }
    if let Some(s) = n.snap.as_deref() {
        add(prop::SCROLL_SNAP, &|b| {
            b.u8(s.axes[0] as u8 | (s.axes[1] as u8) << 1 | (s.mandatory as u8) << 2 | (s.always as u8) << 3);
            b.u8(s.align[0] as u8);
            b.u8(s.align[1] as u8);
            for v in s.padding.into_iter().flatten().chain(s.margin) {
                b.f64(v);
            }
        });
    }
    // Its visibility when it is not visible, as drawn and as computed (a transition of it runs while they differ).
    if n.visibility != [crate::node::VISIBLE; 2] {
        add(prop::VISIBILITY, &|b| {
            b.u8(n.visibility[0]);
            b.u8(n.visibility[1]);
        });
    }
    // Its animations (format 10), its keyframes as its values, and its own opacity when one animates it.
    // Its group opacity (format 12): an element drawn as one picture faded as a whole, compiled at opacity 1.
    if let Some(group) = n.group_opacity {
        add(prop::GROUP_OPACITY, &|b| b.f64(group));
    }
    // How far its background reaches (BACKGROUND_CLIP, 38), but its border box: before its filter.
    if n.background_clip != crate::node::BACKGROUND_CLIP_BORDER_BOX {
        add(prop::BACKGROUND_CLIP, &|b| b.u8(n.background_clip));
    }
    // TEXT_OVERFLOW (47): its lines ellipsized where they pass its content edge; no payload.
    if n.text_overflow {
        add(prop::TEXT_OVERFLOW, &|_| {});
    }
    // CLIP_PATH (44): a byte, the shape (1 polygon: x, y each point; 2 circle: radius, centre x, y; 3 ellipse: radii x, y,
    // centre x, y; 4 inset: top, right, bottom, left, then each corner's radii x, y from the top left; 5 path), a byte (1:
    // fill-rule evenodd), a u16, how many lengths, then each length as two floats, pixels and a percentage of the border
    // box (a radius of percentage -1 is closest-side, -2 farthest-side), then for a path its SVG data in UTF-8 to the end.
    if let Some(clip) = n.clip_path.as_deref() {
        add(prop::CLIP_PATH, &|b| write_clip_path(b, clip));
    }
    // ANCHOR (61): its anchor positioning, as text lines.
    if let Some(anchor) = n.anchor.as_deref() {
        add(prop::ANCHOR, &|b| b.raw(&anchor.to_bytes()));
    }
    // GAP_RULES (76): the rules in its gaps (`gap_rules::GapRules::to_bytes`).
    if let Some(rules) = n.gap_rules.as_deref() {
        add(prop::GAP_RULES, &|b| b.raw(&rules.to_bytes()));
    }
    // BORDER_SHAPE (60): its stroke's width and colour, then its shape as CLIP_PATH's.
    if let Some(shape) = n.border_shape.as_deref() {
        add(prop::BORDER_SHAPE, &|b| {
            b.f32(shape.width as f32);
            b.u32(shape.rgba);
            b.u8(shape.boxes[0]);
            b.u8(shape.boxes[1]);
            for w in shape.borders {
                b.f32(w as f32);
            }
            b.u8(shape.inner.is_some() as u8);
            if let Some(inner) = &shape.inner {
                let mut body = Writer::default();
                write_clip_path(&mut body, inner);
                b.u32(body.bytes.len() as u32);
                b.bytes.extend_from_slice(&body.bytes);
            }
            write_clip_path(b, &shape.shape);
        });
    }
    // Its filter's colour functions (FILTER, 37): its layer's colour matrix, red's row, green's, blue's (weights of red,
    // green and blue, then the offset), twelve floats; its opacity() is in its group opacity.
    // With a blur or a drop shadow, its colour matrices multiplied (what a reader that predates FILTER_STEPS draws).
    if let Some(filter) = n.filter.as_ref() {
        if let Some(matrix) = filter.color_matrix() {
            add(prop::FILTER, &|b| write_floats(b, &matrix.0));
        }
        // FILTER_STEPS (40), for a filter with a blur or a drop shadow only: a byte, how many steps, then each step left
        // to right, a byte its kind and then
        //   1, colour functions: their matrix, twelve floats as FILTER's;
        //   2, blur(): its standard deviation, a float (CSS pixels);
        //   3, drop-shadow(): its offset x and y and its standard deviation, floats (CSS pixels), then its colour, a u32
        //      (straight 0xRRGGBBAA, currentcolor resolved).
        // Each step applies to the picture the previous one made; a reader that knows it ignores FILTER.
        if !filter.is_color_only() {
            add(prop::FILTER_STEPS, &|b| steps(b, filter));
        }
    }
    // BACKDROP (45), an element's backdrop-filter: a float, the alpha its filtered picture is drawn at (its opacity()
    // functions), then its steps as FILTER_STEPS writes them (a byte, how many, possibly none, then each).
    if let Some(backdrop) = n.backdrop.as_deref() {
        add(prop::BACKDROP, &|b| {
            b.f32(backdrop.opacity as f32);
            steps(b, &backdrop.filter);
        });
    }
    // BLEND (46), an element's mix-blend-mode: a byte, 1 multiply … 15 luminosity (not written for normal).
    if n.blend != 0 {
        add(prop::BLEND, &|b| b.u8(n.blend));
    }
    // SCROLLBAR (53), a scrolling box's own bars: a byte of `scrollbar_flag`s, then the colours it says follow (u32s,
    // straight 0xRRGGBBAA: thumb, track, thumb hovered, thumb held), then the thumb's corner radius and its inset from
    // the track's edges (floats, CSS pixels).
    if let Some(bar) = n.scrollbar.as_deref() {
        add(prop::SCROLLBAR, &|b| write_scrollbar(b, bar));
    }
    // MATH (49; 48 is DATE_INPUT on the unified branches), a MathML box's layout (document ABI 42: display: math, or an
    // mtable's inline table): a byte, its kind (LF_UI_MATH_*: 1 row, 2 token, 3 fraction, 4 sub, 5 sup, 6 subsup, 7 under,
    // 8 over, 9 underover, 10 sqrt, 11 root, 12 space, 13 padded, 14 table, 15 bar, 16 surd), a u16, its flags
    // (LF_UI_MATH_FLAG_*), then its fourteen parameters, floats in points. The C# writes it after BLEND (46), right
    // before ANIMATIONS.
    if let Some(math) = n.math.as_deref() {
        add(prop::MATH, &|b| {
            b.u8(math.kind.0 as u8);
            b.u16(math.flags as u16);
            write_floats(b, math.parameters());
        });
    }
    // MULTICOL (51), a box's columns (document ABI 44): a u32 column count, a u32 of LF_UI_MULTICOL_* flags, the column
    // width and the rule's width (doubles), the rule's colour (u32) and LF_UI_RULE_* style (u32), as the core's
    // lf_ui_multicol; then its column height (a double, document ABI 50) when it has one, which a reader of the 32
    // bytes before leaves out (auto). After MATH, before ANIMATIONS, as the C# writes it.
    if let Some(m) = n.multicol.as_deref() {
        add(prop::MULTICOL, &|b| {
            b.u32(m.column_count);
            b.u32(m.flags);
            b.f64(m.column_width);
            b.f64(m.rule_width);
            b.u32(m.rule_rgba);
            b.u32(m.rule_style);
            if m.column_height > 0.0 {
                b.f64(m.column_height);
            }
        });
    }
    if let Some(shape) = n.shape.as_deref() {
        add(prop::SHAPE_OUTSIDE, &|b| b.str(Some(shape)));
    }
    if let Some(motion) = n.motion.as_deref()
        && let Some(animations) = motion.animations.as_ref().filter(|a| !a.is_empty())
    {
        add(prop::ANIMATIONS, &|b| write_animations(b, motion.animated_opacity, animations));
        if animations.iter().any(|a| a.frames.iter().any(|k| k.transform_source.is_some())) {
            add(prop::ANIMATION_TRANSFORMS, &|b| write_animation_transforms(b, animations));
        }
        if animations.iter().any(|a| a.fields & crate::motion::field::SHADOW != 0) {
            add(prop::ANIMATION_SHADOWS, &|b| write_animation_shadows(b, animations));
        }
        if animations.iter().any(|a| a.fields & crate::motion::field::VISIBILITY != 0) {
            add(prop::ANIMATION_VISIBILITY, &|b| write_animation_visibility(b, animations));
        }
        if animations.iter().any(|a| !a.discrete.is_empty()) {
            add(prop::ANIMATION_CUSTOM, &|b| write_animation_custom(b, animations));
        }
        if animations.iter().any(|a| !a.gaps.is_empty()) {
            add(prop::ANIMATION_GAPS, &|b| write_animation_gaps(b, animations));
        }
        if animations.iter().any(|a| a.along.is_some()) {
            add(prop::ANIMATION_ALONG, &|b| write_animation_along(b, animations));
        }
    }
    // A date or time input's fields (DATE_INPUT, 44): FrogLight edits them as the C# view does.
    if let Some(date) = n.date_input.as_deref() {
        add(prop::DATE_INPUT, &|b| write_date_input(b, date));
    }
    // BOX_SHADOW (50), an element's box-shadow (CSS Backgrounds 3 §7.1): a byte, how many shadows (255 at most), then each,
    // the first on top: its offsets x and y, its blur radius and its spread (doubles, CSS pixels), its colour (a u32,
    // straight 0xRRGGBBAA, currentcolor resolved) and a byte, 1 for an inset shadow. Outer ones are drawn under the box's
    // background, inset ones over it inside its padding box.
    if let Some(shadows) = n.shadows.as_ref().filter(|s| !s.is_empty()) {
        add(prop::BOX_SHADOW, &|b| write_box_shadows(b, shadows));
    }
    w.bytes[..2].copy_from_slice(&count.to_le_bytes());
    w.bytes
}

/// FLAGS: the node's FLAG_* bits.
fn flags_of(n: &crate::node::Node) -> u32 {
    let bit = |on: bool, flag: u32| if on { flag } else { 0 };
    bit(n.line_break, FLAG_LINE_BREAK)
        | bit(n.selectable, FLAG_SELECTABLE)
        | bit(n.fixed, FLAG_FIXED)
        | bit(n.click, FLAG_CLICK)
        | bit(n.line_height_fixed, FLAG_LINE_HEIGHT_FIXED)
        | bit(n.no_pointer, FLAG_NO_POINTER)
        | bit(n.page_look, FLAG_PAGE_LOOK)
        | bit(n.app_region == crate::node::APP_REGION_DRAG, FLAG_APP_REGION_DRAG)
        | bit(n.app_region == crate::node::APP_REGION_NO_DRAG, FLAG_APP_REGION_NO_DRAG)
        | bit(n.buried, FLAG_BURIED)
}

/// TEXT_SHADOW's body: how many shadows, then each (offset, standard deviation, colour).
fn write_text_shadow(b: &mut Writer, shadow: &crate::filter::NodeFilter) {
    b.u8(shadow.ops.len() as u8);
    for op in &shadow.ops {
        b.f32(op.dx);
        b.f32(op.dy);
        b.f32(op.sigma);
        b.u32(op.rgba);
    }
}

/// CURSOR's body: its keyword, then its images (address and hotspot each).
fn write_cursor(b: &mut Writer, cursor: &crate::node::Cursor) {
    b.u8(cursor.keyword as u8);
    b.i32(cursor.images.len() as i32);
    for image in &cursor.images {
        b.str(Some(&image.address));
        b.f64(image.hotspot_x.unwrap_or(f64::NAN));
        b.f64(image.hotspot_y.unwrap_or(f64::NAN));
    }
}

/// FIELD's body: an editable field's kind, value, placeholder, name, flags, colours, focus look and text leaf.
fn write_field<P: Places + ?Sized>(b: &mut Writer, field: &crate::node::Field, index: &P) {
    b.u8(field.kind as u8);
    b.str(Some(&field.value));
    b.str(Some(&field.placeholder));
    b.str(field.name.as_deref());
    b.u8((field.read_only as u8) | (field.disabled as u8) << 1 | (field.native_look as u8) << 2 | (field.spelling_off as u8) << 3);
    b.i32(field.max_length);
    b.u32(field.value_rgba);
    b.u32(field.placeholder_rgba);
    b.u32(field.caret_rgba);
    let focus = field.focus.as_ref();
    b.u8(match focus {
        None => 0,
        Some(f) => {
            1 | if f.background.is_none() { 0 } else { 2 }
                | if f.border.is_none() { 0 } else { 4 }
                | if f.text.is_none() { 0 } else { 8 }
                | if f.outline { 16 } else { 0 }
        }
    });
    b.u32(focus.and_then(|f| f.background).unwrap_or(0));
    b.u32(focus.and_then(|f| f.border).unwrap_or(0));
    b.u32(focus.and_then(|f| f.text).unwrap_or(0));
    b.i32(field.leaf.and_then(|l| index.place_of(l)).unwrap_or(-1));
}

/// OUTLINE's body: width, offset, colour, auto, line, then its sides when it has them.
fn write_outline(b: &mut Writer, outline: &crate::node::Outline) {
    b.f64(outline.width);
    b.f64(outline.offset);
    b.u32(outline.rgba);
    b.u8(outline.auto as u8);
    b.u8(outline.line as u8);
    b.u8(outline.sides.is_some() as u8);
    if let Some(sides) = &outline.sides {
        sides_of(b, sides);
    }
}

/// GRID's body: its track lists and areas as strings.
fn write_grid(b: &mut Writer, grid: &crate::node::Grid) {
    for s in [&grid.columns, &grid.rows, &grid.areas, &grid.auto_columns, &grid.auto_rows] {
        b.str(s.as_deref());
    }
}

/// GRID_PLACEMENT's body: its four lines (kind, integer, name).
fn write_grid_placement(b: &mut Writer, place: &crate::node::GridPlacement) {
    for line in [&place.row_start, &place.row_end, &place.column_start, &place.column_end] {
        b.u32(line.kind.0);
        b.i32(line.integer);
        b.str(line.name.as_deref());
    }
}

/// RADII_PERCENT's and RADII_Y_PERCENT's body: the four corners from the top left, clockwise.
fn write_corners(b: &mut Writer, pct: &crate::ui::UiCorners) {
    b.f64(pct.top_left);
    b.f64(pct.top_right);
    b.f64(pct.bottom_right);
    b.f64(pct.bottom_left);
}

/// MEDIA's body: a video's address, its playing flags, then its sizing and controls flags.
fn write_media(b: &mut Writer, video: &crate::node::Media) {
    b.str(video.address.as_deref());
    b.u8((video.controls as u8) | (video.autoplay as u8) << 1 | (video.looping as u8) << 2 | (video.muted as u8) << 3);
    // A second byte (format 13 too, read only when there): 1 its width the video's own, 2 its height, 4
    // controlslist nofullscreen, 8 noplaybackrate, 16 disablepictureinpicture (what FrogLight sizes and draws the
    // controls by, as the C# view does), 32 an address of the web asked for once it is to play.
    let token = |t: &str| video.controls_list.iter().any(|c| c == t);
    b.u8(
        (video.auto_width as u8)
            | (video.auto_height as u8) << 1
            | (token("nofullscreen") as u8) << 2
            | (token("noplaybackrate") as u8) << 3
            | (video.no_picture_in_picture as u8) << 4
            | (video.on_play as u8) << 5,
    );
    // Then its object-fit and object-position, when they are not a video's own (read only when there).
    if let Some((size, position)) = &video.fit {
        b.str(Some(size));
        b.str(Some(position));
    }
}

/// GAUGE's body: value, range and optimum, indeterminate, colour.
fn write_gauge(b: &mut Writer, g: &crate::node::Gauge) {
    for v in [g.value, g.min, g.max, g.low, g.high, g.optimum] {
        b.f64(v);
    }
    b.u8(g.indeterminate as u8);
    b.u32(g.rgba);
}

/// Whether a node has a CHOICE: a list box, option, checkbox, radio button or drop-down list, or any other disabled
/// control (a file input's button, which is a box in one).
fn has_choice(n: &crate::node::Node) -> bool {
    n.disabled && (n.control != crate::node::Control::None || n.name.as_deref() == Some("::file-selector-button"))
        || matches!(
            n.control,
            crate::node::Control::ListBox
                | crate::node::Control::ListOption
                | crate::node::Control::Checkbox
                | crate::node::Control::Radio
                | crate::node::Control::Select
        )
}

/// IFRAME's body: which strings and delays follow, its flags, then them.
fn write_iframe(b: &mut Writer, f: &crate::node::Iframe) {
    let strings = [&f.source, &f.file, &f.url, &f.srcdoc, &f.name, &f.title];
    let mut present = 0u8;
    for (i, s) in strings.iter().enumerate() {
        if s.is_some() {
            present |= 1 << i;
        }
    }
    present |= (f.suspend_after.is_some() as u8) << 6 | (f.unload_after.is_some() as u8) << 7;
    b.u8(present);
    // Flags: 1 scripts, 2 no scrolling, 4 lazy, 8 web view, 16 kept alive, 32 its sandbox read (always, from
    // this compiler: a record without it is an older one, its origin unknown), 64 an opaque origin, 128 a last byte: its
    // referrer policy, and above it what its sandbox keeps its page from.
    let last = f.referrer_policy | f.kept << 4;
    b.u8(
        (f.scripts as u8)
            | (f.no_scrolling as u8) << 1
            | (f.lazy as u8) << 2
            | (f.webview as u8) << 3
            | (f.keep_alive as u8) << 4
            | (f.sandbox_known as u8) << 5
            | (f.opaque_origin as u8) << 6
            | ((last != 0) as u8) << 7,
    );
    for s in strings.into_iter().flatten() {
        b.str(Some(s));
    }
    for v in [f.suspend_after, f.unload_after].into_iter().flatten() {
        b.f64(v);
    }
    // (With flag 128 only.)
    if last != 0 {
        b.u8(last);
    }
}

/// TRANSITIONS' body: how many, then each a property, a duration and a delay in milliseconds, a timing function.
fn write_transitions(b: &mut Writer, transitions: &[crate::motion::TransitionSpec]) {
    b.i32(transitions.len() as i32);
    for spec in transitions {
        b.str(Some(&spec.property));
        b.f64(spec.duration);
        b.f64(spec.delay);
        easing_of(b, &spec.easing);
    }
}

/// A list of numbers: how many (an i32), then each a double.
fn write_numbers(b: &mut Writer, numbers: &[f64]) {
    b.i32(numbers.len() as i32);
    for &v in numbers {
        b.f64(v);
    }
}

/// CLIP_PATH's body: its kind, fill rule, lengths, then a path's data to the end.
fn write_clip_path(b: &mut Writer, clip: &crate::clip_path::ClipPath) {
    b.u8(clip.kind);
    b.u8(clip.even_odd as u8);
    b.u16(clip.values.len() as u16);
    for length in &clip.values {
        b.f32(length.px as f32);
        b.f32(length.percent as f32);
    }
    if let Some(path) = &clip.path {
        b.bytes.extend_from_slice(path.as_bytes());
    }
}

/// Floats one after the other, no count.
fn write_floats(b: &mut Writer, floats: &[f32]) {
    for &f in floats {
        b.f32(f);
    }
}

/// SCROLLBAR's body: its flags, the colours they say follow, the thumb's radius and inset.
fn write_scrollbar(b: &mut Writer, bar: &crate::computed::CompiledScrollbar) {
    use scrollbar_flag::*;
    let colours = [(THUMB, bar.thumb), (TRACK, bar.track), (THUMB_HOVER, bar.thumb_hover), (THUMB_ACTIVE, bar.thumb_active)];
    let mut flags = 0;
    for (flag, on) in [(HIDDEN, bar.hidden), (THIN, bar.thin), (WEBKIT, bar.webkit)] {
        flags |= if on { flag } else { 0 };
    }
    for (flag, colour) in colours {
        flags |= if colour.is_some() { flag } else { 0 };
    }
    b.u8(flags);
    for colour in colours.iter().filter_map(|c| c.1) {
        b.u32(colour);
    }
    b.f32(bar.thumb_radius as f32);
    b.f32(bar.thumb_inset as f32);
}

/// ANIMATIONS' body: its own opacity when an animation moves it, then each animation and its keyframes.
fn write_animations(b: &mut Writer, animated_opacity: Option<f64>, animations: &[crate::motion::Animation]) {
    b.u8(animated_opacity.is_some() as u8);
    if let Some(own) = animated_opacity {
        b.f64(own);
    }
    b.i32(animations.len() as i32);
    for a in animations {
        b.str(Some(&a.name));
        b.f64(a.duration);
        b.f64(a.delay);
        b.f64(a.iterations);
        b.u8(a.direction as u8);
        b.u8(a.fill as u8);
        b.u8(a.paused as u8);
        b.u32(a.fields);
        // The lengths its keyframes move (format 11).
        let kinds = a.lengths.as_deref().unwrap_or(&[]);
        b.i32(kinds.len() as i32);
        for &kind in kinds {
            b.u8(kind);
        }
        b.i32(a.frames.len() as i32);
        for k in &a.frames {
            write_keyframe(b, k);
        }
    }
}

/// On the unit of a keyframe's length: what the length has beside its number follows (`UiLength::reserved`: the percentage
/// of `calc(10px + 10%)`), before the number. Without it, it has nothing.
pub const LENGTH_WHOLE: u32 = 1 << 31;

/// An animation's keyframe in ANIMATIONS: its offset, colours, transformation, opacity, easing, lengths and font.
fn write_keyframe(b: &mut Writer, k: &crate::motion::Keyframe) {
    b.f64(k.offset);
    b.u32(k.rgba);
    b.u32(k.border_rgba);
    b.u32(k.text_rgba);
    let m = &k.transform;
    for v in [m.a, m.b, m.c, m.d, m.e, m.f, m.ew, m.fw, m.eh, m.fh] {
        b.f64(v);
    }
    b.f64(k.opacity);
    easing_of(b, &k.easing);
    // Its lengths in the order of the length kinds (format 11), when it has them.
    let lengths = k.lengths.as_deref().unwrap_or(&[]);
    b.i32(lengths.len() as i32);
    for l in lengths {
        // (A sum's percentage, and what else a length has beside its number: `LENGTH_WHOLE`.)
        if l.reserved != 0 {
            b.u32(l.unit.0 | LENGTH_WHOLE);
            b.u32(l.reserved);
        } else {
            b.u32(l.unit.0);
        }
        b.f64(l.value);
    }
    // Its font's size, line height and letter spacing (format 12), when it has one.
    b.u8(k.font.is_some() as u8);
    if let Some(font) = &k.font {
        b.f64(font.size);
        b.f64(font.line_height);
        b.f64(font.letter_spacing);
    }
}

/// ANIMATION_TRANSFORMS' body: each animation's keyframes' transformation functions.
fn write_animation_transforms(b: &mut Writer, animations: &[crate::motion::Animation]) {
    b.i32(animations.len() as i32);
    for a in animations {
        b.i32(a.frames.len() as i32);
        for k in &a.frames {
            write_numbers(b, &k.transform_source.as_deref().map(|t| t.encode()).unwrap_or_default());
        }
    }
}

/// ANIMATION_SHADOWS' body: each animation's keyframes' shadows (-1 for none).
fn write_animation_shadows(b: &mut Writer, animations: &[crate::motion::Animation]) {
    b.i32(animations.len() as i32);
    for a in animations {
        b.i32(a.frames.len() as i32);
        for k in &a.frames {
            let Some(shadows) = &k.shadows else {
                b.i32(-1);
                continue;
            };
            let count = shadows.len().min(255);
            b.i32(count as i32);
            for s in &shadows[..count] {
                shadow(b, s);
            }
        }
    }
}

/// ANIMATION_VISIBILITY's body: each animation's keyframes' visibility.
fn write_animation_visibility(b: &mut Writer, animations: &[crate::motion::Animation]) {
    b.i32(animations.len() as i32);
    for a in animations {
        b.i32(a.frames.len() as i32);
        for k in &a.frames {
            b.u8(k.visibility);
        }
    }
}

/// ANIMATION_GAPS' body: what each keyframe of each animation leaves out.
fn write_animation_gaps(b: &mut Writer, animations: &[crate::motion::Animation]) {
    b.i32(animations.len() as i32);
    for a in animations {
        b.i32(a.gaps.len() as i32);
        for bits in a.gaps.iter().flat_map(|gap| [gap.skipped, gap.neutral]) {
            // (A u64, its low half first.)
            b.u32(bits as u32);
            b.u32((bits >> 32) as u32);
        }
    }
}

/// ANIMATION_ALONG's body: what each animation goes along that is not the clock.
fn write_animation_along(b: &mut Writer, animations: &[crate::motion::Animation]) {
    b.i32(animations.len() as i32);
    for a in animations {
        b.u8(a.along.is_some() as u8);
        for text in a.along.iter().flat_map(|along| [&along.timeline, &along.from, &along.to]) {
            b.str(Some(text));
        }
    }
}

/// ANIMATION_CUSTOM's body: each animation's custom properties and their keys.
fn write_animation_custom(b: &mut Writer, animations: &[crate::motion::Animation]) {
    b.i32(animations.len() as i32);
    for a in animations {
        b.i32(a.discrete.len() as i32);
        for d in &a.discrete {
            b.str(Some(&d.property));
            b.i32(d.keys.len() as i32);
            for (offset, easing, value) in &d.keys {
                b.f64(*offset);
                easing_of(b, easing);
                // (2: a neutral keyframe, the element's own value with it, which a reader that does not move the property
                // reads as the keyframe's.)
                b.u8(if value.is_some() { 1 } else if d.own.is_some() { 2 } else { 0 });
                if let Some(value) = value.as_ref().or(d.own.as_ref()) {
                    b.str(Some(value));
                }
            }
        }
    }
}

/// DATE_INPUT's body: its type, read-only, value, then each field's kind, range, step, value, placeholder and symbols.
fn write_date_input(b: &mut Writer, date: &crate::dates::DateInput) {
    b.u8(crate::dates::date_type_code(&date.ty));
    b.u8(date.read_only as u8);
    b.str(Some(&date.value));
    b.i32(date.fields.len() as i32);
    for f in &date.fields {
        b.u8(crate::dates::date_kind_code(f.kind));
        b.i32(f.minimum);
        b.i32(f.maximum);
        b.i32(f.step);
        b.i32(f.step_base);
        b.u8(f.value.is_some() as u8);
        b.i32(f.value.unwrap_or(0));
        b.str(Some(&f.placeholder));
        let symbols = f.symbols.as_deref().unwrap_or(&[]);
        b.i32(symbols.len() as i32);
        for symbol in symbols {
            b.str(Some(symbol));
        }
    }
}

/// BOX_SHADOW's body: how many shadows (255 at most), then each.
fn write_box_shadows(b: &mut Writer, shadows: &[crate::node::Shadow]) {
    let count = shadows.len().min(255);
    b.u8(count as u8);
    for s in &shadows[..count] {
        shadow(b, s);
    }
}

/// A timing function: 0 linear (its points: input, output), 1 cubic-bezier (x1 y1 x2 y2), 2 steps (count, position).
fn easing_of(b: &mut Writer, easing: &crate::motion::Easing) {
    use crate::motion::Easing;
    match easing {
        Easing::CubicBezier(x1, y1, x2, y2) => {
            b.u8(1);
            for v in [*x1, *y1, *x2, *y2] {
                b.f64(v);
            }
        }
        Easing::Steps(count, position) => {
            b.u8(2);
            b.i32(*count);
            b.u8(*position as u8);
        }
        Easing::Linear(points) => {
            b.u8(0);
            b.i32(points.len() as i32);
            for (input, output) in points {
                b.f64(*input);
                b.f64(*output);
            }
        }
    }
}

fn text_style(b: &mut Writer, t: &TextStyle) {
    b.f64(t.font_size);
    b.u32(t.rgba);
    b.f64(t.line_height);
    b.f64(t.letter_spacing);
    // Its lines (format 13: 1 under, 2 over, 4 through; a reader of the underline alone took any bit as it), and 8 for no font
    // smoothing, 16 for letters never joined (a reader without them leaves the bits).
    b.u8(t.underline as u8 | (t.overline as u8) << 1 | (t.line_through as u8) << 2 | (t.unsmoothed as u8) << 3 | (t.unligated as u8) << 4);
    b.str(t.face.as_deref());
}

fn sides_of(b: &mut Writer, sides: &BorderSides) {
    for side in [&sides.top, &sides.right, &sides.bottom, &sides.left] {
        b.u8(side.line as u8);
        b.u32(side.rgba);
        b.u32(side.inner_rgba);
    }
}

fn border_image(b: &mut Writer, border: &crate::node::BorderImage) {
    use crate::node::BorderImageLength::{Auto, Number, Percent, Px};
    image(b, &border.image);
    for length in border.slice.iter().chain(&border.width).chain(&border.outset) {
        let (unit, value) = match *length {
            Auto => (0, 0.0),
            Number(v) => (1, v),
            Px(v) => (2, v),
            Percent(v) => (3, v),
        };
        b.u8(unit);
        b.f32(value);
    }
    b.u8(border.fill as u8);
    b.u8(border.repeat[0]);
    b.u8(border.repeat[1]);
}

fn image(b: &mut Writer, image: &Image) {
    b.str(Some(&image.address));
    b.u8(image.is_background as u8);
    b.str(Some(&image.size));
    b.str(Some(&image.position));
    b.str(Some(&image.repeat));
    b.f64(image.alpha);
    // The background layer under it (format 13), and the ones under that.
    b.u8(image.under.is_some() as u8);
    if let Some(under) = &image.under {
        self::image(b, under);
    }
}

/// The deepest tree the core lays out, its root included (`LF_UI_MAX_DEPTH`), read from the core's ABI header when the
/// compiler is built: the two never differ. The compiled tree goes deeper (the HTML parser nests 512 deep, as Chromium);
/// `core_parents` flattens what the core is handed to it (audit of 2026-11-25, D2).
pub const CORE_MAX_DEPTH: usize = header_define(include_str!("../../lilyframe-ui/include/lilyframe_ui.h"), b"#define LF_UI_MAX_DEPTH ");

/// The number a C header defines after `name` (its `u` suffix left); the build fails when it has none.
const fn header_define(header: &str, name: &[u8]) -> usize {
    let h = header.as_bytes();
    let mut i = 0;
    while i + name.len() <= h.len() {
        let mut j = 0;
        while j < name.len() && h[i + j] == name[j] {
            j += 1;
        }
        if j == name.len() {
            let (mut k, mut value) = (i + j, 0usize);
            while k < h.len() && h[k].is_ascii_digit() {
                value = value * 10 + (h[k] - b'0') as usize;
                k += 1;
            }
            assert!(k > i + j, "the define has no number");
            return value;
        }
        i += 1;
    }
    panic!("the core's header does not define it");
}

/// Each node's parent's place in the tree the core is handed (-1 for the root, at depth 1): its own parent's, except
/// under a node at `CORE_MAX_DEPTH`, which has none there: its nodes go beside it, under its parent, as the HTML parser
/// puts an element past 512 beside the deepest one. The pre-order is still one, so a node keeps its place (the states'
/// patches name nodes by it). The C# LilyCoreTree.Parents.
pub fn core_parents<P: Places + ?Sized>(tree: &Tree, nodes: &[NodeId], index: &P) -> Vec<i32> {
    core_tree(tree, nodes, index).0
}

/// `core_parents`, and why the page cannot be handed to the core so (None: it can): a node flattened beside an element
/// would no longer get what that element does to what it holds (`lost_by_flattening`), unless a display: none hides it
/// anyway. The audit of 2026-11-25's decision (N6); the C# LilyCoreTree.Compute.
pub fn core_tree<P: Places + ?Sized>(tree: &Tree, nodes: &[NodeId], index: &P) -> (Vec<i32>, Option<String>) {
    let mut parents: Vec<i32> = Vec::with_capacity(nodes.len());
    let mut depths: Vec<usize> = Vec::with_capacity(nodes.len());
    // Whether a node is display: none or under one, in the compiled tree.
    let mut none: Vec<bool> = Vec::with_capacity(nodes.len());
    let mut refused = None;
    for &n in nodes {
        // (One of the top layer's boxes: under the first of them, `Tree::placed`.)
        let own = tree.placed_parent(n).and_then(|p| index.place_of(p)).unwrap_or(-1);
        let mut parent = own;
        if parent >= 0 && depths[parent as usize] >= CORE_MAX_DEPTH {
            if refused.is_none()
                && !none[own as usize]
                && let Some(what) = lost_by_flattening(&tree[nodes[own as usize]])
            {
                refused = Some(format!(
                    "the page nests deeper than the core lays out ({CORE_MAX_DEPTH} levels) under an element whose {what} what is past that depth would lose"
                ));
            }
            parent = parents[parent as usize];
        }
        depths.push(if parent < 0 { 1 } else { depths[parent as usize] + 1 });
        parents.push(parent);
        none.push((own >= 0 && none[own as usize]) || tree[n].style.display == crate::ui::UiDisplay::None);
    }
    (parents, refused)
}

/// Why the tree under `root` cannot be handed to the core flattened (`core_tree`); None when it can.
pub fn core_refusal(tree: &Tree, root: NodeId) -> Option<String> {
    let nodes = tree.placed(root);
    let index: HashMap<NodeId, i32> = nodes.iter().enumerate().map(|(i, &n)| (n, i as i32)).collect();
    core_tree(tree, &nodes, &index).1
}

/// What `node` does to what it holds that a node flattened beside it would no longer get: its clip (overflow other than
/// visible; paint containment is compiled as one), its group opacity, its filter, its transform, its positioning
/// (absolute, fixed or sticky; relative when its insets move it: the compiler's anonymous boxes are relative with none),
/// a negative margin (floated or not) or text-indent, which keep content off screen; an animation that moves its
/// transform, its opacity or a length, which the host plays on its node and no restyle checks (the audit of 2026-11-25,
/// M-1-bis: an animation to opacity: 0 or translateX(-9999px) drew what flattening put beside it). The C#
/// LilyCoreTree.Lost.
pub fn lost_by_flattening(node: &crate::node::Node) -> Option<&'static str> {
    use crate::ui::{UiEdgeLengths, UiLength, UiLengthUnit, UiPosition};
    let s = &node.style;
    let negative = |l: &UiLength| match l.bounds() {
        Some((a, b)) => a < 0.0 || b < 0.0,
        None => l.unit != UiLengthUnit::Auto && l.value < 0.0,
    };
    if !crate::ui::lot48::overflow_visible(s.overflow) {
        Some("overflow clip")
    } else if node.group_opacity.is_some_and(|o| o < 1.0) {
        Some("opacity")
    } else if node.filter.is_some() {
        Some("filter")
    } else if !s.transform.is_none() {
        Some("transform")
    } else if matches!(s.position, UiPosition::Absolute | UiPosition::Fixed | UiPosition::Sticky)
        || (s.position == UiPosition::Relative && s.inset != UiEdgeLengths::Auto)
    {
        Some("position")
    } else if [&s.margin.left, &s.margin.top, &s.margin.right, &s.margin.bottom].into_iter().any(negative) {
        // A drawer kept off screen by a negative margin, floated or not (the audit's counter-check, M-2).
        Some("negative margin")
    } else if negative(&s.text_indent) {
        // Its first line pushed off screen (M-2).
        Some("negative text-indent")
    } else if node.motion.as_ref().and_then(|m| m.animations.as_ref()).is_some_and(|all| {
        use crate::motion::field::{LENGTH, OPACITY, TRANSFORM};
        all.iter().any(|a| a.fields & (TRANSFORM | OPACITY | LENGTH) != 0)
    }) {
        // M-1-bis: refused at load, as the effect it may reach would be.
        Some("animation")
    } else {
        None
    }
}

/// Whether the core is handed `id` hidden: past `CORE_MAX_DEPTH` (the tree's top at 1), under an element at that depth
/// or deeper that is display: none, which flattening puts it beside: what a display: none holds is not shown (the
/// audit of 2026-11-25's decision, N6). The C# LilyCoreTree.Hidden.
pub fn core_hidden(tree: &Tree, id: NodeId) -> bool {
    let mut depth: usize = 1;
    let mut at = tree.placed_parent(id);
    while let Some(p) = at {
        depth += 1;
        at = tree.placed_parent(p);
    }
    // The ancestors at CORE_MAX_DEPTH or deeper: the first depth - CORE_MAX_DEPTH up from it.
    let mut ancestor = tree.placed_parent(id);
    for _ in 0..depth.saturating_sub(CORE_MAX_DEPTH) {
        let Some(a) = ancestor else { break };
        if tree[a].style.display == crate::ui::UiDisplay::None {
            return true;
        }
        ancestor = tree.placed_parent(a);
    }
    false
}

/// Whether flattening puts what `id` holds beside it: `id` is at the core's deepest level or past it, the tree's top at
/// 1 (`core_parents`). The C# LilyCoreTree.FlattensChildren.
pub fn flattens_children(tree: &Tree, id: NodeId) -> bool {
    let mut depth: usize = 1;
    let mut at = tree.placed_parent(id);
    while let Some(p) = at {
        depth += 1;
        if depth >= CORE_MAX_DEPTH {
            return true;
        }
        at = tree.placed_parent(p);
    }
    depth >= CORE_MAX_DEPTH
}

/// Whether `id` or one of its ancestors is display: none.
fn under_none(tree: &Tree, id: NodeId) -> bool {
    let mut at = Some(id);
    while let Some(n) = at {
        if tree[n].style.display == crate::ui::UiDisplay::None {
            return true;
        }
        at = tree[n].parent;
    }
    false
}

/// What a restyle patched (`patched`), with what flattening puts beside a patched node: its descendants, which a style
/// hiding it hides (`core_hidden`); and why the page cannot be shown so when the restyle gives such a node what
/// flattening would lose (`lost_by_flattening`, the node not under a display: none). A state, a width or a script's
/// change hid nothing past the core's depth, and could give an element there an effect the load refuses (the audit's
/// counter-check of 2026-11-25, M-1). The C# LilyCoreTree.WithFlattened.
pub fn with_flattened(tree: &Tree, patched: &std::collections::HashSet<NodeId>) -> (std::collections::HashSet<NodeId>, Option<String>) {
    let mut all = patched.clone();
    let mut refusal = None;
    for &n in patched {
        if tree[n].children.is_empty() || !flattens_children(tree, n) {
            continue;
        }
        if refusal.is_none()
            && !under_none(tree, n)
            && let Some(what) = lost_by_flattening(&tree[n])
        {
            refusal = Some(format!(
                "the page nests deeper than the core lays out ({CORE_MAX_DEPTH} levels) under an element whose {what} what is past that depth would lose"
            ));
        }
        all.extend(tree.descendants_and_self(n));
    }
    (all, refusal)
}

/// The nodes a bundle holds, in pre-order: each one's parent's place (-1 for the root) and its record; no deeper than the
/// core lays out (`core_parents`).
pub fn node_records(tree: &Tree, root: NodeId) -> Vec<(i32, Vec<u8>)> {
    let nodes = tree.placed(root);
    let mut index = vec![-1; tree.nodes.len()];
    for (place, &n) in nodes.iter().enumerate() {
        index[n] = place as i32;
    }
    let (parents, _) = core_tree(tree, &nodes, &index);
    parents.into_iter().zip(&nodes).map(|(parent, &n)| (parent, record(tree, n, &index))).collect()
}

/// The bundle's `NODE` section body: the count, then each node's parent's place and record (`node_records`).
pub fn node_section(tree: &Tree, root: NodeId) -> Vec<u8> {
    let records = node_records(tree, root);
    let mut w = Writer { bytes: Vec::with_capacity(4 + records.iter().map(|(_, record)| 4 + record.len()).sum::<usize>()) };
    w.i32(records.len() as i32);
    for (parent, record) in &records {
        w.i32(*parent);
        w.raw(record);
    }
    w.bytes
}

/// A NODE section body read back: each node's parent and properties.
pub fn read_nodes(body: &[u8]) -> Vec<(i32, Vec<(u16, Vec<u8>)>)> {
    let count = i32::from_le_bytes(body[0..4].try_into().unwrap()) as usize;
    let mut at = 4;
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        let parent = i32::from_le_bytes(body[at..at + 4].try_into().unwrap());
        at += 4;
        let props = u16::from_le_bytes(body[at..at + 2].try_into().unwrap()) as usize;
        at += 2;
        let mut list = Vec::with_capacity(props);
        for _ in 0..props {
            let tag = u16::from_le_bytes(body[at..at + 2].try_into().unwrap());
            let len = i32::from_le_bytes(body[at + 2..at + 6].try_into().unwrap()) as usize;
            at += 6;
            list.push((tag, body[at..at + len].to_vec()));
            at += len;
        }
        out.push((parent, list));
    }
    out
}

/// Two style records of one length: the fields whose bytes differ, each with both its byte runs, in field order.
fn style_differences(p: &[u8], q: &[u8]) -> String {
    let fields = crate::ui::STYLE_FIELDS;
    let mut seen: Vec<usize> = Vec::new();
    for j in 0..p.len() {
        if p[j] != q[j] {
            let f = fields.iter().rposition(|f| f.1 <= j).unwrap();
            if !seen.contains(&f) {
                seen.push(f);
            }
        }
    }
    let detail: Vec<String> = seen
        .iter()
        .map(|&f| {
            let start = fields[f].1;
            let end = fields.get(f + 1).map_or(p.len(), |n| n.1);
            format!("{} {:02x?} vs {:02x?}", fields[f].0, &p[start..end], &q[start..end])
        })
        .collect();
    detail.join("; ")
}

/// What differs between two NODE section bodies, node by node (a style field by its name), at most `max` lines.
pub fn describe_differences(ours: &[u8], theirs: &[u8], max: usize) -> Vec<String> {
    let (a, b) = (read_nodes(ours), read_nodes(theirs));
    let mut lines = Vec::new();
    if a.len() != b.len() {
        lines.push(format!("{} nodes here, {} in C#", a.len(), b.len()));
    }
    let text = |props: &[(u16, Vec<u8>)], tag: u16| props.iter().find(|p| p.0 == tag).map(|p| String::from_utf8_lossy(&p.1).into_owned()).unwrap_or_default();
    for k in 0..a.len().min(b.len()) {
        if lines.len() >= max {
            break;
        }
        let (x, y) = (&a[k], &b[k]);
        if x == y {
            continue;
        }
        let name = format!("{} '{}'", text(&y.1, prop::NAME), text(&y.1, prop::TEXT).chars().take(24).collect::<String>());
        if x.0 != y.0 {
            lines.push(format!("node {k} {name}: parent {} here, {} in C#", x.0, y.0));
        }
        let tags: Vec<u16> = x.1.iter().map(|p| p.0).collect();
        let theirs_tags: Vec<u16> = y.1.iter().map(|p| p.0).collect();
        if tags != theirs_tags {
            lines.push(format!("node {k} {name}: props {tags:?} here, {theirs_tags:?} in C#"));
        }
        for (p, q) in x.1.iter().zip(y.1.iter()) {
            if p.0 != q.0 || p.1 == q.1 {
                continue;
            }
            if p.0 == prop::STYLE && p.1.len() == q.1.len() {
                lines.push(format!("node {k} {name}: style {}", style_differences(&p.1, &q.1)));
            } else {
                lines.push(format!("node {k} {name}: prop {} {:?} here, {:?} in C#", p.0, String::from_utf8_lossy(&p.1), String::from_utf8_lossy(&q.1)));
            }
        }
    }
    lines
}

/// A filter's steps (FILTER_STEPS): a byte, how many, then each, a byte its kind and its numbers (the C# `Steps`).
fn steps(b: &mut Writer, filter: &crate::filter::NodeFilter) {
    b.u8(filter.ops.len() as u8);
    for op in &filter.ops {
        b.u8(op.kind as u8);
        match op.kind {
            crate::filter::FilterOpKind::Matrix => {
                for f in op.matrix.0 {
                    b.f32(f);
                }
            }
            crate::filter::FilterOpKind::Blur => b.f32(op.sigma),
            crate::filter::FilterOpKind::Apart => b.u32(op.rgba),
            // (A side: how far it goes, then its light as a grey and how much it hides.)
            crate::filter::FilterOpKind::Depth => {
                b.f32(op.dx);
                b.f32(op.dy);
                b.u32(op.rgba);
            }
            crate::filter::FilterOpKind::DropShadow | crate::filter::FilterOpKind::TextShadow => {
                b.f32(op.dx);
                b.f32(op.dy);
                b.f32(op.sigma);
                b.u32(op.rgba);
            }
        }
    }
}
