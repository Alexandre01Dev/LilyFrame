//! Pure-Rust retained document: a transactional mutation core over flexbox-styled nodes, laid out
//! by the flex engine (`flex`) with results reused across commits.
//!
//! This module has no FFI (see `ffi/document.rs`), renderer, DOM or CSS. It produces the renderer's display list
//! (`paint`) and owns its text leaves' strings and fonts.
//! The committed boxes are bit for bit those of `flex::compute_layout` on the same tree; see
//! `UiDocument` for how a batch recomputes only what it can have changed.
#![forbid(unsafe_code)]

use std::cell::OnceCell;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::flex::pass::{LayoutSource, PassError, Workspace};
use crate::flex::{self, Constraints, FlexError};
use crate::layout::{MAX_COORDINATE, MAX_DEPTH};
use crate::text::{self, Font, LineHeight, TextStyle};

pub(crate) const MAX_OPERATIONS: usize = 10_000;
/// Live nodes (and arena slots) one document holds: a bound on its indices, not on its memory (a full page of
/// Wikipedia has some 30,000 nodes, the flat layout's 10,000 refused it). Storage grows by need and fails with
/// `AllocationFailed` first.
pub const MAX_DOCUMENT_NODES: usize = 1 << 20;
/// Fonts one document holds (they are never removed before the document).
pub const MAX_FONTS: usize = 1024;
/// UTF-8 bytes of one text leaf, and of a batch's text.
pub const MAX_TEXT_BYTES: usize = 1 << 24;
/// Bound cumulative removed-node visits and move ancestry checks in one transaction: as many ancestry checks as
/// the deepest moves of a full batch take, which also lets one batch remove a whole document.
const MAX_TRANSACTION_WORK: usize = MAX_OPERATIONS * MAX_DEPTH as usize;
const _: () = assert!(MAX_DOCUMENT_NODES < MAX_TRANSACTION_WORK);

static NEXT_DOCUMENT_EPOCH: AtomicU64 = AtomicU64::new(1);

/// Stable only within one loaded module process and one document epoch.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct NodeId {
    epoch: u64,
    slot: u32,
    generation: u32,
}

impl NodeId {
    /// The arena slot, useful for diagnostics but not as a standalone identity.
    pub const fn slot(self) -> u32 {
        self.slot
    }

    /// The slot generation, useful for diagnostics but not as a standalone identity.
    pub const fn generation(self) -> u32 {
        self.generation
    }

    /// The process-unique document epoch this identifier belongs to (never zero).
    pub const fn document(self) -> u64 {
        self.epoch
    }

    /// Rebuild an identifier from its ABI parts. Validity is checked when the identifier is used.
    pub(crate) const fn from_parts(epoch: u64, slot: u32, generation: u32) -> Self {
        Self {
            epoch,
            slot,
            generation,
        }
    }
}

/// A node's style: its flexbox layout style, its paint (colors, corner radii), and its content: none, a leaf the
/// host measures, or a text the document sets itself.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Style {
    pub layout: flex::Style,
    /// Background, packed RGBA (red in the high byte), carried to the display list; it never affects layout.
    pub rgba: u32,
    /// `Some(key)` for a measured leaf (an image, a host-drawn text): its content box is sized by the [`Measurer`] the
    /// batch is applied with, and `key` names that content for the host. The document keeps the measurer's answers
    /// until the node's style or key changes, so a host gives content a new key whenever it changes.
    pub content: Option<u64>,
    /// Border color, every side; the widths are the layout's border. Paint only.
    pub border_rgba: u32,
    /// Text color of a text leaf. Paint only.
    pub text_rgba: u32,
    /// Corner radii of the border box, in points: the horizontal ones (and the vertical ones of a circular corner).
    /// Paint only.
    pub radii: Corners,
    /// The vertical radii of elliptical corners (document ABI 45, `border-radius: 10px / 20px`): a corner's 0 takes its
    /// horizontal radius, a circular corner, as in every style before (a square one is 0 in `radii`). Paint only.
    pub radii_y: Corners,
    /// CSS `z-index`: `None` is `auto`. An integer makes a positioned box, or a flex item, a stacking context
    /// painted in that layer of its parent context (CSS 2 Appendix E). Paint and hit-testing only.
    pub z_index: Option<i32>,
    /// `Some` for a text leaf: the document holds its string, sets it in one of its fonts and measures it itself.
    pub text: Option<Text>,
    /// Whether the node takes focus, and its place in the sequential (Tab) order, as HTML's `tabindex`: `None`
    /// is not focusable; a negative index is focusable (by a click or the host) but skipped by Tab; 0 comes in
    /// tree order after every positive index, which come first, by value, then in tree order.
    pub focus: Option<i32>,
    /// The node's accessibility role.
    pub role: Role,
    /// Accessibility states, [`access`] bits. `DISABLED` also keeps the node from taking focus.
    pub access: u32,
    /// The accessible name, when the host gives one; like a text leaf's string, it comes from the batch's text and
    /// the document holds it.
    pub label: Option<Label>,
    /// A block container's line boxes: the strut of its own font (on every line it lays out, as CSS's), and the
    /// alignment of its lines (`style.align`). Without it, lines are as tall as what they hold and at the start.
    pub strut: Option<Strut>,
    /// A forced line break (`<br>`): an inline-level leaf with no content.
    pub line_break: bool,
    /// A grid container's track lists and template areas, a grid item's line names (`None` without any).
    pub grid: Option<GridText>,
    /// CSS `cursor` (document ABI 17): a [`cursor`] keyword (`INHERIT`, the parent's) and an image the host
    /// registered (0 for none), which the keyword stands in for when the host cannot show it.
    pub cursor: u8,
    pub cursor_image: u32,
    /// CSS `user-select`, a [`user_select`] value.
    pub user_select: u8,
    /// [`pointer_flags`] bits: editable, `pointer-events: none`.
    pub pointer: u32,
    /// CSS `transform` (document ABI 37), with `transform-origin`, `translate`, `rotate` and `scale` folded in by the
    /// host; `None` is `none`. A transformed box is a stacking context; paint and hit-testing only (CSS Transforms 1
    /// §3: it does not change layout). The identity is a transformation too (document ABI 43: `transform: scale(1)`
    /// makes a stacking context and contains absolute and fixed boxes, as Chromium).
    pub transform: Option<Transform>,
    /// The box has an outline (document ABI 43, `LF_UI_PAINT_OUTLINE`): the display list gives an `Outline` command
    /// where Chromium paints it, and the host draws the ring around the command's border box (its width, style,
    /// colour and offset are the host's). Paint only.
    pub outline: bool,
    /// The box is a stacking context for a reason the core does not see (document ABI 45,
    /// `LF_UI_PAINT_FLAG_STACKING_CONTEXT`): `isolation: isolate`, a `mix-blend-mode`, `opacity` below 1, a `filter`,
    /// a `clip-path` or a mask, `contain: paint`, `will-change` of such a property, as the host's compiler finds them.
    /// It is painted as a transformed box is, at its `z-index` (0 for auto). Paint and hit-testing only: it changes no
    /// layout (the containing blocks some of those make are not given by it).
    pub stacking_context: bool,
    /// A MathML box's layout (document ABI 42): its kind and parameters, for a `display: math` box; `None` for
    /// any other (a `display: math` box without one is a row).
    pub math: Option<flex::MathStyle>,
    /// A multi-column container's columns, or a box's place among them (document ABI 44, `LF_UI_EXTRA_MULTICOL`);
    /// `None` for neither.
    pub multicol: Option<flex::Multicol>,
}

/// A box's transformation (document ABI 37): a 2D affine map of the points of its border box, relative to the box's
/// top left corner, whose translation is affine in the border box's size (percentages of `translate` and of
/// `transform-origin` are of it): `x' = a x + c y + e + ew w + eh h`, `y' = b x + d y + f + fw w + fh h` for a border
/// box `w` by `h`. 3D functions come flattened, as a box without `perspective` is drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Transform {
    pub a: f64,
    pub b: f64,
    pub c: f64,
    pub d: f64,
    pub e: f64,
    pub f: f64,
    pub ew: f64,
    pub fw: f64,
    pub eh: f64,
    pub fh: f64,
}

impl Transform {
    pub const IDENTITY: Transform = Transform {
        a: 1.0,
        b: 0.0,
        c: 0.0,
        d: 1.0,
        e: 0.0,
        f: 0.0,
        ew: 0.0,
        fw: 0.0,
        eh: 0.0,
        fh: 0.0,
    };

    /// It only moves the box, by lengths (no percentage of its size): the same map for any border box, its fragments'.
    pub fn translates(&self) -> bool {
        (self.a, self.b, self.c, self.d) == (1.0, 0.0, 0.0, 1.0) && (self.ew, self.fw, self.eh, self.fh) == (0.0, 0.0, 0.0, 0.0)
    }

    /// It only moves the box and scales it along the axes, without flipping it: what the display list carries in its
    /// rectangles (`Map`); any other is not drawn transformed yet.
    pub fn axis_aligned(&self) -> bool {
        self.b == 0.0 && self.c == 0.0 && self.a > 0.0 && self.d > 0.0
    }

    /// The absolute map a border box `(x, y, w, h)` makes of it, any transformation: `[a, b, c, d, e, f]` with
    /// `x' = a x + c y + e`, `y' = b x + d y + f` (the box's corner and its size folded into the translation).
    pub fn absolute(&self, x: f64, y: f64, width: f64, height: f64) -> [f64; 6] {
        let e = self.e + self.ew * width + self.eh * height;
        let f = self.f + self.fw * width + self.fh * height;
        [
            self.a,
            self.b,
            self.c,
            self.d,
            x - self.a * x - self.c * y + e,
            y - self.b * x - self.d * y + f,
        ]
    }

    /// The map of absolute points a border box `(x, y, w, h)` makes of it, when axis-aligned: `x' = sx x + tx`,
    /// `y' = sy y + ty` as `(sx, sy, tx, ty)`.
    pub fn axis_map(&self, x: f64, y: f64, width: f64, height: f64) -> (f64, f64, f64, f64) {
        let e = self.e + self.ew * width + self.eh * height;
        let f = self.f + self.fw * width + self.fh * height;
        (self.a, self.d, x - self.a * x + e, y - self.d * y + f)
    }
}

/// CSS `cursor` keywords (CSS UI 4 §5.1), in its order, after `INHERIT` (no value of its own: its parent's; the
/// root's is `AUTO`).
pub mod cursor {
    pub const INHERIT: u8 = 0;
    pub const AUTO: u8 = 1;
    pub const DEFAULT: u8 = 2;
    pub const NONE: u8 = 3;
    pub const CONTEXT_MENU: u8 = 4;
    pub const HELP: u8 = 5;
    pub const POINTER: u8 = 6;
    pub const PROGRESS: u8 = 7;
    pub const WAIT: u8 = 8;
    pub const CELL: u8 = 9;
    pub const CROSSHAIR: u8 = 10;
    pub const TEXT: u8 = 11;
    pub const VERTICAL_TEXT: u8 = 12;
    pub const ALIAS: u8 = 13;
    pub const COPY: u8 = 14;
    pub const MOVE: u8 = 15;
    pub const NO_DROP: u8 = 16;
    pub const NOT_ALLOWED: u8 = 17;
    pub const GRAB: u8 = 18;
    pub const GRABBING: u8 = 19;
    pub const ALL_SCROLL: u8 = 20;
    pub const COL_RESIZE: u8 = 21;
    pub const ROW_RESIZE: u8 = 22;
    pub const N_RESIZE: u8 = 23;
    pub const E_RESIZE: u8 = 24;
    pub const S_RESIZE: u8 = 25;
    pub const W_RESIZE: u8 = 26;
    pub const NE_RESIZE: u8 = 27;
    pub const NW_RESIZE: u8 = 28;
    pub const SE_RESIZE: u8 = 29;
    pub const SW_RESIZE: u8 = 30;
    pub const EW_RESIZE: u8 = 31;
    pub const NS_RESIZE: u8 = 32;
    pub const NESW_RESIZE: u8 = 33;
    pub const NWSE_RESIZE: u8 = 34;
    pub const ZOOM_IN: u8 = 35;
    pub const ZOOM_OUT: u8 = 36;
    /// The last keyword.
    pub const LAST: u8 = ZOOM_OUT;
}

/// CSS `user-select` values (CSS UI 4 §6.1).
pub mod user_select {
    pub const AUTO: u8 = 0;
    pub const NONE: u8 = 1;
    pub const TEXT: u8 = 2;
    pub const ALL: u8 = 3;
    pub const CONTAIN: u8 = 4;
}

/// [`super::Style::pointer`] bits.
pub mod pointer_flags {
    /// Editable content (a text field, `contenteditable`), with its subtree: its `auto` cursor is `text`.
    pub const EDITABLE: u32 = 1 << 0;
    /// `pointer-events: none`: never the target of a pointer (its children still can be).
    pub const NONE: u32 = 1 << 1;
    pub const ALL: u32 = (1 << 2) - 1;
}

/// The cursor at a point (`UiDocument::cursor_at`): the node hit, if any, and its computed cursor, `auto`
/// resolved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CursorAt {
    pub node: Option<NodeId>,
    pub keyword: u8,
    pub image: u32,
}

/// A grid container's track lists and template areas and a grid item's line names (document ABI 16, the syntax of
/// [`crate::grid`]): in a mutation, each string's UTF-8 bytes in the batch's text (empty for none); in a committed
/// style, every `start` counts the node's grid string changes and each part keeps its length (as [`Label`]). The
/// document holds the strings, one after the other with a NUL between them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GridText {
    /// By [`grid_part`].
    pub parts: [Label; grid_part::COUNT],
}

/// The parts of a [`GridText`].
pub mod grid_part {
    pub const TEMPLATE_COLUMNS: usize = 0;
    pub const TEMPLATE_ROWS: usize = 1;
    pub const TEMPLATE_AREAS: usize = 2;
    pub const AUTO_COLUMNS: usize = 3;
    pub const AUTO_ROWS: usize = 4;
    /// The names of `grid-row-start`, `-end`, `grid-column-start` and `-end`.
    pub const ROW_START: usize = 5;
    pub const ROW_END: usize = 6;
    pub const COLUMN_START: usize = 7;
    pub const COLUMN_END: usize = 8;
    /// Not a grid's: a float's `shape-outside` (document ABI 52), kept as they are (`flex::pass::shape`).
    pub const SHAPE: usize = 9;
    pub const COUNT: usize = 10;
}

/// A block container's font for its line boxes: `font` (a document font, or 0 for none: only the alignment) set
/// with `style`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Strut {
    pub font: u32,
    pub style: TextStyle,
}

/// An accessible name: in a mutation, its UTF-8 bytes in the batch's text; in a committed style, `start` counts
/// the node's name changes and `length` is its length (as [`Text`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Label {
    pub start: u32,
    pub length: u32,
}

/// Accessibility roles (`LF_UI_ROLE_*`), a subset of ARIA's.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u32)]
pub enum Role {
    /// No role of its own: a generic container, or presentation.
    #[default]
    None = 0,
    Button = 1,
    Checkbox = 2,
    Radio = 3,
    Switch = 4,
    Link = 5,
    /// Static text.
    Text = 6,
    TextField = 7,
    Heading = 8,
    Image = 9,
    List = 10,
    ListItem = 11,
    Group = 12,
    Dialog = 13,
    Slider = 14,
    ProgressBar = 15,
    Tab = 16,
    TabList = 17,
    TabPanel = 18,
    Menu = 19,
    MenuItem = 20,
    ScrollArea = 21,
}

impl Role {
    /// The role numbered `value`, if there is one.
    pub fn from_raw(value: u32) -> Option<Role> {
        const ROLES: [Role; 22] = [
            Role::None,
            Role::Button,
            Role::Checkbox,
            Role::Radio,
            Role::Switch,
            Role::Link,
            Role::Text,
            Role::TextField,
            Role::Heading,
            Role::Image,
            Role::List,
            Role::ListItem,
            Role::Group,
            Role::Dialog,
            Role::Slider,
            Role::ProgressBar,
            Role::Tab,
            Role::TabList,
            Role::TabPanel,
            Role::Menu,
            Role::MenuItem,
            Role::ScrollArea,
        ];
        ROLES.get(value as usize).copied()
    }
}

/// Accessibility state bits (`LF_UI_ACCESS_*`).
pub mod access {
    /// Not operable: it takes no focus.
    pub const DISABLED: u32 = 1 << 0;
    pub const CHECKED: u32 = 1 << 1;
    /// A tri-state check box between checked and unchecked.
    pub const MIXED: u32 = 1 << 2;
    pub const SELECTED: u32 = 1 << 3;
    /// It can expand (with `EXPANDED` when it is).
    pub const EXPANDABLE: u32 = 1 << 4;
    pub const EXPANDED: u32 = 1 << 5;
    /// Hidden from assistive technologies with its subtree, still drawn (`aria-hidden`).
    pub const HIDDEN: u32 = 1 << 6;
    pub const READ_ONLY: u32 = 1 << 7;
    pub const REQUIRED: u32 = 1 << 8;
    /// Every bit.
    pub const ALL: u32 = (1 << 9) - 1;
}

/// Four corners' radii along one axis, in points (a style's `radii` and `radii_y`, the two halves of [`Radii`]).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Corners {
    pub top_left: f64,
    pub top_right: f64,
    pub bottom_right: f64,
    pub bottom_left: f64,
}

impl Corners {
    fn canonical(self) -> Self {
        let zero = |value: f64| if value == 0.0 { 0.0 } else { value };
        Corners {
            top_left: zero(self.top_left),
            top_right: zero(self.top_right),
            bottom_right: zero(self.bottom_right),
            bottom_left: zero(self.bottom_left),
        }
    }

    fn is_valid(&self) -> bool {
        [
            self.top_left,
            self.top_right,
            self.bottom_right,
            self.bottom_left,
        ]
        .iter()
        .all(|&radius| radius.is_finite() && (0.0..=MAX_COORDINATE).contains(&radius))
    }

    pub fn is_zero(&self) -> bool {
        self.top_left == 0.0
            && self.top_right == 0.0
            && self.bottom_right == 0.0
            && self.bottom_left == 0.0
    }
}

/// A box's corners as the display list rounds them (document ABI 45: elliptical, CSS `border-radius: 10px / 20px`):
/// each corner's horizontal radius in `x`, its vertical one in `y`, in points; a corner is square when either is 0.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Radii {
    pub x: Corners,
    pub y: Corners,
}

impl Radii {
    /// Circular corners: each radius on both axes.
    pub const fn circular(radii: Corners) -> Radii {
        Radii { x: radii, y: radii }
    }

    /// No corner is rounded: each has a radius of 0 on one axis at least.
    pub fn is_square(&self) -> bool {
        let (x, y) = (self.x, self.y);
        (x.top_left == 0.0 || y.top_left == 0.0)
            && (x.top_right == 0.0 || y.top_right == 0.0)
            && (x.bottom_right == 0.0 || y.bottom_right == 0.0)
            && (x.bottom_left == 0.0 || y.bottom_left == 0.0)
    }

    /// The same corners with those not kept square (a fragment's: the corners a break cuts off are square).
    pub(crate) fn keep(self, top_left: bool, top_right: bool, bottom_right: bool, bottom_left: bool) -> Radii {
        let pick = |corners: Corners| Corners {
            top_left: if top_left { corners.top_left } else { 0.0 },
            top_right: if top_right { corners.top_right } else { 0.0 },
            bottom_right: if bottom_right { corners.bottom_right } else { 0.0 },
            bottom_left: if bottom_left { corners.bottom_left } else { 0.0 },
        };
        Radii { x: pick(self.x), y: pick(self.y) }
    }
}

/// A text leaf: its font, how it is set, and where its string is.
///
/// In a mutation, `start` and `length` give the string's UTF-8 bytes in the batch's text (on character boundaries).
/// In a committed style, the document holds the string: `length` is its length and `start` counts the node's text
/// changes, so that a new string always makes a new style (and a new measurement).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Text {
    /// A font of this document ([`UiDocument::add_font`]), numbered from 1.
    pub font: u32,
    pub style: TextStyle,
    pub start: u32,
    pub length: u32,
}

impl Style {
    fn canonicalized(self) -> Self {
        let zero = |value: f64| if value == 0.0 { 0.0 } else { value };
        let canonical = |style: TextStyle| TextStyle {
            font_size: zero(style.font_size),
            line_height: match style.line_height {
                LineHeight::Normal => LineHeight::Normal,
                LineHeight::Number(value) => LineHeight::Number(zero(value)),
                LineHeight::Length(value) => LineHeight::Length(zero(value)),
            },
            letter_spacing: zero(style.letter_spacing),
            ..style
        };
        Self {
            layout: self.layout.canonical(),
            radii: self.radii.canonical(),
            radii_y: self.radii_y.canonical(),
            text: self.text.map(|text| Text {
                style: canonical(text.style),
                ..text
            }),
            strut: self.strut.map(|strut| Strut {
                style: canonical(strut.style),
                ..strut
            }),
            ..self
        }
    }

    /// Whether the layout pass asks for this node's content size.
    fn is_measured(&self) -> bool {
        self.content.is_some() || self.text.is_some()
    }
}

/// Sizes a measured leaf's content box: L5's `IContentMeasurer`, told which node and which content it measures.
/// It must be deterministic for a content key, since the document reuses its answers.
pub trait Measurer {
    /// The size of `content` for `request`, or `None` when the host cannot answer: the batch then fails with
    /// [`RetainedError::MeasurementFailed`] and commits nothing. A non-finite or negative size is
    /// [`RetainedError::InvalidMeasurement`].
    fn measure(
        &mut self,
        node: NodeId,
        content: u64,
        request: flex::MeasureRequest,
    ) -> Option<flex::Size>;
}

/// The pass's view of the batch's measurers: text leaves are set by the document, other measured leaves by the
/// host's [`Measurer`] (slots become identities and content keys). A missing answer becomes a non-finite size (which
/// stops the pass) with `failed` or `missing` set, so it is reported as the host's.
struct Measuring<'a, 'h> {
    slots: &'a [Slot],
    styles: &'a StyleTable,
    texts: &'a strings::SlotStrings,
    fonts: &'a [Option<Arc<Font>>],
    epoch: u64,
    host: Option<&'a mut (dyn Measurer + 'h)>,
    failed: bool,
    missing: bool,
}

const NO_SIZE: flex::Size = flex::Size {
    width: f64::NAN,
    height: f64::NAN,
};

impl flex::ContentMeasurer for Measuring<'_, '_> {
    fn measure(&mut self, node: flex::NodeId, request: flex::MeasureRequest) -> flex::Size {
        let index = node.0 as usize;
        let style = &self.styles[index];
        if let Some(text) = style.text {
            // Validated when staged: the font exists and the style is in range.
            return match font_at(self.fonts, text.font) {
                Some(font) => {
                    text::measure(font, &self.texts[index], &text.style, request).unwrap_or(NO_SIZE)
                }
                None => NO_SIZE,
            };
        }
        let Some(host) = self.host.as_mut() else {
            self.missing = true;
            return NO_SIZE;
        };
        let id = NodeId {
            epoch: self.epoch,
            slot: node.0,
            generation: self.slots[index].generation,
        };
        host.measure(id, style.content.unwrap_or(0), request)
            .unwrap_or_else(|| {
                self.failed = true;
                NO_SIZE
            })
    }
    fn baseline(&mut self, node: flex::NodeId) -> Option<f64> {
        let index = node.0 as usize;
        let text = self.styles[index].text?;
        let font = font_at(self.fonts, text.font)?;
        text::first_baseline(font, &self.texts[index], &text.style)
    }

    fn last_baseline(&mut self, node: flex::NodeId, height: f64) -> Option<f64> {
        let index = node.0 as usize;
        let text = self.styles[index].text?;
        let font = font_at(self.fonts, text.font)?;
        Some(text::last_baseline(font, &text.style, height))
    }

    fn overflow_width(&mut self, node: flex::NodeId, width: f64) -> Option<f64> {
        let index = node.0 as usize;
        let text = self.styles[index].text?;
        let font = font_at(self.fonts, text.font)?;
        text::overflow_width(font, &self.texts[index], &text.style, width)
    }

    fn inline_content(&self, node: flex::NodeId) -> Option<flex::InlineContent<'_>> {
        inline_content(self.styles, self.texts, self.fonts, node.0 as usize)
    }

    fn strut(&self, node: flex::NodeId) -> Option<flex::Strut> {
        strut(&self.styles[node.0 as usize], self.fonts)
    }

    fn stops(&self, node: flex::NodeId) -> Option<text::Stops> {
        stops(&self.styles[node.0 as usize], self.fonts)
    }

    fn fitted_strut(&self, node: flex::NodeId, fit: f64) -> Option<flex::Strut> {
        fitted_strut(&self.styles[node.0 as usize], self.fonts, fit)
    }

    fn unwrapped(&self, node: flex::NodeId) -> bool {
        unwrapped(&self.styles[node.0 as usize])
    }

    fn ellipsis(&self, node: flex::NodeId) -> f64 {
        ellipsis(&self.styles[node.0 as usize], self.fonts)
    }
}

/// The font numbered `number` (from 1), when the document holds it.
fn font_at(fonts: &[Option<Arc<Font>>], number: u32) -> Option<&Arc<Font>> {
    fonts.get((number as usize).wrapping_sub(1))?.as_ref()
}

/// A leaf's content in a line: its text run, or a forced break.
fn inline_content<'a>(
    styles: &'a StyleTable,
    texts: &'a strings::SlotStrings,
    fonts: &'a [Option<Arc<Font>>],
    index: usize,
) -> Option<flex::InlineContent<'a>> {
    let style = styles.get(index)?;
    if style.line_break {
        return Some(flex::InlineContent::Break);
    }
    let text = style.text.as_ref()?;
    let font = font_at(fonts, text.font)?;
    Some(flex::InlineContent::Text {
        font,
        text: &texts[index],
        style: &text.style,
    })
}

/// The width of an ellipsis in a container's font, its letters not spaced (Chromium 152, probed).
fn ellipsis(style: &Style, fonts: &[Option<Arc<Font>>]) -> f64 {
    let Some((strut, font)) = style.strut.as_ref().and_then(|strut| Some((strut, font_at(fonts, strut.font)?))) else {
        return 0.0;
    };
    let plain = text::TextStyle { letter_spacing: 0.0, word_spacing: 0.0, ..strut.style };
    crate::inline::ellipsis_of(font, &plain).1
}

/// The tab stops of a container's lines, in its own font.
fn stops(style: &Style, fonts: &[Option<Arc<Font>>]) -> Option<text::Stops> {
    let strut = style.strut.as_ref()?;
    Some(text::Stops::of(font_at(fonts, strut.font)?, &strut.style))
}

/// Whether the lines of a box of this style do not wrap.
fn unwrapped(style: &Style) -> bool {
    style.strut.is_some_and(|strut| !strut.style.white_space.wraps())
}

/// A container's strut and line alignment.
fn strut(style: &Style, fonts: &[Option<Arc<Font>>]) -> Option<flex::Strut> {
    strut_of(style.strut?, fonts)
}

/// `strut`, its text `fit` times as large (`text-fit`).
fn fitted_strut(style: &Style, fonts: &[Option<Arc<Font>>], fit: f64) -> Option<flex::Strut> {
    let strut = style.strut?;
    strut_of(Strut { style: strut.style.fitted(fit), ..strut }, fonts)
}

fn strut_of(strut: Strut, fonts: &[Option<Arc<Font>>]) -> Option<flex::Strut> {
    let font = font_at(fonts, strut.font);
    let traits = font.map_or(Default::default(), |font| text::scaled_traits(font, &strut.style));
    Some(flex::Strut {
        metrics: font.map(|font| text::line_metrics(font, &strut.style)),
        align: strut.style.align,
        align_last: strut.style.align_last,
        justify: strut.style.justify,
        wrap_style: strut.style.wrap.style,
        area: font.map_or((0.0, 0.0), |font| text::content_area(font, &strut.style)),
        size: if font.is_some() {
            strut.style.font_size
        } else {
            0.0
        },
        x_height: font.map_or(0.0, |font| text::x_height(font, &strut.style)),
        cap_height: font.map_or(0.0, |font| text::cap_height(font, &strut.style)),
        em_ascent: traits.em_ascent,
        marks: (traits.over, traits.under),
        indent: strut.style.indent,
        bidi: strut.style.bidi,
        hollow: strut.style.hollow,
        fit: strut.style.fit,
        sideways: strut.style.orientation == text::TextOrientation::Sideways,
    })
}

/// Style fields a patch can set, one bit each (`StylePatch::fields`).
pub mod fields {
    pub const DISPLAY: u32 = 1 << 0;
    pub const DIRECTION: u32 = 1 << 1;
    pub const WRAP: u32 = 1 << 2;
    pub const JUSTIFY_CONTENT: u32 = 1 << 3;
    pub const ALIGN_ITEMS: u32 = 1 << 4;
    pub const ALIGN_SELF: u32 = 1 << 5;
    pub const ALIGN_CONTENT: u32 = 1 << 6;
    pub const POSITION: u32 = 1 << 7;
    pub const OVERFLOW: u32 = 1 << 8;
    pub const BOX_SIZING: u32 = 1 << 9;
    pub const ORDER: u32 = 1 << 10;
    pub const RGBA: u32 = 1 << 11;
    pub const GROW: u32 = 1 << 12;
    pub const SHRINK: u32 = 1 << 13;
    pub const ASPECT_RATIO: u32 = 1 << 14;
    pub const BASIS: u32 = 1 << 15;
    pub const WIDTH: u32 = 1 << 16;
    pub const HEIGHT: u32 = 1 << 17;
    pub const MIN_WIDTH: u32 = 1 << 18;
    pub const MIN_HEIGHT: u32 = 1 << 19;
    pub const MAX_WIDTH: u32 = 1 << 20;
    pub const MAX_HEIGHT: u32 = 1 << 21;
    pub const ROW_GAP: u32 = 1 << 22;
    pub const COLUMN_GAP: u32 = 1 << 23;
    pub const PADDING: u32 = 1 << 24;
    pub const MARGIN: u32 = 1 << 25;
    pub const INSET: u32 = 1 << 26;
    pub const BORDER: u32 = 1 << 27;
    /// The node's content: none, a measured leaf and its key, or a text leaf (its string, font and text style).
    pub const CONTENT: u32 = 1 << 28;
    pub const BORDER_RGBA: u32 = 1 << 29;
    pub const RADII: u32 = 1 << 30;
    pub const TEXT_RGBA: u32 = 1 << 31;
    /// Every field.
    pub const ALL: u32 = u32::MAX;
}

/// Semantic fields a patch can set, one bit each (`StylePatch::semantics`), beside the style fields.
pub mod semantic_fields {
    /// [`super::Style::focus`].
    pub const FOCUS: u32 = 1 << 0;
    /// [`super::Style::role`] and [`super::Style::access`].
    pub const ROLE: u32 = 1 << 1;
    /// [`super::Style::label`].
    pub const LABEL: u32 = 1 << 2;
    /// [`super::Style::cursor`], `cursor_image`, `user_select` and `pointer` (document ABI 17).
    pub const POINTER: u32 = 1 << 3;
    /// Every semantic field.
    pub const ALL: u32 = (1 << 4) - 1;
}

/// A field-wise patch: the fields named by `fields` and `semantics` are taken from `style`, the others are left
/// unchanged. An empty patch is a no-op.
#[derive(Clone, Copy, Debug, Default)]
pub struct StylePatch {
    pub fields: u32,
    pub semantics: u32,
    /// [`extras`] bits: the fields outside the style the patch sets (document ABI 42).
    pub extras: u32,
    pub style: Style,
}

/// The fields of a node an operation sets beside its style (`LF_UI_EXTRA_*`, document ABI 42).
pub mod extras {
    /// Its MathML layout ([`super::Style::math`]).
    pub const MATH: u32 = 1 << 0;
    /// Its columns, or its place among its parent's (document ABI 44, [`super::Style::multicol`]).
    pub const MULTICOL: u32 = 1 << 1;
    /// A float's `shape-outside` (document ABI 52, [`super::grid_part::SHAPE`]): it comes with the display, as the grid's
    /// strings do, and a display set without it has none.
    pub const SHAPE: u32 = 1 << 2;
    /// What it is to depth (document ABI 52, `super::space`): beside the mutation, by its place in the batch
    /// ([`super::Depths`]).
    pub const DEPTH: u32 = 1 << 3;
    pub const ALL: u32 = MATH | MULTICOL | SHAPE | DEPTH;
}

impl StylePatch {
    fn apply(self, style: &mut Style) {
        if self.extras & extras::MATH != 0 {
            style.math = self.style.math;
        }
        if self.extras & extras::MULTICOL != 0 {
            style.multicol = self.style.multicol;
        }
        let has = |bit: u32| self.fields & bit != 0;
        let (from, to) = (&self.style.layout, &mut style.layout);
        // The table's and the grid's fields go with the display.
        if has(fields::DISPLAY) {
            to.display = from.display;
            to.inline = from.inline;
            to.table = from.table;
            to.grid = from.grid;
            // The writing mode and the direction go with the display (document ABIs 25 and 27).
            to.writing_mode = from.writing_mode;
            to.text_direction = from.text_direction;
            // Size containment goes with the display (document ABI 29).
            to.contain = from.contain;
            to.compressible = from.compressible;
            to.anonymous = from.anonymous;
            to.settles = from.settles;
            to.contain_intrinsic_width = from.contain_intrinsic_width;
            to.contain_intrinsic_height = from.contain_intrinsic_height;
            // So does the line clamp (document ABI 32).
            to.line_clamp = from.line_clamp;
            // And a block container's `orphans` and `widows`, and where an inline-level box finds its baseline (document
            // ABI 45).
            to.orphans = from.orphans;
            to.widows = from.widows;
            to.inline_baseline = from.inline_baseline;
            style.grid = self.style.grid;
        }
        if has(fields::DIRECTION) {
            to.direction = from.direction;
        }
        if has(fields::WRAP) {
            to.wrap = from.wrap;
            to.flex_line_count = from.flex_line_count;
        }
        if has(fields::JUSTIFY_CONTENT) {
            to.justify_content = from.justify_content;
            to.justify_content_safe = from.justify_content_safe;
        }
        // A block container's justify-items and a block-level box's justify-self go with the flex alignments.
        if has(fields::ALIGN_ITEMS) {
            to.align_items = from.align_items;
            to.align_items_safe = from.align_items_safe;
            to.justify_items = from.justify_items;
        }
        if has(fields::ALIGN_SELF) {
            to.align_self = from.align_self;
            (to.align_self_safe, to.align_self_unsafe) = (from.align_self_safe, from.align_self_unsafe);
            to.justify_self = from.justify_self;
            to.justify_self_unsafe = from.justify_self_unsafe;
            to.vertical_align = from.vertical_align;
        }
        if has(fields::ALIGN_CONTENT) {
            to.align_content = from.align_content;
            (to.align_content_safe, to.align_content_unsafe) = (from.align_content_safe, from.align_content_unsafe);
        }
        if has(fields::POSITION) {
            to.position = from.position;
            to.float = from.float;
            to.initial_letter = from.initial_letter;
            to.clear = from.clear;
        }
        // The scrollbars' width goes with the overflow (document ABI 9), and what its word's high bits say (ABI 50).
        if has(fields::OVERFLOW) {
            to.overflow = from.overflow;
            to.overflow_y = from.overflow_y;
            to.scrollbar_width = from.scrollbar_width;
            to.scrollbar_gutter = from.scrollbar_gutter;
            to.overflow_clip_margin = from.overflow_clip_margin;
        }
        if has(fields::BOX_SIZING) {
            to.box_sizing = from.box_sizing;
        }
        if has(fields::ORDER) {
            to.order = from.order;
        }
        if has(fields::GROW) {
            to.grow = from.grow;
        }
        if has(fields::SHRINK) {
            to.shrink = from.shrink;
        }
        if has(fields::ASPECT_RATIO) {
            to.aspect_ratio = from.aspect_ratio;
            to.content_ratio = from.content_ratio;
        }
        if has(fields::BASIS) {
            to.basis = from.basis;
        }
        if has(fields::WIDTH) {
            to.width = from.width;
        }
        if has(fields::HEIGHT) {
            to.height = from.height;
        }
        if has(fields::MIN_WIDTH) {
            to.min_width = from.min_width;
        }
        if has(fields::MIN_HEIGHT) {
            to.min_height = from.min_height;
        }
        if has(fields::MAX_WIDTH) {
            to.max_width = from.max_width;
        }
        if has(fields::MAX_HEIGHT) {
            to.max_height = from.max_height;
        }
        if has(fields::ROW_GAP) {
            to.row_gap = from.row_gap;
        }
        if has(fields::COLUMN_GAP) {
            to.column_gap = from.column_gap;
        }
        if has(fields::PADDING) {
            to.padding = from.padding;
        }
        // margin-trim goes with the margins (document ABI 20).
        if has(fields::MARGIN) {
            to.margin = from.margin;
            to.margin_trim = from.margin_trim;
            to.text_box = from.text_box;
        }
        if has(fields::INSET) {
            to.inset = from.inset;
        }
        if has(fields::BORDER) {
            to.border = from.border;
        }
        // z-index goes with the position (it is the paint order of positioned boxes), and so does the transformation
        // (document ABI 37: a stacking context, drawn where it moves the box).
        if has(fields::POSITION) {
            style.z_index = self.style.z_index;
            style.transform = self.style.transform;
        }
        // The outline goes with the background (document ABI 43), and so does the stacking context's marker (45): paint
        // only.
        if has(fields::RGBA) {
            style.rgba = self.style.rgba;
            style.outline = self.style.outline;
            style.stacking_context = self.style.stacking_context;
        }
        if has(fields::CONTENT) {
            style.content = self.style.content;
            style.layout.replaced = self.style.layout.replaced;
            style.text = self.style.text;
            style.strut = self.style.strut;
            style.line_break = self.style.line_break;
        }
        if has(fields::BORDER_RGBA) {
            style.border_rgba = self.style.border_rgba;
        }
        if has(fields::RADII) {
            style.radii = self.style.radii;
            style.radii_y = self.style.radii_y;
        }
        if has(fields::TEXT_RGBA) {
            style.text_rgba = self.style.text_rgba;
        }
        if self.semantics & semantic_fields::FOCUS != 0 {
            style.focus = self.style.focus;
        }
        if self.semantics & semantic_fields::ROLE != 0 {
            style.role = self.style.role;
            style.access = self.style.access;
        }
        if self.semantics & semantic_fields::LABEL != 0 {
            style.label = self.style.label;
        }
        if self.semantics & semantic_fields::POINTER != 0 {
            style.cursor = self.style.cursor;
            style.cursor_image = self.style.cursor_image;
            style.user_select = self.style.user_select;
            style.pointer = self.style.pointer;
        }
        *style = style.canonicalized();
    }
}

/// A stable document ID or the operation index of an earlier `Insert` in this batch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeRef {
    Existing(NodeId),
    /// Index into the `Mutation` slice; it must name a preceding `Insert` operation.
    Inserted(usize),
}

/// Exactly the four mutation kinds supported by this safe Rust prototype.
#[derive(Clone, Copy, Debug)]
pub enum Mutation {
    Insert {
        parent: Option<NodeRef>,
        /// Insert immediately before this direct child, or append when absent.
        before: Option<NodeRef>,
        style: Style,
    },
    Patch {
        target: NodeRef,
        fields: StylePatch,
    },
    Move {
        target: NodeRef,
        parent: NodeRef,
        /// Insert immediately before this direct child, or append when absent.
        before: Option<NodeRef>,
    },
    RemoveSubtree {
        target: NodeRef,
    },
}

/// What a batch says of boxes seen in depth ([`space`]), beside its mutations: the place of an insertion or a patch in the
/// batch, in order, and where its string is in the batch's text (empty: nothing any more).
pub(crate) type Depths = [(u32, Label)];

/// Errors are returned before any committed model, IDs, revisions, or output are changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RetainedError {
    AllocationFailed,
    StaleRevision {
        expected: u64,
        actual: u64,
    },
    RevisionExhausted,
    DocumentEpochExhausted,
    InvalidOperationCount,
    NodeLimit,
    DepthLimit,
    WorkLimit,
    InvalidReference,
    WrongDocument,
    StaleId,
    InvalidParent,
    InvalidAnchor,
    RootOperation,
    Cycle,
    GenerationExhausted,
    InvalidTree,
    InvalidStyle,
    GeometryLimit,
    /// A measured leaf had to be laid out and the batch was applied without a measurer.
    MissingMeasurer,
    /// The measurer did not answer (`None`).
    MeasurementFailed,
    /// The measurer answered a non-finite or negative size.
    InvalidMeasurement,
    /// A text leaf names a font the document does not hold.
    InvalidFont,
    /// A font to remove or replace is still named by a node's text or strut.
    FontInUse,
    /// A text's range is outside the batch's text or not on character boundaries, or too long.
    InvalidText,
}

impl Style {
    /// Its border box's corner radii on both axes: `radii` and `radii_y`, a vertical 0 taking the horizontal radius.
    pub fn border_radii(&self) -> Radii {
        let (x, y) = (self.radii, self.radii_y);
        let or = |vertical: f64, horizontal: f64| if vertical == 0.0 { horizontal } else { vertical };
        Radii {
            x,
            y: Corners {
                top_left: or(y.top_left, x.top_left),
                top_right: or(y.top_right, x.top_right),
                bottom_right: or(y.bottom_right, x.bottom_right),
                bottom_left: or(y.bottom_left, x.bottom_left),
            },
        }
    }

    /// Whether the node itself may take focus (focusable and not disabled); a hidden ancestor is not considered.
    pub fn takes_focus(&self) -> bool {
        self.focus.is_some() && self.access & access::DISABLED == 0
    }
}

/// IDs returned by `Insert`, in insert-operation order. `None` means the inserted node was
/// removed later in that same batch and therefore was never published as a committed node.
#[derive(Debug, PartialEq, Eq)]
pub struct BatchResult {
    pub inserted_ids: Vec<Option<NodeId>>,
    pub document_revision: u64,
    pub scene_revision: u64,
}

/// One ordered absolute rectangle in a committed snapshot.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RetainedRect {
    pub id: NodeId,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub rgba: u32,
}

/// Borrowed safe Rust snapshot; no native pointer or cross-thread ownership is exposed.
#[derive(Clone, Copy, Debug)]
pub struct Snapshot<'a> {
    pub document_revision: u64,
    pub scene_revision: u64,
    pub rects: &'a [RetainedRect],
}

/// One renderer-facing display-list edit produced by a committed batch.
///
/// Replaying a batch's commands in order onto the previous painter-ordered display list yields the
/// new one. Structural commands come first, in operation order, and describe each intermediate step
/// (so runs and anchors refer to the list as it is when the command is applied). `Update` commands
/// follow them; each names a node that is live after the batch and carries its complete new box.
/// A run is a node and all its descendants, which are contiguous in painter (pre)order.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SceneCommand {
    /// A new node placed immediately after `after` in painter order, or first when `after` is `None`.
    /// Its box arrives in a later `Update` of the same batch unless a later command removes it.
    Insert { node: NodeId, after: Option<NodeId> },
    /// Remove the painter-order run `first..=last` (a whole subtree).
    Remove { first: NodeId, last: NodeId },
    /// Move the painter-order run `first..=last` to immediately after `after` (never inside the run).
    Move {
        first: NodeId,
        last: NodeId,
        after: Option<NodeId>,
    },
    /// The node's absolute border box and color after the batch.
    Update {
        node: NodeId,
        x: f64,
        y: f64,
        width: f64,
        height: f64,
        rgba: u32,
    },
}

/// A failed transaction: the error and, when known, the operation and node that caused it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Failure {
    pub error: RetainedError,
    /// Index of the operation being applied, or `None` for whole-batch and final validation errors.
    pub operation: Option<usize>,
    /// The node whose final style or geometry failed validation, when one is responsible.
    pub node: Option<NodeId>,
}

impl Failure {
    const fn of(error: RetainedError) -> Self {
        Self {
            error,
            operation: None,
            node: None,
        }
    }
}

/// Output sizes of a staged, not yet committed, batch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Staged {
    pub inserted: usize,
    pub commands: usize,
}

/// Revisions after a commit and the layout work done by the committed batch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct BatchSummary {
    pub document_revision: u64,
    pub scene_revision: u64,
    /// Number of nodes whose box was computed by this batch's layout pass.
    pub placed: usize,
}

#[derive(Clone, Copy, Debug)]
struct Pending {
    arena_changed: bool,
    /// The batch's layout ran: committing it commits that layout (`Workspace::note_committed`).
    laid_out: bool,
    /// The batch, or one before it, left its layout to a later one (`UiDocument::hold_layout`).
    owes_layout: bool,
    scene_changed: bool,
    document_revision: u64,
    scene_revision: u64,
}

/// An absolute border box, compared bit for bit.
#[derive(Clone, Copy, Debug)]
struct Rect {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

impl Rect {
    fn same_bits(self, other: Self) -> bool {
        self.x.to_bits() == other.x.to_bits()
            && self.y.to_bits() == other.y.to_bits()
            && self.width.to_bits() == other.width.to_bits()
            && self.height.to_bits() == other.height.to_bits()
    }
}

impl Rect {
    const EMPTY: Rect = Rect {
        x: 0.0,
        y: 0.0,
        width: 0.0,
        height: 0.0,
    };

    fn is_empty(self) -> bool {
        !(self.width > 0.0 && self.height > 0.0)
    }

    /// Half-open containment: `x <= px < x + width`, and the same vertically.
    pub(crate) fn contains(self, x: f64, y: f64) -> bool {
        x >= self.x && x < self.x + self.width && y >= self.y && y < self.y + self.height
    }

    /// The smallest box holding both; empty boxes hold nothing and are ignored.
    fn union(self, other: Rect) -> Rect {
        if other.is_empty() {
            return self;
        }
        if self.is_empty() {
            return other;
        }
        let left = self.x.min(other.x);
        let top = self.y.min(other.y);
        let right = (self.x + self.width).max(other.x + other.width);
        let bottom = (self.y + self.height).max(other.y + other.height);
        Rect {
            x: left,
            y: top,
            width: right - left,
            height: bottom - top,
        }
    }
}

/// `LF_TEST_REST`, for the whole suite to be run so once: `1` has every batch followed by a rest (`trim_idle`), `layout`
/// every layout begin with what no layout can take up taken out of the pools (`compact_layouts`), `few` that with one
/// cached layout kept for each node; or what a test asks for its own thread (`TEST_REST`). (Asked once: Windows allocates
/// to read it, which the tests that count allocations counted.)
#[cfg(test)]
pub(crate) fn test_rest() -> Option<&'static str> {
    static REST: std::sync::LazyLock<Option<String>> = std::sync::LazyLock::new(|| std::env::var("LF_TEST_REST").ok());
    TEST_REST.get().or(REST.as_deref())
}

/// For a test that counts allocations, eras or cached layouts: no rest and no compaction that it did not ask for.
#[cfg(test)]
pub(crate) fn as_shipped() {
    TEST_REST.set(Some(""));
}

#[cfg(test)]
thread_local! {
    pub(crate) static TEST_REST: std::cell::Cell<Option<&'static str>> = const { std::cell::Cell::new(None) };
}

/// Which arena box laid out a node's children at its last placement: an era of the layout
/// workspace and a range of its child records. Equal identities mean an identical subtree layout.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct LayoutIdentity {
    era: u64,
    children: u32,
    child_count: u32,
}

#[derive(Clone, Copy, Debug)]
struct Node {
    parent: Option<u32>,
    first_child: Option<u32>,
    last_child: Option<u32>,
    previous_sibling: Option<u32>,
    next_sibling: Option<u32>,
    /// Absolute box; `None` only for a node inserted by the batch being staged, until it is placed.
    rect: Option<Rect>,
    /// The union of the subtree's non-empty boxes (children may overflow their parent).
    bounds: Rect,
    /// Depth including the root (1), valid whenever `rect` is.
    depth: u32,
    /// Its record's place among the records of the box it is a child of (`LayoutIdentity::children`), as the layout
    /// that placed it gave it: what its used margins and padding are read by (`cssom::used_edges`), without counting
    /// its siblings.
    record_index: u32,
    layout: Option<LayoutIdentity>,
    /// The baseline it sits on in a line, from the top of `rect` (NaN when the box has none): an inline-block's
    /// last (CSS 2.1 §10.8.1), any other box's first. The painter sets a line of inline boxes again from it.
    baseline: f64,
    /// A scroll container's end padding (right, bottom, or left, top, `flex::pass::scrolls_back`: its in-flow children's scrollable overflow reaches past them)
    /// and the scrollbars the layout gave it (the vertical bar's width, the horizontal bar's height); zero for any
    /// other box. Single precision: padding and scrollbars in points, and nodes stay small.
    scroller: [f32; 4],
    /// A multi-column container's columns as its layout filled them (`BoxRecord::columns`), 0 for any other box: its
    /// rules go in the gaps between them (audit of 2026-11-25, A1).
    columns: u16,
    /// Its content box has a height of its own (`flex::pass::DEFINITE`), which its inline boxes' offsets are of.
    definite: bool,
    /// Its `position-visibility` hides it, with all it holds (`flex::pass::UNSEEN`): neither drawn, hit nor told.
    unseen: bool,
    /// A fixed box is below it: hit-testing does not prune it by its bounds or its clip.
    fixed_inside: bool,
    /// An absolute box is below it with none but static boxes between them (one with a transformation among them, which
    /// contains it, is not told: a transformation is paint, and may come without a placement). When it is no containing
    /// block itself (`UiDocument::contains_absolute`), its clip and its scroll offset are not that box's.
    absolute_inside: bool,
}

impl Node {
    fn same_links(&self, other: &Self) -> bool {
        self.parent == other.parent
            && self.first_child == other.first_child
            && self.last_child == other.last_child
            && self.previous_sibling == other.previous_sibling
            && self.next_sibling == other.next_sibling
    }
}

/// Room the arena keeps past its length: a quarter, or what the host reserved; past it, an eighth.
fn spare<T>(vec: &mut Vec<T>, reserved: usize) {
    let len = vec.len();
    let kept = (len + len / 8 + 64).max(reserved);
    if vec.capacity() > (len + len / 4 + 64).max(reserved) {
        vec.shrink_to(kept);
    }
}

/// At rest: the room past the length given back, but for a sixteenth (a change that adds a few nodes copies nothing).
fn give_back<T>(vec: &mut Vec<T>) {
    let kept = vec.len() + vec.len() / 16 + 16;
    if vec.capacity() > kept + kept / 16 {
        vec.shrink_to(kept);
    }
}

/// Room a per-batch output keeps: past 1,024 entries and four times what this batch needs, it shrinks to that need.
fn trim<T>(vec: &mut Vec<T>, needed: usize) {
    if vec.capacity() > 1024 && vec.capacity() > 4 * needed {
        vec.truncate(needed.min(vec.len()));
        vec.shrink_to(needed.max(64));
    }
}

/// Replaced content: what the host measures. Not an empty box with a ratio: an ordinary block with `aspect-ratio`
/// is no replaced element, it breaks across columns and its percentage width is not compressed (Chromium
/// `LayoutBox::IsMonolithic`, `layout/layout_box.cc`; Edge 158, WPT css-sizing `aspect-ratio/block-aspect-ratio-054`:
/// a 25 x 400 empty block with `aspect-ratio: 1/16` fills four 100 high columns).
fn replaced(style: &Style, _node: &Node) -> bool {
    style.content.is_some()
}

/// Styles are stored canonically (every zero is +0), so equal styles are equal field by field.
fn same_style(left: &Style, right: &Style) -> bool {
    left == right
}

/// Whether two texts measure the same: they differ at most in what only paint reads (their alignment).
fn same_text_layout(left: Option<Text>, right: Option<Text>) -> bool {
    match (left, right) {
        (Some(left), Some(right)) => {
            Text {
                style: right.style,
                ..left
            } == right
                && left.style.same_layout(&right.style)
        }
        (left, right) => left == right,
    }
}

/// Whether two styles have the same paint: colors, radii and content. The scene revision follows boxes and paint;
/// layout fields the display list also reads (border widths, padding, overflow) advance only the document revision,
/// which versions the display list.
fn same_paint(left: &Style, right: &Style) -> bool {
    left.z_index == right.z_index
        && left.transform == right.transform
        && left.strut == right.strut
        && left.line_break == right.line_break
        && left.rgba == right.rgba
        && left.border_rgba == right.border_rgba
        && left.text_rgba == right.text_rgba
        && left.radii == right.radii
        && left.radii_y == right.radii_y
        && left.stacking_context == right.stacking_context
        && left.content == right.content
        && left.text == right.text
}

#[derive(Clone, Copy, Debug)]
struct Slot {
    generation: u32,
    retired: bool,
    node: Option<Node>,
}

/// Per-slot batch stamps. A stamp equal to the current batch number means "already done".
#[derive(Clone, Copy, Debug, Default)]
struct Marks {
    touched: u64,
    invalidated: u64,
    restyled: u64,
    /// Where the batch journaled the slot and its style (valid when touched or restyled in it, for a committed slot).
    slot_at: u32,
    style_at: u32,
}

/// Whether a box lies within the coordinates, whole.
fn inside(rect: Rect) -> bool {
    let within = |edge: f64| edge.is_finite() && edge.abs() <= MAX_COORDINATE;
    within(rect.x) && within(rect.y) && within(rect.x + rect.width) && within(rect.y + rect.height)
}

/// A box as far as the coordinates go: each of its edges stops at their bound. None for one that is no number.
fn bounded(rect: Rect) -> Option<Rect> {
    let stop = |edge: f64| (!edge.is_nan()).then(|| edge.clamp(-MAX_COORDINATE, MAX_COORDINATE));
    let (x, y) = (stop(rect.x)?, stop(rect.y)?);
    let (right, bottom) = (stop(rect.x + rect.width)?, stop(rect.y + rect.height)?);
    Some(Rect { x, y, width: right - x, height: bottom - y })
}

/// The staged arena as the layout pass sees it.
struct StagedTree<'a> {
    slots: &'a [Slot],
    styles: &'a StyleTable,
    grids: &'a strings::SlotStrings,
    /// What the batch invalidated (`Marks::invalidated` at `batch`); all of it while a held batch's layout is owed.
    marks: &'a [Marks],
    batch: u64,
    owed: bool,
    /// Some node has had a writing mode of its own.
    writing_modes: bool,
    /// `UiDocument::annotated`.
    annotated: bool,
    /// The nodes' anchor records, by slot (`UiDocument::set_anchors`).
    anchors: &'a [AnchorEntry],
    /// What the host says of the boxes seen in depth (`space`).
    depths: &'a strings::SlotStrings,
    scrolls: &'a [scroll::ScrollOffset],
}

/// A node's anchor record (CSS Anchor Positioning 1, `UiDocument::set_anchors`), kept between batches by its slot.
#[derive(Clone, Debug)]
struct AnchorEntry {
    slot: u32,
    generation: u32,
    /// Its place among the changes given since the last batch (`UiDocument::merge_anchors`).
    order: u32,
    anchoring: flex::Anchoring,
}

/// Why an anchor record is refused (`UiDocument::set_anchors`): the node keeps the one it had.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnchorError {
    /// A field cut short, an unknown tag, a value out of range (`flex::Anchoring::from_record`).
    Malformed,
    /// More names, rules or fallbacks than the bounds.
    TooMany,
    /// The identifier is another document's.
    WrongDocument,
    /// The identifier names no live node.
    StaleId,
    AllocationFailed,
}

/// The anchor record of the live node in `slot` among `anchors`.
fn anchoring_of<'a>(anchors: &'a [AnchorEntry], slots: &[Slot], slot: u32) -> Option<&'a flex::Anchoring> {
    if anchors.is_empty() {
        return None;
    }
    let entry = &anchors[anchors.binary_search_by_key(&slot, |entry| entry.slot).ok()?];
    let live = slots.get(slot as usize).is_some_and(|own| own.node.is_some() && own.generation == entry.generation);
    live.then_some(&entry.anchoring)
}

impl UiDocument {
    /// How many slots are live, and how many distinct styles the table holds (a memory audit).
    #[cfg(test)]
    pub(crate) fn distinct_styles(&self) -> (usize, usize) {
        let live = self.slots.iter().filter(|slot| slot.node.is_some()).count();
        (live, self.styles.distinct())
    }

    /// Bytes each of its stores holds, the layout's workspace by store (a memory audit; `LF_TRACE_DOCUMENT_HEAP`).
    pub(crate) fn heap_report(&self) -> Vec<(&'static str, usize)> {
        fn vec<T>(vec: &Vec<T>) -> usize {
            vec.capacity() * std::mem::size_of::<T>()
        }
        let mut report = vec![
            ("slots", vec(&self.slots)),
            ("styles", self.styles.heap_bytes()),
            (
                "journal",
                vec(&self.slot_journal) + vec(&self.style_journal),
            ),
            ("texts", self.texts.heap_bytes()),
            ("labels", self.labels.heap_bytes()),
            ("grids", self.grids.heap_bytes()),
            ("depths", self.depths.heap_bytes()),
            ("anchors", vec(&self.anchors) + vec(&self.anchor_dirty) + vec(&self.anchor_changes)),
            (
                "marks",
                vec(&self.marks) + vec(&self.touched) + vec(&self.restyled),
            ),
            (
                "placement",
                vec(&self.placement) + vec(&self.invalidated) + vec(&self.walk),
            ),
            (
                "outputs",
                vec(&self.inserted_by_op) + vec(&self.inserted) + vec(&self.commands),
            ),
            ("lines", self.kept_lines.borrow().heap_bytes()),
            ("changes", self.changes.heap_bytes() + vec(&self.text_weights)),
            ("stretches", self.stretches.borrow().heap_bytes()),
        ];
        report.extend(self.engine.heap_report());
        report
    }

    /// The committed tree as boxes see it.
    fn boxes(&self) -> Boxes<'_> {
        Boxes {
            slots: &self.slots,
            styles: &self.styles,
        }
    }
}

/// The tree as boxes see it (CSS Display 3 §2.5): a `display: contents` node has no box, and its children are in its
/// place. The layout pass, the lines and the painter walk it; events, focus and accessibility walk the nodes.
#[derive(Clone, Copy)]
struct Boxes<'a> {
    slots: &'a [Slot],
    styles: &'a StyleTable,
}

impl Boxes<'_> {
    fn node(&self, node: u32) -> Option<&Node> {
        self.slots.get(node as usize)?.node.as_ref()
    }

    /// A node without a box of its own.
    fn contents(&self, node: u32) -> bool {
        self.styles[node as usize].layout.display == flex::Display::Contents
    }

    /// `node`, or when it has no box the first node inside it or after it that has one.
    fn from(&self, mut node: Option<u32>) -> Option<u32> {
        let mut steps = self.slots.len().saturating_mul(2) + 2;
        while let Some(current) = node {
            steps = steps.checked_sub(1)?;
            if !self.contents(current) {
                return Some(current);
            }
            node = self
                .node(current)?
                .first_child
                .or_else(|| self.after(current));
        }
        None
    }

    /// The node after `node` among its box's children: its next sibling, or the next sibling of the contents nodes it
    /// ends.
    fn after(&self, node: u32) -> Option<u32> {
        let mut current = node;
        loop {
            let entry = self.node(current)?;
            if let Some(next) = entry.next_sibling {
                return Some(next);
            }
            let parent = entry.parent?;
            if !self.contents(parent) || self.node(parent)?.parent.is_none() {
                return None;
            }
            current = parent;
        }
    }

    pub(crate) fn first_child(&self, node: u32) -> Option<u32> {
        self.from(self.node(node)?.first_child)
    }

    pub(crate) fn next_sibling(&self, node: u32) -> Option<u32> {
        // (Most often its own next sibling, which has a box.)
        match self.node(node)?.next_sibling {
            Some(next) if !self.contents(next) => Some(next),
            _ => self.from(self.after(node)),
        }
    }

    /// The box after `node`'s subtree in a walk of `root`'s: its next sibling, or its nearest ancestor's below `root`;
    /// none when the walk is over.
    pub(crate) fn after_subtree(&self, mut node: u32, root: u32) -> Option<u32> {
        loop {
            if let Some(sibling) = self.next_sibling(node) {
                return Some(sibling);
            }
            let parent = self.parent(node)?;
            if parent == root {
                return None;
            }
            node = parent;
        }
    }

    /// The nearest ancestor with a box (the root has one, as the layout lays it out).
    pub(crate) fn parent(&self, node: u32) -> Option<u32> {
        let mut parent = self.node(node)?.parent?;
        while self.contents(parent) {
            match self.node(parent)?.parent {
                Some(above) => parent = above,
                None => break,
            }
        }
        Some(parent)
    }
}

impl StagedTree<'_> {
    fn boxes(&self) -> Boxes<'_> {
        Boxes {
            slots: self.slots,
            styles: self.styles,
        }
    }
}

/// A box seen in depth (`depth`: what the host says of it, `space`) that is turned or scaled: drawn once, on its plane, so
/// columns keep it whole (`LayoutSource::unbreakable`, document ABI 44 steps 2a and 2c). Any other is drawn in each of its
/// fragments (`Workspace::box_fragments`), through its transformation about each (`parts`), as Blink splits any transformed
/// box (WPT css-break `transform-000` to `-025`).
fn drawn_on_a_plane(style: &Style, depth: &str) -> bool {
    !depth.is_empty() && (style.transform.is_some_and(|transform| !transform.translates()) || space::turns(depth))
}

/// A multi-column container (document ABI 44).
fn multicol_container(style: &Style) -> bool {
    style.multicol.is_some_and(|multicol| multicol.is_container())
}

/// A box painted from a whole device pixel (`flex::Style::settles`).
pub(crate) fn settles(style: &Style) -> bool {
    style.layout.settles
}

/// A ruby column on a line (`flex::contain::RUBY_COLUMN`).
fn ruby_column(style: &Style) -> bool {
    style.layout.contain & flex::contain::RUBY_COLUMN != 0
}

/// A box with its edges on each of its fragments.
fn cloned_box(style: &Style) -> bool {
    style.multicol.is_some_and(|multicol| multicol.clones())
}

/// Whether a box has a transformation that makes it the containing block of its absolute and fixed descendants (CSS
/// Transforms 1 §2); an inline box is not transformable (§3), its transformation does nothing.
fn transformed(style: &Style) -> bool {
    style.transform.is_some() && !(style.layout.inline && style.layout.display == flex::Display::Block)
}

impl LayoutSource for StagedTree<'_> {
    fn unbreakable(&self, node: u32) -> bool {
        self.slots[node as usize].node.is_some() && drawn_on_a_plane(&self.styles[node as usize], &self.depths[node as usize])
    }

    fn capacity(&self) -> usize {
        self.slots.len()
    }

    fn contains_positioned(&self, node: u32) -> bool {
        self.slots[node as usize].node.is_some() && transformed(&self.styles[node as usize])
    }

    fn may_hold_absolutes(&self, node: u32) -> bool {
        // As it was last placed, unless something in it changed since: what is in it changed with its ancestors
        // invalidated (`invalidate_ancestry`).
        self.owed
            || self.slots[node as usize].node.is_none_or(|node| node.absolute_inside || node.rect.is_none())
            || self.marks.get(node as usize).is_some_and(|marks| marks.invalidated == self.batch)
    }

    fn style(&self, node: u32) -> &flex::Style {
        // The pass follows validated links from the root, so every node it names is live; a dead
        // slot can only come from a corrupted arena, whose layout is then simply wrong.
        if self.slots[node as usize].node.is_some() {
            &self.styles[node as usize].layout
        } else {
            &flex::Style::DEFAULT
        }
    }

    // The pass sees the boxes: a `display: contents` node's children in its place.
    fn first_child(&self, node: u32) -> Option<u32> {
        self.boxes().first_child(node)
    }

    fn next_sibling(&self, node: u32) -> Option<u32> {
        self.boxes().next_sibling(node)
    }

    fn parent(&self, node: u32) -> Option<u32> {
        self.boxes().parent(node)
    }

    fn is_measured(&self, node: u32) -> bool {
        self.slots[node as usize].node.is_some() && self.styles[node as usize].is_measured()
    }

    fn place_among(&self, node: u32) -> Option<u32> {
        self.slots[node as usize].node.as_ref().map(|node| node.record_index)
    }

    fn is_replaced(&self, node: u32) -> bool {
        self.slots[node as usize]
            .node
            .as_ref()
            .is_some_and(|entry| replaced(&self.styles[node as usize], entry))
    }

    fn grid_text(&self, node: u32) -> Option<&str> {
        let index = node as usize;
        (self.slots[index].node.is_some() && self.styles[index].grid.is_some())
            .then(|| &self.grids[index])
    }

    fn math(&self, node: u32) -> Option<&flex::MathStyle> {
        let index = node as usize;
        if self.slots[index].node.is_some() {
            self.styles[index].math.as_ref()
        } else {
            None
        }
    }

    fn multicol(&self, node: u32) -> Option<&flex::Multicol> {
        let index = node as usize;
        if self.slots[index].node.is_some() {
            self.styles[index].multicol.as_ref()
        } else {
            None
        }
    }

    fn writing_modes(&self) -> bool {
        self.writing_modes
    }
    fn annotated(&self) -> bool {
        self.annotated
    }

    fn has_anchors(&self) -> bool {
        !self.anchors.is_empty()
    }

    fn anchoring(&self, node: u32) -> Option<&flex::Anchoring> {
        anchoring_of(self.anchors, self.slots, node)
    }

    fn drawing(&self, node: u32, width: f64, height: f64) -> Option<flex::pass::anchor::Drawing> {
        self.slots[node as usize].node.as_ref()?;
        space::drawing(&self.styles[node as usize], &self.depths[node as usize], self.parent(node).is_none(), width, height)
    }

    fn scrolled(&self, node: u32) -> (f64, f64) {
        let live = |entry: &&scroll::ScrollOffset| self.slots[node as usize].node.is_some() && entry.generation == self.slots[node as usize].generation;
        scroll::entry_of(self.scrolls, node).ok().map(|index| &self.scrolls[index]).filter(live).map_or((0.0, 0.0), |entry| (entry.x, entry.y))
    }
}

/// Bounded retained document.
///
/// The committed arena (`slots`, `free`, `root`, `live_count`) and the staged arena are equal
/// between batches. A batch edits only the staged arena and records every slot it touches, so
/// committing copies, and rolling back restores, just those slots: the cost of a batch is
/// proportional to what it changes, not to the size of the document.
///
/// Layout is selective. The flex engine keeps, across commits, every result it computed: a node's
/// result depends only on its subtree and on the constraints it is laid out with. A batch
/// *invalidates* the nodes whose subtree it changed — a node whose layout style changed, the
/// parents that gained, lost or reordered children, and every ancestor of these — and nothing else
/// (a color change invalidates nothing and runs no layout). The pass then computes again only the
/// invalidated nodes and whatever their new constraints reach; every other node's result comes
/// from the cache. Placing the result descends into a subtree only when its box, depth or layout
/// identity changed, so subtrees whose boxes cannot change are neither visited nor emitted. The
/// committed boxes are bit for bit those of `flex::compute_layout` on the same tree, which the
/// tests check after every commit.
pub struct UiDocument {
    epoch: u64,
    document_revision: u64,
    scene_revision: u64,
    root: Option<u32>,
    live_count: usize,
    /// Committed styles with a `z-index` (removed nodes' included): none, and the painter and hit-testing skip
    /// the layers other than 0.
    pub(crate) z_indexed: usize,
    /// Committed styles with an outline (document ABI 43; removed nodes' included): none, and the painter skips its
    /// outline walks.
    pub(crate) outlined: usize,
    /// The painter's list of the stacking contexts it gathers (`paint::Painter::gathered`), kept between paints so that
    /// a paint allocates nothing once it has grown.
    pub(crate) paint_layers: std::cell::RefCell<Vec<paint::Gathered>>,
    /// The band of the page painted, top and bottom in the page's space (`set_paint_window`): the in-flow boxes all
    /// of whose in-flow content is outside it are not painted. None: everything is.
    pub(crate) paint_window: std::cell::Cell<Option<(f64, f64)>>,
    /// The device pixels a point covers (`set_paint_scale`).
    pub(crate) paint_scale: std::cell::Cell<f64>,
    /// Committed styles of boxes painted from a whole device pixel (`flex::Style::settles`; removed nodes' included):
    /// none, and neither the painter nor hit-testing looks for them.
    pub(crate) settling: usize,
    /// How far down and up each slot's subtree reaches, for the scene and document revisions it was found at.
    pub(crate) extents: std::cell::RefCell<paint::Extents>,
    /// When each slot last changed, and the bytes of its text (`command_budget`), with the document's.
    pub(crate) changes: changes::Changes,
    text_weights: Vec<u32>,
    pub(crate) text_weight: usize,
    /// The parts of the display list the last paints gave alike (`paint::Stretches`).
    pub(crate) stretches: std::cell::RefCell<paint::Stretches>,
    /// How far the boxes asked about scroll (`scroll`), by slot, for one scene and document revision: a host asks at
    /// each frame, and each answer walks all the box holds.
    scroll_rooms: std::cell::RefCell<(u64, u64, Vec<(u32, scroll::Range)>)>,
    /// The painter's inline runs of each block container as it last drew them (`paint::CachedRuns`): drawn again from
    /// here while the block's layout, content box and place are the same and no node in it was touched since.
    pub(crate) run_cache: std::cell::RefCell<std::collections::HashMap<u32, paint::CachedRuns>>,
    /// The lines of the containers last asked where something in them is (`lines`).
    kept_lines: std::cell::RefCell<lines::KeptLines>,
    /// Hit-testing's list of the stacking contexts it gathers (`pointer::Hit::layers_of`), kept between hit tests as
    /// the painter's.
    pub(crate) hit_layers: std::cell::RefCell<Vec<pointer::GatheredHit>>,
    /// Committed styles of multi-column containers (document ABI 44; removed nodes' included): none, and a box that
    /// starts or stops being drawn on a plane needs no layout (`drawn_on_a_plane`).
    pub(crate) multicols: usize,
    /// Committed styles of ruby columns (`flex::contain::RUBY_COLUMN`; removed nodes' included): none, and the painter
    /// asks no line about them.
    pub(crate) ruby_columns: usize,
    /// Committed styles of boxes with their edges on each of their fragments (`Multicol::clones`; removed nodes' included):
    /// none, and the painter asks no line about them.
    pub(crate) cloned_boxes: usize,
    /// The arena: one copy, which a batch edits in place (`slot_journal` keeps what it changed).
    slots: Vec<Slot>,
    /// Each slot's style, beside the arena so that moving or re-placing a node copies a small node, not
    /// its style. `styles.len() == slots.len()`.
    styles: StyleTable,
    free: Vec<u32>,
    /// The arena's length when the batch began: slots past it are new.
    committed_len: usize,
    /// What the batch changed, as it was: each committed slot it touched (`Marks::slot_at`) and style it restyled
    /// (`Marks::style_at`), the first time. A rollback puts them back; a commit forgets them.
    slot_journal: Vec<Slot>,
    style_journal: Vec<Style>,
    /// The committed arena as a second copy, to check that a rollback puts everything back.
    #[cfg(test)]
    shadow: (Vec<Slot>, StyleTable),

    staged_root: Option<u32>,
    staged_live_count: usize,
    staged_free: Vec<u32>,
    /// Each slot's text-leaf string and accessible name, beside the styles and staged the same way.
    texts: strings::SlotStrings,
    labels: strings::SlotStrings,
    /// Each slot's grid strings (`Style::grid`), joined by NULs.
    grids: strings::SlotStrings,
    /// What the host says of the boxes seen in depth (`space`), and the planes that makes, found once a batch.
    depths: strings::SlotStrings,
    space: OnceCell<Option<Box<space::Space>>>,
    /// Room to join a node's grid strings and check its template areas in, kept between batches.
    grid_scratch: (String, crate::grid::AreaScratch),
    /// The fonts text leaves are set in, numbered from 1 (`None`: removed, its number in `free_fonts`).
    fonts: Vec<Option<Arc<Font>>>,
    /// A font with emphasis marks was held: the painter looks for them.
    pub(crate) marked_fonts: bool,
    /// Numbers of removed fonts, which `add_font` gives out again first.
    free_fonts: Vec<u32>,

    // Per-batch journal. `marks.len() >= slots.len()` always holds.
    batch: u64,
    marks: Vec<Marks>,
    touched: Vec<u32>,
    /// Slots whose staged style the batch set; commit and rollback copy only these styles.
    restyled: Vec<u32>,
    /// Committed and staged free lists agree on `..free_low_water` during a batch.
    free_low_water: usize,
    staging: bool,

    // Selective layout: the flex workspace, the nodes this batch invalidated, and scratch.
    engine: Workspace,
    invalidated: Vec<u32>,
    layout_needed: bool,
    /// The next batches leave their layout to the first after them that does not (`Self::hold_layout`).
    held: bool,
    /// The host reads boxes and paint, not the scene's updates: batches write none (`Self::want_scene`).
    sceneless: bool,
    /// A box past the coordinates stops at their bound, and its batch is kept (`Self::bound_boxes`).
    bounds_boxes: bool,
    /// Committed batches were held: nodes have no box yet, or an older one.
    layout_owed: bool,
    placement: Vec<Placement>,
    walk: Vec<usize>,

    /// Lazily materialized committed scene for the borrowed Rust `snapshot()` API only. The C ABI
    /// reads the committed arena directly and never builds it.
    snapshot_cache: OnceCell<Vec<RetainedRect>>,

    // Reusable per-batch outputs: steady-state batches allocate nothing.
    inserted_by_op: Vec<Option<NodeId>>,
    inserted: Vec<Option<NodeId>>,
    commands: Vec<SceneCommand>,
    placed: usize,
    pending: Option<Pending>,

    // Pointer state: committed and staged hover chains, and the last batch's events.
    pointers: Vec<pointer::PointerState>,
    staged_pointers: Vec<pointer::PointerState>,
    events: Vec<PointerEvent>,
    /// Propagation paths of the last batch's bubbling events.
    event_paths: Vec<NodeId>,
    // Focus: committed and staged (by a pointer or key batch), and the last key batch's events.
    focused: Option<NodeId>,
    focus_visible: bool,
    staged_focused: Option<NodeId>,
    staged_focus_visible: bool,
    key_events: Vec<focus::KeyEvent>,
    key_paths: Vec<NodeId>,
    /// The committed nodes the host scrolled away from their origin (`scroll`).
    scrolls: Vec<scroll::ScrollOffset>,

    #[cfg(test)]
    layout_invocations: u64,
    #[cfg(test)]
    fail_after_mutations: bool,
    /// Nodes whose box the last staged batch computed, in placement order.
    #[cfg(test)]
    placed_log: Vec<NodeId>,
    /// Check every commit and rollback against a full traversal and the stateless layout oracle.
    #[cfg(test)]
    pub(crate) verify_commits: bool,
    /// `MAX_DOCUMENT_NODES`, lower in the tests that reach it.
    node_limit: usize,
    /// The nodes the host reserved room for: the arena keeps that much.
    reserved: usize,
    /// A staged style has had a writing mode other than `horizontal-tb` (then the layout reads styles in frames).
    writing_modes: bool,
    /// A ruby column has been in the document (`annotated`).
    had_ruby: bool,
    /// The nodes' anchor records by slot (`set_anchors`), and the slots whose record changed since the last batch: the
    /// next forgets their layouts and their ancestors' (`stage_anchors`).
    anchors: Vec<AnchorEntry>,
    anchor_dirty: Vec<u32>,
    /// The records given since the last batch, in the order given (an empty one takes a node's away): put among
    /// `anchors` by the next (`merge_anchors`), all at once (one put in a sorted list at a time moves those after it:
    /// ten thousand taken away from the first are fifty million moves).
    anchor_changes: Vec<AnchorEntry>,
    /// The verifier's measurer for measured leaves: a pure function of the content key, as the
    /// test's own measurer must be.
    #[cfg(test)]
    pub(crate) verify_measurer: Option<fn(u64, flex::MeasureRequest) -> flex::Size>,
    /// The comparison build's Taffy view, kept between batches (see `taffy_layout.rs`).
    #[cfg(feature = "taffy")]
    taffy: taffy_layout::TaffyState,
}

impl UiDocument {
    /// Create an empty document with a process-unique epoch. Epochs do not survive module reloads.
    pub fn new() -> Result<Self, RetainedError> {
        // Rust 1.99 renamed `fetch_update` to `try_update`; older toolchains have only the old name.
        #[allow(deprecated)]
        let epoch = NEXT_DOCUMENT_EPOCH
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |current| {
                current.checked_add(1)
            })
            .map_err(|_| RetainedError::DocumentEpochExhausted)?;
        Ok(Self {
            epoch,
            document_revision: 0,
            scene_revision: 0,
            root: None,
            live_count: 0,
            z_indexed: 0,
            outlined: 0,
            paint_layers: std::cell::RefCell::new(Vec::new()),
            paint_window: std::cell::Cell::new(None),
            paint_scale: std::cell::Cell::new(1.0),
            settling: 0,
            extents: std::cell::RefCell::default(),
            changes: changes::Changes::default(),
            text_weights: Vec::new(),
            text_weight: 0,
            stretches: std::cell::RefCell::default(),
            scroll_rooms: std::cell::RefCell::new((u64::MAX, u64::MAX, Vec::new())),
            run_cache: std::cell::RefCell::new(std::collections::HashMap::new()),
            kept_lines: std::cell::RefCell::default(),
            hit_layers: std::cell::RefCell::new(Vec::new()),
            multicols: 0,
            ruby_columns: 0,
            cloned_boxes: 0,
            slots: Vec::new(),
            styles: StyleTable::default(),
            free: Vec::new(),
            staged_root: None,
            staged_live_count: 0,
            committed_len: 0,
            slot_journal: Vec::new(),
            style_journal: Vec::new(),
            #[cfg(test)]
            shadow: (Vec::new(), StyleTable::default()),
            staged_free: Vec::new(),
            texts: strings::SlotStrings::default(),
            labels: strings::SlotStrings::default(),
            grids: strings::SlotStrings::default(),
            depths: strings::SlotStrings::default(),
            space: OnceCell::new(),
            grid_scratch: (String::new(), crate::grid::AreaScratch::default()),
            fonts: Vec::new(),
            marked_fonts: false,
            free_fonts: Vec::new(),
            batch: 0,
            marks: Vec::new(),
            touched: Vec::new(),
            restyled: Vec::new(),
            free_low_water: 0,
            staging: false,
            engine: Workspace::default(),
            invalidated: Vec::new(),
            layout_needed: false,
            held: false,
            sceneless: false,
            bounds_boxes: false,
            layout_owed: false,
            placement: Vec::new(),
            walk: Vec::new(),
            anchors: Vec::new(),
            anchor_dirty: Vec::new(),
            anchor_changes: Vec::new(),
            snapshot_cache: OnceCell::new(),
            inserted_by_op: Vec::new(),
            inserted: Vec::new(),
            commands: Vec::new(),
            placed: 0,
            pending: None,
            pointers: Vec::new(),
            staged_pointers: Vec::new(),
            events: Vec::new(),
            event_paths: Vec::new(),
            focused: None,
            focus_visible: false,
            staged_focused: None,
            staged_focus_visible: false,
            key_events: Vec::new(),
            key_paths: Vec::new(),
            scrolls: Vec::new(),
            #[cfg(test)]
            layout_invocations: 0,
            #[cfg(test)]
            fail_after_mutations: false,
            #[cfg(test)]
            placed_log: Vec::new(),
            #[cfg(test)]
            verify_commits: true,
            node_limit: MAX_DOCUMENT_NODES,
            reserved: 0,
            writing_modes: false,
            had_ruby: false,
            #[cfg(test)]
            verify_measurer: None,
            #[cfg(feature = "taffy")]
            taffy: taffy_layout::TaffyState::default(),
        })
    }

    /// A lower node limit, for the tests that reach it.
    #[cfg(test)]
    pub(crate) fn limit_nodes(&mut self, limit: usize) {
        self.node_limit = limit;
    }

    /// Reserve capacity for `nodes` live nodes in every node-scaled buffer, so that batches up to
    /// that size do not grow storage. Reservation never changes the committed document.
    pub fn reserve(&mut self, nodes: usize) -> Result<(), RetainedError> {
        if nodes > self.node_limit {
            return Err(RetainedError::NodeLimit);
        }
        let failed = |_| RetainedError::AllocationFailed;
        self.reserved = self.reserved.max(nodes);
        self.slots.try_reserve(nodes).map_err(failed)?;
        self.styles.try_reserve(nodes)?;
        self.texts.reserve(nodes).map_err(failed)?;
        self.labels.reserve(nodes).map_err(failed)?;
        self.grids.reserve(nodes).map_err(failed)?;
        self.depths.reserve(nodes).map_err(failed)?;
        self.restyled.try_reserve(nodes).map_err(failed)?;
        self.free.try_reserve(nodes).map_err(failed)?;
        self.staged_free.try_reserve(nodes).map_err(failed)?;
        self.marks.try_reserve(nodes).map_err(failed)?;
        self.touched.try_reserve(nodes).map_err(failed)?;
        self.invalidated.try_reserve(nodes).map_err(failed)?;
        self.placement
            .try_reserve(MAX_DEPTH as usize + 1)
            .map_err(failed)?;
        self.walk.try_reserve(nodes).map_err(failed)?;
        self.engine
            .reserve(nodes)
            .map_err(|_| RetainedError::AllocationFailed)?;
        if self.sceneless {
            return Ok(());
        }
        self.commands.try_reserve(nodes).map_err(failed)
    }

    /// Current document revision. A model no-op does not advance it.
    pub const fn document_revision(&self) -> u64 {
        self.document_revision
    }

    /// Current ordered-rectangle/color revision. It advances only when snapshot contents change.
    pub const fn scene_revision(&self) -> u64 {
        self.scene_revision
    }

    /// Borrow the currently committed ordered rectangles and their revision metadata.
    ///
    /// The ordered vector is built on the first call after a scene change (one allocation); batch
    /// application never builds it.
    pub fn snapshot(&self) -> Snapshot<'_> {
        let rects = self
            .snapshot_cache
            .get_or_init(|| self.committed_scene().collect());
        Snapshot {
            document_revision: self.document_revision,
            scene_revision: self.scene_revision,
            rects,
        }
    }

    /// Whether `slot` is laid out but not shown by its `position-visibility`; what it holds is not either.
    pub(crate) fn unseen(&self, slot: u32) -> bool {
        self.slots.get(slot as usize).and_then(|entry| entry.node.as_ref()).is_some_and(|node| node.unseen)
    }

    /// The slots of the boxes not shown (`unseen`): only a box with an anchor record is one.
    pub(crate) fn unseen_slots(&self) -> impl Iterator<Item = u32> + '_ {
        self.anchors.iter().map(|entry| entry.slot).filter(|&slot| self.unseen(slot))
    }

    /// Whether `slot` is one of the boxes not shown, or in one.
    pub(crate) fn in_unseen(&self, slot: u32) -> bool {
        let up = |&at: &u32| self.slots.get(at as usize).and_then(|entry| entry.node.as_ref()).and_then(|node| node.parent);
        std::iter::successors(Some(slot), up).take(MAX_DEPTH as usize + 1).any(|at| self.unseen(at))
    }

    /// The committed scene in painter (pre)order, read directly from the committed arena.
    pub(crate) fn committed_scene(&self) -> CommittedScene<'_> {
        CommittedScene {
            document: self,
            slots: &self.slots,
            styles: &self.styles,
            epoch: self.epoch,
            root: self.root,
            current: self.root,
            remaining: self.live_count,
        }
    }

    /// Apply one ordered transaction against an expected base revision, with no measurer: a batch
    /// that has to lay out a measured leaf fails with [`RetainedError::MissingMeasurer`].
    pub fn apply_batch(
        &mut self,
        expected_revision: u64,
        operations: &[Mutation],
    ) -> Result<BatchResult, RetainedError> {
        self.apply_batch_with(expected_revision, operations, None)
    }

    /// [`Self::apply_batch`] with the measurer that sizes measured leaves. It is called during the
    /// call only, for requests the document has not answered before for that content.
    pub fn apply_batch_with(
        &mut self,
        expected_revision: u64,
        operations: &[Mutation],
        measurer: Option<&mut dyn Measurer>,
    ) -> Result<BatchResult, RetainedError> {
        self.apply_batch_text(expected_revision, operations, "", measurer)
    }

    /// Hold `font` for text leaves; returns its number (from 1), which styles name in [`Text::font`]: the number of
    /// a removed font when there is one, else the next. At most [`MAX_FONTS`] are held at once.
    pub fn add_font(&mut self, font: Arc<Font>) -> Result<u32, RetainedError> {
        // A new font has no users yet. Even a reused number was checked by
        // unused_font when freed. The patch adopting it invalidates its runs.
        self.marked_fonts |= font.has_marks();
        if let Some(number) = self.free_fonts.pop() {
            self.fonts[number as usize - 1] = Some(font);
            return Ok(number);
        }
        if self.fonts.len() >= MAX_FONTS {
            return Err(RetainedError::InvalidFont);
        }
        self.fonts
            .try_reserve(1)
            .map_err(|_| RetainedError::AllocationFailed)?;
        // Room for this number in the free list: removing it later allocates nothing.
        self.free_fonts
            .try_reserve(self.fonts.len() + 1 - self.free_fonts.len())
            .map_err(|_| RetainedError::AllocationFailed)?;
        self.fonts.push(Some(font));
        Ok(self.fonts.len() as u32)
    }

    /// The font numbered `font` (from 1).
    pub fn font(&self, font: u32) -> Option<&Arc<Font>> {
        font_at(&self.fonts, font)
    }

    /// Stop holding the font numbered `font`, which no node's text or strut may name: the document drops its share
    /// of it, and [`Self::add_font`] gives the number out again. Between batches.
    pub fn remove_font(&mut self, font: u32) -> Result<(), RetainedError> {
        self.unused_font(font)?;
        self.fonts[font as usize - 1] = None;
        // Reserved when the number was made.
        self.free_fonts.push(font);
        Ok(())
    }

    /// Hold `replacement` under the number of the font numbered `font`, which no node's text or strut may name (its
    /// nodes' layout would otherwise be stale). Between batches.
    pub fn replace_font(&mut self, font: u32, replacement: Arc<Font>) -> Result<(), RetainedError> {
        self.unused_font(font)?;
        self.marked_fonts |= replacement.has_marks();
        self.fonts[font as usize - 1] = Some(replacement);
        Ok(())
    }

    /// Whether annotations may be somewhere in the document, a ruby column or a font drawn with emphasis marks: every line
    /// then says what room it leaves to those beside it (`LayoutSource::annotated`). Once so, it stays.
    fn annotated(&self) -> bool {
        self.had_ruby || self.marked_fonts
    }

    /// `InvalidFont` when no font has this number, `FontInUse` when a committed node's text or strut names it.
    fn unused_font(&self, font: u32) -> Result<(), RetainedError> {
        if self.font(font).is_none() {
            return Err(RetainedError::InvalidFont);
        }
        let named = self.slots.iter().enumerate().any(|(index, slot)| {
            slot.node.is_some()
                && self.styles.get(index).is_some_and(|style| {
                    style.text.is_some_and(|text| text.font == font)
                        || style.strut.is_some_and(|strut| strut.font == font)
                })
        });
        if named {
            return Err(RetainedError::FontInUse);
        }
        Ok(())
    }

    /// The committed accessible name of a node, when it has one.
    pub fn label_of(&self, id: NodeId) -> Option<&str> {
        committed_node(&self.slots, self.epoch, id)?;
        self.styles[id.slot as usize].label?;
        Some(&self.labels[id.slot as usize])
    }

    /// The committed grid strings of a node, by [`grid_part`] (empty for none), when it has any.
    pub fn grid_of(&self, id: NodeId) -> Option<[&str; grid_part::COUNT]> {
        committed_node(&self.slots, self.epoch, id)?;
        self.styles[id.slot as usize].grid?;
        let mut parts = [""; grid_part::COUNT];
        for (index, part) in self.grids[id.slot as usize].split('\0').enumerate() {
            *parts.get_mut(index)? = part;
        }
        Some(parts)
    }

    /// The committed string of a text leaf.
    pub fn text_of(&self, id: NodeId) -> Option<&str> {
        committed_node(&self.slots, self.epoch, id)?;
        self.styles[id.slot as usize].text?;
        Some(&self.texts[id.slot as usize])
    }

    /// The committed style of a node.
    pub fn style_of(&self, id: NodeId) -> Option<&Style> {
        committed_node(&self.slots, self.epoch, id)?;
        Some(&self.styles[id.slot as usize])
    }

    /// [`Self::apply_batch_with`] for a batch whose text leaves take their strings from `text` (see [`Text`]).
    pub fn apply_batch_text(
        &mut self,
        expected_revision: u64,
        operations: &[Mutation],
        text: &str,
        measurer: Option<&mut dyn Measurer>,
    ) -> Result<BatchResult, RetainedError> {
        // The result vector is the only allocation of this convenience API; reserve it before any
        // state changes so a failed reservation cannot follow a commit.
        let insert_count = operations
            .iter()
            .filter(|operation| matches!(operation, Mutation::Insert { .. }))
            .count();
        let mut inserted_ids = Vec::new();
        if operations.len() <= MAX_OPERATIONS {
            inserted_ids
                .try_reserve_exact(insert_count)
                .map_err(|_| RetainedError::AllocationFailed)?;
        }
        self.stage_batch_text(expected_revision, operations, text, &[], measurer)
            .map_err(|failure| failure.error)?;
        let summary = self.commit_staged();
        inserted_ids.extend_from_slice(&self.inserted);
        Ok(BatchResult {
            inserted_ids,
            document_revision: summary.document_revision,
            scene_revision: summary.scene_revision,
        })
    }

    /// Display-list edits of the last committed batch, empty when its scene did not change.
    pub fn last_scene_commands(&self) -> &[SceneCommand] {
        &self.commands
    }

    /// Identifiers inserted by the last committed batch, in insert-operation order.
    pub(crate) fn last_inserted(&self) -> &[Option<NodeId>] {
        &self.inserted
    }

    /// Number of live nodes in the committed document.
    pub fn live_count(&self) -> usize {
        self.live_count
    }

    /// Validate and stage a whole batch without committing it. The staged outputs can be inspected
    /// with `last_inserted` and `last_scene_commands`; then call `commit_staged` or `discard_staged`.
    /// Steady-state staging reuses document-owned scratch and allocates nothing.
    #[cfg(test)]
    pub(crate) fn stage_batch(
        &mut self,
        expected_revision: u64,
        operations: &[Mutation],
        measurer: Option<&mut dyn Measurer>,
    ) -> Result<Staged, Failure> {
        self.stage_batch_text(expected_revision, operations, "", &[], measurer)
    }

    /// [`Self::stage_batch`] with the batch's text, where text leaves' strings are, and what it says of depth.
    pub(crate) fn stage_batch_text(
        &mut self,
        expected_revision: u64,
        operations: &[Mutation],
        text: &str,
        depths: &Depths,
        measurer: Option<&mut dyn Measurer>,
    ) -> Result<Staged, Failure> {
        self.discard_staged();
        if text.len() > MAX_TEXT_BYTES {
            return Err(Failure::of(RetainedError::InvalidText));
        }
        if expected_revision != self.document_revision {
            return Err(Failure::of(RetainedError::StaleRevision {
                expected: expected_revision,
                actual: self.document_revision,
            }));
        }
        if operations.len() > MAX_OPERATIONS {
            return Err(Failure::of(RetainedError::InvalidOperationCount));
        }
        if operations.is_empty() && (self.held || !self.layout_owed) && self.anchor_dirty.is_empty() {
            self.pending = Some(Pending {
                arena_changed: false,
                laid_out: false,
                owes_layout: self.layout_owed,
                scene_changed: false,
                document_revision: self.document_revision,
                scene_revision: self.scene_revision,
            });
            return Ok(Staged {
                inserted: 0,
                commands: 0,
            });
        }
        let result = self.stage_operations(operations, text, depths, measurer);
        if result.is_err() {
            self.discard_staged();
        }
        result
    }

    fn stage_operations(
        &mut self,
        operations: &[Mutation],
        text: &str,
        depths: &Depths,
        measurer: Option<&mut dyn Measurer>,
    ) -> Result<Staged, Failure> {
        let insert_count = operations
            .iter()
            .filter(|operation| matches!(operation, Mutation::Insert { .. }))
            .count();
        // Clear first: resize keeps the previous batch's entries, which must never resolve.
        self.inserted_by_op.clear();
        // A batch much larger than this one (a page's first) left its outputs' room: give it back.
        trim(&mut self.inserted_by_op, operations.len());
        trim(&mut self.inserted, insert_count);
        trim(&mut self.commands, operations.len());
        // The arena grows by doubling: past a quarter of spare room (and what the host reserved), it gives it back.
        spare(&mut self.slots, self.reserved);
        self.styles.spare(self.reserved);
        spare(&mut self.marks, self.reserved);
        self.inserted_by_op
            .try_reserve(operations.len())
            .map_err(|_| Failure::of(RetainedError::AllocationFailed))?;
        self.inserted_by_op.resize(operations.len(), None);
        self.inserted
            .try_reserve(insert_count)
            .map_err(|_| Failure::of(RetainedError::AllocationFailed))?;

        self.begin_staging().map_err(Failure::of)?;
        let anchored = self.stage_anchors().map_err(Failure::of)?;
        let mut work = 0usize;
        let mut depths = depths.iter().peekable();
        for (operation_index, operation) in operations.iter().enumerate() {
            let depth = depths.next_if(|(at, _)| *at as usize == operation_index).map(|(_, range)| *range);
            self.stage_operation(operation_index, *operation, text, &mut work)
                .and_then(|()| depth.map_or(Ok(()), |range| self.stage_depth(operation_index, operation, range, text)))
                .map_err(|error| Failure {
                    error,
                    operation: Some(operation_index),
                    node: None,
                })?;
        }

        #[cfg(test)]
        if self.fail_after_mutations {
            self.fail_after_mutations = false;
            return Err(Failure::of(RetainedError::AllocationFailed));
        }

        self.validate_touched()?;
        let (model_changed, structure_changed) = self.classify_touched();
        // (A changed anchor record changes boxes as a style would.)
        let model_changed = model_changed || anchored;
        self.forget_runs();
        let mut scene_changed = false;
        let mut next_document_revision = self.document_revision;
        let mut next_scene_revision = self.scene_revision;
        // What batches held before it left to it.
        let owed = self.layout_owed && !self.held;
        if model_changed || owed {
            next_document_revision = self
                .document_revision
                .checked_add(1)
                .ok_or(Failure::of(RetainedError::RevisionExhausted))?;
            if owed || (self.layout_needed && !self.held) {
                self.layout_staged(measurer)?;
            }
            let updates = self.emit_updates()?;
            scene_changed = structure_changed || updates;
            if scene_changed {
                next_scene_revision = self
                    .scene_revision
                    .checked_add(1)
                    .ok_or(Failure::of(RetainedError::RevisionExhausted))?;
            }
        }

        for id in &mut self.inserted {
            if let Some(candidate_id) = *id
                && !staged_id_is_live(&self.slots, self.epoch, candidate_id)
            {
                *id = None;
            }
        }
        if !scene_changed {
            // Edits that cancel out (or change only non-visual style) leave the display list as is.
            self.commands.clear();
        }
        // Make the commit infallible: reserve the committed arena's growth now.
        let failed = |_| Failure::of(RetainedError::AllocationFailed);
        self.free
            .try_reserve(self.staged_free.len().saturating_sub(self.free.len()))
            .map_err(failed)?;
        self.pending = Some(Pending {
            arena_changed: true,
            laid_out: owed || (model_changed && self.layout_needed && !self.held),
            owes_layout: self.held && (self.layout_owed || (model_changed && self.layout_needed)),
            scene_changed,
            document_revision: next_document_revision,
            scene_revision: next_scene_revision,
        });
        Ok(Staged {
            inserted: self.inserted.len(),
            commands: self.commands.len(),
        })
    }

    fn begin_staging(&mut self) -> Result<(), RetainedError> {
        self.batch = self
            .batch
            .checked_add(1)
            .ok_or(RetainedError::RevisionExhausted)?;
        self.staging = true;
        self.touched.clear();
        self.restyled.clear();
        self.committed_len = self.slots.len();
        self.slot_journal.clear();
        self.style_journal.clear();
        self.invalidated.clear();
        self.engine.begin_batch(self.layout_owed);
        self.layout_needed = false;
        self.free_low_water = self.free.len();
        #[cfg(test)]
        self.placed_log.clear();
        Ok(())
    }

    fn stage_operation(
        &mut self,
        operation_index: usize,
        operation: Mutation,
        text: &str,
        work: &mut usize,
    ) -> Result<(), RetainedError> {
        match operation {
            Mutation::Insert {
                parent,
                before,
                style,
            } => {
                let mut style = style.canonicalized();
                let source = text_source(&style, text)?;
                let name = label_source(&style, text)?;
                let grid = self.join_grid(&style, text)?;
                if let Some(grid) = style.grid.as_mut() {
                    for part in &mut grid.parts {
                        part.start = 0;
                    }
                }
                if let Some(text) = style.text.as_mut() {
                    // A new node: its string's serial starts anywhere, since nothing compares it with an older one.
                    text.start = 0;
                }
                if let Some(label) = style.label.as_mut() {
                    label.start = 0;
                }
                let parent_slot = match parent {
                    Some(parent_ref) => Some(self.resolve_staged(parent_ref, operation_index)?),
                    None => None,
                };
                let before_slot = match before {
                    Some(before_ref) => Some(self.resolve_staged(before_ref, operation_index)?),
                    None => None,
                };
                let slot = self.insert_staged(parent_slot, before_slot, style, work)?;
                if let Some(source) = source {
                    self.stage_text(slot, source)?;
                }
                if let Some(name) = name {
                    self.stage_label(slot, name)?;
                }
                if grid {
                    self.stage_grid(slot)?;
                }
                // A reused slot must not answer with its previous occupant's results.
                self.invalidate(slot)?;
                if let Some(parent) = parent_slot {
                    self.invalidate_ancestry(parent)?;
                }
                let id = self.id_for_staged(slot);
                self.inserted_by_op[operation_index] = Some(id);
                self.inserted.push(Some(id));
            }
            Mutation::Patch { target, fields } => {
                let slot = self.resolve_staged(target, operation_index)?;
                if self.slots[slot as usize].node.is_none() {
                    return Err(RetainedError::StaleId);
                }
                let old = self.styles[slot as usize];
                let mut style = old;
                fields.apply(&mut style);
                let mut source = None;
                if fields.fields & fields::CONTENT != 0 {
                    source = text_source(&style, text)?;
                }
                let mut new_string = false;
                if let (Some(source), Some(new)) = (source, style.text.as_mut()) {
                    let same = old.text.is_some() && self.texts[slot as usize] == *source;
                    // The same string keeps its serial; a new one takes the next, so the style differs.
                    new.start = match old.text {
                        Some(old) if same => old.start,
                        Some(old) => old.start.wrapping_add(1),
                        None => 0,
                    };
                    new.length = source.len() as u32;
                    new_string = !same;
                }
                let mut name = None;
                if fields.semantics & semantic_fields::LABEL != 0 {
                    name = label_source(&style, text)?;
                }
                // The grid strings come with the display.
                let grid = fields.fields & fields::DISPLAY != 0 && self.join_grid(&style, text)?;
                let mut new_grid = false;
                if grid && let Some(new) = style.grid.as_mut() {
                    let same = old.grid.is_some()
                        && self.grids[slot as usize] == *self.grid_scratch.0;
                    let serial = match old.grid {
                        Some(old) if same => old.parts[0].start,
                        Some(old) => old.parts[0].start.wrapping_add(1),
                        None => 0,
                    };
                    for part in &mut new.parts {
                        part.start = serial;
                    }
                    new_grid = !same;
                }
                let mut new_name = false;
                if let (Some(name), Some(new)) = (name, style.label.as_mut()) {
                    let same = old.label.is_some() && self.labels[slot as usize] == *name;
                    new.start = match old.label {
                        Some(old) if same => old.start,
                        Some(old) => old.start.wrapping_add(1),
                        None => 0,
                    };
                    new.length = name.len() as u32;
                    new_name = !same;
                }
                if !same_style(&old, &style) {
                    self.restyle(slot, style)?;
                    if new_string && let Some(source) = source {
                        self.stage_text(slot, source)?;
                    }
                    if new_name && let Some(name) = name {
                        self.stage_label(slot, name)?;
                    }
                    if new_grid {
                        self.stage_grid(slot)?;
                    }
                    if old.transform.is_none() && style.transform.is_some() {
                        self.moves_out(slot)?;
                    }
                    // Paint is not layout: only a layout style or content change invalidates anything (new
                    // content also forgets the measurements of the old; a text's alignment is paint).
                    if old.layout != style.layout
                        || old.content != style.content
                        || !same_text_layout(old.text, style.text)
                        || old.strut != style.strut
                        || old.line_break != style.line_break
                        || old.grid != style.grid
                        || old.math != style.math
                        || old.multicol != style.multicol
                        // Columns split a box or keep it whole by what it is drawn on (steps 2a and 2c), while the
                        // document has columns at all.
                        || (self.multicols > 0 && {
                            let depth = &self.depths[slot as usize];
                            drawn_on_a_plane(&old, depth) != drawn_on_a_plane(&style, depth)
                        })
                        // A static box's absolute descendants are placed from it once it has a transformation (CSS
                        // Transforms 1 §2), and no more once it has none; it holds the spanners in it while it has one.
                        || (transformed(&old) != transformed(&style)
                            && (self.multicols > 0
                                || style.layout.position == flex::Position::Static
                                    && self.slots[slot as usize].node.is_some_and(|node| node.absolute_inside)))
                        // An anchor is where its transformation and those around it draw it (`flex::pass::anchor`).
                        || (old.transform != style.transform && self.holds_anchor(slot))
                    {
                        self.invalidate_ancestry(slot)?;
                    }
                    // Its children are frame roots, or no longer (`flex::pass::frame`).
                    if old.layout.writing_mode != style.layout.writing_mode
                        || old.layout.text_direction != style.layout.text_direction
                    {
                        let node = |slots: &[Slot], index: u32| {
                            slots[index as usize].node.ok_or(RetainedError::InvalidTree)
                        };
                        let mut child = node(&self.slots, slot)?.first_child;
                        while let Some(index) = child {
                            self.invalidate(index)?;
                            child = node(&self.slots, index)?.next_sibling;
                        }
                    }
                }
            }
            Mutation::Move {
                target,
                parent,
                before,
            } => {
                let target_slot = self.resolve_staged(target, operation_index)?;
                let parent_slot = self.resolve_staged(parent, operation_index)?;
                let before_slot = match before {
                    Some(before_ref) => Some(self.resolve_staged(before_ref, operation_index)?),
                    None => None,
                };
                self.move_staged(target_slot, parent_slot, before_slot, work)?;
            }
            Mutation::RemoveSubtree { target } => {
                let target_slot = self.resolve_staged(target, operation_index)?;
                self.remove_subtree_staged(target_slot, work)?;
            }
        }
        Ok(())
    }

    fn ensure_marks(&mut self, slot: u32) -> Result<(), RetainedError> {
        let index = slot as usize;
        if self.marks.len() <= index {
            self.marks
                .try_reserve(index + 1 - self.marks.len())
                .map_err(|_| RetainedError::AllocationFailed)?;
            self.marks.resize(index + 1, Marks::default());
        }
        Ok(())
    }

    /// Record that a staged slot differs, or may differ, from its committed copy.
    fn touch(&mut self, slot: u32) -> Result<(), RetainedError> {
        self.ensure_marks(slot)?;
        let index = slot as usize;
        if self.marks[index].touched != self.batch {
            self.touched
                .try_reserve(1)
                .map_err(|_| RetainedError::AllocationFailed)?;
            if index < self.committed_len {
                self.slot_journal
                    .try_reserve(1)
                    .map_err(|_| RetainedError::AllocationFailed)?;
                self.marks[index].slot_at = self.slot_journal.len() as u32;
                self.slot_journal.push(self.slots[index]);
            }
            self.marks[index].touched = self.batch;
            self.touched.push(slot);
        }
        Ok(())
    }

    /// A slot as the committed document has it: journaled when the batch touched it, none when the batch made it.
    fn committed_slot(&self, slot: u32) -> Option<&Slot> {
        let index = slot as usize;
        if !self.staging {
            return self.slots.get(index);
        }
        if index >= self.committed_len {
            return None;
        }
        if self
            .marks
            .get(index)
            .is_some_and(|marks| marks.touched == self.batch)
        {
            self.slot_journal.get(self.marks[index].slot_at as usize)
        } else {
            self.slots.get(index)
        }
    }

    /// A committed slot's style as the committed document has it (see [`Self::committed_slot`]).
    fn committed_style(&self, slot: u32) -> &Style {
        let index = slot as usize;
        if self.staging
            && index < self.committed_len
            && self
                .marks
                .get(index)
                .is_some_and(|marks| marks.restyled == self.batch)
        {
            &self.style_journal[self.marks[index].style_at as usize]
        } else {
            &self.styles[index]
        }
    }

    /// Only the idle host calls this. Keep space for small interactive edits,
    /// never reduce a buffer while a batch could still need its rollback data.
    /// The document at rest (its page has not changed for a while): what only a batch or a layout works in is given
    /// back, and the room its lists doubled to. Nothing it computed is: the next batch lays out what it changes, and
    /// allocates what it works in again.
    pub(crate) fn trim_idle(&mut self) {
        if self.staging {
            return;
        }
        self.slot_journal.shrink_to(64);
        self.style_journal.shrink_to(64);
        // (What the host reserved was for the batches that built the page.)
        self.reserved = 0;
        give_back(&mut self.slots);
        give_back(&mut self.marks);
        give_back(&mut self.text_weights);
        self.changes.give_back();
        *self.stretches.get_mut() = paint::Stretches::default();
        self.styles.trim_idle();
        self.texts.trim();
        self.labels.trim();
        self.grids.trim();
        self.depths.trim();
        self.free.shrink_to(self.free.len());
        self.staged_free.shrink_to(self.free.len());
        self.touched.shrink_to(64);
        self.restyled.shrink_to(64);
        self.invalidated.shrink_to(64);
        self.walk.shrink_to(64);
        self.placement.shrink_to(64);
        // (The last batch's outputs, which its host may still read, keep what they hold.)
        self.inserted_by_op.shrink_to(64);
        self.inserted.shrink_to(64);
        self.commands.shrink_to(64);
        self.compact_layouts(true);
        self.engine.forget_compaction();
        self.engine.trim_idle();
        if std::env::var_os("LF_TRACE_DOCUMENT_HEAP").is_some() {
            let report = self.heap_report();
            let all: Vec<String> = report.iter().map(|(name, bytes)| format!("{} {}", name.trim(), bytes >> 10)).collect();
            eprintln!("document: {} slots, {} live; KB: {}", self.slots.len(), self.live_count, all.join(", "));
        }
    }

    /// Forget the batch's journal, keeping the room a usual batch needs: a batch that restyled the whole document
    /// gives its room back.
    fn forget_journal(&mut self) {
        self.slot_journal.clear();
        self.style_journal.clear();
        // The styles the batch left are no longer needed to roll it back.
        self.styles.settle();
        const KEPT: usize = 1024;
        if self.style_journal.capacity() > KEPT {
            self.style_journal.shrink_to(KEPT);
        }
        if self.slot_journal.capacity() > KEPT {
            self.slot_journal.shrink_to(KEPT);
        }
    }

    /// Mutable staged node, journaled first.
    fn node_mut(&mut self, slot: u32) -> Result<&mut Node, RetainedError> {
        self.touch(slot)?;
        self.slots[slot as usize]
            .node
            .as_mut()
            .ok_or(RetainedError::InvalidTree)
    }

    /// Set a staged style, journaled: the slot is touched (its color may need an update) and
    /// recorded once per batch, so that commit and rollback copy only the styles that changed.
    fn restyle(&mut self, slot: u32, style: Style) -> Result<(), RetainedError> {
        self.touch(slot)?;
        let index = slot as usize;
        if self.marks[index].restyled != self.batch {
            self.restyled
                .try_reserve(1)
                .map_err(|_| RetainedError::AllocationFailed)?;
            if index < self.committed_len {
                self.style_journal
                    .try_reserve(1)
                    .map_err(|_| RetainedError::AllocationFailed)?;
                self.marks[index].style_at = self.style_journal.len() as u32;
                self.style_journal.push(self.styles[index]);
            }
            self.marks[index].restyled = self.batch;
            self.restyled.push(slot);
        }
        self.writing_modes |=
            flex::pass::frame::Frame::of(&style.layout) != flex::pass::frame::Frame::HORIZONTAL;
        self.had_ruby |= ruby_column(&style);
        self.styles.set(index, style)?;
        Ok(())
    }

    /// Set a staged text leaf's string, journaled once per batch like a style. Its storage is kept across
    /// changes (the one it replaces serves the next), so a string no longer than those a slot had allocates nothing.
    fn stage_text(&mut self, slot: u32, source: &str) -> Result<(), RetainedError> {
        self.texts
            .set(slot, source)
            .map_err(|_| RetainedError::AllocationFailed)
    }

    /// Check a style's grid strings in the batch's text and join them, NUL between them, in `grid_scratch`: false
    /// when it has none. A string outside the text is `InvalidText`; one the grammar refuses, `InvalidStyle`.
    fn join_grid(&mut self, style: &Style, text: &str) -> Result<bool, RetainedError> {
        use crate::grid;
        let Some(parts) = style.grid else {
            return Ok(false);
        };
        let (joined, areas) = &mut self.grid_scratch;
        joined.clear();
        for (index, part) in parts.parts.iter().enumerate() {
            let start = part.start as usize;
            let end = start
                .checked_add(part.length as usize)
                .ok_or(RetainedError::InvalidText)?;
            if end > text.len() || !text.is_char_boundary(start) || !text.is_char_boundary(end) {
                return Err(RetainedError::InvalidText);
            }
            let source = &text[start..end];
            let valid = match index {
                grid_part::TEMPLATE_COLUMNS | grid_part::TEMPLATE_ROWS => {
                    grid::track_list(source, &mut grid::Check).is_ok()
                }
                grid_part::TEMPLATE_AREAS => grid::areas(source, &mut grid::Check, areas).is_ok(),
                grid_part::AUTO_COLUMNS | grid_part::AUTO_ROWS => {
                    grid::auto_tracks(source, &mut grid::Check).is_ok()
                }
                // (One the layout cannot read is no shape.)
                grid_part::SHAPE => true,
                _ => source.is_empty() || grid::is_name(source),
            };
            if !valid || source.contains('\0') {
                return Err(RetainedError::InvalidStyle);
            }
            if index > 0 {
                joined
                    .try_reserve(1)
                    .map_err(|_| RetainedError::AllocationFailed)?;
                joined.push('\0');
            }
            joined
                .try_reserve(source.len())
                .map_err(|_| RetainedError::AllocationFailed)?;
            joined.push_str(source);
        }
        Ok(true)
    }

    /// Set a staged grid's strings from `grid_scratch`, as [`Self::stage_text`] sets a string.
    fn stage_grid(&mut self, slot: u32) -> Result<(), RetainedError> {
        self.grids
            .set(slot, &self.grid_scratch.0)
            .map_err(|_| RetainedError::AllocationFailed)
    }

    /// Set a staged accessible name, as [`Self::stage_text`] sets a string.
    fn stage_label(&mut self, slot: u32, source: &str) -> Result<(), RetainedError> {
        self.labels
            .set(slot, source)
            .map_err(|_| RetainedError::AllocationFailed)
    }

    /// Set what the operation at `index` says of its node's depth: paint, but for hit-testing, which prunes by where boxes
    /// are laid out.
    fn stage_depth(&mut self, index: usize, operation: &Mutation, range: Label, text: &str) -> Result<(), RetainedError> {
        let slot = match operation {
            Mutation::Insert { .. } => self.inserted_by_op[index].ok_or(RetainedError::InvalidReference)?.slot,
            Mutation::Patch { target, .. } => self.resolve_staged(*target, index)?,
            _ => return Err(RetainedError::InvalidReference),
        };
        let source = text
            .get(range.start as usize..(range.start as usize).saturating_add(range.length as usize))
            .ok_or(RetainedError::InvalidText)?;
        if !source.is_empty() && !space::valid(source) {
            return Err(RetainedError::InvalidStyle);
        }
        if self.depths[slot as usize] == *source {
            return Ok(());
        }
        self.touch(slot)?;
        let style = &self.styles[slot as usize];
        let whole = self.multicols > 0 && drawn_on_a_plane(style, &self.depths[slot as usize]) != drawn_on_a_plane(style, source);
        self.depths.set(slot, source).map_err(|_| RetainedError::AllocationFailed)?;
        if whole || self.holds_anchor(slot) {
            self.invalidate_ancestry(slot)?;
        }
        self.moves_out(slot)
    }

    /// `slot` may be drawn away from where its ancestors' bounds hold it from now on: `Node::fixed_inside` above it until
    /// they are placed again (a transformation is paint, and places nothing).
    fn moves_out(&mut self, slot: u32) -> Result<(), RetainedError> {
        let mut at = self.slots[slot as usize].node.as_ref().and_then(|node| node.parent);
        while let Some(slot) = at {
            let node = self.slots[slot as usize].node.as_ref().ok_or(RetainedError::InvalidTree)?;
            if node.fixed_inside {
                break;
            }
            at = node.parent;
            self.node_mut(slot)?.fixed_inside = true;
        }
        Ok(())
    }

    /// Forget the layout results cached for `slot`, once per batch, and remember it: a rollback
    /// forgets again whatever the staged pass computed for it.
    fn invalidate(&mut self, slot: u32) -> Result<(), RetainedError> {
        self.forget_layouts(slot, flex::pass::Workspace::invalidate)?;
        // (Forgotten before, for what is in it: it is itself another now.)
        self.engine.note_changed(slot);
        Ok(())
    }

    /// `forget` the cached layouts of `slot`, once per batch.
    fn forget_layouts(&mut self, slot: u32, forget: impl FnOnce(&mut flex::pass::Workspace, u32)) -> Result<(), RetainedError> {
        self.ensure_marks(slot)?;
        self.layout_needed = true;
        if self.marks[slot as usize].invalidated != self.batch {
            self.invalidated
                .try_reserve(1)
                .map_err(|_| RetainedError::AllocationFailed)?;
            self.marks[slot as usize].invalidated = self.batch;
            self.invalidated.push(slot);
            forget(&mut self.engine, slot);
        }
        Ok(())
    }

    /// Invalidate `slot` and every staged ancestor. The walk stops at a node invalidated earlier in
    /// the batch: its ancestors were invalidated with it, and a move invalidates the new parent's
    /// ancestry, so "invalidated implies every current ancestor invalidated" always holds.
    fn invalidate_ancestry(&mut self, slot: u32) -> Result<(), RetainedError> {
        self.engine.note_changed(slot);
        let mut current = Some(slot);
        // Bounded even on a corrupted arena: a chain cannot be longer than the arena.
        let mut budget = self.slots.len() + 1;
        while let Some(index) = current {
            self.ensure_marks(index)?;
            if self.marks[index as usize].invalidated == self.batch || budget == 0 {
                break;
            }
            budget -= 1;
            self.forget_layouts(index, if index == slot { flex::pass::Workspace::invalidate } else { flex::pass::Workspace::invalidate_around })?;
            current = self.slots[index as usize]
                .node
                .as_ref()
                .and_then(|node| node.parent);
        }
        Ok(())
    }

    /// Give a live node its anchor record (`flex::Anchoring::from_record`: the names it is an anchor by, and how anchors
    /// place it), for the next batch's layout and those after it; an empty record takes its record away. The record is
    /// read whole before anything is kept: one refused leaves the node's as it was, as does an identifier that names no
    /// live node of the document. A removed node's record goes with it.
    ///
    /// The layout cache: the next batch forgets the cached layouts of the node and of all its ancestors
    /// (`stage_anchors`), as a change of its style would. An anchored box is laid out by its containing block, from
    /// the anchors laid out below that block (`flex::pass::anchor`); so any change to an anchor's box, or to a record,
    /// forgets the containing block's layout, and one answered from the cache is one below which nothing an anchor
    /// reads changed.
    pub fn set_anchors(&mut self, node: NodeId, record: &[u8]) -> Result<(), AnchorError> {
        let anchoring = flex::Anchoring::from_record(record).map_err(|error| match error {
            flex::AnchorRecordError::Malformed => AnchorError::Malformed,
            flex::AnchorRecordError::TooMany => AnchorError::TooMany,
        })?;
        self.discard_staged();
        if node.epoch != self.epoch {
            return Err(AnchorError::WrongDocument);
        }
        if committed_node(&self.slots, self.epoch, node).is_none() {
            return Err(AnchorError::StaleId);
        }
        let entry = AnchorEntry { slot: node.slot, generation: node.generation, order: 0, anchoring };
        let same = |had: &AnchorEntry| had.slot == node.slot && had.generation == node.generation && had.anchoring == entry.anchoring;
        // The record it has: its last change, or (none given since the batch) its committed one.
        let unchanged = match self.anchor_changes.last() {
            Some(last) => same(last),
            None => match self.anchors.binary_search_by_key(&node.slot, |entry| entry.slot) {
                Ok(at) => same(&self.anchors[at]),
                Err(_) => entry.anchoring == flex::Anchoring::default(),
            },
        };
        if unchanged {
            return Ok(());
        }
        // (Room first: nothing changes when there is none. Past as many changes as slots, they are put in place.)
        let failed = |_| AnchorError::AllocationFailed;
        if self.anchor_dirty.len() >= self.slots.len() {
            self.anchor_dirty.sort_unstable();
            self.anchor_dirty.dedup();
        }
        if self.anchor_changes.len() >= self.slots.len().max(64) {
            self.merge_anchors().map_err(|_| AnchorError::AllocationFailed)?;
        }
        self.anchor_dirty.try_reserve(1).map_err(failed)?;
        self.anchor_changes.try_reserve(1).map_err(failed)?;
        self.anchor_changes.push(entry);
        self.anchor_dirty.push(node.slot);
        Ok(())
    }

    /// Puts the records given since the last batch (`anchor_changes`) among the others, sorted by slot: of a slot's,
    /// the last given, an empty one taking the slot's away. One sort of the changes, one walk of both lists.
    fn merge_anchors(&mut self) -> Result<(), RetainedError> {
        if self.anchor_changes.is_empty() {
            return Ok(());
        }
        let mut merged = Vec::new();
        merged
            .try_reserve(self.anchors.len() + self.anchor_changes.len())
            .map_err(|_| RetainedError::AllocationFailed)?;
        // (Their order kept among one slot's changes: the last of a run is the last given.)
        let changes = &mut self.anchor_changes;
        for (at, change) in changes.iter_mut().enumerate() {
            change.order = at as u32;
        }
        changes.sort_unstable_by_key(|change| (change.slot, change.order));
        let empty = flex::Anchoring::default();
        let (mut old, mut new) = (0, 0);
        loop {
            let change = (new < changes.len()).then(|| {
                let mut last = new;
                while last + 1 < changes.len() && changes[last + 1].slot == changes[new].slot {
                    last += 1;
                }
                last
            });
            match (self.anchors.get(old), change) {
                (Some(had), Some(last)) if had.slot < changes[last].slot => {
                    merged.push(had.clone());
                    old += 1;
                }
                (had, Some(last)) => {
                    old += had.is_some_and(|had| had.slot == changes[last].slot) as usize;
                    if changes[last].anchoring != empty {
                        merged.push(changes[last].clone());
                    }
                    new = last + 1;
                }
                (Some(had), None) => {
                    merged.push(had.clone());
                    old += 1;
                }
                (None, None) => break,
            }
        }
        changes.clear();
        self.anchors = merged;
        Ok(())
    }

    /// The nodes whose anchor record changed since the last batch (`set_anchors`): their layouts and their ancestors'
    /// forgotten, before the batch's operations (the tree as committed). Whether there were any.
    fn stage_anchors(&mut self) -> Result<bool, RetainedError> {
        self.merge_anchors()?;
        for at in 0..self.anchor_dirty.len() {
            let slot = self.anchor_dirty[at];
            if self.slots.get(slot as usize).is_some_and(|own| own.node.is_some()) {
                self.invalidate_ancestry(slot)?;
            }
        }
        Ok(!self.anchor_dirty.is_empty())
    }

    /// Whether `slot` or a node in it is an anchor by some name: up from each anchor of the document, none for a
    /// document without any.
    fn holds_anchor(&self, slot: u32) -> bool {
        self.anchors.iter().filter(|entry| !entry.anchoring.names().is_empty()).any(|entry| {
            let mut at = Some(entry.slot);
            // Bounded even on a corrupted arena, as `invalidate_ancestry`.
            for _ in 0..=self.slots.len() {
                match at {
                    Some(index) if index == slot => return true,
                    Some(index) => at = self.slots[index as usize].node.as_ref().and_then(|node| node.parent),
                    None => return false,
                }
            }
            false
        })
    }

    /// A slot's anchor record, when it holds a live node and has one (`set_anchors`; the verifier's oracle).
    #[cfg(test)]
    pub(crate) fn anchoring(&self, slot: u32) -> Option<&flex::Anchoring> {
        anchoring_of(&self.anchors, &self.slots, slot)
    }

    /// Structure and style validation of the final staged tree, limited to touched nodes: an
    /// untouched node's links, style and neighbors are those already validated at its commit.
    fn validate_touched(&self) -> Result<(), Failure> {
        match self.staged_root {
            Some(root) => {
                if self.slots[root as usize]
                    .node
                    .is_none_or(|node| node.parent.is_some())
                {
                    return Err(Failure::of(RetainedError::InvalidTree));
                }
            }
            None if self.staged_live_count != 0 => {
                return Err(Failure::of(RetainedError::InvalidTree));
            }
            None => {}
        }
        let Some(root) = self.staged_root else {
            return Ok(());
        };
        for &slot in &self.touched {
            let Some(node) = self.slots[slot as usize].node else {
                continue;
            };
            validate_tree_links(&self.slots, root, slot, node).map_err(Failure::of)?;
            let style = &self.styles[slot as usize];
            if !staged_style_valid(style, &node) {
                return Err(Failure {
                    error: RetainedError::InvalidStyle,
                    operation: None,
                    node: Some(self.id_for_staged(slot)),
                });
            }
            let strut_font = style.strut.map_or(0, |strut| strut.font);
            if style
                .text
                .is_some_and(|text| self.font(text.font).is_none())
                || (strut_font != 0 && self.font(strut_font).is_none())
            {
                return Err(Failure {
                    error: RetainedError::InvalidFont,
                    operation: None,
                    node: Some(self.id_for_staged(slot)),
                });
            }
        }
        Ok(())
    }

    /// Layout invalidation already covers each changed subtree's ancestors, including
    /// both parents of a move. Keep unrelated blocks' tapes when rows enter or leave
    /// a viewport. A block which moved still has to match its content box and map.
    fn forget_runs(&mut self) {
        let cache = self.run_cache.get_mut();
        if cache.is_empty() {
            return;
        }
        for &slot in &self.invalidated {
            if self.slots[slot as usize].node.is_none() {
                cache.remove(&slot);
            } else if let Some(runs) = cache.get_mut(&slot) {
                runs.valid = false;
            }
        }
        // A paint-only change (e.g. syntax colour) can still appear in the
        // surrounding line. Every restyled slot is touched, once per batch.
        for &slot in &self.touched {
            let mut at = Some(slot);
            let mut steps = 0;
            while let Some(current) = at
                && steps <= MAX_DEPTH as usize + 1
                && self.marks[current as usize].invalidated != self.batch
            {
                // (Kept, its tape's room with it, to be set again.)
                if let Some(runs) = cache.get_mut(&current) {
                    runs.valid = false;
                }
                at = self.slots.get(current as usize).and_then(|s| s.node).and_then(|n| n.parent);
                steps += 1;
            }
        }
    }

    /// (model changed, structure changed), comparing touched staged slots with committed ones.
    fn classify_touched(&self) -> (bool, bool) {
        let mut model = false;
        for &slot in &self.touched {
            let staged = &self.slots[slot as usize];
            let committed = self.committed_slot(slot);
            match (committed.and_then(|slot| slot.node), staged.node) {
                (None, None) => {}
                (Some(old), Some(new))
                    if committed
                        .is_some_and(|old_slot| old_slot.generation == staged.generation)
                        && old.same_links(&new) =>
                {
                    model |= !same_style(self.committed_style(slot), &self.styles[slot as usize]) || self.depths.journaled(slot);
                }
                _ => return (true, true),
            }
        }
        (model, false)
    }

    /// What the next layouts can not take up taken out of the engine's pools (`Workspace::compact`), and the layout
    /// identities of this era renamed: those of the nodes, those a refused batch puts back (`slot_journal`), those the
    /// painter kept runs by.
    fn compact_layouts(&mut self, at_rest: bool) {
        let era = self.engine.era();
        let laid_out = |slot: &Slot| slot.node.as_ref()?.layout.filter(|identity| identity.era == era);
        let committed = self.slots.iter().chain(&self.slot_journal).filter_map(laid_out);
        if !self.engine.compact(committed.map(|identity| (identity.children, identity.child_count)), at_rest) {
            return;
        }
        let engine = &self.engine;
        let rename = |identity: &mut LayoutIdentity| {
            if identity.era == era {
                identity.era = engine.era();
                identity.children = engine.moved_children(identity.children);
            }
        };
        let nodes = self.slots.iter_mut().chain(&mut self.slot_journal).filter_map(|slot| slot.node.as_mut());
        nodes.filter_map(|node| node.layout.as_mut()).for_each(rename);
        self.run_cache.get_mut().values_mut().map(paint::CachedRuns::laid_out).for_each(rename);
    }

    /// Lay out the staged tree, reusing every cached result the batch did not invalidate, then
    /// place the result. `placed` counts the nodes whose layout the pass computed.
    fn layout_staged(&mut self, measurer: Option<&mut dyn Measurer>) -> Result<(), Failure> {
        #[cfg(test)]
        {
            self.layout_invocations = self.layout_invocations.saturating_add(1);
        }
        #[cfg(feature = "taffy")]
        {
            return self.layout_staged_taffy(measurer);
        }
        #[allow(unreachable_code)]
        let Some(root) = self.staged_root else {
            return Ok(());
        };
        if self.engine.full() {
            self.compact_layouts(false);
        }
        #[cfg(test)]
        if matches!(test_rest(), Some("layout" | "few")) {
            self.compact_layouts(true);
        }
        let tree = StagedTree {
            slots: &self.slots,
            styles: &self.styles,
            grids: &self.grids,
            marks: &self.marks,
            batch: self.batch,
            owed: self.layout_owed,
            writing_modes: self.writing_modes,
            annotated: self.annotated(),
            anchors: &self.anchors,
            depths: &self.depths,
            scrolls: &self.scrolls,
        };
        let mut measuring = Measuring {
            slots: &self.slots,
            styles: &self.styles,
            texts: &self.texts,
            fonts: &self.fonts,
            epoch: self.epoch,
            host: measurer,
            failed: false,
            missing: false,
        };
        self.engine.set_live_nodes(self.staged_live_count);
        let outcome = self
            .engine
            .layout(&tree, root, Constraints::default(), Some(&mut measuring));
        let (host_failed, missing) = (measuring.failed, measuring.missing);
        let record = match outcome {
            Ok(record) => record,
            Err(failure) => {
                let mut failure = self.pass_failure(failure, host_failed);
                if missing {
                    failure.error = RetainedError::MissingMeasurer;
                }
                return Err(failure);
            }
        };
        self.placed = self.engine.computed().len();
        #[cfg(test)]
        for index in 0..self.engine.computed().len() {
            let id = self.id_for_staged(self.engine.computed()[index]);
            self.placed_log.push(id);
        }
        self.place_tree(root, record)
    }

    fn pass_failure(&self, failure: PassError, host_failed: bool) -> Failure {
        let error = match failure.error {
            FlexError::DepthLimit => RetainedError::DepthLimit,
            FlexError::AllocationFailed => RetainedError::AllocationFailed,
            FlexError::InvalidStyle(_) => RetainedError::InvalidStyle,
            FlexError::NotFinite | FlexError::NotConverged => RetainedError::GeometryLimit,
            FlexError::MissingMeasurer => RetainedError::MissingMeasurer,
            FlexError::InvalidMeasurement(_) if host_failed => RetainedError::MeasurementFailed,
            FlexError::InvalidMeasurement(_) => RetainedError::InvalidMeasurement,
            _ => RetainedError::InvalidTree,
        };
        Failure {
            error,
            operation: None,
            node: failure
                .node
                .filter(|&slot| (slot as usize) < self.slots.len())
                .map(|slot| self.id_for_staged(slot)),
        }
    }

    /// Write the pass's boxes into the staged nodes, top-down. A subtree is entered only when its
    /// root's absolute box, depth or layout identity changed: otherwise every box in it is
    /// unchanged too, and it is neither visited nor emitted. Bounds are recomputed on the way up.
    fn place_tree(&mut self, root: u32, record: u32) -> Result<(), Failure> {
        self.placement.clear();
        if let Some(frame) = self.enter(
            root,
            (record, 0),
            (0.0, 0.0),
            flex::pass::frame::Frame::HORIZONTAL,
            (0.0, 0.0),
            1,
            (0.0, 0.0),
        )? {
            self.push_placement(frame)?;
        }
        while let Some(&top) = self.placement.last() {
            let last = self.placement.len() - 1;
            if top.only.0 < top.only.1 {
                self.placement[last].only.0 += 1;
                self.place_changed(self.engine.changed_child(top.only.0 as usize), &top)?;
                continue;
            }
            if top.altered {
                // (What the others say of their bounds is known: gone over, none is placed again.)
                let own = &mut self.placement[last];
                (own.partly, own.altered, own.child, own.index) = (false, false, self.slots[top.slot as usize].node.as_ref().and_then(|node| node.first_child), 0);
                (own.bounds, own.fixed, own.absolute) = (Rect::EMPTY.union(top.rect), false, false);
                continue;
            }
            match top.child {
                Some(child)
                    if self.styles[child as usize].layout.display == flex::Display::Contents =>
                {
                    let next = self.staged_node(child)?.next_sibling;
                    self.placement[last].child = next;
                    let frame = self.enter_contents(child, &top)?;
                    self.push_placement(frame)?;
                }
                Some(child) => {
                    let child_record = self
                        .engine
                        .children_of(self.engine.record(top.record))
                        .get(top.index as usize)
                        .copied()
                        .ok_or(Failure::of(RetainedError::InvalidTree))?;
                    let next = self.staged_node(child)?.next_sibling;
                    self.placement[last].child = next;
                    self.placement[last].index += 1;
                    match self.enter(
                        child,
                        (child_record, top.index),
                        (top.rect.x, top.rect.y),
                        top.frame,
                        (top.rect.width, top.rect.height),
                        top.depth + 1,
                        top.stuck,
                    )? {
                        Some(frame) => self.push_placement(frame)?,
                        None => {
                            let node = self.staged_node(child)?;
                            let (bounds, fixed) =
                                (node.bounds, node.fixed_inside || self.staged_fixed(child));
                            let absolute = self.staged_absolute(child, node.absolute_inside);
                            self.placement[last].bounds = self.placement[last].bounds.union(bounds);
                            self.placement[last].fixed |= fixed;
                            self.placement[last].absolute |= absolute;
                        }
                    }
                }
                None => self.leave_placement(top)?,
            }
        }
        Ok(())
    }

    /// Places `child`, which changed inside, in `top`, the rest of which stands.
    fn place_changed(&mut self, child: u32, top: &Placement) -> Result<(), Failure> {
        let index = self.staged_node(child)?.record_index;
        let list = self.engine.children_of(self.engine.record(top.record));
        let record = *list.get(index as usize).filter(|&&record| self.engine.source_of(self.engine.record(record).node) == child).ok_or(Failure::of(RetainedError::InvalidTree))?;
        let placed = self.enter(child, (record, index), (top.rect.x, top.rect.y), top.frame, (top.rect.width, top.rect.height), top.depth + 1, top.stuck)?;
        match placed {
            Some(frame) => self.push_placement(frame),
            None => Ok(()),
        }
    }

    /// `place_tree` is done with the node on top of the placement stack (`top`, popped here): its bounds are stored,
    /// and added to its parent's.
    fn leave_placement(&mut self, top: Placement) -> Result<(), Failure> {
        self.placement.pop();
        // A contents node's children took records of the box it is in: the next ones are after them.
        if top.contents
            && let Some(parent) = self.placement.last_mut()
        {
            parent.index = top.index;
        }
        let node = self.staged_node(top.slot)?;
        if !node.bounds.same_bits(top.bounds)
            || node.fixed_inside != top.fixed
            || node.absolute_inside != top.absolute
        {
            let staged = self.node_mut(top.slot).map_err(Failure::of)?;
            staged.bounds = top.bounds;
            staged.fixed_inside = top.fixed;
            staged.absolute_inside = top.absolute;
            if let Some(parent) = self.placement.last_mut() {
                parent.altered |= parent.partly;
            }
        }
        let fixed = top.fixed || self.staged_fixed(top.slot);
        let absolute = self.staged_absolute(top.slot, top.absolute);
        if let Some(parent) = self.placement.last_mut() {
            parent.bounds = parent.bounds.union(top.bounds);
            parent.fixed |= fixed;
            parent.absolute |= absolute;
        }
        Ok(())
    }

    /// How far a sticky box moves from where it is laid out (`sticky_shift`), its containing block and scrollport
    /// from the placement stack.
    fn sticky_shift(
        &self,
        slot: u32,
        rect: Rect,
        laid_out: &crate::flex::pass::BoxRecord,
    ) -> (f64, f64) {
        let around = self
            .placement
            .iter()
            .rev()
            .filter(|placement| !placement.contents)
            .map(|placement| (placement, &self.styles[placement.slot as usize].layout));
        let Some(parent) = sticky_block(around) else {
            return (0.0, 0.0);
        };
        let children = self
            .engine
            .children_of(self.engine.record(parent.record))
            .iter()
            .map(|&record| {
                let child = self.engine.record(record);
                let (x, y, width, height) = flex::pass::frame::physical_rect(
                    (child.x, child.y, child.width, child.height),
                    parent.frame,
                    (parent.rect.width, parent.rect.height),
                );
                let rect = Rect { x: parent.rect.x + x, y: parent.rect.y + y, width, height };
                (rect, child.margins)
            });
        let block = sticky_container(
            &self.styles[parent.slot as usize].layout,
            self.content_box(parent.slot, parent.rect),
            children,
        );
        // Each axis sticks to the nearest scroll container that scrolls on that axis (Blink:
        // `LayoutObject::ContainingScrollContainerLayer(PhysicalAxis)`, core/layout/layout_object.cc, and
        // `FragmentBuilder::PropagateStickyDescendants`: a single-axis scroller consumes its axis only).
        let view_on = |vertical: bool| {
            self.placement
                .iter()
                .rev()
                .filter(|placement| !placement.contents)
                .find(|placement| {
                    let layout = &self.styles[placement.slot as usize].layout;
                    if vertical { layout.overflow_y().scrollable() } else { layout.overflow.scrollable() }
                })
                .map(|scroller| self.scrollport(scroller.slot, scroller.rect))
                .unwrap_or_else(|| self.placement.first().map_or(rect, |root| root.rect))
        };
        let (across, down) = (view_on(false), view_on(true));
        let view = Rect { x: across.x, width: across.width, y: down.y, height: down.height };
        sticky_shift(
            &self.styles[slot as usize].layout,
            rect,
            laid_out.margins,
            block,
            view,
        )
    }

    /// A box's content box from its border box.
    fn content_box(&self, slot: u32, rect: Rect) -> Rect {
        let style = &self.styles[slot as usize].layout;
        let padding = style.padding.resolve(Some(rect.width));
        let border = style.border;
        Rect {
            x: rect.x + border.left + padding.left,
            y: rect.y + border.top + padding.top,
            width: (rect.width - border.horizontal() - padding.horizontal()).max(0.0),
            height: (rect.height - border.vertical() - padding.vertical()).max(0.0),
        }
    }

    /// A scroll container's scrollport less its padding: what a sticky box stays in.
    fn scrollport(&self, slot: u32, rect: Rect) -> Rect {
        let mut view = self.content_box(slot, rect);
        if let Some(node) = self.slots[slot as usize].node.as_ref() {
            let [_, _, bar_x, bar_y] = node.scroller.map(f64::from);
            view.width = (view.width - bar_x).max(0.0);
            if self.styles[slot as usize].layout.bar_on_left() {
                view.x += bar_x;
            }
            view.height = (view.height - bar_y).max(0.0);
        }
        view
    }

    /// A `display: contents` node: an empty box at the origin (as Chromium's `getBoundingClientRect`), its depth, no
    /// layout of its own; its children are placed with the records and origin of the box it is in.
    fn enter_contents(&mut self, slot: u32, outer: &Placement) -> Result<Placement, Failure> {
        let depth = outer.depth + 1;
        if depth > MAX_DEPTH {
            return Err(self.failure_at(slot, RetainedError::DepthLimit));
        }
        let node = self.staged_node(slot)?;
        let first_child = node.first_child;
        if !(node.depth == depth
            && node.rect.is_some_and(|old| old.same_bits(Rect::EMPTY))
            && node.layout.is_none())
        {
            let staged = self.node_mut(slot).map_err(Failure::of)?;
            staged.rect = Some(Rect::EMPTY);
            staged.depth = depth;
            staged.layout = None;
            staged.baseline = f64::NAN;
            staged.scroller = [0.0; 4];
            staged.columns = 0;
            staged.definite = false;
            staged.unseen = false;
        }
        Ok(Placement {
            slot,
            record: outer.record,
            rect: outer.rect,
            depth,
            child: first_child,
            index: outer.index,
            only: (0, 0),
            partly: false,
            altered: false,
            bounds: Rect::EMPTY,
            fixed: false,
            absolute: false,
            contents: true,
            frame: outer.frame,
            stuck: outer.stuck,
        })
    }

    /// A box drawn away from where its ancestors' bounds hold it: fixed, or transformed (document ABI 37). The walks
    /// that prune by bounds (hit-testing) go into the subtrees that hold one whatever the point.
    fn staged_fixed(&self, slot: u32) -> bool {
        let style = &self.styles[slot as usize];
        style.layout.position == flex::Position::Fixed || style.transform.is_some() || !self.depths[slot as usize].is_empty()
    }

    /// What a node tells its parent's `Node::absolute_inside`: it is an absolute box, or it holds one that it is not the
    /// containing block of by its position. A change of either invalidates its ancestors' layout, so they are placed again.
    fn staged_absolute(&self, slot: u32, inside: bool) -> bool {
        let layout = &self.styles[slot as usize].layout;
        match layout.display {
            flex::Display::None => false,
            flex::Display::Contents => inside,
            _ => match layout.position {
                flex::Position::Absolute => true,
                flex::Position::Static => inside,
                _ => false,
            },
        }
    }

    fn push_placement(&mut self, frame: Placement) -> Result<(), Failure> {
        self.placement
            .try_reserve(1)
            .map_err(|_| Failure::of(RetainedError::AllocationFailed))?;
        self.placement.push(frame);
        Ok(())
    }

    /// Place one node at `record`, relative to its parent's absolute origin: the record is in the writing mode its
    /// parent laid it out in (`frame`), from the parent's border box (`parent`: width, height). `None` when its box,
    /// depth and layout identity are those already committed, so that its subtree is unchanged.
    fn enter(
        &mut self,
        slot: u32,
        (record, record_index): (u32, u32),
        (origin_x, origin_y): (f64, f64),
        frame: flex::pass::frame::Frame,
        parent: (f64, f64),
        depth: u32,
        stuck: (f64, f64),
    ) -> Result<Option<Placement>, Failure> {
        let laid_out = *self.engine.record(record);
        if depth > MAX_DEPTH {
            return Err(self.failure_at(slot, RetainedError::DepthLimit));
        }
        let (x, y, width, height) = flex::pass::frame::physical_rect(
            (laid_out.x, laid_out.y, laid_out.width, laid_out.height),
            frame,
            parent,
        );
        let position = self.styles[slot as usize].layout.position;
        let (mut stuck, (origin_x, origin_y)) = if position == flex::Position::Fixed {
            ((0.0, 0.0), (origin_x - stuck.0, origin_y - stuck.1))
        } else {
            (stuck, (origin_x, origin_y))
        };
        let mut rect = Rect {
            x: origin_x + x,
            y: origin_y + y,
            width,
            height,
        };
        if position == flex::Position::Sticky {
            let (dx, dy) = self.sticky_shift(slot, rect, &laid_out);
            rect.x += dx;
            rect.y += dy;
            stuck = (stuck.0 + dx, stuck.1 + dy);
        }
        if self.contains_fixed(slot) {
            stuck = (0.0, 0.0);
        }
        if !inside(rect) {
            // (One that is no number is still refused.)
            match bounded(rect).filter(|_| self.bounds_boxes) {
                Some(kept) => rect = kept,
                None => return Err(self.failure_at(slot, RetainedError::GeometryLimit)),
            }
        }
        let identity = LayoutIdentity {
            era: self.engine.era(),
            children: laid_out.children,
            child_count: laid_out.child_count,
        };
        // An inline-level box sits on its last baseline (the first but for an inline-block's; inline-flex and
        // inline-table on their first), as the layout set its line.
        let layout = &self.styles[slot as usize].layout;
        let baseline = if layout.inline && !layout.on_first_baseline() {
            self.engine.last_baseline(&laid_out).unwrap_or(f64::NAN)
        } else {
            laid_out.baseline
        };
        let scroller = scroller_room(layout, &laid_out, frame);
        let node = self.staged_node(slot)?;
        if node.depth == depth
            && node.rect.is_some_and(|old| old.same_bits(rect))
            && node.layout == Some(identity)
            && node.baseline.to_bits() == baseline.to_bits()
            && node.scroller == scroller
            && node.columns == laid_out.columns
            && node.definite == laid_out.definite()
            && node.unseen == laid_out.unseen()
            && node.record_index == record_index
        {
            let Some(changed) = self.engine.opened(slot) else { return Ok(None) };
            return Ok(Some(Placement {
                slot,
                record,
                rect,
                depth,
                child: None,
                index: 0,
                only: (changed.start as u32, changed.end as u32),
                partly: true,
                altered: false,
                bounds: node.bounds,
                fixed: node.fixed_inside,
                absolute: node.absolute_inside,
                contents: false,
                frame: if on_lines(layout) { frame } else { flex::pass::frame::Frame::of(layout) },
                stuck,
            }));
        }
        let first_child = node.first_child;
        // (An inline box lays nothing out itself: what it holds is on its container's lines, in its container's frame.)
        let layout_frame = if on_lines(layout) { frame } else { flex::pass::frame::Frame::of(layout) };
        let staged = self.node_mut(slot).map_err(Failure::of)?;
        staged.rect = Some(rect);
        staged.depth = depth;
        staged.layout = Some(identity);
        staged.baseline = baseline;
        staged.scroller = scroller;
        staged.columns = laid_out.columns;
        staged.definite = laid_out.definite();
        staged.unseen = laid_out.unseen();
        staged.record_index = record_index;
        Ok(Some(Placement {
            slot,
            record,
            rect,
            depth,
            child: first_child,
            index: 0,
            only: (0, 0),
            partly: false,
            altered: false,
            bounds: Rect::EMPTY.union(rect),
            fixed: false,
            absolute: false,
            contents: false,
            frame: layout_frame,
            stuck,
        }))
    }

    /// One `Update` per live touched node whose box or color differs from its committed copy, or
    /// that is new. Returns whether any was emitted.
    fn emit_updates(&mut self) -> Result<bool, Failure> {
        let mut emitted = false;
        for index in 0..self.touched.len() {
            let slot = self.touched[index];
            let Some(node) = self.slots[slot as usize].node.as_ref() else {
                continue;
            };
            let (rect, rgba, unseen) = (node.rect, self.styles[slot as usize].rgba, node.unseen);
            // (Not placed yet: its update comes with the layout it waits for.)
            if rect.is_none() && self.held {
                continue;
            }
            let id = self.id_for_staged(slot);
            let rect = rect.ok_or(Failure::of(RetainedError::InvalidTree))?;
            let old = self
                .committed_slot(slot)
                .filter(|old| old.generation == id.generation)
                .and_then(|old| old.node);
            let unchanged = old.is_some_and(|old| {
                same_paint(self.committed_style(slot), &self.styles[slot as usize])
                    && !self.depths.journaled(slot)
                    && old.rect.is_some_and(|old| old.same_bits(rect))
                    && old.unseen == unseen
            });
            if !unchanged {
                self.push_command(SceneCommand::Update {
                    node: id,
                    x: rect.x,
                    y: rect.y,
                    width: rect.width,
                    height: rect.height,
                    rgba,
                })
                .map_err(Failure::of)?;
                emitted = true;
            }
        }
        Ok(emitted)
    }

    /// A staged node, borrowed: a node carries its whole style, too large to copy on the placement path.
    fn staged_node(&self, slot: u32) -> Result<&Node, Failure> {
        self.slots[slot as usize]
            .node
            .as_ref()
            .ok_or(Failure::of(RetainedError::InvalidTree))
    }

    fn failure_at(&self, slot: u32, error: RetainedError) -> Failure {
        Failure {
            error,
            operation: None,
            node: Some(self.id_for_staged(slot)),
        }
    }

    /// The counts of z-indexed, outlined and multi-column styles, following the committed slots the batch restyled
    /// (those below `committed_len`).
    fn recount_restyled(&mut self, committed_len: usize) {
        for &slot in &self.restyled {
            if (slot as usize) < committed_len {
                let (old, new) = (
                    self.committed_style(slot).z_index.is_some(),
                    self.styles[slot as usize].z_index.is_some(),
                );
                // Saturating: a count that drifted stays a count (audit F4), `verify_consistency` recounts.
                self.z_indexed = (self.z_indexed + usize::from(new)).saturating_sub(usize::from(old));
                let (old, new) = (self.committed_style(slot).outline, self.styles[slot as usize].outline);
                self.outlined = (self.outlined + usize::from(new)).saturating_sub(usize::from(old));
                let (old, new) = (
                    multicol_container(self.committed_style(slot)),
                    multicol_container(&self.styles[slot as usize]),
                );
                self.multicols = (self.multicols + usize::from(new)).saturating_sub(usize::from(old));
                let (old, new) = (ruby_column(self.committed_style(slot)), ruby_column(&self.styles[slot as usize]));
                self.ruby_columns = (self.ruby_columns + usize::from(new)).saturating_sub(usize::from(old));
                let (old, new) = (cloned_box(self.committed_style(slot)), cloned_box(&self.styles[slot as usize]));
                self.cloned_boxes = (self.cloned_boxes + usize::from(new)).saturating_sub(usize::from(old));
                let (old, new) = (settles(self.committed_style(slot)), settles(&self.styles[slot as usize]));
                self.settling = (self.settling + usize::from(new)).saturating_sub(usize::from(old));
            }
        }
    }

    /// The styles of the slots the batch took out (`staged_free` past its low water: freed in it and not reused) let go,
    /// each slot given the default style, the counts of styles with a z-index, an outline or columns following.
    fn release_removed_styles(&mut self) {
        for at in self.free_low_water..self.staged_free.len() {
            let index = self.staged_free[at] as usize;
            if let Some(old) = self.styles.release_slot(index, Style::default()) {
                let default = Style::default();
                self.z_indexed = (self.z_indexed + usize::from(default.z_index.is_some())).saturating_sub(usize::from(old.z_index.is_some()));
                self.outlined = (self.outlined + usize::from(default.outline)).saturating_sub(usize::from(old.outline));
                self.multicols =
                    (self.multicols + usize::from(multicol_container(&default))).saturating_sub(usize::from(multicol_container(&old)));
                self.ruby_columns = self.ruby_columns.saturating_sub(usize::from(ruby_column(&old)));
                self.cloned_boxes = self.cloned_boxes.saturating_sub(usize::from(cloned_box(&old)));
                self.settling = self.settling.saturating_sub(usize::from(settles(&old)));
            }
        }
    }

    /// Publish a staged batch. Infallible: everything that can fail happened while staging.
    pub(crate) fn commit_staged(&mut self) -> BatchSummary {
        let summary = self.commit_staged_batch();
        #[cfg(test)]
        if test_rest() == Some("1") {
            self.trim_idle();
        }
        summary
    }

    fn commit_staged_batch(&mut self) -> BatchSummary {
        if let Some(pending) = self.pending.take() {
            if pending.laid_out {
                self.engine.note_committed();
            }
            self.layout_owed = pending.owes_layout;
            if pending.arena_changed {
                let committed_len = self.committed_len;
                // The arena holds the batch already: only the count of z-indexed styles follows.
                self.z_indexed += self
                    .styles
                    .iter_from(committed_len)
                    .filter(|style| style.z_index.is_some())
                    .count();
                self.outlined += self.styles.iter_from(committed_len).filter(|style| style.outline).count();
                self.multicols += self.styles.iter_from(committed_len).filter(|style| multicol_container(style)).count();
                self.ruby_columns += self.styles.iter_from(committed_len).filter(|style| ruby_column(style)).count();
                self.cloned_boxes += self.styles.iter_from(committed_len).filter(|style| cloned_box(style)).count();
                self.settling += self.styles.iter_from(committed_len).filter(|style| settles(style)).count();
                self.recount_restyled(committed_len);
                self.release_removed_styles();
                self.texts.commit();
                self.labels.commit();
                self.grids.commit();
                self.depths.commit();
                // The strings of the slots the batch took out given back.
                for at in self.free_low_water..self.staged_free.len() {
                    let index = self.staged_free[at] as usize;
                    self.texts.release_slot(index);
                    self.labels.release_slot(index);
                    self.grids.release_slot(index);
                    self.depths.release_slot(index);
                }
                // The removed nodes' anchor records go with them; the changed ones are laid out (`stage_anchors`).
                if !self.anchors.is_empty() && self.free_low_water < self.staged_free.len() {
                    let slots = &self.slots;
                    self.anchors.retain(|entry| {
                        slots.get(entry.slot as usize).is_some_and(|own| own.node.is_some() && own.generation == entry.generation)
                    });
                }
                self.anchor_dirty.clear();
                self.free.truncate(self.free_low_water);
                self.free
                    .extend_from_slice(&self.staged_free[self.free_low_water..]);
                self.root = self.staged_root;
                self.live_count = self.staged_live_count;
                self.space = OnceCell::new();
            }
            if pending.scene_changed {
                self.snapshot_cache = OnceCell::new();
            }
            self.document_revision = pending.document_revision;
            self.scene_revision = pending.scene_revision;
            self.staging = false;
            self.note_changes();
            // Offsets past how far their nodes scroll now come back; removed nodes' go.
            self.clamp_scrolls();
            self.touched.clear();
            self.restyled.clear();
            self.forget_journal();
            self.styles.compact();
            #[cfg(test)]
            if self.verify_commits {
                self.shadow = (self.slots.clone(), self.styles.clone());
                self.verify_consistency();
            }
        }
        BatchSummary {
            document_revision: self.document_revision,
            scene_revision: self.scene_revision,
            placed: self.placed,
        }
    }

    /// Whether the next batches leave their layout to the first after them that does not (an empty one does): a change
    /// of the page made of several (nodes taken out, others put in, what stays patched) is laid out once. Until then the
    /// document's boxes are not to be read: its new nodes have none.
    pub fn hold_layout(&mut self, held: bool) {
        self.held = held;
    }

    /// Whether a box that lies past the coordinates (`MAX_COORDINATE`) stops at their bound, as a browser's lengths stop at
    /// their longest, or refuses its batch, as in a new document. A page of the web is laid out whatever its author wrote: one
    /// box too far (a `<textarea cols="2147483647">`, forty blocks as high as a length can be) left it blank.
    pub fn bound_boxes(&mut self, bounded: bool) {
        self.bounds_boxes = bounded;
    }

    /// Whether a batch gives its scene commands (`Self::commands`); at first it does. A host that reads the boxes and the
    /// paint has no use for them: they were a buffer to size, and a batch of more than it holds was made, and laid out,
    /// twice.
    pub fn want_scene(&mut self, wanted: bool) {
        self.sceneless = !wanted;
        if !wanted {
            self.commands = Vec::new();
        }
    }

    /// Drop a staged batch: restore the touched staged slots from the committed arena. The
    /// committed document is unchanged and outputs are cleared.
    pub(crate) fn discard_staged(&mut self) {
        if self.staging {
            self.roll_back_staged();
        }
        self.pending = None;
        self.inserted.clear();
        self.commands.clear();
        self.placed = 0;
        #[cfg(test)]
        self.placed_log.clear();
    }

    /// `discard_staged`'s rollback of a batch being staged: the touched slots and restyled styles back from the
    /// journal, what the batch added dropped, the free list and the root as committed.
    fn roll_back_staged(&mut self) {
        // Whatever the staged pass cached for an invalidated node describes the staged tree.
        for &slot in &self.invalidated {
            self.engine.invalidate(slot);
        }
        self.engine.take_back();
        #[cfg(feature = "taffy")]
        {
            self.taffy.stale = true;
        }
        self.invalidated.clear();
        let committed_len = self.committed_len;
        for &slot in &self.touched {
            if (slot as usize) < committed_len {
                self.slots[slot as usize] = self.slot_journal[self.marks[slot as usize].slot_at as usize];
            }
        }
        for &slot in &self.restyled {
            if (slot as usize) < committed_len {
                self.styles.restore(slot as usize, self.style_journal[self.marks[slot as usize].style_at as usize]);
            }
        }
        self.forget_journal();
        self.restyled.clear();
        self.texts.discard(committed_len);
        self.labels.discard(committed_len);
        self.grids.discard(committed_len);
        self.depths.discard(committed_len);
        self.slots.truncate(committed_len);
        self.styles.truncate(committed_len);
        self.styles.settle();
        #[cfg(test)]
        if self.verify_commits {
            self.verify_rolled_back();
        }
        self.staged_free.truncate(self.free_low_water);
        // The staged list held the committed one at batch start, so its capacity suffices.
        self.staged_free.extend_from_slice(&self.free[self.free_low_water..]);
        self.staged_root = self.root;
        self.staged_live_count = self.live_count;
        self.touched.clear();
        self.staging = false;
        #[cfg(test)]
        if self.verify_commits {
            self.verify_consistency();
        }
    }

    fn resolve_staged(
        &self,
        reference: NodeRef,
        operation_index: usize,
    ) -> Result<u32, RetainedError> {
        let id = match reference {
            NodeRef::Existing(id) => id,
            NodeRef::Inserted(insert_index) => {
                if insert_index >= operation_index {
                    return Err(RetainedError::InvalidReference);
                }
                let Some(Some(id)) = self.inserted_by_op.get(insert_index) else {
                    return Err(RetainedError::InvalidReference);
                };
                *id
            }
        };
        if id.epoch != self.epoch {
            return Err(RetainedError::WrongDocument);
        }
        let Some(slot) = self.slots.get(id.slot as usize) else {
            return Err(RetainedError::StaleId);
        };
        if slot.generation != id.generation || slot.node.is_none() {
            return Err(RetainedError::StaleId);
        }
        Ok(id.slot)
    }

    fn id_for_staged(&self, slot_index: u32) -> NodeId {
        NodeId {
            epoch: self.epoch,
            slot: slot_index,
            generation: self.slots[slot_index as usize].generation,
        }
    }

    /// Painter-order predecessor of a staged node: the last descendant of its previous sibling, else
    /// its parent. Steps are charged to the transaction work budget.
    fn staged_predecessor(
        &self,
        slot: u32,
        work: &mut usize,
    ) -> Result<Option<NodeId>, RetainedError> {
        let node = self.slots[slot as usize]
            .node
            .ok_or(RetainedError::InvalidTree)?;
        let predecessor = match node.previous_sibling {
            Some(previous) => Some(self.staged_last_descendant(previous, work)?),
            None => node.parent,
        };
        Ok(predecessor.map(|index| self.id_for_staged(index)))
    }

    /// Last node of a staged subtree in painter order, following last children.
    fn staged_last_descendant(&self, slot: u32, work: &mut usize) -> Result<u32, RetainedError> {
        let mut current = slot;
        loop {
            let node = self.slots[current as usize]
                .node
                .ok_or(RetainedError::InvalidTree)?;
            let Some(last) = node.last_child else {
                return Ok(current);
            };
            charge_work(work, 1)?;
            current = last;
        }
    }

    fn push_command(&mut self, command: SceneCommand) -> Result<(), RetainedError> {
        if self.sceneless {
            return Ok(());
        }
        self.commands
            .try_reserve(1)
            .map_err(|_| RetainedError::AllocationFailed)?;
        self.commands.push(command);
        Ok(())
    }

    /// The slot a new staged node takes: the last free one, else a new one at the end of the arena (room for it
    /// reserved).
    fn next_staged_slot(&mut self) -> Result<u32, RetainedError> {
        if let Some(free_slot) = self.staged_free.last().copied() {
            let slot = self.slots[free_slot as usize];
            if slot.retired || slot.generation == u32::MAX {
                return Err(RetainedError::GenerationExhausted);
            }
            return Ok(free_slot);
        }
        if self.slots.len() >= self.node_limit {
            return Err(RetainedError::NodeLimit);
        }
        self.slots.try_reserve(1).map_err(|_| RetainedError::AllocationFailed)?;
        Ok(self.slots.len() as u32)
    }

    fn insert_staged(
        &mut self,
        parent: Option<u32>,
        before: Option<u32>,
        style: Style,
        work: &mut usize,
    ) -> Result<u32, RetainedError> {
        match (self.staged_root, parent) {
            (None, None) if before.is_none() => {}
            (Some(_), None) | (None, Some(_)) => return Err(RetainedError::RootOperation),
            (None, None) => return Err(RetainedError::InvalidAnchor),
            (Some(_), Some(_)) => {}
        }
        if self.staged_live_count >= self.node_limit {
            return Err(RetainedError::NodeLimit);
        }
        if let Some(parent_index) = parent {
            self.require_live_staged(parent_index)?;
        }
        if let Some(anchor) = before {
            self.require_live_staged(anchor)?;
            if self.slots[anchor as usize]
                .node
                .is_some_and(|node| node.parent != parent)
            {
                return Err(RetainedError::InvalidAnchor);
            }
        }

        let new_slot = self.next_staged_slot()?;

        let node = Node {
            parent,
            first_child: None,
            last_child: None,
            previous_sibling: None,
            next_sibling: None,
            rect: None,
            bounds: Rect::EMPTY,
            depth: 0,
            layout: None,
            baseline: f64::NAN,
            scroller: [0.0; 4],
            columns: 0,
            definite: false,
            unseen: false,
            fixed_inside: false,
            absolute_inside: false,
            record_index: 0,
        };
        if self.staged_free.last().is_some() {
            self.free_low_water = self.free_low_water.min(self.staged_free.len() - 1);
            let free_slot = self.staged_free.pop();
            debug_assert_eq!(free_slot, Some(new_slot));
            self.touch(new_slot)?;
            let slot = &mut self.slots[new_slot as usize];
            slot.generation += 1;
            slot.retired = false;
            slot.node = Some(node);
            self.restyle(new_slot, style)?;
        } else {
            self.styles
                .try_reserve(1)
                .map_err(|_| RetainedError::AllocationFailed)?;
            self.texts
                .push_slot()
                .map_err(|_| RetainedError::AllocationFailed)?;
            self.labels
                .push_slot()
                .map_err(|_| RetainedError::AllocationFailed)?;
            self.grids
                .push_slot()
                .map_err(|_| RetainedError::AllocationFailed)?;
            self.depths
                .push_slot()
                .map_err(|_| RetainedError::AllocationFailed)?;
            self.slots.push(Slot {
                generation: 1,
                retired: false,
                node: Some(node),
            });
            self.writing_modes |=
                flex::pass::frame::Frame::of(&style.layout) != flex::pass::frame::Frame::HORIZONTAL;
            self.had_ruby |= ruby_column(&style);
            self.styles.push(style)?;
            self.touch(new_slot)?;
        }
        if let Some(parent_index) = parent {
            self.insert_child_link(new_slot, parent_index, before)?;
        } else {
            self.staged_root = Some(new_slot);
        }
        self.staged_live_count += 1;
        let after = self.staged_predecessor(new_slot, work)?;
        let node = self.id_for_staged(new_slot);
        self.push_command(SceneCommand::Insert { node, after })?;
        Ok(new_slot)
    }

    fn insert_child_link(
        &mut self,
        child: u32,
        parent: u32,
        before: Option<u32>,
    ) -> Result<(), RetainedError> {
        if let Some(anchor) = before {
            let anchor_node = self.slots[anchor as usize]
                .node
                .ok_or(RetainedError::InvalidAnchor)?;
            if anchor_node.parent != Some(parent) {
                return Err(RetainedError::InvalidAnchor);
            }
            let previous = anchor_node.previous_sibling;
            if let Some(previous_slot) = previous {
                self.node_mut(previous_slot)?.next_sibling = Some(child);
            } else {
                self.node_mut(parent)?.first_child = Some(child);
            }
            self.node_mut(anchor)?.previous_sibling = Some(child);
            let inserted_node = self.node_mut(child)?;
            inserted_node.parent = Some(parent);
            inserted_node.previous_sibling = previous;
            inserted_node.next_sibling = Some(anchor);
            Ok(())
        } else {
            let parent_node = self.slots[parent as usize]
                .node
                .ok_or(RetainedError::InvalidParent)?;
            if let Some(last) = parent_node.last_child {
                self.node_mut(last)?.next_sibling = Some(child);
                let child_node = self.node_mut(child)?;
                child_node.parent = Some(parent);
                child_node.previous_sibling = Some(last);
            } else {
                self.node_mut(parent)?.first_child = Some(child);
                self.node_mut(child)?.parent = Some(parent);
            }
            self.node_mut(parent)?.last_child = Some(child);
            Ok(())
        }
    }

    fn move_staged(
        &mut self,
        target: u32,
        parent: u32,
        before: Option<u32>,
        work: &mut usize,
    ) -> Result<(), RetainedError> {
        self.require_live_staged(target)?;
        self.require_live_staged(parent)?;
        if self.staged_root == Some(target) {
            return Err(RetainedError::RootOperation);
        }
        if let Some(anchor) = before {
            self.require_live_staged(anchor)?;
            if self.slots[anchor as usize]
                .node
                .is_none_or(|node| node.parent != Some(parent))
            {
                return Err(RetainedError::InvalidAnchor);
            }
        }

        let target_node = self.slots[target as usize]
            .node
            .ok_or(RetainedError::StaleId)?;
        if before == Some(target)
            || (target_node.parent == Some(parent)
                && (before == target_node.next_sibling
                    || (before.is_none()
                        && self.slots[parent as usize]
                            .node
                            .is_some_and(|node| node.last_child == Some(target)))))
        {
            return Ok(());
        }

        let mut ancestor = Some(parent);
        while let Some(index) = ancestor {
            charge_work(work, 1)?;
            if index == target {
                return Err(RetainedError::Cycle);
            }
            ancestor = self.slots[index as usize]
                .node
                .ok_or(RetainedError::InvalidTree)?
                .parent;
        }

        let last = self.staged_last_descendant(target, work)?;
        let old_parent = target_node.parent.ok_or(RetainedError::RootOperation)?;
        // Both parents' subtrees change; the moved subtree itself does not, and keeps its results.
        self.invalidate_ancestry(old_parent)?;
        self.detach_staged(target)?;
        self.insert_child_link(target, parent, before)?;
        self.invalidate_ancestry(parent)?;
        let after = self.staged_predecessor(target, work)?;
        let first = self.id_for_staged(target);
        let last = self.id_for_staged(last);
        self.push_command(SceneCommand::Move { first, last, after })
    }

    fn detach_staged(&mut self, target: u32) -> Result<(), RetainedError> {
        let node = self.slots[target as usize]
            .node
            .ok_or(RetainedError::StaleId)?;
        let parent = node.parent.ok_or(RetainedError::RootOperation)?;
        if let Some(previous) = node.previous_sibling {
            self.node_mut(previous)?.next_sibling = node.next_sibling;
        } else {
            self.node_mut(parent)?.first_child = node.next_sibling;
        }
        if let Some(next) = node.next_sibling {
            self.node_mut(next)?.previous_sibling = node.previous_sibling;
        } else {
            self.node_mut(parent)?.last_child = node.previous_sibling;
        }
        let target_node = self.node_mut(target)?;
        target_node.parent = None;
        target_node.previous_sibling = None;
        target_node.next_sibling = None;
        Ok(())
    }

    fn remove_subtree_staged(
        &mut self,
        target: u32,
        work: &mut usize,
    ) -> Result<(), RetainedError> {
        self.require_live_staged(target)?;
        self.walk.clear();
        let mut current = Some(target);
        while let Some(index) = current {
            charge_work(work, 1)?;
            if self.walk.len() >= self.staged_live_count {
                return Err(RetainedError::InvalidTree);
            }
            self.walk
                .try_reserve(1)
                .map_err(|_| RetainedError::AllocationFailed)?;
            self.walk.push(index as usize);
            current = next_in_subtree(&self.slots, target, index)?;
        }

        let reusable = self
            .walk
            .iter()
            .filter(|&&index| self.slots[index].generation < u32::MAX)
            .count();
        self.staged_free
            .try_reserve(reusable)
            .map_err(|_| RetainedError::AllocationFailed)?;
        self.touched
            .try_reserve(self.walk.len())
            .map_err(|_| RetainedError::AllocationFailed)?;
        // The preorder walk ends at the subtree's last node in painter order.
        let last = *self.walk.last().ok_or(RetainedError::InvalidTree)? as u32;
        let first = self.id_for_staged(target);
        let last = self.id_for_staged(last);
        self.push_command(SceneCommand::Remove { first, last })?;

        if self.staged_root == Some(target) {
            self.staged_root = None;
        } else {
            let parent = self.slots[target as usize]
                .node
                .and_then(|node| node.parent)
                .ok_or(RetainedError::InvalidTree)?;
            self.invalidate_ancestry(parent)?;
            self.detach_staged(target)?;
        }
        for index in 0..self.walk.len() {
            let slot_index = self.walk[index];
            self.touch(slot_index as u32)?;
            // The slot may be reused: its previous occupant's results must never answer.
            self.invalidate(slot_index as u32)?;
            let slot = &mut self.slots[slot_index];
            slot.node = None;
            if slot.generation == u32::MAX {
                slot.retired = true;
            } else {
                self.staged_free.push(slot_index as u32);
            }
        }
        self.staged_live_count -= self.walk.len();
        Ok(())
    }

    fn require_live_staged(&self, slot: u32) -> Result<(), RetainedError> {
        self.slots
            .get(slot as usize)
            .filter(|slot| slot.node.is_some())
            .map(|_| ())
            .ok_or(RetainedError::StaleId)
    }

    /// Test-only: staged equals committed, every live node is reachable once with valid links,
    /// depths and boxes, and the committed boxes equal the stateless layout of the same tree.
    #[cfg(test)]
    /// A rollback put back the committed arena as it was.
    fn verify_rolled_back(&self) {
        let (slots, styles) = &self.shadow;
        assert_eq!(self.slots.len(), slots.len());
        assert_eq!(self.styles.len(), styles.len());
        for (index, (now, then)) in self.slots.iter().zip(slots).enumerate() {
            assert_eq!(now.generation, then.generation);
            assert_eq!(now.retired, then.retired);
            match (now.node, then.node) {
                (None, None) => {}
                (Some(a), Some(b)) => {
                    assert!(a.same_links(&b));
                    assert!(same_style(&self.styles[index], &styles[index]));
                    assert_eq!(a.depth, b.depth);
                    assert!(self.layout_owed || a.rect.zip(b.rect).is_some_and(|(a, b)| a.same_bits(b)));
                }
                _ => panic!("a rollback left a slot's liveness changed"),
            }
        }
    }

    #[cfg(test)]
    fn verify_consistency(&self) {
        assert_eq!(self.styles.len(), self.slots.len());
        // The style table against its slots, and the counts the painter and hit-testing skip work by (audit E2, F4).
        self.styles.verify();
        assert_eq!(self.z_indexed, self.styles.iter().filter(|style| style.z_index.is_some()).count());
        assert_eq!(self.outlined, self.styles.iter().filter(|style| style.outline).count());
        assert_eq!(self.multicols, self.styles.iter().filter(|style| multicol_container(style)).count());
        assert_eq!(self.ruby_columns, self.styles.iter().filter(|style| ruby_column(style)).count());
        assert_eq!(self.cloned_boxes, self.styles.iter().filter(|style| cloned_box(style)).count());
        assert_eq!(self.settling, self.styles.iter().filter(|style| settles(style)).count());
        assert!(self.slot_journal.is_empty() && self.style_journal.is_empty());
        self.texts.verify(self.slots.len());
        self.labels.verify(self.slots.len());
        self.grids.verify(self.slots.len());
        self.depths.verify(self.slots.len());
        assert!(self.restyled.is_empty());
        for (index, slot) in self.slots.iter().enumerate() {
            match (slot.node, slot.node) {
                (None, None) => {}
                (Some(a), Some(b)) => {
                    assert!(a.same_links(&b));
                    if let Some(text) = self.styles[index].text {
                        assert_eq!(self.texts[index].len(), text.length as usize);
                    }
                    if let Some(label) = self.styles[index].label {
                        assert_eq!(self.labels[index].len(), label.length as usize);
                    }
                    if let Some(grid) = self.styles[index].grid {
                        let joined: usize =
                            grid.parts.iter().map(|part| part.length as usize).sum();
                        assert_eq!(self.grids[index].len(), joined + grid_part::COUNT - 1);
                    }
                    assert_eq!(a.depth, b.depth);
                    assert!(self.layout_owed || a.rect.zip(b.rect).is_some_and(|(a, b)| a.same_bits(b)));
                }
                _ => panic!("staged and committed liveness differ"),
            }
        }
        // (No boxes to compare until the layout held batches wait for.)
        if self.layout_owed {
            return;
        }
        assert_eq!(self.free, self.staged_free);
        assert_eq!(self.root, self.staged_root);
        // The comparison build lays out with Taffy: the core's stateless engine is not its oracle.
        if cfg!(feature = "taffy") {
            return;
        }
        assert_eq!(self.live_count, self.staged_live_count);

        let Some(root) = self.root else {
            assert_eq!(self.live_count, 0);
            return;
        };
        // The committed tree, in preorder, as a stateless flex tree.
        let mut order = Vec::new();
        let mut tree_ids = vec![u32::MAX; self.slots.len()];
        let mut tree: Option<flex::FlexTree> = None;
        // Content by stateless tree node (preorder, as the tree numbers its nodes): a host key, or a text's slot.
        let mut contents: Vec<Option<Result<u64, u32>>> = Vec::new();
        let mut current = Some(root);
        while let Some(slot) = current {
            let node = self.slots[slot as usize]
                .node
                .expect("reachable node is live");
            validate_tree_links(&self.slots, root, slot, node).unwrap();
            let expected_depth = node.parent.map_or(1, |parent| {
                self.slots[parent as usize].node.unwrap().depth + 1
            });
            assert_eq!(node.depth, expected_depth);
            let style = self.styles[slot as usize];
            let measured = style.is_measured();
            let id = match (node.parent, tree.as_mut()) {
                (None, None) => {
                    let mut made = if measured {
                        flex::FlexTree::new_measured(style.layout)
                    } else {
                        flex::FlexTree::new(style.layout)
                    };
                    made.marked = self.marked_fonts;
                    tree = Some(made);
                    flex::NodeId::ROOT
                }
                (Some(parent), Some(tree)) => {
                    let parent = flex::NodeId(tree_ids[parent as usize]);
                    assert_ne!(parent.0, u32::MAX, "parent precedes child");
                    if measured {
                        tree.add_measured(parent, style.layout).unwrap()
                    } else {
                        tree.add(parent, style.layout).unwrap()
                    }
                }
                _ => panic!("the root comes first and only once"),
            };
            if style.grid.is_some()
                && let Some(tree) = tree.as_mut()
            {
                tree.set_grid_text(id, &self.grids[slot as usize]).unwrap();
            }
            if replaced(&style, &node)
                && let Some(tree) = tree.as_mut()
            {
                tree.set_replaced(id).unwrap();
            }
            if transformed(&style)
                && let Some(tree) = tree.as_mut()
            {
                tree.set_contains_positioned(id).unwrap();
            }
            if let (Some(multicol), Some(tree)) = (style.multicol, tree.as_mut()) {
                tree.set_multicol(id, multicol).unwrap();
            }
            if drawn_on_a_plane(&style, &self.depths[slot as usize])
                && let Some(tree) = tree.as_mut()
            {
                tree.set_unbreakable(id).unwrap();
            }
            if let (Some(anchoring), Some(tree)) = (self.anchoring(slot), tree.as_mut()) {
                tree.set_anchoring(id, anchoring.clone()).unwrap();
            }
            if let Some(rect) = self.slots[slot as usize].node.and_then(|node| node.rect)
                && let Some(drawing) = space::drawing(&self.styles[slot as usize], &self.depths[slot as usize], self.boxes().parent(slot).is_none(), rect.width, rect.height)
            {
                tree.as_mut().unwrap().set_drawing(id, drawing).unwrap();
            }
            if let (Some(tree), scrolled) = (tree.as_mut(), self.scroll_of(slot))
                && scrolled != (0.0, 0.0)
            {
                tree.set_scrolled(id, scrolled).unwrap();
            }
            assert_eq!(id.0 as usize, contents.len());
            contents.push(match (style.content, style.text) {
                (Some(key), _) => Some(Ok(key)),
                (None, Some(_)) => Some(Err(slot)),
                (None, None) => None,
            });
            tree_ids[slot as usize] = id.0;
            order.push(slot);
            current = next_in_tree(&self.slots, root, slot).unwrap();
        }
        assert_eq!(order.len(), self.live_count);
        let tree = tree.unwrap();
        struct Replay<'a> {
            contents: &'a [Option<Result<u64, u32>>],
            measure: Option<fn(u64, flex::MeasureRequest) -> flex::Size>,
            document: &'a UiDocument,
            /// Each tree node's slot.
            slots: &'a [u32],
        }
        impl flex::ContentMeasurer for Replay<'_> {
            fn measure(&mut self, node: flex::NodeId, request: flex::MeasureRequest) -> flex::Size {
                match self.contents[node.0 as usize].unwrap() {
                    Ok(key) => (self
                        .measure
                        .expect("measured leaves need `verify_measurer`"))(
                        key, request
                    ),
                    Err(slot) => {
                        let text = self.document.styles[slot as usize].text.unwrap();
                        let font = self.document.font(text.font).unwrap();
                        text::measure(
                            font,
                            &self.document.texts[slot as usize],
                            &text.style,
                            request,
                        )
                        .unwrap()
                    }
                }
            }

            fn baseline(&mut self, node: flex::NodeId) -> Option<f64> {
                let Some(Err(slot)) = self.contents[node.0 as usize] else {
                    return None;
                };
                let text = self.document.styles[slot as usize].text?;
                let font = self.document.font(text.font)?;
                text::first_baseline(font, &self.document.texts[slot as usize], &text.style)
            }

            fn last_baseline(&mut self, node: flex::NodeId, height: f64) -> Option<f64> {
                let Some(Err(slot)) = self.contents[node.0 as usize] else {
                    return None;
                };
                let text = self.document.styles[slot as usize].text?;
                let font = self.document.font(text.font)?;
                Some(text::last_baseline(font, &text.style, height))
            }

            fn overflow_width(&mut self, node: flex::NodeId, width: f64) -> Option<f64> {
                let Some(Err(slot)) = self.contents[node.0 as usize] else {
                    return None;
                };
                let text = self.document.styles[slot as usize].text?;
                let font = self.document.font(text.font)?;
                text::overflow_width(
                    font,
                    &self.document.texts[slot as usize],
                    &text.style,
                    width,
                )
            }

            fn inline_content(&self, node: flex::NodeId) -> Option<flex::InlineContent<'_>> {
                let slot = *self.slots.get(node.0 as usize)? as usize;
                inline_content(
                    &self.document.styles,
                    &self.document.texts,
                    &self.document.fonts,
                    slot,
                )
            }

            fn strut(&self, node: flex::NodeId) -> Option<flex::Strut> {
                let slot = *self.slots.get(node.0 as usize)? as usize;
                strut(&self.document.styles[slot], &self.document.fonts)
            }

            fn stops(&self, node: flex::NodeId) -> Option<text::Stops> {
                let slot = *self.slots.get(node.0 as usize)? as usize;
                stops(&self.document.styles[slot], &self.document.fonts)
            }

            fn fitted_strut(&self, node: flex::NodeId, fit: f64) -> Option<flex::Strut> {
                let slot = *self.slots.get(node.0 as usize)? as usize;
                fitted_strut(&self.document.styles[slot], &self.document.fonts, fit)
            }

            fn unwrapped(&self, node: flex::NodeId) -> bool {
                self.slots.get(node.0 as usize).is_some_and(|&slot| unwrapped(&self.document.styles[slot as usize]))
            }

            fn ellipsis(&self, node: flex::NodeId) -> f64 {
                let slot = self.slots.get(node.0 as usize).map(|&slot| slot as usize);
                slot.map_or(0.0, |slot| ellipsis(&self.document.styles[slot], &self.document.fonts))
            }
        }
        let mut replay = Replay {
            contents: &contents,
            measure: self.verify_measurer,
            document: self,
            slots: &order,
        };
        let layout = flex::compute_layout(&tree, Constraints::default(), Some(&mut replay))
            .expect("the committed tree lays out (measured leaves need `verify_measurer`)");
        // Absolute boxes, bit for bit, and the subtree bounds the hit test relies on.
        let mut absolute = vec![Rect::EMPTY; self.slots.len()];
        // (`Placement::stuck`.)
        let mut stuck = vec![(0.0, 0.0); self.slots.len()];
        for &slot in &order {
            let node = self.slots[slot as usize].node.unwrap();
            let relative = layout.node(flex::NodeId(tree_ids[slot as usize])).bounds;
            // Placed in its box's parent; a contents node is an empty box at the origin.
            let around = self.boxes().parent(slot);
            let mut origin = around.map_or(Rect::EMPTY, |parent| absolute[parent as usize]);
            let mut held = around.map_or((0.0, 0.0), |parent| stuck[parent as usize]);
            if self.styles[slot as usize].layout.position == flex::Position::Fixed {
                (origin.x, origin.y, held) = (origin.x - held.0, origin.y - held.1, (0.0, 0.0));
            }
            let mut expected = if self.boxes().contents(slot) && node.parent.is_some() {
                Rect::EMPTY
            } else {
                Rect {
                    x: origin.x + relative.x,
                    y: origin.y + relative.y,
                    width: relative.width,
                    height: relative.height,
                }
            };
            if self.styles[slot as usize].layout.position == flex::Position::Sticky
                && let Some(parent) = sticky_block(
                    std::iter::successors(self.boxes().parent(slot), |&above| self.boxes().parent(above))
                        .map(|above| (above, &self.styles[above as usize].layout)),
                )
            {
                let origin = absolute[parent as usize];
                let boxes = self.boxes();
                let children = std::iter::successors(boxes.first_child(parent), |&child| {
                    boxes.next_sibling(child)
                })
                .map(|child| {
                    let node = layout.node(flex::NodeId(tree_ids[child as usize]));
                    let bounds = node.bounds;
                    let rect = Rect {
                        x: origin.x + bounds.x,
                        y: origin.y + bounds.y,
                        width: bounds.width,
                        height: bounds.height,
                    };
                    (rect, node.margins)
                });
                let block = sticky_container(
                    &self.styles[parent as usize].layout,
                    self.content_box(parent, origin),
                    children,
                );
                let mut view = absolute[root as usize];
                let (mut found_x, mut found_y) = (false, false);
                let mut above = Some(parent);
                while let Some(index) = above {
                    let layout = &self.styles[index as usize].layout;
                    let port = self.scrollport(index, absolute[index as usize]);
                    if !found_x && layout.overflow.scrollable() {
                        (view.x, view.width, found_x) = (port.x, port.width, true);
                    }
                    if !found_y && layout.overflow_y().scrollable() {
                        (view.y, view.height, found_y) = (port.y, port.height, true);
                    }
                    if found_x && found_y {
                        break;
                    }
                    above = self.boxes().parent(index);
                }
                let margins = layout.node(flex::NodeId(tree_ids[slot as usize])).margins;
                let (dx, dy) = sticky_shift(
                    &self.styles[slot as usize].layout,
                    expected,
                    margins,
                    block,
                    view,
                );
                expected.x += dx;
                expected.y += dy;
                held = (held.0 + dx, held.1 + dy);
            }
            stuck[slot as usize] = if self.contains_fixed(slot) { (0.0, 0.0) } else { held };
            if self.bounds_boxes && !inside(expected) {
                expected = bounded(expected).unwrap();
            }
            assert!(
                node.rect.is_some_and(|rect| rect.same_bits(expected)),
                "slot {slot}: committed {:?}, stateless layout {expected:?}",
                node.rect
            );
            absolute[slot as usize] = expected;
        }
        fn bounds(slots: &[Slot], absolute: &[Rect], slot: u32) -> Rect {
            let node = slots[slot as usize].node.unwrap();
            let mut result = Rect::EMPTY.union(absolute[slot as usize]);
            let mut child = node.first_child;
            while let Some(index) = child {
                result = result.union(bounds(slots, absolute, index));
                child = slots[index as usize].node.unwrap().next_sibling;
            }
            assert!(
                node.bounds.same_bits(result),
                "slot {slot}: bounds {:?}, expected {result:?}",
                node.bounds
            );
            result
        }
        bounds(&self.slots, &absolute, root);
    }
}

/// Iterator over the committed scene in painter (pre)order, without allocation.
pub(crate) struct CommittedScene<'a> {
    document: &'a UiDocument,
    slots: &'a [Slot],
    styles: &'a StyleTable,
    epoch: u64,
    root: Option<u32>,
    current: Option<u32>,
    remaining: usize,
}

impl CommittedScene<'_> {
    /// Number of items the iterator still yields (the committed live count when fresh).
    pub(crate) fn remaining(&self) -> usize {
        self.remaining
    }
}

impl Iterator for CommittedScene<'_> {
    type Item = RetainedRect;

    /// Lean preorder step. The committed tree was validated when it was committed (every touched
    /// node's links, and a full check in tests), so this does not re-validate neighbors; it stays
    /// bounded even on a corrupted arena: at most `remaining` items, and climbs of at most the
    /// arena size.
    fn next(&mut self) -> Option<RetainedRect> {
        if self.remaining == 0 {
            return None;
        }
        let slot = self.current?;
        let entry = self.slots.get(slot as usize)?;
        let node = entry.node?;
        self.remaining -= 1;
        self.current = match node.first_child {
            Some(child) => Some(child),
            None => {
                let mut cursor = Some(slot);
                let mut next = None;
                for _ in 0..self.slots.len() {
                    let Some(index) = cursor.filter(|&index| Some(index) != self.root) else {
                        break;
                    };
                    let cursor_node = self.slots.get(index as usize).and_then(|slot| slot.node);
                    if let Some(sibling) = cursor_node.and_then(|node| node.next_sibling) {
                        next = Some(sibling);
                        break;
                    }
                    cursor = cursor_node.and_then(|node| node.parent);
                }
                next
            }
        };
        let rect = self.document.set_at(slot, node.rect?);
        Some(RetainedRect {
            id: NodeId {
                epoch: self.epoch,
                slot,
                generation: entry.generation,
            },
            x: rect.x,
            y: rect.y,
            width: rect.width,
            height: rect.height,
            rgba: self.styles[slot as usize].rgba,
        })
    }
}

/// What a scroll container keeps for its scrollable overflow, from its box as laid out in `frame`: its end padding
/// (right, bottom; left, top where its content goes that way: `scrolls_back`) and its scrollbars (vertical, horizontal). Zeros for any other box.
fn scroller_room(layout: &flex::Style, laid_out: &flex::pass::BoxRecord, frame: flex::pass::frame::Frame) -> [f32; 4] {
    if !layout.scroll_container() {
        return [0.0; 4];
    }
    let bar = |flag: u8| {
        if laid_out.flags & flag != 0 {
            layout.scrollbar_width as f32
        } else {
            0.0
        }
    };
    let padding = flex::pass::frame::physical_edges(laid_out.padding, frame);
    let (left, up) = flex::pass::scrolls_back(layout);
    [
        if left { padding.left } else { padding.right } as f32,
        if up { padding.top } else { padding.bottom } as f32,
        bar(crate::flex::pass::VERTICAL_BAR),
        bar(crate::flex::pass::HORIZONTAL_BAR),
    ]
}

/// Whether a touched node's style is valid for it: its layout, columns, radii and accessibility bits, its text and
/// strut styles in range. L5: a measured node must be a leaf (adding a child touches the parent, so validation sees
/// it); a break is a leaf with nothing else in it.
fn staged_style_valid(style: &Style, node: &Node) -> bool {
    let in_range = |style: &TextStyle| {
        style.is_valid()
            && style.font_size <= MAX_COORDINATE
            && style.line_height_value() <= MAX_COORDINATE
            && style.letter_spacing.abs() <= MAX_COORDINATE
    };
    let measured_parent = style.is_measured() && node.first_child.is_some();
    let text_valid = style.text.is_none_or(|text| style.content.is_none() && in_range(&text.style))
        && style.strut.is_none_or(|strut| strut.font == 0 || in_range(&strut.style))
        && (!style.line_break || (style.text.is_none() && style.content.is_none() && node.first_child.is_none()));
    !(measured_parent
        || !flex::valid_style(&style.layout)
        || style.multicol.is_some_and(|multicol| !multicol.is_valid())
        || !style.radii.is_valid()
        || !style.radii_y.is_valid()
        || style.access & !access::ALL != 0
        || !text_valid)
}

fn validate_tree_links(
    slots: &[Slot],
    root: u32,
    index: u32,
    node: Node,
) -> Result<(), RetainedError> {
    validate_child_links(slots, index, node)?;
    match node.parent {
        Some(parent) => validate_sibling_links(slots, parent, index, node),
        None if index != root || node.previous_sibling.is_some() || node.next_sibling.is_some() => {
            Err(RetainedError::InvalidTree)
        }
        None => Ok(()),
    }
}

/// The live node in slot `index`, else an invalid tree.
fn linked_node(slots: &[Slot], index: u32) -> Result<Node, RetainedError> {
    slots
        .get(index as usize)
        .and_then(|slot| slot.node)
        .ok_or(RetainedError::InvalidTree)
}

/// `validate_tree_links` for a node's children: both ends or neither, each end a child of the node with nothing
/// before (the first) or after it (the last).
fn validate_child_links(slots: &[Slot], index: u32, node: Node) -> Result<(), RetainedError> {
    match (node.first_child, node.last_child) {
        (None, None) => Ok(()),
        (Some(first), Some(last)) => {
            let first_node = linked_node(slots, first)?;
            let last_node = linked_node(slots, last)?;
            if first_node.parent != Some(index)
                || first_node.previous_sibling.is_some()
                || last_node.parent != Some(index)
                || last_node.next_sibling.is_some()
            {
                return Err(RetainedError::InvalidTree);
            }
            Ok(())
        }
        _ => Err(RetainedError::InvalidTree),
    }
}

/// `validate_tree_links` for a node with a parent: its siblings link back to it under the same parent, and without
/// one before (after) it, it is its parent's first (last) child.
fn validate_sibling_links(slots: &[Slot], parent: u32, index: u32, node: Node) -> Result<(), RetainedError> {
    let parent_node = linked_node(slots, parent)?;
    if let Some(previous) = node.previous_sibling {
        let previous_node = linked_node(slots, previous)?;
        if previous_node.parent != Some(parent) || previous_node.next_sibling != Some(index) {
            return Err(RetainedError::InvalidTree);
        }
    } else if parent_node.first_child != Some(index) {
        return Err(RetainedError::InvalidTree);
    }
    if let Some(next) = node.next_sibling {
        let next_node = linked_node(slots, next)?;
        if next_node.parent != Some(parent) || next_node.previous_sibling != Some(index) {
            return Err(RetainedError::InvalidTree);
        }
    } else if parent_node.last_child != Some(index) {
        return Err(RetainedError::InvalidTree);
    }
    Ok(())
}

/// Validating preorder step, used by the test-only full consistency check.
#[cfg(test)]
fn next_in_tree(slots: &[Slot], root: u32, current: u32) -> Result<Option<u32>, RetainedError> {
    let node = slots
        .get(current as usize)
        .and_then(|slot| slot.node)
        .ok_or(RetainedError::InvalidTree)?;
    if let Some(child) = node.first_child {
        let child_node = slots
            .get(child as usize)
            .and_then(|slot| slot.node)
            .ok_or(RetainedError::InvalidTree)?;
        if child_node.parent != Some(current) {
            return Err(RetainedError::InvalidTree);
        }
        return Ok(Some(child));
    }
    let mut cursor = current;
    for _ in 0..slots.len() {
        if cursor == root {
            return Ok(None);
        }
        let cursor_node = slots
            .get(cursor as usize)
            .and_then(|slot| slot.node)
            .ok_or(RetainedError::InvalidTree)?;
        if let Some(sibling) = cursor_node.next_sibling {
            let sibling_node = slots
                .get(sibling as usize)
                .and_then(|slot| slot.node)
                .ok_or(RetainedError::InvalidTree)?;
            if sibling_node.parent != cursor_node.parent
                || sibling_node.previous_sibling != Some(cursor)
            {
                return Err(RetainedError::InvalidTree);
            }
            return Ok(Some(sibling));
        }
        cursor = cursor_node.parent.ok_or(RetainedError::InvalidTree)?;
    }
    Err(RetainedError::InvalidTree)
}

fn next_in_subtree(
    slots: &[Slot],
    subtree_root: u32,
    current: u32,
) -> Result<Option<u32>, RetainedError> {
    let node = slots
        .get(current as usize)
        .and_then(|slot| slot.node)
        .ok_or(RetainedError::InvalidTree)?;
    if let Some(child) = node.first_child {
        if slots
            .get(child as usize)
            .and_then(|slot| slot.node)
            .is_none_or(|child_node| child_node.parent != Some(current))
        {
            return Err(RetainedError::InvalidTree);
        }
        return Ok(Some(child));
    }
    let mut cursor = current;
    for _ in 0..slots.len() {
        if cursor == subtree_root {
            return Ok(None);
        }
        let cursor_node = slots
            .get(cursor as usize)
            .and_then(|slot| slot.node)
            .ok_or(RetainedError::InvalidTree)?;
        if let Some(sibling) = cursor_node.next_sibling {
            if slots
                .get(sibling as usize)
                .and_then(|slot| slot.node)
                .is_none_or(|sibling_node| {
                    sibling_node.parent != cursor_node.parent
                        || sibling_node.previous_sibling != Some(cursor)
                })
            {
                return Err(RetainedError::InvalidTree);
            }
            return Ok(Some(sibling));
        }
        cursor = cursor_node.parent.ok_or(RetainedError::InvalidTree)?;
    }
    Err(RetainedError::InvalidTree)
}

fn staged_id_is_live(slots: &[Slot], epoch: u64, id: NodeId) -> bool {
    id.epoch == epoch
        && slots
            .get(id.slot as usize)
            .is_some_and(|slot| slot.generation == id.generation && slot.node.is_some())
}

/// The containing block of a sticky box, from the boxes it is in (`around`, the nearest first): an inline box is not one
/// (Chromium `LayoutObject::ContainingBlock`), nor are the row and the row group of a table, whose cells and rows stay
/// in the table (Chromium 152, probed: a cell of a second `tbody` with `bottom` comes up to the table's content edge;
/// WPT css-position `sticky/position-sticky-table-td-bottom`). A row or a group outside a table is laid out as a block,
/// and is one.
fn sticky_block<'s, T>(around: impl Iterator<Item = (T, &'s flex::Style)>) -> Option<T> {
    let mut part = None;
    for (item, style) in around {
        let in_table = matches!(
            style.display,
            flex::Display::TableRow
                | flex::Display::TableRowGroup
                | flex::Display::TableHeaderGroup
                | flex::Display::TableFooterGroup
        );
        if part.is_none() {
            if inline_box(style) {
                continue;
            }
            if !in_table {
                return Some(item);
            }
            part = Some(item);
        } else if style.display == flex::Display::Table {
            return Some(item);
        } else if !in_table {
            break;
        }
    }
    part
}

/// The rectangle a sticky box stays in: its containing block's content box (`content`), or, on an axis that block
/// scrolls, as far as its children reach there, an in-flow child's end margin with it (its scrollable overflow less
/// its padding; Chromium 158 `LayoutBoxModelObject::ComputeStickyPositionConstraints`, layout_box_model_object.cc,
/// takes the sticky container's `ScrollableOverflowRect` when it is the scroll container, whose in-flow bounds
/// `BoxFragmentBuilder::AddChildInternal`, box_fragment_builder.cc, gives the children's margin boxes, end margins no
/// less than 0; Edge 158, WPT css-position `sticky/position-sticky-large-top`: `top: 200px` in a 200 high scroller
/// holding 250 of content is at 200). `children` are its children's border boxes, in `content`'s coordinates, and
/// margins. What the children's own descendants reach is not counted.
fn sticky_container(
    style: &flex::Style,
    content: Rect,
    children: impl Iterator<Item = (Rect, flex::Edges)>,
) -> Rect {
    let (scrolls_x, scrolls_y) = (style.overflow.scrollable(), style.overflow_y().scrollable());
    if !scrolls_x && !scrolls_y {
        return content;
    }
    let (mut right, mut bottom) = (content.x + content.width, content.y + content.height);
    for (rect, margins) in children {
        right = right.max(rect.x + rect.width + margins.right.max(0.0));
        bottom = bottom.max(rect.y + rect.height + margins.bottom.max(0.0));
    }
    Rect {
        width: if scrolls_x { right - content.x } else { content.width },
        height: if scrolls_y { bottom - content.y } else { content.height },
        ..content
    }
}

/// An inline box whose content is on its container's lines (`Pass::inline_box`).
fn on_lines(style: &flex::Style) -> bool {
    inline_box(style) && style.float == flex::Float::None && !style.position.out_of_flow()
}

/// An inline box (`display: inline`: an inline-level box whose inner display is a block's, not an inline-block's):
/// no containing block of its own.
fn inline_box(style: &flex::Style) -> bool {
    style.inline && style.display == flex::Display::Block
}

/// The committed node named by `id`, if it is live in `slots`.
/// How far a sticky box moves from where it is laid out (CSS Positioned Layout 3 §3.4, as Edge 158 at a scroll of 0):
/// each side whose inset is set keeps its border box that far inside `view` (its nearest scrollport less its scroll
/// container's padding, the root's box without one), without its margin box leaving `block` (its parent's content
/// box). Scroll offsets do not move it yet.
fn sticky_shift(
    style: &flex::Style,
    rect: Rect,
    margins: flex::Edges,
    block: Rect,
    view: Rect,
) -> (f64, f64) {
    let margins = sticky_margins(style, margins);
    // A percentage inset is of the scrollport, not of the containing block (Chromium 158
    // `ComputeStickyPositionConstraints`, layout_box_model_object.cc: `MinimumValueForLength` of the constraining
    // rectangle's size; Edge 158, WPT css-position `sticky/position-sticky-top-and-bottom-003`: `bottom: 10%` in a
    // 250 high scroller holding 500 is 25).
    let dx = sticky_axis_shift(
        style.inset.left.resolve(Some(view.width)),
        style.inset.right.resolve(Some(view.width)),
        (rect.x, rect.width),
        (view.x, view.width),
        (block.x, block.width),
        (margins.left, margins.right),
    );
    let dy = sticky_axis_shift(
        style.inset.top.resolve(Some(view.height)),
        style.inset.bottom.resolve(Some(view.height)),
        (rect.y, rect.height),
        (view.y, view.height),
        (block.y, block.height),
        (margins.top, margins.bottom),
    );
    (dx, dy)
}

/// The margins that keep a sticky box off its containing block's edges: the specified ones, an automatic one counting for
/// nothing though it is used (Chromium `LayoutBoxModelObject::ComputeStickyPositionConstraints` contracts the sticky
/// container's rectangle by the style's margin lengths, where `auto` is 0; Edge 158, WPT css-position
/// `sticky/position-sticky-margins-003`: a `margin-left: auto; right: 0` box 400 in comes back to 0).
fn sticky_margins(style: &flex::Style, used: flex::Edges) -> flex::Edges {
    flex::Edges {
        left: if style.margin.left.is_auto() { 0.0 } else { used.left },
        top: if style.margin.top.is_auto() { 0.0 } else { used.top },
        right: if style.margin.right.is_auto() { 0.0 } else { used.right },
        bottom: if style.margin.bottom.is_auto() { 0.0 } else { used.bottom },
    }
}

/// `sticky_shift` along one axis: how far a sticky box (`low`, `length` along it) moves for its `start` and `end`
/// insets within its view, without its margin box leaving its containing block.
fn sticky_axis_shift(
    start: Option<f64>,
    end: Option<f64>,
    (low, length): (f64, f64),
    (view_low, view_length): (f64, f64),
    (block_low, block_length): (f64, f64),
    (margin_low, margin_high): (f64, f64),
) -> f64 {
    let mut shift = 0.0;
    if let Some(inset) = end {
        // Not past the view's end less the inset; no higher than its containing block's start.
        let over = low + length - (view_low + view_length - inset);
        let room = (low - margin_low - block_low).max(0.0);
        if over > 0.0 {
            shift -= over.min(room);
        }
    }
    if let Some(inset) = start {
        // Not before the view's start plus the inset; no lower than its containing block's end.
        let under = view_low + inset - (low + shift);
        let room = (block_low + block_length - (low + shift + length + margin_high)).max(0.0);
        if under > 0.0 {
            shift += under.min(room);
        }
    }
    shift
}

fn committed_node(slots: &[Slot], epoch: u64, id: NodeId) -> Option<&Node> {
    if id.epoch != epoch {
        return None;
    }
    slots
        .get(id.slot as usize)
        .filter(|slot| slot.generation == id.generation)
        .and_then(|slot| slot.node.as_ref())
}

/// The accessible name a style's label names in the batch's text, if it has one.
fn label_source<'t>(style: &Style, text: &'t str) -> Result<Option<&'t str>, RetainedError> {
    let Some(label) = style.label else {
        return Ok(None);
    };
    let start = label.start as usize;
    let end = start
        .checked_add(label.length as usize)
        .ok_or(RetainedError::InvalidText)?;
    if end > text.len() || !text.is_char_boundary(start) || !text.is_char_boundary(end) {
        return Err(RetainedError::InvalidText);
    }
    Ok(Some(&text[start..end]))
}

/// The string a style's text names in the batch's text, if it is a text leaf.
fn text_source<'t>(style: &Style, text: &'t str) -> Result<Option<&'t str>, RetainedError> {
    let Some(leaf) = style.text else {
        return Ok(None);
    };
    let start = leaf.start as usize;
    let end = start
        .checked_add(leaf.length as usize)
        .ok_or(RetainedError::InvalidText)?;
    if end > text.len() || !text.is_char_boundary(start) || !text.is_char_boundary(end) {
        return Err(RetainedError::InvalidText);
    }
    Ok(Some(&text[start..end]))
}

fn charge_work(work: &mut usize, amount: usize) -> Result<(), RetainedError> {
    *work = work.checked_add(amount).ok_or(RetainedError::WorkLimit)?;
    if *work > MAX_TRANSACTION_WORK {
        return Err(RetainedError::WorkLimit);
    }
    Ok(())
}

/// One node on the placement walk's stack.
#[derive(Clone, Copy, Debug)]
struct Placement {
    slot: u32,
    record: u32,
    rect: Rect,
    depth: u32,
    /// The next child to place, and its position among the record's children.
    child: Option<u32>,
    index: u32,
    /// Those to place in its place, when it is where it was and holds what it held but in them (`Workspace::opened`):
    /// `Workspace::changed_child`'s, from here to there.
    only: (u32, u32),
    /// It has such a list; and one of those reaches elsewhere now, or says something else of itself: all its children tell
    /// theirs again.
    partly: bool,
    altered: bool,
    /// Union of the boxes placed so far in this subtree, and whether a fixed box is below it, or an absolute one
    /// (`Node::absolute_inside`).
    bounds: Rect,
    fixed: bool,
    absolute: bool,
    /// A `display: contents` node: `record`, `rect`, `index` and `frame` are the box's it is in.
    contents: bool,
    /// The frame its children's records are in.
    frame: flex::pass::frame::Frame,
    /// How far the sticky boxes it is and is in moved it, up to the box that holds what is fixed in it: a fixed box is
    /// placed from where they were laid out (CSS Positioned Layout 3 §3.4 moves what they hold, not what the window does).
    stuck: (f64, f64),
}

mod changes;
mod paint;
#[cfg(test)]
pub(crate) use paint::AsInAProgram;
mod parts;
#[cfg(test)]
mod perf_tests;
#[cfg(feature = "taffy")]
mod taffy_layout;
pub use paint::{CommandBudget, DisplayList, PaintCommand, PaintCounts, PaintGlyph, PaintRect, PaintSink};

mod lines;
mod space;

mod strings;

mod styles;
use styles::StyleTable;
pub use styles::chain_steps as style_chain_steps;

mod accessibility;
pub use accessibility::{AccessCounts, AccessNode, AccessSink, AccessTree, access_states};

mod tree;
pub use tree::{DocumentTree, TreeCounts, TreeNode, TreeSink, tree_flags};

mod focus;
pub use focus::{
    KeyAction, KeyError, KeyEvent, KeyEventKind, KeyFailure, KeyInput, MAX_KEY_INPUTS,
};

mod scroll;
pub use scroll::{ScrollError, ScrollState};
mod cssom;
pub use cssom::{DRAWN_LIMIT, NodeBoxes, NodePlace, StickyRoom, WaysUp, box_flags};

mod pointer;
pub use pointer::{
    InteractionState, MAX_BUTTONS, MAX_POINTER_INPUTS, MAX_POINTERS, PointerAction, PointerError,
    PointerEvent, PointerEventKind, PointerFailure, PointerInput,
};

#[cfg(test)]
mod measured_tests;
#[cfg(test)]
pub(crate) mod test_styles;
#[cfg(test)]
pub(crate) mod test_documents;
#[cfg(test)]
mod tests;
