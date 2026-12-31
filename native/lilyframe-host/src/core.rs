//! The core's C ABI (document ABI 33, text ABI 2) as this crate calls it: the structures of `lilyframe_ui.h`, written
//! out with their offsets checked, and the exports, resolved against the `lilyframe_ui` crate linked into this one.
#![allow(dead_code)]

use core::ffi::c_void;

use crate::style::Style;

/// Document ABI 40: the style's text-indent, word-spacing (38), font-kerning (39); a font size may be 0 (40); a
/// length may be a `calc()` of px and a percentage (41, unit 7), the text flags at 932 (41).
/// MathML Core (42): display math and the operation's math record.
/// 43: the identity is a transformation (only all zero is none), `paint_flags` at 684 under the RGBA field
/// (`PAINT_FLAG_OUTLINE`, the compiler sets it with an outline), and the `PAINT_OUTLINE` command for such a node, at which
/// the view draws its ring (`View::paint_outline`).
/// 44: multi-column layout, the operation's `lf_ui_multicol` (`lf_ui_op` 1120 bytes) and `PAINT_COLUMN_RULE`.
/// 45: the style's `orphans`, `widows` and `baseline_flags` (936 to 944, under the display field), the stacking
/// context's paint flag, elliptical corners' `radii_y` (944 to 976, under RADII; the paint command's at 104,
/// `PaintCommand` 120 bytes; `lf_ui_op` 1160): bundles' styles are 936 bytes, read zero-extended (the initial values,
/// circular corners), until the compilers write them; the view still draws a corner's horizontal radius on both axes.
/// 46: `lf_ui_box` ends with the box where it is drawn, through the transformations (`LayoutBox::drawn_*`, 264 bytes).
/// 49: the style's `contain` word's `LF_UI_CONTAIN_COMPRESSIBLE` (bit 8, no CSS value): a form control's percentage
/// width compresses in a min-content width; the compiler writes it in the style it compiles, the host passes it on.
/// 50: text-orientation, text-combine-upright, column-height (`lf_ui_multicol` 40 bytes, `lf_ui_op` 1168),
/// column-wrap and avoid-break flags, scrollbar-gutter, overflow-clip-margin, hidden borders; text ABI 3. The host
/// sends their initial values until the compilers write them.
/// 52: a float's `shape-outside`, a string of the batch's text (`shape_offset`, `shape_length`), and what a node is to
/// depth, another (`depth_offset`, `depth_length`; `lf_ui_op` 1184 bytes).
/// Added to it: the `contain` word's `LF_UI_CONTAIN_SETTLES` (`CONTAIN_SETTLES`), a box painted from a whole device pixel.
pub const DOCUMENT_ABI: u32 = 52;
/// `LF_UI_CONTAIN_SETTLES`: the box, and what is in it, is painted from a whole device pixel (`View::settled`).
pub const CONTAIN_SETTLES: u32 = 1 << 10;
/// `LF_UI_EXTRA_MATH` (document ABI 42): an insert or a patch sets the node's MathML layout.
pub const EXTRA_MATH: u32 = 1;
/// `LF_UI_EXTRA_MULTICOL` (document ABI 44): an insert or a patch sets the node's columns.
pub const EXTRA_MULTICOL: u32 = 2;
/// `LF_UI_EXTRA_SHAPE` (document ABI 52): an insert or a patch of the display sets the float's shape.
pub const EXTRA_SHAPE: u32 = 4;
/// `LF_UI_EXTRA_DEPTH` (document ABI 52): an insert or a patch says what the node is to depth.
pub const EXTRA_DEPTH: u32 = 8;
/// The most operations one batch carries (`LF_UI_MAX_OPERATIONS`); a document holds up to 2^20 nodes.
pub const MAX_OPERATIONS: usize = 10_000;
/// The text of a batch from which the next begins: half the most the core takes (`LF_UI_MAX_TEXT_BYTES`), room for what
/// one more box says.
pub const FULL_TEXT: usize = 1 << 23;
pub const DOCUMENT_MAX_NODES: u32 = 1 << 20;
/// `LF_UI_MEASURE_EXACTLY`: the side the core fixed.
pub const MEASURE_EXACTLY: u32 = 1;
pub const TEXT_ABI: u32 = 4;

pub const OK: u32 = 0;
pub const BUFFER_TOO_SMALL: u32 = 7;

pub const OP_INSERT: u32 = 1;
pub const OP_PATCH: u32 = 2;
/// Moves `target` under `parent` (before `before`, or last); fields and semantics 0, a zero style.
pub const OP_MOVE: u32 = 3;
/// Takes `target` and everything under it out of the document.
pub const OP_REMOVE_SUBTREE: u32 = 4;
pub const REF_NONE: u32 = 0;
pub const REF_EXISTING: u32 = 1;
pub const REF_INSERTED: u32 = 2;
pub const NO_OPERATION: u32 = u32::MAX;

pub const PAINT_FILL: u32 = 1;
pub const PAINT_BORDER: u32 = 2;
pub const PAINT_TEXT: u32 = 3;
pub const PAINT_CONTENT: u32 = 4;
pub const PAINT_PUSH_CLIP: u32 = 5;
pub const PAINT_POP_CLIP: u32 = 6;
/// Draw what follows, until the matching POP_TRANSFORM, through a matrix (document ABI 37): a b c d in the radii (top
/// left, top right, bottom right, bottom left), e f in the rectangle's position, x' = a x + c y + e, y' = b x + d y + f;
/// the commands inside as laid out, within the transformations already pushed.
pub const PAINT_PUSH_TRANSFORM: u32 = 7;
pub const PAINT_POP_TRANSFORM: u32 = 8;
/// A PUSH_TRANSFORM's flags (document ABI 52): a plane seen in depth, in place of a matrix (`planes`), in the 3D rendering
/// context of the plane it comes in.
pub const PAINT_PLANE: u32 = 1;
pub const PAINT_PLANE_INSIDE: u32 = 2;
/// Document ABI 44: a rule between two columns (`node` the container, `rect` the rule, `rgba`, `content` its style).
pub const PAINT_COLUMN_RULE: u32 = 10;
/// Document ABI 43: a node's outline (its border box in `rect`), where Chromium paints it; the host draws the ring.
pub const PAINT_OUTLINE: u32 = 9;
/// `LF_UI_PAINT_FLAG_OUTLINE` (document ABI 43), in the style's `paint_flags` (684).
pub const PAINT_FLAG_OUTLINE: u32 = 1;
/// `LF_UI_PAINT_FLAG_STACKING_CONTEXT` (document ABI 45): a stacking context the core does not see (`isolation`, ...),
/// which the compilers mark.
pub const PAINT_FLAG_STACKING_CONTEXT: u32 = 2;
/// `LF_UI_CONTAIN_FIRST_LINE` (document ABI 52): with `display: none`, a node of its block's first line alone.
pub const CONTAIN_FIRST_LINE: u32 = 1 << 6;

pub const KEY_FOCUS_NEXT: u32 = 4;
pub const KEY_FOCUS_PREVIOUS: u32 = 5;
pub const KEY_FOCUS_NODE: u32 = 6;
pub const KEY_BLUR: u32 = 7;
pub const KEY_INPUT_FOCUS_VISIBLE: u32 = 2;

pub const FOCUS_FOCUSABLE: u32 = 1;
pub const ROLE_BUTTON: u32 = 1;
pub const ROLE_LINK: u32 = 5;
pub const ROLE_TEXT_FIELD: u32 = 7;
pub const USER_SELECT_NONE: u32 = 1;
pub const USER_SELECT_TEXT: u32 = 2;
pub const POINTER_EDITABLE: u32 = 1;
/// `pointer-events: none`: never hit (its children still may be).
pub const POINTER_NONE: u32 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[repr(C)]
pub struct NodeId {
    pub document: u64,
    pub slot: u32,
    pub generation: u32,
}

impl NodeId {
    pub fn is_none(&self) -> bool {
        self.document == 0 && self.slot == 0 && self.generation == 0
    }
}

#[derive(Debug, Clone, Copy, Default)]
#[repr(C)]
pub struct NodeRef {
    pub kind: u32,
    pub operation: u32,
    pub id: NodeId,
}

impl NodeRef {
    pub fn existing(id: NodeId) -> Self {
        Self { kind: REF_EXISTING, operation: 0, id }
    }
    pub fn inserted(operation: u32) -> Self {
        Self { kind: REF_INSERTED, operation, id: NodeId::default() }
    }
}

#[derive(Clone)]
#[repr(C)]
pub struct Op {
    pub kind: u32,
    pub fields: u32,
    pub target: NodeRef,
    pub parent: NodeRef,
    pub before: NodeRef,
    pub style: Style,
    pub semantics: u32,
    /// `LF_UI_EXTRA_*` (document ABI 42).
    pub extras: u32,
    /// A MathML box's layout, with [`EXTRA_MATH`].
    pub math: Math,
    /// A box's columns, with [`EXTRA_MULTICOL`] (document ABI 44).
    pub multicol: Multicol,
    /// A float's shape in the batch's text, with [`EXTRA_SHAPE`] (document ABI 52).
    pub shape_offset: u32,
    pub shape_length: u32,
    /// What the node is to depth, in the batch's text, with [`EXTRA_DEPTH`] (document ABI 52).
    pub depth_offset: u32,
    pub depth_length: u32,
}

/// `lf_ui_multicol` (document ABI 44): a multi-column container's `column-count` (0 auto), flags
/// (`LF_UI_MULTICOL_*`), `column-width` (0 auto) and rule (width, colour, `LF_UI_RULE_*` style); a child's flags.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[repr(C)]
pub struct Multicol {
    pub column_count: u32,
    pub flags: u32,
    pub column_width: f64,
    pub rule_width: f64,
    pub rule_rgba: u32,
    pub rule_style: u32,
    /// `column-height` (document ABI 50): 0 is auto.
    pub column_height: f64,
}

/// `lf_ui_math` (document ABI 42): a MathML box's kind (`LF_UI_MATH_*`, 0 for none), flags and parameters in
/// points (the bundle's MATH prop, 49).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[repr(C)]
pub struct Math {
    pub kind: u32,
    pub flags: u32,
    pub params: [f32; 14],
}

impl Op {
    /// The extras word for a node's math (none without one).
    pub fn extras_of(math: &Math) -> u32 {
        if math.kind == 0 { 0 } else { EXTRA_MATH }
    }

    /// The same with its float's shape, where it has one (its place in the batch's text).
    pub fn shaped(mut self, (offset, length): (u32, u32)) -> Self {
        if length > 0 {
            self.extras |= EXTRA_SHAPE;
            (self.shape_offset, self.shape_length) = (offset, length);
        }
        self
    }

    /// The same saying what the node is to depth (`depth`'s place in the batch's text, empty for a flat box); as it was
    /// without one.
    pub fn seen(mut self, depth: Option<(u32, u32)>) -> Self {
        if let Some((offset, length)) = depth {
            self.extras |= EXTRA_DEPTH;
            (self.depth_offset, self.depth_length) = (offset, length);
        }
        self
    }
}

/// `LF_UI_MULTICOL_*` bits (document ABI 44): a container's fill, a child's span and breaks, and any box's
/// `box-decoration-break: clone` (bit 9).
pub const MULTICOL_FLAGS: u32 = 0b11_1111_1111;
/// `LF_UI_MAX_ANCHOR_NAMES`, `LF_UI_MAX_ANCHOR_FALLBACKS`: what an anchor record holds at most (document ABI 52).
pub const MAX_ANCHOR_NAMES: usize = 8;
pub const MAX_ANCHOR_FALLBACKS: usize = 16;
/// `LF_UI_MAX_ANCHOR_RECORD`.
pub const MAX_ANCHOR_RECORD: usize = 8192;
/// `LF_UI_MULTICOL_MAX_COUNT`.
pub const MULTICOL_MAX_COUNT: u32 = 65535;
/// `LF_UI_RULE_OUTSET`, the last rule style.
pub const RULE_STYLE_LAST: u32 = 9;

impl Multicol {
    /// What the core takes (lilyframe_ui.h, document ABI 44): a count up to 65535, finite widths from 0 to 1e9, known
    /// flags and rule styles.
    pub fn valid(&self) -> bool {
        let width = |w: f64| w.is_finite() && (0.0..=1e9).contains(&w);
        self.column_count <= MULTICOL_MAX_COUNT
            && self.flags & !MULTICOL_FLAGS == 0
            && width(self.column_width)
            && width(self.rule_width)
            && width(self.column_height)
            && self.flags & 0b110_0000 != 0b110_0000
            && self.rule_style <= RULE_STYLE_LAST
    }

    /// Whether it makes its box a multi-column container (the core's `Multicol::is_container`).
    pub fn is_container(&self) -> bool {
        self.column_count > 0 || self.column_width > 0.0 || self.column_height > 0.0
    }

    /// The extras word for a node's columns (none without them).
    pub fn extras_of(multicol: Option<&Multicol>) -> u32 {
        if multicol.is_some_and(|m| *m != Multicol::default()) { EXTRA_MULTICOL } else { 0 }
    }
}

#[derive(Debug, Clone, Copy, Default)]
#[repr(C)]
pub struct BatchResult {
    pub document_revision: u64,
    pub scene_revision: u64,
    pub error_node: NodeId,
    pub inserted_count: u32,
    pub command_count: u32,
    pub error_operation: u32,
    pub placed_count: u32,
}

#[derive(Debug, Clone, Copy, Default)]
#[repr(C)]
pub struct SceneCommand {
    pub kind: u32,
    pub rgba: u32,
    pub node: NodeId,
    pub last: NodeId,
    pub after: NodeId,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, Copy, Default)]
#[repr(C)]
pub struct SceneItem {
    pub id: NodeId,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub rgba: u32,
    /// [`SCENE_UNSEEN`].
    pub flags: u32,
}

/// The box is neither drawn nor hit (`position-visibility`): `LF_UI_SCENE_UNSEEN`.
pub const SCENE_UNSEEN: u32 = 1;

#[derive(Debug, Clone, Copy, Default)]
#[repr(C)]
pub struct SceneInfo {
    pub document_revision: u64,
    pub scene_revision: u64,
    pub item_count: u32,
    pub reserved: u32,
}

#[derive(Debug, Clone, Copy, Default)]
#[repr(C)]
pub struct PaintRect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

#[derive(Debug, Clone, Copy, Default)]
#[repr(C)]
pub struct PaintCommand {
    pub kind: u32,
    pub rgba: u32,
    pub node: NodeId,
    pub rect: PaintRect,
    /// top-left, top-right, bottom-right, bottom-left
    pub radii: [f32; 4],
    /// left, top, right, bottom
    pub border: [f32; 4],
    pub content: u64,
    pub font: u32,
    pub first_glyph: u32,
    pub glyph_count: u32,
    pub font_size: f32,
    pub baseline: f32,
    /// PUSH_TRANSFORM: `PAINT_PLANE`, `PAINT_PLANE_INSIDE`.
    pub flags: u32,
    /// The corners' vertical radii (document ABI 45), as `radii`.
    pub radii_y: [f32; 4],
}

#[derive(Debug, Clone, Copy, Default)]
#[repr(C)]
pub struct PaintGlyph {
    /// With `GLYPH_UPRIGHT` where it stands upright on a vertical line.
    pub codepoint: u32,
    pub x: f32,
}

/// `LF_UI_GLYPH_UPRIGHT`.
const GLYPH_UPRIGHT: u32 = 1 << 31;

impl PaintGlyph {
    /// Its character's code.
    pub fn code(&self) -> u32 {
        self.codepoint & !GLYPH_UPRIGHT
    }

    pub fn character(&self) -> Option<char> {
        char::from_u32(self.code())
    }

    pub fn upright(&self) -> bool {
        self.codepoint & GLYPH_UPRIGHT != 0
    }
}

#[derive(Debug, Clone, Copy, Default)]
#[repr(C)]
pub struct PaintInfo {
    pub document_revision: u64,
    pub scene_revision: u64,
    pub command_count: u32,
    pub glyph_count: u32,
    pub clip_depth: u32,
    pub reserved: u32,
}

#[derive(Debug, Clone, Copy, Default)]
#[repr(C)]
pub struct KeyInput {
    pub kind: u32,
    pub key: u32,
    pub modifiers: u32,
    pub flags: u32,
    pub codepoint: u32,
    pub reserved: u32,
    pub node: NodeId,
}

#[derive(Debug, Clone, Copy, Default)]
#[repr(C)]
pub struct KeyEvent {
    pub kind: u32,
    pub input: u32,
    pub key: u32,
    pub modifiers: u32,
    pub codepoint: u32,
    pub flags: u32,
    pub target: NodeId,
    pub path_start: u32,
    pub path_length: u32,
}

#[derive(Debug, Clone, Copy, Default)]
#[repr(C)]
/// A node's boxes as the CSSOM View reads them (`lf_ui_box`, document ABI 26; the drawn box, 46). `x`..`height` are
/// the border box as laid out with the scroll offsets, `drawn_*` where it is drawn, through the transformations.
pub struct LayoutBox {
    pub node: NodeId,
    pub flags: u32,
    pub reserved: u32,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    /// Left, top, right, bottom each.
    pub margin: [f64; 4],
    pub border: [f64; 4],
    pub padding: [f64; 4],
    pub client_width: f64,
    pub client_height: f64,
    pub scroll_width: f64,
    pub scroll_height: f64,
    pub scroll_x: f64,
    pub scroll_y: f64,
    pub offset_parent: NodeId,
    pub offset_x: f64,
    pub offset_y: f64,
    pub drawn_x: f64,
    pub drawn_y: f64,
    pub drawn_width: f64,
    pub drawn_height: f64,
}

/// `lf_ui_tree_node` (`lf_ui_document_read_tree`, additive to document ABI 49): one node of a document's whole tree, in
/// tree pre-order; its strings in the call's text buffer.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[repr(C)]
pub struct TreeNode {
    pub node: NodeId,
    /// The parent's entry, `u32::MAX` for the root.
    pub parent: u32,
    pub depth: u32,
    pub role: u32,
    /// `TREE_TEXT`, `TREE_LABEL`.
    pub flags: u32,
    pub text_start: u32,
    pub text_length: u32,
    pub label_start: u32,
    pub label_length: u32,
}

/// `lf_ui_tree_info`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[repr(C)]
pub struct TreeInfo {
    pub document_revision: u64,
    pub node_count: u32,
    pub text_bytes: u32,
}

/// A text leaf: `text_start`, `text_length` name its string.
pub const TREE_TEXT: u32 = 1;
/// `label_start`, `label_length` name its label.
pub const TREE_LABEL: u32 = 2;

pub const BOX_LAID_OUT: u32 = 1;
pub const BOX_SCROLLS: u32 = 2;
pub const BOX_FIXED: u32 = 4;
pub const BOX_INLINE: u32 = 8;

/// `lf_ui_scroll` (document ABI 18): a scroll container, where it is scrolled and how far it scrolls.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
#[repr(C)]
pub struct Scroll {
    pub node: NodeId,
    pub x: f64,
    pub y: f64,
    pub max_x: f64,
    pub max_y: f64,
    /// 0 or less: how far it scrolls left and up, where its content goes that way (`direction: rtl`).
    pub min_x: f64,
    pub min_y: f64,
}

impl Scroll {
    /// Whether it scrolls across, or down.
    pub fn moves(&self, across: bool) -> bool {
        let (least, most) = self.range(across);
        most > least
    }

    /// The least and the most offset along x or y.
    pub fn range(&self, across: bool) -> (f64, f64) {
        if across { (self.min_x, self.max_x) } else { (self.min_y, self.max_y) }
    }
}

#[derive(Debug, Clone, Copy, Default)]
#[repr(C)]
pub struct PointerResult {
    pub scene_revision: u64,
    pub count: u32,
    pub error_input: u32,
    pub path_count: u32,
    pub reserved: u32,
}

/// `lf_ui_point`: a point in the document's coordinates.
#[derive(Debug, Clone, Copy, Default)]
#[repr(C)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

/// `lf_ui_cursor`: the node a point hits (all zero for none), its cursor keyword (`auto` resolved) and its image.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CursorAt {
    pub node: NodeId,
    pub cursor: u32,
    pub image: u32,
}

const _: () = assert!(size_of::<CursorAt>() == 24);

#[derive(Debug, Clone, Copy, Default)]
#[repr(C)]
pub struct FontMetrics {
    pub pixel_size: f64,
    pub ascent: f64,
    pub descent: f64,
    pub line_gap: f64,
    pub missing_advance: f64,
    /// Text ABI 3: the lowercase x's height, 0 when unknown.
    pub x_height: f64,
    /// The capitals' height (text ABI 4), 0 when unknown.
    pub cap_height: f64,
}

#[derive(Debug, Clone, Copy, Default)]
#[repr(C)]
pub struct GlyphAdvance {
    pub codepoint: u32,
    pub reserved: u32,
    pub advance: f64,
}

#[derive(Debug, Clone, Copy, Default)]
#[repr(C)]
pub struct KernPair {
    pub left: u32,
    pub right: u32,
    pub adjustment: f64,
}

/// `lf_ui_font_traits`: the height of its text's emphasis marks, the em's part over the baseline and `FONT_*` flags.
#[derive(Debug, Clone, Copy, Default)]
#[repr(C)]
pub struct FontTraits {
    pub over: f64,
    pub under: f64,
    pub em_ascent: f64,
    pub flags: u32,
    pub reserved: u32,
    pub upright: f64,
}

/// `LF_UI_FONT_SPLIT_KERNING`.
pub const FONT_SPLIT_KERNING: u32 = 1;

#[derive(Debug, Clone, Copy, Default)]
#[repr(C)]
pub struct TextStyleRaw {
    pub font_size: f64,
    pub line_height: f64,
    pub letter_spacing: f64,
}

#[derive(Debug, Clone, Copy, Default)]
#[repr(C)]
pub struct MeasureAxis {
    pub mode: u32,
    pub reserved: u32,
    pub size: f64,
}

#[derive(Debug, Clone, Copy, Default)]
#[repr(C)]
pub struct MeasureRequest {
    pub node: NodeId,
    pub content: u64,
    pub width: MeasureAxis,
    pub height: MeasureAxis,
}

#[derive(Debug, Clone, Copy, Default)]
#[repr(C)]
pub struct Size {
    pub width: f64,
    pub height: f64,
}

pub enum Document {}
pub enum TextFont {}

pub type MeasureFn = Option<unsafe extern "C" fn(*mut c_void, *const MeasureRequest, u32, *mut Size) -> u32>;

// The structures as the header lays them out.
const _: () = {
    assert!(size_of::<NodeId>() == 16);
    assert!(size_of::<NodeRef>() == 24);
    assert!(size_of::<Op>() == 1184);
    assert!(std::mem::offset_of!(Op, shape_offset) == 1168);
    assert!(std::mem::offset_of!(Op, depth_offset) == 1176);
    assert!(std::mem::offset_of!(Op, multicol) == 1128);
    assert!(size_of::<Multicol>() == 40);
    assert!(size_of::<Math>() == 64);
    assert!(core::mem::offset_of!(Op, style) == 80);
    assert!(core::mem::offset_of!(Op, semantics) == 1056);
    assert!(size_of::<BatchResult>() == 48);
    assert!(size_of::<SceneCommand>() == 88);
    assert!(size_of::<SceneItem>() == 56);
    assert!(size_of::<SceneInfo>() == 24);
    assert!(size_of::<PaintCommand>() == 120);
    assert!(core::mem::offset_of!(PaintCommand, content) == 72);
    assert!(core::mem::offset_of!(PaintCommand, baseline) == 96);
    assert!(size_of::<PaintGlyph>() == 8);
    assert!(size_of::<PaintInfo>() == 32);
    assert!(size_of::<KeyInput>() == 40);
    assert!(size_of::<KeyEvent>() == 48);
    assert!(size_of::<PointerResult>() == 24);
    assert!(size_of::<Scroll>() == 64);
    assert!(size_of::<LayoutBox>() == 264);
    assert!(size_of::<TreeNode>() == 48);
    assert!(size_of::<TreeInfo>() == 16);
    assert!(size_of::<Style>() == crate::style::STYLE_SIZE);
    assert!(size_of::<FontMetrics>() == 56);
    assert!(size_of::<GlyphAdvance>() == 16);
    assert!(size_of::<KernPair>() == 16);
    assert!(size_of::<FontTraits>() == 40);
    assert!(size_of::<TextStyleRaw>() == 24);
    assert!(size_of::<MeasureRequest>() == 56);
};

// The core is linked in (this crate depends on lilyframe_ui); these resolve to its #[no_mangle] exports.
#[allow(clashing_extern_declarations)]
unsafe extern "C" {
    pub fn lf_ui_document_abi_version() -> u32;
    pub fn lf_ui_document_create(abi: u32, reserve: u32, out: *mut *mut Document) -> u32;
    pub fn lf_ui_document_destroy(document: *mut Document);
    pub fn lf_ui_document_apply(
        document: *mut Document,
        expected_revision: u64,
        operations: *const Op,
        operation_count: u32,
        text: *const u8,
        text_length: u32,
        inserted: *mut NodeId,
        inserted_capacity: u32,
        commands: *mut SceneCommand,
        command_capacity: u32,
        measure: MeasureFn,
        measure_context: *mut c_void,
        out: *mut BatchResult,
    ) -> u32;
    pub fn lf_ui_document_read_scene(document: *mut Document, items: *mut SceneItem, capacity: u32, out: *mut SceneInfo) -> u32;
    pub fn lf_ui_document_set_scroll(
        document: *mut Document,
        scrolls: *const Scroll,
        scroll_count: u32,
        states: *mut Scroll,
        state_capacity: u32,
        out: *mut PointerResult,
    ) -> u32;
    pub fn lf_ui_document_scroll_states(
        document: *mut Document,
        nodes: *const NodeId,
        node_count: u32,
        states: *mut Scroll,
        state_capacity: u32,
        out: *mut PointerResult,
    ) -> u32;
    pub fn lf_ui_document_read_boxes(
        document: *mut Document,
        nodes: *const NodeId,
        node_count: u32,
        boxes: *mut LayoutBox,
        box_capacity: u32,
        out: *mut PointerResult,
    ) -> u32;
    /// The same record with its place alone (flags, border box, drawn box, border, client size), the rest zero.
    pub fn lf_ui_document_read_places(
        document: *mut Document,
        nodes: *const NodeId,
        node_count: u32,
        boxes: *mut LayoutBox,
        box_capacity: u32,
        out: *mut PointerResult,
    ) -> u32;
    /// A node's boxes where they are drawn, one for each line for an inline box or a text: x, y, width and height each.
    pub fn lf_ui_document_read_client_rects(document: *mut Document, node: NodeId, rects: *mut f64, capacity: u32, count: *mut u32) -> u32;
    /// The parts a transformed box the columns broke is drawn in: each of its fragments, x, y, width and height.
    pub fn lf_ui_document_read_parts(document: *mut Document, node: NodeId, parts: *mut f64, capacity: u32, count: *mut u32) -> u32;
    /// Whether a node's box is at a point, both as laid out: on one of its lines for an inline box or a text.
    pub fn lf_ui_document_is_at(document: *mut Document, node: NodeId, x: f64, y: f64, out: *mut u32) -> u32;
    /// Each node's committed style as the host sent it (all zero for a node no longer in the document).
    pub fn lf_ui_document_read_styles(
        document: *mut Document,
        nodes: *const NodeId,
        node_count: u32,
        styles: *mut Style,
        style_capacity: u32,
        out: *mut PointerResult,
    ) -> u32;
    /// The whole tree (every live node, in pre-order), with text leaves' strings and labels.
    pub fn lf_ui_document_read_tree(
        document: *mut Document,
        nodes: *mut TreeNode,
        node_capacity: u32,
        text: *mut u8,
        text_capacity: u32,
        out: *mut TreeInfo,
    ) -> u32;
    pub fn lf_ui_document_read_paint(
        document: *mut Document,
        commands: *mut PaintCommand,
        command_capacity: u32,
        glyphs: *mut PaintGlyph,
        glyph_capacity: u32,
        out: *mut PaintInfo,
    ) -> u32;
    pub fn lf_ui_document_set_paint_window(document: *mut Document, enabled: u32, top: f64, bottom: f64) -> u32;
    pub fn lf_ui_document_set_paint_scale(document: *mut Document, scale: f64) -> u32;
    pub fn lf_ui_document_hold_layout(document: *mut Document, held: u32) -> u32;
    pub fn lf_ui_document_want_scene(document: *mut Document, wanted: u32) -> u32;
    pub fn lf_ui_document_bound_boxes(document: *mut Document, bounded: u32) -> u32;
    /// A node's anchor record (document ABI 52; `Document::sync_anchors` makes it).
    pub fn lf_ui_document_set_anchors(document: *mut Document, node: NodeId, record: *const u8, length: u32) -> u32;
    /// The containing block an inline box is for the absolute boxes in it: x, y, width and height, written for `OK` alone.
    pub fn lf_ui_document_inline_containing_block(document: *mut Document, node: NodeId, out: *mut f64) -> u32;
    pub fn lf_ui_document_sticky_room(document: *mut Document, node: NodeId, out: *mut f64) -> u32;
    /// The number a text leaf's `content` says a hyphen by (`hyphenate-character`), 0 for `-`.
    pub fn lf_ui_hyphen(text: *const u8, length: u32) -> u32;
    pub fn lf_ui_document_add_font(document: *mut Document, font: *const TextFont, out: *mut u32) -> u32;
    pub fn lf_ui_document_key_events(
        document: *mut Document,
        inputs: *const KeyInput,
        input_count: u32,
        events: *mut KeyEvent,
        event_capacity: u32,
        paths: *mut NodeId,
        path_capacity: u32,
        out: *mut PointerResult,
    ) -> u32;
    pub fn lf_ui_document_focused(document: *mut Document, out_node: *mut NodeId, out_visible: *mut u32) -> u32;
    /// The node at each point, as the core hit-tests (every box, not only those that paint; `pointer-events: none`
    /// let through; clipping and paint order kept); a node of id 0 where nothing is.
    pub fn lf_ui_document_hit_test(
        document: *mut Document,
        points: *const Point,
        point_count: u32,
        hits: *mut NodeId,
        hit_capacity: u32,
        out: *mut PointerResult,
    ) -> u32;
    /// The cursor at each point (document ABI 17): the node `lf_ui_document_hit_test` finds there and its computed
    /// cursor, `auto` resolved (0 where nothing is hit).
    pub fn lf_ui_document_cursor_at(
        document: *mut Document,
        points: *const Point,
        point_count: u32,
        cursors: *mut CursorAt,
        cursor_capacity: u32,
        out: *mut PointerResult,
    ) -> u32;
    /// `lf_ui_text_font_create_kerned` with the font's traits (added to text ABI 3).
    pub fn lf_ui_text_font_create_with(
        abi: u32,
        metrics: *const FontMetrics,
        glyphs: *const GlyphAdvance,
        glyph_count: u32,
        pairs: *const KernPair,
        pair_count: u32,
        traits: *const FontTraits,
        out: *mut *mut TextFont,
    ) -> u32;
    pub fn lf_ui_text_font_destroy(font: *mut TextFont);
    pub fn lf_ui_text_measure(
        font: *const TextFont,
        text: *const u8,
        length: u32,
        style: *const TextStyleRaw,
        request: *const MeasureRequest,
        out: *mut Size,
    ) -> u32;
}

/// Keeps the core's objects in this crate's link (its exports are only named through the block above).
#[doc(hidden)]
pub fn link() -> u32 {
    lilyframe_ui::lf_ui_document_abi_version()
}
