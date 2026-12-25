//! The core's style record (`lf_ui_style`, document ABI 45, 976 bytes) as raw bytes, the members each patch field
//! (`LF_UI_FIELD_*`) and semantic field (`LF_UI_SEMANTIC_*`) covers, and typed reads of what the host needs.

pub const STYLE_SIZE: usize = 976;
/// The style before document ABI 45 (`orphans`, `widows`, `baseline_flags`, `radii_y`), as bundles hold it: read
/// zero-extended (their initial values, circular corners).
pub const STYLE_SIZE_ABI44: usize = 936;
/// The style before document ABI 38 (text-indent, word-spacing, font-kerning), as bundles of format 12 hold it.
pub const STYLE_SIZE_ABI37: usize = 904;
/// The style of bundles 8 and 9 (document ABI 33): read zero-extended.
pub const STYLE_SIZE_ABI33: usize = 824;
/// The record's size in bundles of format 6 and 7 (document ABI 23 to 26): what follows is zero (left to right, no
/// containment nor line clamp, automatic intrinsic sizes).
pub const STYLE_SIZE_ABI26: usize = 784;

/// `LF_UI_FIELD_*` bits: the core's own.
pub use lilyframe_ui::retained::fields as field;

/// `LF_UI_SEMANTIC_*` bits: the core's own.
pub use lilyframe_ui::retained::semantic_fields as semantic;

/// The byte ranges of `lf_ui_style` each field bit covers (its decoder reads them, a patch zeroes them outside its mask).
const FIELD_RANGES: [&[(usize, usize)]; 32] = [
    // DISPLAY: display, a table's fields, a grid's strings and an item's lines, the writing mode (ABI 25), the direction
    // (ABI 27), size containment and its intrinsic sizes (ABI 29), the line clamp (ABI 32), orphans, widows and the
    // baseline flags (ABI 45).
    &[(0, 4), (600, 640), (640, 684), (688, 752), (772, 776), (784, 824), (936, 944)],
    &[(4, 8)],
    &[(8, 12)],
    &[(12, 16)],
    &[(16, 20), (444, 448)],
    &[(20, 24), (508, 512), (588, 600)],
    &[(24, 28)],
    &[(28, 32), (580, 588), (776, 784), (824, 904)],
    &[(32, 36), (560, 568)],
    &[(36, 40)],
    &[(40, 44)],
    // RGBA: the background, and the paint flags (document ABI 43, the outline).
    &[(44, 48), (684, 688)],
    &[(48, 56)],
    &[(56, 64)],
    &[(64, 72)],
    &[(72, 88)],
    &[(88, 104)],
    &[(104, 120)],
    &[(120, 136)],
    &[(136, 152)],
    &[(152, 168)],
    &[(168, 184)],
    &[(184, 200)],
    &[(200, 216)],
    &[(216, 280)],
    &[(280, 344), (768, 772)],
    &[(344, 408)],
    &[(408, 440)],
    // CONTENT: kind, key, font, text range, size, line height, letter spacing, white space, alignment, line height unit.
    // Then text-indent and word-spacing (ABI 38), font-kerning (ABI 39) and the text flags (ABI 41).
    &[(440, 444), (448, 456), (496, 508), (512, 536), (568, 580), (904, 936)],
    &[(456, 460)],
    // RADII: the horizontal radii, then the vertical ones (ABI 45).
    &[(464, 496), (944, 976)],
    &[(460, 464)],
];

const SEMANTIC_RANGES: [&[(usize, usize)]; 4] = [&[(536, 544)], &[(544, 552)], &[(552, 560)], &[(752, 768)]];

/// The core's style as its 976 bytes, read and written by offset.
#[derive(Clone, PartialEq, Eq, Hash)]
#[repr(C, align(8))]
pub struct Style(pub [u8; STYLE_SIZE]);

/// A style shared between the nodes that have the same (a page of 27,000 nodes has a few hundred distinct styles), copied
/// when one of them changes it: reads and writes go through it as through the style itself.
#[derive(Clone, Default)]
pub struct SharedStyle(std::rc::Rc<Style>);

/// The styles of a live page's nodes, one copy each (`Page::rebase`): each node a restyle or a script's change brings
/// was given a style of its own, 976 bytes, the same as its siblings' (a list of 3,000 rows, 50 MB). Keyed by a quick
/// hash of the bytes (a page made again in full hashes each of its nodes' styles); the styles no node has any more are
/// let go as the table grows.
#[derive(Default)]
pub struct StyleTable {
    by_hash: std::collections::HashMap<u64, Vec<SharedStyle>>,
    count: usize,
    kept_after_prune: usize,
}

impl StyleTable {
    fn quick_hash(style: &Style) -> u64 {
        let mut h: u64 = 0;
        for chunk in style.0.chunks_exact(8) {
            let w = u64::from_le_bytes(chunk.try_into().unwrap());
            h = (h.rotate_left(5) ^ w).wrapping_mul(0x51_7c_c1_b7_27_22_0a_95);
        }
        h
    }

    /// The table's copy of a style read from a record, added there when it is new: no copy is made of one it has.
    pub fn of(&mut self, style: Style) -> SharedStyle {
        let h = Self::quick_hash(&style);
        if let Some(found) = self.by_hash.get(&h).and_then(|list| list.iter().find(|s| *s.0 == style)) {
            return found.clone();
        }
        self.intern(&style.into())
    }

    /// `style` as the table's copy of it (`style` itself, added, when it is new).
    pub fn intern(&mut self, style: &SharedStyle) -> SharedStyle {
        let h = Self::quick_hash(style);
        let list = self.by_hash.entry(h).or_default();
        if let Some(found) = list.iter().find(|s| std::rc::Rc::ptr_eq(&s.0, &style.0) || *s.0 == *style.0) {
            return found.clone();
        }
        list.push(style.clone());
        self.count += 1;
        if self.count > 2 * self.kept_after_prune + 256 {
            self.prune();
        }
        style.clone()
    }

    /// Lets go of the styles only the table holds.
    pub(crate) fn prune(&mut self) {
        self.by_hash.retain(|_, list| {
            list.retain(|s| std::rc::Rc::strong_count(&s.0) > 1);
            !list.is_empty()
        });
        self.count = self.by_hash.values().map(Vec::len).sum();
        self.kept_after_prune = self.count;
    }
}

impl From<Style> for SharedStyle {
    fn from(style: Style) -> Self {
        SharedStyle(std::rc::Rc::new(style))
    }
}

impl std::ops::Deref for SharedStyle {
    type Target = Style;
    fn deref(&self) -> &Style {
        &self.0
    }
}

impl std::ops::DerefMut for SharedStyle {
    fn deref_mut(&mut self) -> &mut Style {
        std::rc::Rc::make_mut(&mut self.0)
    }
}

impl PartialEq for SharedStyle {
    fn eq(&self, other: &Self) -> bool {
        std::rc::Rc::ptr_eq(&self.0, &other.0) || *self.0 == *other.0
    }
}

impl Eq for SharedStyle {}

impl std::fmt::Debug for SharedStyle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

impl std::fmt::Debug for Style {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Style(display {}, overflow {}, position {})", self.display(), self.overflow(), self.position())
    }
}

/// A CSS length as the core takes it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Length {
    Auto,
    Points(f64),
    Percent(f64),
}

impl Length {
    /// The points it resolves to against `of` (auto: 0).
    pub fn resolve(self, of: f64) -> f64 {
        match self {
            Length::Auto => 0.0,
            Length::Points(p) => p,
            Length::Percent(p) => p / 100.0 * of,
        }
    }

    /// Only a length in points (what the host reads off a field's padding): 0 otherwise.
    pub fn points(self) -> f64 {
        match self {
            Length::Points(p) => p,
            _ => 0.0,
        }
    }
}

pub const DISPLAY_FLEX: u32 = 0;
pub const DISPLAY_BLOCK: u32 = 1;
pub const DISPLAY_NONE: u32 = 2;
pub const DISPLAY_INLINE: u32 = 4;
pub const DISPLAY_INLINE_BLOCK: u32 = 5;
pub const DISPLAY_INLINE_FLEX: u32 = 6;
pub const DISPLAY_TABLE: u32 = 7;
pub const DISPLAY_INLINE_TABLE: u32 = 8;
pub const DISPLAY_TABLE_ROW_GROUP: u32 = 9;
pub const DISPLAY_TABLE_HEADER_GROUP: u32 = 10;
pub const DISPLAY_TABLE_FOOTER_GROUP: u32 = 11;
pub const DISPLAY_TABLE_ROW: u32 = 12;
pub const DISPLAY_TABLE_CELL: u32 = 13;
pub const DISPLAY_GRID: u32 = 17;
pub const DISPLAY_INLINE_GRID: u32 = 18;
pub const DISPLAY_CONTENTS: u32 = 19;
pub const OVERFLOW_VISIBLE: u32 = 0;
pub const OVERFLOW_HIDDEN: u32 = 1;
pub const OVERFLOW_SCROLL: u32 = 2;
pub const OVERFLOW_AUTO: u32 = 3;
pub const OVERFLOW_CLIP: u32 = 4;
pub const POSITION_RELATIVE: u32 = 0;
pub const POSITION_ABSOLUTE: u32 = 1;
pub const POSITION_STATIC: u32 = 2;
pub const POSITION_FIXED: u32 = 3;
/// In flow, kept inside its scrollport by its insets (document ABI 30).
pub const POSITION_STICKY: u32 = 4;
pub const FLOAT_NONE: u32 = 0;
pub const CONTENT_NONE: u32 = 0;
/// A leaf the host measures (a replaced element: its natural size), its content the host's key.
pub const CONTENT_MEASURED: u32 = 1;
pub const CONTENT_TEXT: u32 = 2;
pub const CONTENT_BREAK: u32 = 3;
/// A replaced element (document ABI 35): measured by the host as CONTENT_MEASURED, sized as CSS sizes replaced boxes.
pub const CONTENT_REPLACED: u32 = 4;
pub const LINE_HEIGHT_NORMAL: u32 = 0;
/// A line height given as a length (document ABI 11): the core rounds it to 1/64 px, as Chromium.
pub const LINE_HEIGHT_LENGTH: u32 = 2;
pub const LENGTH_AUTO: u32 = 0;
pub const LENGTH_POINTS: u32 = 1;
pub const LENGTH_PERCENT: u32 = 2;

/// Where each length kind of `lilyframe_compiler::motion::length` is (WIDTH = 4 first): a `UiLength` (unit, reserved,
/// value) for the sizes, gaps, padding, margins and insets, a number of pixels for the border widths and the radii.
const LENGTH_AT: [usize; 28] = [
    88, 104, 120, 136, 152, 168, // width, height, min-width, min-height, max-width, max-height
    232, 248, 264, 216, // padding top, right, bottom, left
    296, 312, 328, 280, // margin top, right, bottom, left
    360, 376, 392, 344, // top, right, bottom, left
    184, 200, // row-gap, column-gap
    416, 424, 432, 408, // border widths top, right, bottom, left
    464, 472, 480, 488, // radii top-left, top-right, bottom-right, bottom-left
];
/// The first kind given in pixels (the border widths, then the radii).
const LENGTH_PIXELS_FROM: usize = 20;

impl Default for Style {
    fn default() -> Self {
        Style([0; STYLE_SIZE])
    }
}

impl Style {
    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        // An older style: the members added since are zero (text-indent auto, word-spacing 0, font-kerning auto).
        if bytes.len() == STYLE_SIZE_ABI26
            || bytes.len() == STYLE_SIZE_ABI33
            || bytes.len() == STYLE_SIZE_ABI37
            || bytes.len() == STYLE_SIZE_ABI44
        {
            let mut array = [0u8; STYLE_SIZE];
            array[..bytes.len()].copy_from_slice(bytes);
            return Some(Style(array));
        }
        let array: [u8; STYLE_SIZE] = bytes.try_into().ok()?;
        Some(Style(array))
    }

    pub fn u32_at(&self, at: usize) -> u32 {
        u32::from_le_bytes(self.0[at..at + 4].try_into().unwrap())
    }

    pub fn i32_at(&self, at: usize) -> i32 {
        self.u32_at(at) as i32
    }

    pub fn f64_at(&self, at: usize) -> f64 {
        f64::from_le_bytes(self.0[at..at + 8].try_into().unwrap())
    }

    pub fn set_u32(&mut self, at: usize, value: u32) {
        self.0[at..at + 4].copy_from_slice(&value.to_le_bytes());
    }

    pub fn set_i32(&mut self, at: usize, value: i32) {
        self.set_u32(at, value as u32);
    }

    pub fn set_f64(&mut self, at: usize, value: f64) {
        self.0[at..at + 8].copy_from_slice(&value.to_le_bytes());
    }

    pub fn length_at(&self, at: usize) -> Length {
        match self.u32_at(at) {
            LENGTH_POINTS => Length::Points(self.f64_at(at + 8)),
            LENGTH_PERCENT => Length::Percent(self.f64_at(at + 8)),
            _ => Length::Auto,
        }
    }

    pub fn set_length(&mut self, at: usize, length: Length) {
        let (unit, value) = match length {
            Length::Auto => (LENGTH_AUTO, 0.0),
            Length::Points(p) => (LENGTH_POINTS, p),
            Length::Percent(p) => (LENGTH_PERCENT, p),
        };
        self.set_u32(at, unit);
        self.set_u32(at + 4, 0);
        self.set_f64(at + 8, value);
    }

    pub fn display(&self) -> u32 {
        self.u32_at(0)
    }

    /// A length by its kind (`lilyframe_compiler::motion::length`): a border width or a radius as pixels.
    pub fn length_of(&self, kind: u8) -> lilyframe_compiler::ui::UiLength {
        use lilyframe_compiler::ui::{UiLength, UiLengthUnit};
        let i = kind.wrapping_sub(lilyframe_compiler::motion::length::WIDTH) as usize;
        let Some(&at) = LENGTH_AT.get(i) else { return UiLength::default() };
        if i >= LENGTH_PIXELS_FROM {
            return UiLength::Points(self.f64_at(at));
        }
        UiLength { unit: UiLengthUnit(self.u32_at(at)), reserved: self.u32_at(at + 4), value: self.f64_at(at + 8) }
    }

    /// A length set by its kind (a border width's or a radius's value alone).
    pub fn set_length_of(&mut self, kind: u8, l: lilyframe_compiler::ui::UiLength) {
        let i = kind.wrapping_sub(lilyframe_compiler::motion::length::WIDTH) as usize;
        let Some(&at) = LENGTH_AT.get(i) else { return };
        if i >= LENGTH_PIXELS_FROM {
            self.set_f64(at, l.value);
            return;
        }
        self.set_u32(at, l.unit.0);
        self.set_u32(at + 4, l.reserved);
        self.set_f64(at + 8, l.value);
    }
    /// The transformation (document ABI 36): a b c d e f ew fw eh fh; all zero for none.
    pub fn transform(&self) -> [f64; 10] {
        std::array::from_fn(|i| self.f64_at(824 + 8 * i))
    }

    pub fn set_transform(&mut self, t: &[f64; 10]) {
        for (i, v) in t.iter().enumerate() {
            self.0[824 + 8 * i..832 + 8 * i].copy_from_slice(&v.to_le_bytes());
        }
    }

    /// Whether it is transformed: not all zero (document ABI 43: the identity is a transformation too).
    pub fn transformed(&self) -> bool {
        self.transform() != [0.0; 10]
    }

    /// The ratio of its box, or below zero of its content box (its natural one); 0 for none.
    pub fn aspect_ratio(&self) -> f64 {
        self.f64_at(64)
    }

    /// Whether its size is contained along an axis (`LF_UI_CONTAIN_SIZE`).
    pub fn size_contained(&self) -> bool {
        self.u32_at(784) & 3 != 0
    }

    /// Whether it is painted from a whole device pixel, with all that is in it (`LF_UI_CONTAIN_SETTLES`).
    pub fn settles(&self) -> bool {
        self.u32_at(784) & crate::core::CONTAIN_SETTLES != 0
    }

    /// Whether the node is for its block's first line only (`LF_UI_CONTAIN_FIRST_LINE`): no box of its own.
    pub fn first_line(&self) -> bool {
        self.display() == DISPLAY_NONE && self.u32_at(784) & crate::core::CONTAIN_FIRST_LINE != 0
    }

    /// Whether the absolute boxes in it have it as their containing block: it is positioned or transformed (CSS Transforms
    /// 1 §2; not an inline box, which is not), and has a box.
    pub fn contains_absolute(&self) -> bool {
        self.display() != DISPLAY_CONTENTS
            && (self.position() != POSITION_STATIC || self.display() != DISPLAY_INLINE && self.transformed())
    }

    /// Marked as a stacking context by its compiler (document ABI 45, `paint_flags` at 684): `isolation: isolate`,
    /// `mix-blend-mode`, `contain: paint`, `will-change`...
    pub fn stacking_context(&self) -> bool {
        self.u32_at(684) & crate::core::PAINT_FLAG_STACKING_CONTEXT != 0
    }

    /// What decides where its box is painted, of the Position field: that field's members but the transformation's
    /// numbers (the position scheme, z-index, float), and whether it is transformed. A Position patch keeping them only
    /// turns a transformation (the painting order holds).
    pub fn paint_position(&self) -> ([u8; 20], bool) {
        let mut out = [0u8; 20];
        let mut at = 0;
        for &(a, b) in FIELD_RANGES[7] {
            if a == 824 {
                continue;
            }
            out[at..at + b - a].copy_from_slice(&self.0[a..b]);
            at += b - a;
        }
        debug_assert_eq!(at, out.len());
        (out, self.transformed())
    }

    pub fn position(&self) -> u32 {
        self.u32_at(28)
    }
    /// A text's word spacing (document ABI 38): added after each space and no-break space.
    pub fn word_spacing(&self) -> f64 {
        self.f64_at(920)
    }
    /// No text-indent (document ABI 38: a box sent without a font has no lines of its own to indent), word spacing nor white
    /// space.
    pub fn clear_text_indent(&mut self) {
        self.set_length(904, Length::Auto);
        self.set_f64(920, 0.0);
        self.set_u32(568, 0);
    }
    /// `overflow-x` (`LF_UI_OVERFLOW_*`): the word's low byte (document ABI 48: its bits 8 to 11 are `overflow-y`).
    pub fn overflow(&self) -> u32 {
        self.u32_at(32) & 0xff
    }
    /// `overflow-y` (document ABI 48): the word's bits 8 to 11 less one, or `overflow-x` when they are 0.
    pub fn overflow_y(&self) -> u32 {
        match self.u32_at(32) >> 8 & 0xf {
            0 => self.overflow(),
            y => y - 1,
        }
    }
    /// How many gutters a scroll container always keeps beside its content (`scrollbar-gutter`: the overflow word's bits 12,
    /// `stable`, and 13, `both-edges`).
    pub fn kept_gutters(&self) -> u32 {
        (self.u32_at(32) >> 12 & 1) + (self.u32_at(32) >> 13 & 1)
    }
    /// Whether either axis is not visible: the box clips (and may scroll).
    pub fn clips(&self) -> bool {
        self.overflow() != OVERFLOW_VISIBLE || self.overflow_y() != OVERFLOW_VISIBLE
    }
    /// Whether it is a scroll container: hidden, auto or scroll on an axis (CSS Overflow 3 §3.1; `clip` makes none).
    pub fn scroll_container(&self) -> bool {
        [self.overflow(), self.overflow_y()].iter().any(|&axis| !matches!(axis, OVERFLOW_VISIBLE | OVERFLOW_CLIP))
    }
    /// Whether the reader scrolls it on either axis (auto or scroll).
    pub fn user_scrolls(&self) -> bool {
        matches!(self.overflow(), OVERFLOW_AUTO | OVERFLOW_SCROLL) || matches!(self.overflow_y(), OVERFLOW_AUTO | OVERFLOW_SCROLL)
    }
    pub fn rgba(&self) -> u32 {
        self.u32_at(44)
    }
    pub fn set_rgba(&mut self, rgba: u32) {
        self.set_u32(44, rgba);
    }
    pub fn width(&self) -> Length {
        self.length_at(88)
    }
    pub fn set_width(&mut self, l: Length) {
        self.set_length(88, l)
    }
    pub fn set_height(&mut self, l: Length) {
        self.set_length(104, l)
    }
    /// Margins left, top, right, bottom.
    pub fn margin(&self) -> [Length; 4] {
        [self.length_at(280), self.length_at(296), self.length_at(312), self.length_at(328)]
    }
    /// Insets left, top, right, bottom.
    pub fn inset(&self) -> [Length; 4] {
        [self.length_at(344), self.length_at(360), self.length_at(376), self.length_at(392)]
    }
    /// Whether its direction is right to left (CSS direction, the word at offset 636, document ABI 27).
    pub fn text_direction_rtl(&self) -> bool {
        self.u32_at(636) == 1
    }
    /// Where an inline box is on its line (`LF_UI_VERTICAL_ALIGN_*`, 0 on the baseline).
    pub fn vertical_align(&self) -> u32 {
        self.u32_at(588)
    }
    /// How its lines are aligned, its `text-align-last` and the rest left out.
    pub fn text_align(&self) -> lilyframe_compiler::ui::UiTextAlign {
        lilyframe_compiler::ui::UiTextAlign(self.u32_at(core::mem::offset_of!(lilyframe_compiler::ui::UiStyle, text_align)) & 0xff)
    }
    /// Its writing mode (`LF_UI_WRITING_MODE_*`, 0 where its lines are horizontal).
    pub fn writing_mode(&self) -> u32 {
        self.u32_at(core::mem::offset_of!(lilyframe_compiler::ui::UiStyle, writing_mode))
    }
    /// Its writing mode's axes: whether its lines run down or up the page, whether they start at the end of that axis (the
    /// right, or the bottom), and whether its blocks do (they start at the right).
    pub fn axes(&self) -> (bool, bool, bool) {
        use lilyframe_compiler::ui::UiWritingMode;
        let (vertical, reversed) = self.line_axis();
        (vertical, reversed, [UiWritingMode::VerticalRl, UiWritingMode::SidewaysRl].contains(&UiWritingMode(self.writing_mode())))
    }
    /// Whether its vertical scrollbar is on its left: its lines run right to left across the page (the core's
    /// `Style::bar_on_left`).
    pub fn bar_on_left(&self) -> bool {
        self.line_axis() == (false, true) && self.u32_at(32) >> 14 & 3 != 3
    }
    /// Where its lines run (CSS Writing Modes 4 §2.1): whether down or up the page, and whether they start at the end of
    /// that axis (the right, or the bottom).
    pub fn line_axis(&self) -> (bool, bool) {
        let mode = lilyframe_compiler::ui::UiWritingMode(self.writing_mode());
        (mode != lilyframe_compiler::ui::UiWritingMode::HorizontalTb, self.text_direction_rtl() != (mode == lilyframe_compiler::ui::UiWritingMode::SidewaysLr))
    }
    /// `LF_UI_FLOAT_*`: `float_side`'s low byte (document ABI 48: its bits 8 to 31 are a `::first-letter`'s
    /// `initial-letter`).
    pub fn float(&self) -> u32 {
        self.u32_at(776) & 0xff
    }
    /// Padding left, top, right, bottom.
    pub fn padding(&self) -> [Length; 4] {
        [self.length_at(216), self.length_at(232), self.length_at(248), self.length_at(264)]
    }
    /// Border widths left, top, right, bottom.
    pub fn border(&self) -> [f64; 4] {
        [self.f64_at(408), self.f64_at(416), self.f64_at(424), self.f64_at(432)]
    }
    pub fn content_kind(&self) -> u32 {
        self.u32_at(440)
    }
    pub fn border_rgba(&self) -> u32 {
        self.u32_at(456)
    }
    pub fn set_border_rgba(&mut self, rgba: u32) {
        self.set_u32(456, rgba);
    }
    pub fn text_rgba(&self) -> u32 {
        self.u32_at(460)
    }
    /// Corner radii top-left, top-right, bottom-right, bottom-left.
    pub fn radii(&self) -> [f64; 4] {
        [self.f64_at(464), self.f64_at(472), self.f64_at(480), self.f64_at(488)]
    }
    /// The corners' vertical radii (document ABI 45, `radii_y` at 944): a corner that writes none takes its horizontal
    /// one (a circle, as every corner of a style written before).
    pub fn radii_y(&self) -> [f64; 4] {
        let across = self.radii();
        std::array::from_fn(|i| {
            let down = self.f64_at(944 + 8 * i);
            if down > 0.0 { down } else { across[i] }
        })
    }
    /// The corners' vertical radii as the style has them (`radii_y` at 944): 0 for a corner written with one radius
    /// (a circular corner, and every corner of a style written before), whatever its percentages.
    pub fn radii_y_raw(&self) -> [f64; 4] {
        std::array::from_fn(|i| self.f64_at(944 + 8 * i))
    }
    pub fn set_radii(&mut self, r: [f64; 4]) {
        for (i, v) in r.iter().enumerate() {
            self.set_f64(464 + 8 * i, *v);
        }
    }
    /// Its radii as the core takes them, none below zero: the pixels of `calc(100% - 1px)` are, whose corners the host works
    /// out in the box (`Node::radii_xy`). The core refuses a whole batch for one that is.
    pub fn bound_radii(&mut self) {
        for at in (0..4).flat_map(|i| [464 + 8 * i, 944 + 8 * i]) {
            if self.f64_at(at) < 0.0 {
                self.set_f64(at, 0.0);
            }
        }
    }
    pub fn line_height_unit(&self) -> u32 {
        self.u32_at(576)
    }
    pub fn scrollbar_width(&self) -> f64 {
        self.f64_at(560)
    }

    /// The patch field bits and semantic bits whose members differ between two styles.
    pub fn changes(&self, other: &Style) -> (u32, u32) {
        let differ = |ranges: &[(usize, usize)]| ranges.iter().any(|&(a, b)| self.0[a..b] != other.0[a..b]);
        let mut fields = 0u32;
        for (bit, ranges) in FIELD_RANGES.iter().enumerate() {
            if differ(ranges) {
                fields |= 1 << bit;
            }
        }
        let mut semantics = 0u32;
        for (bit, ranges) in SEMANTIC_RANGES.iter().enumerate() {
            if differ(ranges) {
                semantics |= 1 << bit;
            }
        }
        (fields, semantics)
    }

    /// Copies the members of `fields` and `semantics` from `from`.
    pub fn copy_fields(&mut self, from: &Style, fields: u32, semantics: u32) {
        for (bit, ranges) in FIELD_RANGES.iter().enumerate() {
            if fields & (1 << bit) != 0 {
                for &(a, b) in ranges.iter() {
                    self.0[a..b].copy_from_slice(&from.0[a..b]);
                }
            }
        }
        for (bit, ranges) in SEMANTIC_RANGES.iter().enumerate() {
            if semantics & (1 << bit) != 0 {
                for &(a, b) in ranges.iter() {
                    self.0[a..b].copy_from_slice(&from.0[a..b]);
                }
            }
        }
    }

    /// This style with every member outside `fields` and `semantics` zeroed, as a PATCH carries it.
    pub fn masked(&self, fields: u32, semantics: u32) -> Style {
        let mut out = Style::default();
        out.copy_fields(self, fields, semantics);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges_cover_the_record_once() {
        let mut owner = [0u8; STYLE_SIZE];
        for ranges in FIELD_RANGES.iter().chain(SEMANTIC_RANGES.iter()) {
            for &(a, b) in ranges.iter() {
                for byte in owner.iter_mut().take(b).skip(a) {
                    assert_eq!(*byte, 0, "a member under two fields");
                    *byte = 1;
                }
            }
        }
        // Every byte is under one field (document ABI 43 gave the reserved word at 684 to RGBA).
        let free: Vec<usize> = (0..STYLE_SIZE).filter(|&i| owner[i] == 0).collect();
        assert_eq!(free, Vec::<usize>::new());
    }

    #[test]
    fn pruning_preserves_a_live_style_and_drops_unused_entries() {
        let mut table = StyleTable::default();
        let live = table.intern(&Style::default().into());
        let mut other = Style::default();
        other.set_width(Length::Points(3.0));
        table.intern(&other.into());
        assert_eq!(table.count, 2);
        table.prune();
        assert_eq!(table.count, 1);
        assert!(std::rc::Rc::ptr_eq(&live.0, &table.intern(&Style::default().into()).0));
        drop(live);
        table.prune();
        assert_eq!(table.count, 0);
    }

    #[test]
    fn changes_and_copies() {
        let mut a = Style::default();
        let mut b = Style::default();
        b.set_rgba(0x112233FF);
        b.set_width(Length::Points(12.0));
        assert_eq!(a.changes(&b), (field::RGBA | field::WIDTH, 0));
        a.copy_fields(&b, field::RGBA, 0);
        assert_eq!(a.rgba(), 0x112233FF);
        assert_eq!(a.width(), Length::Auto);
        assert_eq!(b.masked(field::WIDTH, 0).rgba(), 0);
    }
}
