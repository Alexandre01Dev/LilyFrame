//! Text measurement for measured leaves: line breaking over a font's glyph metrics, the same rules on every host.
//!
//! The host owns fonts and their rasterizer (FrogEngine: FreeType, integer pixel advances, no shaping); this module
//! owns the rules that turn a string and a [`MeasureRequest`] into a content box:
//!
//! - `white-space: normal`: runs of spaces, tabs, line feeds, carriage returns and form feeds collapse into one space,
//!   and a space at the start or end of a line takes no room; `nowrap` collapses them the same way but never breaks;
//!   `pre`, `pre-wrap` and `break-spaces` keep spaces and tabs (a tab is one space's advance for now) and
//!   `pre-line` collapses them; those four keep newlines (`\n`, `\r\n`, `\r`) as forced breaks, each segment
//!   between them a paragraph of its own lines (a newline at the very end starts no line; an empty text is one empty
//!   line); `pre` never wraps, the others wrap; kept spaces at the end of a line hang in `pre-wrap` (they take no
//!   room) and take room in `pre` and `break-spaces`;
//! - break opportunities are those spaces, zero-width spaces, and those Edge 158 takes inside a word (`breaks_after`):
//!   after a hyphen before a letter or a digit (`well-known`, `2020-11-25`), after a question mark (`x?y=z`), and
//!   after a slash before a letter that is not ASCII only (`and/or` and a URL's path stay whole); no hyphenation, and
//!   no other break inside a word (a word wider than the line overflows it, as `overflow-wrap: normal` does);
//! - a line is filled greedily, word after word, while it fits;
//! - a character's advance is the font's advance scaled from the font's pixel size to the style's font size, plus the
//!   letter spacing (after every character, spaces included, as browsers do; negative spacing narrows, and a width
//!   that would be negative is 0), plus the font's kerning with the character after it (its pairs, from the host's
//!   `kern` table or GPOS pair adjustments, scaled the same way): within a word, across a collapsed space (the pairs
//!   with a space), and across a break after a hyphen or a slash; an inline run also kerns a text's last character
//!   with the next text's first across inline box edges that take no room ([`crate::inline`], as Edge 158); with
//!   `font-kerning: none`, no pairs;
//! - a line's height is `normal` (the font's ascent minus its descent plus its line gap, scaled), a multiple of the
//!   font size, or a length;
//! - `text-align` places each line in the width it is set in ([`set`]): start, end, centered, or justified (the room
//!   left shared by the collapsed spaces between its words, except on the last line); a line wider than that width is
//!   at the start. Alignment never changes a measurement.
//!
//! For one line without letter spacing at the font's own size, the width is the sum of the glyph advances, which is
//! what FrogEngine's `font_measure_text` returns (a glyph the font lacks counts `missing_advance`, 0 to match it).
//! Requests: max-content (`Undefined`) is one line; min-content is the widest word, with as many lines as that width
//! needs; `Exactly` and `AtMost` wrap at their size. The height axis is ignored: text takes the height its lines need.
#![forbid(unsafe_code)]

use std::sync::atomic::{AtomicU64, Ordering};

use crate::flex::{in_units, of_units};
use crate::flex::{MeasureMode, MeasureRequest, Size};
pub use justify::TextJustify;
pub(crate) use justify::{Shares, ideograph, stretches};

/// How many of the screen's pixels a CSS pixel covers (a double's bits; 1 unless the host says otherwise), read by
/// `line_metrics` alone, for the half-leading: Chromium lays a page out in the screen's pixels.
static SCREEN_SCALE: AtomicU64 = AtomicU64::new(1f64.to_bits());

thread_local! {
    /// The zoom of the page this thread lays out or paints (`set_zoom`).
    static ZOOM: std::cell::Cell<f64> = const { std::cell::Cell::new(1.0) };
}

/// The page this thread lays out or paints from now on is zoomed so much: a CSS pixel covers that many times the screen's
/// pixels. The host's to say around each call, with the zoom it measures the page's fonts for; the one before is returned.
pub fn set_zoom(zoom: f64) -> f64 {
    ZOOM.replace(if zoom.is_finite() && zoom > 0.0 { zoom } else { 1.0 })
}

/// The screen's pixels a CSS pixel covers from now on. The host's to say, with the scale it measures its fonts for
/// (`lilyframe_host::set_screen_scale`): a document laid out before keeps its lines until it is made again.
pub fn set_screen_scale(scale: f64) {
    SCREEN_SCALE.store(scale.to_bits(), Ordering::Relaxed);
}

/// The screen's pixels a CSS pixel covers, the page zoomed as it is: Chromium lays a page out in them.
pub fn screen() -> f64 {
    f64::from_bits(SCREEN_SCALE.load(Ordering::Relaxed)) * ZOOM.get()
}

/// A line accepts another word while it stays within this much of the available width (rounding of sums).
const FIT_EPSILON: f64 = 1e-7;

/// `value` rounded up to Chromium's layout unit, 1/64 px (`LayoutUnit::FromFloatCeil`), sums' rounding forgiven: a
/// text's part on a line takes its width so rounded (`ShapeResult::SnappedWidth`).
pub(crate) fn ceil_unit(value: f64) -> f64 {
    of_units((in_units(value) - 1e-6).ceil())
}

/// Chromium's layout unit, 1/64 px: a line holds what is up to one unit wider than its room (`AvailableWidthToFit`, the
/// room plus `LayoutUnit::Epsilon`), so a text whose width rounds up past the room still fits (Edge 158 keeps an
/// 18ch text, 197.9375 rounded, on an 18ch line truncated to 197.921875).
pub(crate) fn unit() -> f64 {
    of_units(1.0)
}

/// A glyph advance as Chromium's shaper keeps it: a float truncated to 1/65536 px (HarfBuzz's 16.16 positions,
/// `SkiaScalarToHarfBuzzPosition`). Edge 158 measures "abcde" at 25.6 px in Times New Roman 3820 64ths wide and
/// "iiii" at 17.6 px in Arial 1001, where the exact advances add up to just over (3821 and 1002 once rounded up).
pub(crate) fn shaped(advance: f64) -> f64 {
    let fixed = (advance as f32 * 65536.0).trunc();
    if fixed.is_finite() { f64::from(fixed) / 65536.0 } else { advance }
}

/// Half of `room` as Chromium halves its layout unit (`LayoutUnit / 2`): its 64ths, rounded to the nearest first,
/// halved and truncated toward zero. A centered line starts that far in (in WPT CSS2 `text-transform-bicameral-009`,
/// Edge 158 puts a span of a centered line at 54.59375, where the exact half put it at 54.6015625).
pub(crate) fn half_unit(room: f64) -> f64 {
    if !room.is_finite() {
        return room / 2.0;
    }
    of_units((in_units(room).round() / 2.0).trunc())
}

/// A font's line metrics at its pixel size, as FreeType reports them (FrogEngine's `font_get_metrics`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FontMetrics {
    /// The size the advances and metrics are given at (FrogEngine loads a font at a pixel size).
    pub pixel_size: f64,
    /// Above the baseline, positive.
    pub ascent: f64,
    /// Below the baseline, zero or negative (FreeType's sign).
    pub descent: f64,
    pub line_gap: f64,
    /// The advance of a character the font has no glyph for (0 matches FrogEngine, which skips it).
    pub missing_advance: f64,
    /// The height of its lowercase x above the baseline (text ABI 3), 0 when the host does not know it: what
    /// `vertical-align: middle` centres on (then half the font's size).
    pub x_height: f64,
    /// The capitals' height; 0 when unknown.
    pub cap_height: f64,
}

/// What is wrong with a font description.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FontError {
    /// A metric is non-finite, or out of its range (pixel size not positive, a positive descent, ...).
    InvalidMetrics,
    /// The glyph at this index has an invalid codepoint (beyond U+10FFFF, or a surrogate) or advance.
    InvalidGlyph(usize),
    /// The glyph at this index does not have a larger codepoint than the one before it.
    UnsortedGlyphs(usize),
    /// The kerning pair at this index has an invalid codepoint or a non-finite adjustment.
    InvalidKerning(usize),
    /// The kerning pair at this index does not come after the one before it (by left, then right codepoint).
    UnsortedKerning(usize),
    /// A trait is non-finite, negative or too large ([`Font::with`]).
    InvalidTraits,
    AllocationFailed,
}

/// Glyph advances by codepoint: a direct table for ASCII, a sorted list for the rest; and kerning pairs.
#[derive(Clone, Debug)]
pub struct Font {
    metrics: FontMetrics,
    /// ASCII advances; NaN where the font has no glyph.
    ascii: [f64; 128],
    /// Them as a text of the font's own pixel size takes them (`shaped`), what a missing glyph takes among them. (Exact:
    /// a float over 65536 is a float.) None when one is past what a float holds.
    set: Option<Box<[f32; 128]>>,
    /// Other codepoints, strictly increasing.
    others: Vec<(u32, f64)>,
    /// Kerning adjustments at the pixel size by (left << 32 | right), strictly increasing; and where those of each ASCII
    /// character start among them (the next one's start, their end): most lookups end there, the others look among the
    /// character's own pairs, tens of them where a font has thousands.
    kerning: Vec<(u64, f64)>,
    ascii_pairs: [u32; 129],
    /// For each ASCII character, a bit for each one it kerns with: a pair of a text's letters is most often none, and is
    /// not looked for.
    ascii_kerned: Option<Box<[u128; 128]>>,
    traits: FontTraits,
}

/// What a font has beside its metrics and glyphs.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FontTraits {
    /// The height of the marks over and under the text set in it (CSS `text-emphasis`), at its pixel size: annotations on
    /// the text's em box, no part of its line's box (`inline.rs`, `Reach`).
    pub over: f64,
    pub under: f64,
    /// How much of an em is over the baseline, at its pixel size; 0 when the host does not know it.
    pub em_ascent: f64,
    /// Half of a pair's kerning is in each of its two glyphs' advances (a `kern` or `kerx` table's, as HarfBuzz sets
    /// them), not all of it in the first one's: where an inline box ends between them (`Font::second_share`), and how
    /// wide a word is that a line ends with.
    pub split_kerning: bool,
    /// How far a character that stands upright takes a vertical line on, at its pixel size (`TextOrientation`); 0 when the
    /// host does not know it: as far as it is wide.
    pub upright: f64,
}

impl Font {
    /// Of a pair's kerning, what is in its second glyph's advance (`FontTraits::split_kerning`; HarfBuzz halves its
    /// integers, to no more than a unit of the font).
    pub(crate) fn second_share(&self, kerning: f64) -> f64 {
        if self.traits.split_kerning { kerning / 2.0 } else { 0.0 }
    }

    /// A font from its metrics and its glyphs, given in strictly increasing codepoint order.
    pub fn new(metrics: FontMetrics, glyphs: &[(u32, f64)]) -> Result<Font, FontError> {
        Font::kerned(metrics, glyphs, &[])
    }

    /// A font with kerning: `pairs` (left codepoint, right codepoint, the advance adjustment after left when right
    /// follows it, at the font's pixel size), strictly increasing by left then right.
    pub fn kerned(
        metrics: FontMetrics,
        glyphs: &[(u32, f64)],
        pairs: &[(u32, u32, f64)],
    ) -> Result<Font, FontError> {
        let mut font = Font::unkerned(metrics, glyphs)?;
        font.kerning
            .try_reserve_exact(pairs.len())
            .map_err(|_| FontError::AllocationFailed)?;
        let mut previous: Option<u64> = None;
        for (index, &(left, right, adjustment)) in pairs.iter().enumerate() {
            if char::from_u32(left).is_none()
                || char::from_u32(right).is_none()
                || !adjustment.is_finite()
            {
                return Err(FontError::InvalidKerning(index));
            }
            let key = (u64::from(left) << 32) | u64::from(right);
            if previous.is_some_and(|previous| key <= previous) {
                return Err(FontError::UnsortedKerning(index));
            }
            previous = Some(key);
            font.kerning.push((key, adjustment));
        }
        for left in 0..=128u32 {
            let start = font.kerning.partition_point(|&(key, _)| key < u64::from(left) << 32);
            // (More pairs than that are looked for among them all.)
            font.ascii_pairs[left as usize] = u32::try_from(start).unwrap_or(u32::MAX);
        }
        if !font.kerning.is_empty() {
            let mut kerned = Box::new([0u128; 128]);
            for &(key, _) in &font.kerning {
                let (left, right) = ((key >> 32) as usize, key as u32);
                if left < 128 && right < 128 {
                    kerned[left] |= 1 << right;
                }
            }
            font.ascii_kerned = Some(kerned);
        }
        Ok(font)
    }

    fn unkerned(metrics: FontMetrics, glyphs: &[(u32, f64)]) -> Result<Font, FontError> {
        let finite_nonnegative = |value: f64| value.is_finite() && value >= 0.0;
        if !(metrics.pixel_size.is_finite() && metrics.pixel_size > 0.0)
            || !finite_nonnegative(metrics.ascent)
            || !(metrics.descent.is_finite() && metrics.descent <= 0.0)
            // (A few fonts have a negative one, their lines closer than their letters are tall.)
            || !finite_nonnegative(metrics.ascent - metrics.descent + metrics.line_gap)
            || !finite_nonnegative(metrics.missing_advance)
            || !finite_nonnegative(metrics.x_height)
            || !finite_nonnegative(metrics.cap_height)
        {
            return Err(FontError::InvalidMetrics);
        }
        let mut ascii = [f64::NAN; 128];
        let mut others = Vec::new();
        let first_other = glyphs.partition_point(|&(codepoint, _)| codepoint < 128);
        others
            .try_reserve_exact(glyphs.len() - first_other)
            .map_err(|_| FontError::AllocationFailed)?;
        let mut previous: Option<u32> = None;
        for (index, &(codepoint, advance)) in glyphs.iter().enumerate() {
            if char::from_u32(codepoint).is_none() || !finite_nonnegative(advance) {
                return Err(FontError::InvalidGlyph(index));
            }
            if previous.is_some_and(|previous| codepoint <= previous) {
                return Err(FontError::UnsortedGlyphs(index));
            }
            previous = Some(codepoint);
            if codepoint < 128 {
                ascii[codepoint as usize] = advance;
            } else {
                others.push((codepoint, advance));
            }
        }
        let set = ascii.map(|advance| shaped(if advance.is_nan() { metrics.missing_advance } else { advance }) as f32);
        let set = set.iter().all(|advance| advance.is_finite()).then(|| Box::new(set));
        Ok(Font {
            metrics,
            ascii,
            set,
            others,
            kerning: Vec::new(),
            ascii_pairs: [0; 129],
            ascii_kerned: None,
            traits: FontTraits::default(),
        })
    }

    /// The font with these traits.
    pub fn with(self, traits: FontTraits) -> Result<Font, FontError> {
        let within = |value: f64, most: f64| (0.0..=most).contains(&value);
        if !(within(traits.over, crate::flex::LAYOUT_UNIT_MAX)
            && within(traits.under, crate::flex::LAYOUT_UNIT_MAX)
            && within(traits.em_ascent, self.metrics.pixel_size))
        {
            return Err(FontError::InvalidTraits);
        }
        Ok(Font { traits, ..self })
    }

    pub fn traits(&self) -> FontTraits {
        self.traits
    }

    /// Whether the text set in it has emphasis marks.
    pub fn has_marks(&self) -> bool {
        self.traits.over > 0.0 || self.traits.under > 0.0
    }

    /// Whether the font has kerning pairs.
    pub fn kerns(&self) -> bool {
        !self.kerning.is_empty()
    }

    /// Whether a kerning pair may start with `left`: false when none does (no pair, or an ASCII character that starts
    /// none), so that what may follow it need not be looked at.
    pub fn kerns_after(&self, left: char) -> bool {
        !self.kerning.is_empty() && self.pairs_after(left).is_none_or(|pairs| !pairs.is_empty())
    }

    /// Whether `left` and `right` are known to be no kerning pair at a look: two ASCII characters.
    #[inline]
    fn apart(&self, left: char, right: char) -> bool {
        match &self.ascii_kerned {
            None => true,
            Some(kerned) => (left as usize) < 128 && (right as usize) < 128 && kerned[left as usize] >> right as u32 & 1 == 0,
        }
    }

    /// The kerning adjustment after `left` when `right` follows it, at the font's pixel size (0 without a pair, and
    /// between letters of two scripts: `ТA`, a Cyrillic letter and a Latin one).
    pub fn kern(&self, left: char, right: char) -> f64 {
        let pairs = self.pairs_after(left).unwrap_or(&self.kerning);
        if pairs.is_empty() {
            return 0.0;
        }
        let key = (u64::from(left as u32) << 32) | u64::from(right as u32);
        match pairs.binary_search_by_key(&key, |&(key, _)| key) {
            Ok(index) if !script::differ(left, right) => pairs[index].1,
            _ => 0.0,
        }
    }

    /// The kerning pairs that start with `left`; `None` for a character that is not ASCII (they are among them all).
    fn pairs_after(&self, left: char) -> Option<&[(u64, f64)]> {
        let left = left as usize;
        if left >= 128 {
            return None;
        }
        self.kerning.get(self.ascii_pairs[left] as usize..self.ascii_pairs[left + 1] as usize)
    }

    /// The kerning pairs, as [`Font::kerned`] takes them.
    #[cfg(feature = "record")]
    pub fn kerning(&self) -> Vec<(u32, u32, f64)> {
        self.kerning
            .iter()
            .map(|&(key, adjustment)| ((key >> 32) as u32, key as u32, adjustment))
            .collect()
    }

    pub fn metrics(&self) -> FontMetrics {
        self.metrics
    }

    /// The height of the font's lowercase x at its pixel size, when its host gave it (text ABI 3).
    pub fn x_height(&self) -> Option<f64> {
        (self.metrics.x_height > 0.0).then_some(self.metrics.x_height)
    }

    /// The glyph table, in increasing codepoint order, as [`Font::new`] takes it.
    #[cfg(feature = "record")]
    pub fn glyphs(&self) -> Vec<(u32, f64)> {
        let ascii = (0..128u32)
            .filter(|&codepoint| !self.ascii[codepoint as usize].is_nan())
            .map(|codepoint| (codepoint, self.ascii[codepoint as usize]));
        ascii.chain(self.others.iter().copied()).collect()
    }

    /// The advance of `character` at the font's pixel size.
    pub fn advance(&self, character: char) -> f64 {
        let codepoint = character as u32;
        let found = if codepoint < 128 {
            self.ascii[codepoint as usize]
        } else {
            self.others
                .binary_search_by_key(&codepoint, |&(codepoint, _)| codepoint)
                .map_or(f64::NAN, |index| self.others[index].1)
        };
        if found.is_nan() {
            self.metrics.missing_advance
        } else {
            found
        }
    }
}

/// How a text is set: its font size, line height, letter spacing, wrapping and alignment.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TextStyle {
    pub font_size: f64,
    pub line_height: LineHeight,
    /// Added after every character; may be negative.
    pub letter_spacing: f64,
    /// Added after every word separator (a space or a no-break space, kept or collapsed; CSS `word-spacing`); may be
    /// negative.
    pub word_spacing: f64,
    pub white_space: WhiteSpace,
    /// Paint only: where each line goes in the width it is set in.
    pub align: TextAlign,
    /// Paint only, as `align`: where the last line goes (`text-align-last`).
    pub align_last: TextAlignLast,
    /// Paint only: where a justified line takes its room (`text-justify`).
    pub justify: TextJustify,
    /// A block container's `text-indent`: how far its first line starts in (CSS Text 3 §8.1); its lines' only.
    pub indent: TextIndent,
    /// CSS `font-kerning`: whether the font's kerning pairs apply.
    pub kerning: FontKerning,
    /// CSS `overflow-wrap` and `word-break` (document ABI 41): where a word may break.
    pub wrap: TextWrap,
    /// An inline box's CSS `unicode-bidi` (document ABI 41, with its strut): what it opens for the bidi algorithm.
    pub bidi: UnicodeBidi,
    /// CSS `text-orientation` and `text-combine-upright: all` (document ABI 50): kept; a vertical container reads
    /// `sideways` for its baseline (`flex::Strut::sideways`), no layout the rest yet.
    pub orientation: TextOrientation,
    pub combine_upright: bool,
    /// CSS `text-autospace: normal`: room between ideographs and the letters and digits beside them.
    pub autospace: bool,
    /// A box's: it gives its lines nothing of its own font's line box where they hold none of its text (Quirks Mode
    /// §3.1, the line height calculation quirk).
    pub hollow: bool,
    /// CSS `text-fit` (document ABI 52): a block container's, how its lines' text is scaled to their room; and of a text's
    /// letter and word spacings, whether they are percentages of its font size, scaled with it.
    pub fit: TextFit,
    /// CSS `hyphenate-character`: what a line that breaks at a soft hyphen ends with.
    pub hyphen: Hyphen,
}

/// CSS `text-fit` (CSS Text 5): the text of a container's lines grows or shrinks until they fill their room, once they
/// are broken at its own size.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TextFit {
    pub scale: FitScale,
    pub lines: FitLines,
    /// How far it goes, a multiple of the font's size (0: no limit).
    pub limit: f32,
    /// The letter and the word spacing are percentages.
    pub letters: bool,
    pub words: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FitScale {
    #[default]
    None,
    Grow,
    Shrink,
}

/// The lines a [`TextFit`] scales.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FitLines {
    /// All of them alike, as far as the one that has the least room allows.
    #[default]
    Consistent,
    /// Each by itself, but the last one and those a forced break ends.
    PerLine,
    /// Each by itself.
    PerLineAll,
}

impl TextFit {
    pub const NONE: TextFit = TextFit { scale: FitScale::None, lines: FitLines::Consistent, limit: 0.0, letters: false, words: false };

    /// How a line whose text takes `text` of its `width` is scaled to be `room` wide; `None` when nothing says it (no text on
    /// it, no room known).
    pub(crate) fn of_line(self, width: f64, text: f64, room: f64) -> Option<f64> {
        if self.scale == FitScale::None || !(text > 0.0) || !room.is_finite() {
            return None;
        }
        let scale = ((room - (width - text)) / text).max(0.0);
        let limit = f64::from(self.limit);
        Some(match self.scale {
            FitScale::Shrink => scale.max(limit).min(1.0),
            _ if limit > 0.0 => scale.min(limit).max(1.0),
            _ => scale.max(1.0),
        })
    }
}

/// CSS `unicode-bidi` (CSS Writing Modes 3 §2.2): what an inline box opens for the bidi algorithm in its direction,
/// as the explicit formatting characters do (`embed` as RLE or LRE, `isolate` as RLI or LRI, `bidi-override` as RLO or
/// LRO, `isolate-override` as an isolate holding an override; `plaintext` as an isolate here).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum UnicodeBidi {
    #[default]
    Normal,
    Embed,
    Isolate,
    BidiOverride,
    IsolateOverride,
    Plaintext,
    /// `plaintext` in a block container whose `text-align` is `left` or `right`: its lines stay on that side whatever
    /// their paragraph's direction.
    PlaintextAligned,
}

impl UnicodeBidi {
    /// Whether its box's text is all set in its direction, whatever its characters.
    pub(crate) fn overrides(self) -> bool {
        matches!(self, UnicodeBidi::BidiOverride | UnicodeBidi::IsolateOverride)
    }
}

/// CSS `overflow-wrap` (`word-wrap`) and `word-break` (CSS Text 3 §5).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TextWrap {
    pub overflow: OverflowWrap,
    pub word_break: WordBreak,
    /// `text-wrap-style` (CSS Text 4 §6.2), read on a block container: how its lines are chosen.
    pub style: WrapStyle,
    pub line_break: LineBreak,
    pub tab: TabSize,
}

/// CSS `text-wrap-style`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WrapStyle {
    /// Lines fill greedily.
    #[default]
    Auto,
    /// Lines as even as their count allows: the narrowest width that keeps it (6 lines at most, as Chromium).
    Balance,
    /// Lines fill greedily, but the last one does not hold a lone short word when a slightly narrower width avoids it.
    Pretty,
}

/// CSS `overflow-wrap`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OverflowWrap {
    #[default]
    Normal,
    /// A word that does not fit a line of its own breaks where it overflows; min-content sizes keep it whole.
    BreakWord,
    /// As `BreakWord`, and min-content sizes break it anywhere too.
    Anywhere,
}

/// CSS `word-break`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WordBreak {
    #[default]
    Normal,
    /// Lines may break between any two letters.
    BreakAll,
    /// No break between two letters, CJK ones included (`漢字漢字` stays whole); punctuation still breaks (`漢字、 |
    /// 漢字`), as in Edge 158.
    KeepAll,
    /// Deprecated: `Normal` with `overflow-wrap: anywhere`, whatever `overflow-wrap` says (CSS Text 3 §5.2).
    BreakWord,
}

/// CSS `line-break` (CSS Text 3 §5.3).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LineBreak {
    /// As `Normal` (Chromium's).
    #[default]
    Auto,
    /// The least strict: also before iteration marks and between inseparable characters.
    Loose,
    Normal,
    /// `Loose` in a text whose language is Chinese, Japanese or Korean: also before centred punctuation, postfixes and
    /// hyphens next to an ideograph, after prefixes.
    LooseCjk,
    /// `Normal` in one of these languages: also before a wave dash and a double hyphen.
    NormalCjk,
    /// The most: not before a small kana or the prolonged sound mark.
    Strict,
    /// Around every character, punctuation and no-break spaces included.
    Anywhere,
}

/// CSS `tab-size` (CSS Text 3 §4.2): how far apart the tab stops of a text that keeps its tabs are.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TabSize {
    /// That many spaces of the block container, with their letter and word spacing.
    Spaces(f32),
    Pixels(f32),
}

/// What the tab stops of a block container's lines are counted in: its own font's space with its letter and word spacing,
/// whatever the text a tab is in has (CSS Text 3 §4.2; Chromium 152: a `<code>` smaller than its `<pre>`), and its letter
/// spacing, a tab's whole advance when `tab-size` is 0.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stops {
    pub space: f64,
    pub letter: f64,
}

impl Stops {
    pub(crate) fn of(font: &Font, style: &TextStyle) -> Stops {
        Stops { space: space_advance(font, style), letter: style.letter_spacing }
    }
}

impl Default for TabSize {
    fn default() -> TabSize {
        TabSize::Spaces(8.0)
    }
}

impl TextWrap {
    /// All normal.
    pub const NORMAL: TextWrap = TextWrap {
        overflow: OverflowWrap::Normal,
        word_break: WordBreak::Normal,
        style: WrapStyle::Auto,
        line_break: LineBreak::Auto,
        tab: TabSize::Spaces(8.0),
    };

    /// A word wider than a line of its own breaks where it overflows (CSS Text 3 §5.5).
    pub(crate) fn breaks_overflowing(self) -> bool {
        self.overflow != OverflowWrap::Normal || self.word_break == WordBreak::BreakWord
    }

    /// Min-content sizes count a break between any two letters of a word. (With `break-all` a word ends at each of its
    /// breaks already, and none comes before a full stop.)
    pub(crate) fn breaks_anywhere(self) -> bool {
        self.overflow == OverflowWrap::Anywhere || self.word_break == WordBreak::BreakWord
    }

    /// Lines break between any two letters, as at a zero-width space.
    pub(crate) fn breaks_all(self) -> bool {
        self.word_break == WordBreak::BreakAll
    }

    /// Lines do not break between two letters, CJK ones included.
    pub(crate) fn keeps_all(self) -> bool {
        self.word_break == WordBreak::KeepAll
    }
}

/// CSS `font-kerning`: the font's kerning pairs apply but with `none` (Edge 158 kerns with `auto`, its initial value).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FontKerning {
    #[default]
    Auto,
    Normal,
    None,
}

/// CSS `text-indent`: a length and a percentage of the block container's width, added; may be negative.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TextIndent {
    pub px: f64,
    pub percent: f64,
    /// `hanging`: the lines it says are the ones not indented, the others are.
    pub hanging: bool,
    /// `each-line`: the lines after a forced break too.
    pub each_line: bool,
}

impl TextIndent {
    /// No indent.
    pub const NONE: TextIndent = TextIndent { px: 0.0, percent: 0.0, hanging: false, each_line: false };

    /// The indent in a block container `width` wide: a percentage of an infinite width (a max-content size) is none,
    /// as Edge 158 sizes `float: left; text-indent: 20%`; within ±2^25 px, as Chromium clamps lengths (`-1e12em`
    /// takes the text out of sight without leaving the coordinates the document holds).
    pub fn resolve(self, width: f64) -> f64 {
        const LIMIT: f64 = 33_554_432.0;
        let part = if width.is_finite() { self.percent / 100.0 * width } else { 0.0 };
        (self.px + part).clamp(-LIMIT, LIMIT)
    }

    /// The indents of the lines of a container `width` wide: its first line's, those of the lines after a forced break, those of
    /// the others.
    pub fn lines(self, width: f64) -> [f64; 3] {
        let indent = self.resolve(width);
        let of = |said: bool| if said != self.hanging { indent } else { 0.0 };
        [of(true), of(self.each_line), of(false)]
    }
}

/// CSS `line-height`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum LineHeight {
    /// The font's own line metrics: its ascent minus its descent plus its line gap, scaled.
    #[default]
    Normal,
    /// A multiple of the font size (0 is lines of no height).
    Number(f64),
    /// A length.
    Length(f64),
}

/// CSS `white-space` (CSS Text 3): whether spaces and tabs collapse, whether newlines are forced breaks, and whether
/// lines wrap.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WhiteSpace {
    /// Spaces, tabs and newlines collapse into one space; lines break at them.
    #[default]
    Normal,
    /// Collapsed as `normal`; one line.
    NoWrap,
    /// Spaces and tabs kept, newlines are forced breaks; no other break.
    Pre,
    /// Kept as `pre`, and lines wrap after spaces; spaces at the end of a line hang (take no room).
    PreWrap,
    /// Spaces and tabs collapse, newlines are forced breaks, lines wrap.
    PreLine,
    /// Kept as `pre-wrap`, but spaces at the end of a line take room.
    BreakSpaces,
}

impl WhiteSpace {
    /// Lines break at spaces (and the other soft wrap opportunities).
    pub fn wraps(self) -> bool {
        !matches!(self, WhiteSpace::NoWrap | WhiteSpace::Pre)
    }

    /// Spaces and tabs are kept, each taking a space's advance.
    pub fn keeps_spaces(self) -> bool {
        matches!(
            self,
            WhiteSpace::Pre | WhiteSpace::PreWrap | WhiteSpace::BreakSpaces
        )
    }

    /// Newlines are forced line breaks.
    pub fn keeps_newlines(self) -> bool {
        !matches!(self, WhiteSpace::Normal | WhiteSpace::NoWrap)
    }

    /// Kept spaces at the end of a line take room (they hang in `pre-wrap`).
    fn counts_trailing(self) -> bool {
        matches!(self, WhiteSpace::Pre | WhiteSpace::BreakSpaces)
    }
}

/// CSS `text-align` (left to right: start is left).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextAlign {
    #[default]
    Start,
    End,
    Center,
    /// Each line but the last fills the width, its room shared by the collapsed spaces between its words; a line
    /// without one is at the start.
    Justify,
}

/// CSS `text-align-last` (CSS Text 3 §6.3): where a block's last line goes, and each line a forced break ends.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextAlignLast {
    /// As `text-align` says, but `justify`: at the start.
    #[default]
    Auto,
    Start,
    End,
    Center,
    /// The last line fills the width too.
    Justify,
}

impl TextAlignLast {
    /// A line's alignment under `align`: `last` for a block's last line or one a forced break ends. A line with
    /// `Justify` fills the width at its spaces (one without a space is at the start).
    pub fn of_line(self, align: TextAlign, last: bool) -> TextAlign {
        match (last, self) {
            (false, _) => align,
            (true, TextAlignLast::Auto) if align == TextAlign::Justify => TextAlign::Start,
            (true, TextAlignLast::Auto) => align,
            (true, TextAlignLast::Start) => TextAlign::Start,
            (true, TextAlignLast::End) => TextAlign::End,
            (true, TextAlignLast::Center) => TextAlign::Center,
            (true, TextAlignLast::Justify) => TextAlign::Justify,
        }
    }
}

/// CSS `text-orientation` (CSS Writing Modes 3 §5.1), inherited: how a vertical line sets its characters. Only a text on a
/// vertical line may be `Upright` or `MixedUpright`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextOrientation {
    /// On a horizontal line; or `mixed` as told by a host that knows no upright character: they all lie on their side.
    #[default]
    Mixed,
    /// Every character stands upright.
    Upright,
    Sideways,
    /// `mixed`: ideographs, kana and what goes with them stand upright, letters lie on their side.
    MixedUpright,
}

impl TextOrientation {
    /// Whether `character` stands upright.
    pub(crate) fn stands(self, character: char) -> bool {
        match self {
            TextOrientation::Mixed | TextOrientation::Sideways => false,
            TextOrientation::Upright => true,
            TextOrientation::MixedUpright => upright::stands(character),
        }
    }
}

impl TextStyle {
    /// The same style but for its alignment, which only paint reads: two texts that differ only there measure the
    /// same.
    pub fn same_layout(&self, other: &TextStyle) -> bool {
        TextStyle {
            align: other.align,
            align_last: other.align_last,
            justify: other.justify,
            ..*self
        } == *other
    }

    /// The style of the same text `fit` times as large (`text-fit`): its line height follows but for a length, and its
    /// spacings where they are percentages.
    pub(crate) fn fitted(&self, fit: f64) -> TextStyle {
        TextStyle {
            font_size: self.font_size * fit,
            letter_spacing: if self.fit.letters { self.letter_spacing * fit } else { self.letter_spacing },
            word_spacing: if self.fit.words { self.word_spacing * fit } else { self.word_spacing },
            ..*self
        }
    }

    /// The line height's value (0 for `normal`).
    pub fn line_height_value(&self) -> f64 {
        match self.line_height {
            LineHeight::Normal => 0.0,
            LineHeight::Number(value) | LineHeight::Length(value) => value,
        }
    }
}

/// What is wrong with a measurement's input.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextError {
    /// A non-finite or out-of-range style value (a negative font size, a negative line height, NaN or infinite
    /// letter spacing).
    InvalidStyle,
    /// A request size is non-finite or negative.
    InvalidRequest,
}

impl TextStyle {
    /// Whether every value is in range: a finite font size, zero (CSS `font-size: 0`: no advance, no line height) or
    /// positive, a finite line height, zero or positive, and finite letter and word spacings and indent.
    pub fn is_valid(&self) -> bool {
        let line_height = self.line_height_value();
        self.font_size.is_finite()
            && self.font_size >= 0.0
            && line_height.is_finite()
            && line_height >= 0.0
            && self.letter_spacing.is_finite()
            && self.word_spacing.is_finite()
            && self.indent.px.is_finite()
            && self.indent.percent.is_finite()
            && self.fit.limit.is_finite()
            && self.fit.limit >= 0.0
    }
}

/// The content box of `text` set in `font` with `style`, for `request`.
pub fn measure(
    font: &Font,
    text: &str,
    style: &TextStyle,
    request: MeasureRequest,
) -> Result<Size, TextError> {
    if !style.is_valid() {
        return Err(TextError::InvalidStyle);
    }
    let valid = |size: f64| size.is_finite() && size >= 0.0;
    if !valid(request.width.size) || !valid(request.height.size) {
        return Err(TextError::InvalidRequest);
    }
    let setter = Setter::new(font, style);
    let (one_line, widest_word, paragraphs) = setter.scan(text);
    if paragraphs == 0 {
        // Only collapsible white space: no line box at all.
        return Ok(Size::default());
    }
    // Negative letter spacing can make a word or a line narrower than nothing: it takes no room. Each line takes its
    // width rounded up to 1/64 px ([`ceil_unit`]).
    let (one_line, widest_word) = (ceil_unit(one_line.max(0.0)), ceil_unit(widest_word.max(0.0)));
    let wraps = style.white_space.wraps();
    let (width, lines) = match request.width.mode {
        // No soft break: min-content, max-content and fit-content are all its paragraphs' lines.
        MeasureMode::Exactly if !wraps => (request.width.size, paragraphs),
        _ if !wraps => (one_line, paragraphs),
        MeasureMode::Undefined => (one_line, paragraphs),
        MeasureMode::MinContent => {
            let (widest, lines) = setter.wrap(text, widest_word);
            // Kept spaces that indent a paragraph go with its first word.
            if style.white_space.keeps_spaces() {
                (widest_word.max(widest), lines)
            } else {
                (widest_word, lines)
            }
        }
        MeasureMode::Exactly => {
            let (_, lines) = setter.wrap(text, request.width.size);
            (request.width.size, lines)
        }
        MeasureMode::AtMost => {
            let (widest, lines) = setter.wrap(text, request.width.size);
            (widest.max(0.0), lines)
        }
    };
    Ok(Size {
        width,
        height: lines as f64 * setter.line_height(),
    })
}

/// How wide `text` set in `font` with `style` is when it is set `width` wide, when that is wider than `width`: a
/// word longer than the line, or a `nowrap` line. The style must be valid.
pub fn overflow_width(font: &Font, text: &str, style: &TextStyle, width: f64) -> Option<f64> {
    let request = MeasureRequest {
        width: crate::flex::MeasureAxis::new(MeasureMode::AtMost, width.max(0.0)),
        height: crate::flex::MeasureAxis::new(MeasureMode::Undefined, 0.0),
    };
    let widest = measure(font, text, style, request).ok()?.width;
    (widest > width + FIT_EPSILON).then_some(widest)
}

/// The vertical metrics of a set line: its height, and where its baseline is from its top (the half-leading above
/// the content area floored to a whole pixel, as Chromium does).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LineMetrics {
    pub height: f64,
    /// From the top of the line box: half the leading, then the scaled ascent (CSS's inline box model).
    pub baseline: f64,
}

/// The line box of `style` in `font`. The style must be valid ([`TextStyle::is_valid`]).
pub fn line_metrics(font: &Font, style: &TextStyle) -> LineMetrics {
    let setter = Setter::new(font, style);
    let height = setter.line_height();
    let metrics = font.metrics;
    let scale = setter.scale();
    let content = (metrics.ascent - metrics.descent) * scale;
    let screen = screen();
    LineMetrics {
        height,
        baseline: half_leading(height - content, screen) + metrics.ascent * scale,
    }
}

/// The room above the content area of a line with `leading` more than it: Chromium's LayoutNG floors the half to a whole
/// pixel of the screen (`screen` of them a CSS pixel) and gives the rest below (NGLineHeightMetrics::AddLeading): an
/// 18 px line of 17 px text has it at the top, not 0.5 px down, but on a Retina screen, where that is a pixel.
fn half_leading(leading: f64, screen: f64) -> f64 {
    (leading / 2.0 * screen).floor() / screen
}

/// The first baseline of `text` set in `font` with `style`, from the top of its content box: its first line's, or
/// `None` when it has no word (no line box). The style must be valid.
pub fn first_baseline(font: &Font, text: &str, style: &TextStyle) -> Option<f64> {
    let setter = Setter::new(font, style);
    let lines = if style.white_space.keeps_newlines() {
        setter.paragraphs(text).next().is_some()
    } else {
        !setter.blank(text)
    };
    lines.then(|| line_metrics(font, style).baseline)
}

/// The last baseline of a text set in `font` with `style` in lines `height` high in all (as [`measure`] gives
/// them), from the top of its content box: its last line's. Only a text with a line has one ([`first_baseline`]);
/// this does not look at the text. The style must be valid.
pub fn last_baseline(font: &Font, style: &TextStyle, height: f64) -> f64 {
    let metrics = line_metrics(font, style);
    metrics.baseline + (height - metrics.height).max(0.0)
}

/// Receives the lines of a set text: each line's glyphs, in order, then the end of that line.
pub trait LineSink {
    /// A character that is drawn, at `x` from the start of the width the text is set in. Collapsible white space
    /// has no glyph.
    fn glyph(&mut self, character: char, x: f64);
    /// The glyphs since the previous line end make a line that starts at `x` (its alignment's offset) and is
    /// `width` wide (the whole width for a justified line).
    fn end_line(&mut self, x: f64, width: f64);
}

/// Sets `text` in lines within `limit`, as [`measure`] breaks them for `Exactly` and `AtMost` requests (a word
/// wider than `limit` has a line of its own; `nowrap` sets one line), aligns each line in `limit`, and returns the
/// line count. Each glyph is placed after its line's offset and the advances, letter spacing included, of the
/// characters before it on its line (and, justified, the room shared out to the spaces before it). The style must be
/// valid.
pub fn set(
    font: &Font,
    text: &str,
    style: &TextStyle,
    limit: f64,
    sink: &mut impl LineSink,
) -> usize {
    let setter = Setter::new(font, style);
    let mut lines = 0;
    for paragraph in setter.paragraphs(text) {
        lines += setter.set_paragraph(paragraph, limit, sink);
    }
    lines
}

/// The paragraphs of a text that make lines (`Setter::paragraphs`).
#[derive(Clone)]
pub(crate) struct Paragraphs<'a, 't> {
    setter: Setter<'a>,
    text: &'t str,
    segments: Segments<'t>,
    first: bool,
}

impl<'t> Iterator for Paragraphs<'_, 't> {
    type Item = &'t str;

    fn next(&mut self) -> Option<&'t str> {
        let white_space = self.setter.style.white_space;
        let first = std::mem::replace(&mut self.first, false);
        if !white_space.keeps_newlines() {
            // The whole text (without a word, it makes no line: each reader finds that out as it reads it).
            return first.then_some(self.text);
        }
        let (segment, broken) = self.segments.next()?;
        // After a final newline, nothing starts; in `pre-line`, collapsed white space after the last one neither.
        let last_empty = !broken
            && !first
            && (segment.is_empty()
                || (!white_space.keeps_spaces() && self.setter.blank(segment)));
        (!last_empty).then_some(segment)
    }
}

/// A text split at its newlines (`\n`, `\r\n`, `\r`): each segment, and whether a newline ends it.
#[derive(Clone)]
pub(crate) struct Segments<'t> {
    rest: Option<&'t str>,
}

impl<'t> Iterator for Segments<'t> {
    type Item = (&'t str, bool);

    fn next(&mut self) -> Option<(&'t str, bool)> {
        let rest = self.rest?;
        match rest.find(['\n', '\r']) {
            Some(index) => {
                let newline = if rest[index..].starts_with("\r\n") {
                    2
                } else {
                    1
                };
                self.rest = Some(&rest[index + newline..]);
                Some((&rest[..index], true))
            }
            None => {
                self.rest = None;
                Some((rest, false))
            }
        }
    }
}

/// `text` split at its newlines.
pub(crate) fn segments(text: &str) -> Segments<'_> {
    Segments { rest: Some(text) }
}

#[derive(Clone, Copy)]
pub(crate) struct Setter<'a> {
    font: &'a Font,
    style: &'a TextStyle,
    /// The style's size over the font's pixel size: worked out once, asked for each character.
    scale: f64,
    /// What its ASCII characters take (`Font::set`) when the style is of the font's own size and they lie on their line.
    plain: Option<&'a [f32; 128]>,
}

/// A word: the text between break opportunities.
#[derive(Clone, Copy)]
pub(crate) struct Word<'t> {
    pub(crate) text: &'t str,
    pub(crate) width: f64,
    /// The room it takes after the previous word on the same line: a space's advance when collapsible white space
    /// came between them, nothing when only zero-width spaces did; the kept spaces' advances when spaces are kept
    /// (before a paragraph's first word, its indentation).
    pub(crate) joiner: f64,
    /// Collapsible white space came before it (a justification opportunity).
    pub(crate) spaced: bool,
    /// The part of the joiner that never collapses, a line's start apart: all of it when spaces are kept, else from the
    /// first of the other space separators before the word (an ideographic space, an en space: `separator`).
    pub(crate) kept: f64,
    /// The kept white space before it when it holds a tab, whose advance depends on where it is (`gap_width`); else "".
    pub(crate) tabs: &'t str,
}

/// The words of a text, in order.
#[derive(Clone)]
pub(crate) struct Words<'a, 't> {
    setter: Setter<'a>,
    text: &'t str,
    /// Where its next character is.
    at: usize,
    /// What its ASCII letters take (`Setter::plain`) when two that touch part only where `parts` says.
    plain: Option<&'a [f32; 128]>,
    /// The character that ended the previous word was collapsible white space.
    spaced: bool,
    /// The style keeps spaces: each takes a space's advance (`gap`, since the previous word, whose text starts at
    /// `from`; `tabbed` when a kept tab is in it).
    keeps: bool,
    gap: f64,
    from: usize,
    tabbed: bool,
    /// `gap` up to the first separator that never collapses in it, and what collapsed spaces add after the last one.
    lead: Option<f64>,
    tail: f64,
    /// `white-space: break-spaces`: white space is letters a line may break after (CSS Text 3 §3).
    letters: bool,
    /// Lines do not wrap in it: a word goes on past what would be a break inside it.
    whole: bool,
    space: f64,
    /// The previous word's last character, and whether it ended at a break inside a word (the next word touches it).
    last: Option<char>,
    joined: bool,
    /// The font has kerning pairs.
    kerns: bool,
    /// How the last word kerns with the space after it is in its width and that space's already.
    counted: bool,
    /// It is set in a right-to-left context, and the last letter before the text ([`Words::across`]).
    right_to_left: bool,
    led: Option<char>,
    /// The text's only word was a zero-width space.
    held: bool,
    /// A zero-width space ended the previous word; and one came between the previous word and the last one read (after
    /// the last one, once every word is read): a break opportunity there.
    zero: bool,
    broke: bool,
}

impl<'t> Words<'_, 't> {
    /// Its words are cut where lines may break inside them, or not (`white-space: nowrap`, `pre`).
    pub(crate) fn wrapping(mut self, wraps: bool) -> Self {
        self.whole = !wraps;
        self
    }

    /// The last letter of the texts before it on its lines.
    pub(crate) fn after(mut self, letter: Option<char>) -> Self {
        self.led = letter;
        self
    }

    /// Its context is right to left ([`Words::across`]).
    pub(crate) fn in_right_to_left(mut self, right_to_left: bool) -> Self {
        self.right_to_left = right_to_left;
        self
    }

    /// How the white space before `at` kerns with `last` before it and with `next` after it. Chromium 152 shapes a text
    /// by runs of one direction and one script, and nothing kerns from one to the next: white space is of the script of
    /// the letter before it, wherever that is (`Привет W` has none of the pair of a space and a `W`, `abc W` has it), and
    /// of the direction of the letters on its two sides, or of its context's when they differ.
    fn across(&self, last: Option<char>, next: Option<char>, at: usize) -> f64 {
        use crate::bidi::{Class, class_of};
        let before = last.map_or(0.0, |last| self.setter.kern(last, ' '));
        let after = next.map_or(0.0, |next| self.setter.kern(' ', next));
        if before == 0.0 && after == 0.0 {
            return 0.0;
        }
        // (Not looked for far, so that a text without a letter is not read again for each of its spaces.)
        let letter = |c: char| script::of(c).map(|script| (script, matches!(class_of(c), Class::R | Class::Al)));
        let left = self.text[..at].chars().rev().take(64).chain(self.led).find_map(letter);
        let right = self.text[at..].chars().take(64).find_map(letter);
        let turned = match (left, right) {
            (Some((_, left)), Some((_, right))) if left == right => left,
            _ => self.right_to_left,
        };
        let with = |side: Option<(u8, bool)>| side.is_none_or(|(_, side)| side == turned);
        let one_script = left.is_none() || right.is_none() || left.map(|(script, _)| script) == right.map(|(script, _)| script);
        (if with(left) { before } else { 0.0 }) + if with(right) && one_script { after } else { 0.0 }
    }

    /// Once every word is read: the collapsed spaces after the last one, one space's advance for each run of white
    /// space (zero-width spaces part the runs); none when spaces are kept (`trailing`), those after the last separator
    /// that never collapses when there is one.
    pub(crate) fn trailing_collapsed(&self) -> f64 {
        match self.lead {
            _ if self.keeps => 0.0,
            Some(_) => self.tail,
            None => self.gap,
        }
    }

    /// Whether a zero-width space came before the word just read, since the one before it or the text's start; once
    /// every word is read, after the last one.
    pub(crate) fn broke(&self) -> bool {
        self.broke
    }

    /// Once every word is read: the kept spaces after the last one, and the collapsed one before them (none when spaces
    /// collapse, but for separators that never do).
    pub(crate) fn trailing(&self) -> (f64, f64) {
        match self.lead {
            _ if self.keeps => (0.0, self.gap),
            Some(lead) => (lead, self.gap - lead - self.tail),
            None => (0.0, 0.0),
        }
    }

    /// Once every word is read: the text of the kept spaces after the last one when it holds a tab (`Word::tabs`).
    pub(crate) fn trailing_tabs(&self) -> &'t str {
        if self.tabbed { &self.text[self.from..] } else { "" }
    }

    /// The last character of the last word read, if any.
    pub(crate) fn last_char(&self) -> Option<char> {
        self.last
    }

    /// Whether how that word kerns with the space after it is counted already.
    pub(crate) fn kerned(&self) -> bool {
        self.counted
    }

    /// Whether `word` (one of these words) ends the text: nothing, not even white space, comes after it.
    pub(crate) fn ends_text(&self, word: &Word<'_>) -> bool {
        word.text.as_bytes().as_ptr_range().end == self.text.as_bytes().as_ptr_range().end
    }
}

impl<'t> Iterator for Words<'_, 't> {
    type Item = Word<'t>;

    fn next(&mut self) -> Option<Word<'t>> {
        let mut spaced = std::mem::take(&mut self.spaced);
        let mut gap = std::mem::take(&mut self.gap);
        let joined = std::mem::take(&mut self.joined);
        let mut zero = std::mem::take(&mut self.zero);
        let counted = std::mem::take(&mut self.counted);
        let mut tabbed = std::mem::take(&mut self.tabbed);
        let mut lead = self.lead.take();
        let mut tail = 0.0;
        let keeps = self.keeps;
        // In a run of collapsible white space: only a space right after another one collapses (CSS Text 3 §4.1.1), so
        // the spaces a zero-width space parts each take room, as Chromium's
        // `InlineItemsBuilder::AppendCollapseWhitespace` keeps them (Edge 158, WPT CSS2 `white-space-normal-005`:
        // `X<span>&#x200B; &#x200B; &#x200B; &#x200B;</span>X` has a span three spaces wide).
        let mut run = spaced;
        let (start, first) = loop {
            let Some((index, character)) = self.read() else {
                // Kept spaces after the last word stay for `trailing`, collapsed ones for `trailing_collapsed`.
                (self.spaced, self.gap, self.broke) = (spaced, gap, zero);
                (self.tabbed, self.lead, self.tail, self.counted) = (tabbed, lead, tail, counted);
                return None;
            };
            match self.space_of(character) {
                None if character == ZERO_WIDTH_SPACE => {
                    // Alone in its text, but for white space, it holds a line as a word does (`<div>&#x200B;</div>` is
                    // a line high in Chromium).
                    if start_of_text(self.last, self.held) && self.text[index..].chars().all(|c| c == ZERO_WIDTH_SPACE || collapsible(c)) {
                        self.held = true;
                        break (index, character);
                    }
                    (zero, run) = (true, false)
                }
                None => break (index, character),
                Some(true) => {
                    spaced = true;
                    tabbed |= keeps && character == '\t';
                    if keeps || !run {
                        gap += self.space;
                        tail += self.space;
                    }
                    run = true;
                }
                Some(false) => {
                    lead.get_or_insert(gap);
                    gap += self.setter.character(character);
                    (run, tail) = (false, 0.0);
                }
            }
        };
        self.broke = zero;
        let tabs = if tabbed { &self.text[self.from..start] } else { "" };
        let mut width = self.setter.character(first);
        let mut end = self.text.len();
        let (mut current, mut after) = (first, start + first.len_utf8());
        let mut previous: Option<char> = None;
        let wrap = self.setter.style.wrap;
        loop {
            // Most of a text: ASCII letters that touch, which no line breaks between.
            if let Some(set) = self.plain {
                let letter_spacing = self.setter.style.letter_spacing;
                let bytes = self.text.as_bytes();
                while let Some(&next) = bytes.get(after)
                    && current.is_ascii()
                    && !parts(current as u8, next)
                {
                    let character = next as char;
                    if self.kerns && !self.setter.font.apart(current, character) {
                        width += self.setter.kerned(current, character);
                    }
                    width += f64::from(set[usize::from(next & 127)]) + letter_spacing;
                    previous = Some(current);
                    (current, after) = (character, after + 1);
                }
                self.at = after;
            }
            // A break inside the word, after `current`: the word ends with it.
            if !self.whole
                && let Some(next) = self.text[after..].chars().next()
                && kept_break(self.letters, current, next, wrap).unwrap_or_else(|| {
                    may_break_after(current, next) && breaks_after(previous, current, next)
                        // Past ASCII (CJK text breaks between its letters), or wherever the style has it.
                        || breaks_touching(&self.text[..after], &self.text[after..], current, next, wrap)
                })
            {
                end = after;
                self.joined = true;
                break;
            }
            let Some((index, character)) = self.read() else {
                break;
            };
            let space = self.space_of(character);
            if space.is_some() || character == ZERO_WIDTH_SPACE {
                self.spaced = space == Some(true);
                self.zero = space.is_none();
                self.tabbed = keeps && character == '\t';
                // The word kerns with the space after it, wherever the line ends: the first letter's share of the pair is
                // in its width, the rest in the space's. (A collapsed space that ends the text: the reader of the texts
                // knows whether anything follows it.)
                self.counted = self.kerns
                    && space == Some(true)
                    && !self.tabbed
                    && (keeps || self.text[self.at..].chars().any(|c| !collapsible(c)));
                let pair = if self.counted { self.across(Some(current), None, self.at) } else { 0.0 };
                let second = self.setter.font.second_share(pair);
                width += pair - second;
                self.gap = match space {
                    Some(true) => self.space + second,
                    Some(false) => {
                        self.lead = Some(0.0);
                        self.setter.character(character)
                    }
                    None => 0.0,
                };
                end = index;
                break;
            }
            if self.kerns {
                width += self.setter.kern(current, character);
            }
            width += self.setter.character(character);
            previous = Some(current);
            (current, after) = (self.setter.passed(current, character), index + character.len_utf8());
        }
        self.from = end;
        // A line may break after the zero-width space that holds it.
        self.zero |= first == ZERO_WIDTH_SPACE;
        let last = self.last.replace(current);
        // Kerning with what is before it: across the space (the pairs with a space), or with the word it touches.
        let kerning = match last {
            Some(last) if spaced && !counted => self.across(Some(last), Some(first), start),
            // (A text's first word kerns with the space before it too.)
            _ if spaced => self.across(None, Some(first), start),
            Some(last) if joined => self.setter.kern(last, first),
            _ => 0.0,
        };
        // Kept spaces take their advances; collapsed ones one space's.
        let joiner = if keeps && gap <= 0.0 && !joined { gap } else { gap + kerning };
        Some(Word {
            text: &self.text[start..end],
            width,
            joiner,
            spaced,
            kept: match lead {
                _ if joined => 0.0,
                _ if keeps => joiner,
                Some(lead) => joiner - lead,
                None => 0.0,
            },
            tabs,
        })
    }
}

/// Whether no word came from a text yet, its last word's last character `last`; `held`: but a zero-width space.
fn start_of_text(last: Option<char>, held: bool) -> bool {
    last.is_none() && !held
}

impl Words<'_, '_> {
    /// Whether white space or another word follows the last word read, for sure: not zero-width spaces, nor spaces that
    /// never collapse, that may end the text.
    #[inline]
    pub(crate) fn goes_on(&self) -> bool {
        match self.text.as_bytes().get(self.from) {
            None => false,
            Some(&next) if next < 128 => true,
            Some(_) => self.text[self.from..].chars().next().is_some_and(|next| next != ZERO_WIDTH_SPACE && !separator(next)),
        }
    }

    /// Whether every character of its text is read.
    pub(crate) fn at_end(&self) -> bool {
        self.at == self.text.len()
    }

    /// The next character, and where it is.
    #[inline]
    fn read(&mut self) -> Option<(usize, char)> {
        let at = self.at;
        let character = self.text[at..].chars().next()?;
        self.at += character.len_utf8();
        Some((at, character))
    }

    /// Whether `character` is white space that parts words: collapsible (kept when the style keeps spaces), or not (the
    /// other space separators, which hang at a line's end as kept spaces do). None is when it is a letter.
    fn space_of(&self, character: char) -> Option<bool> {
        if self.letters {
            None
        } else if collapsible(character) {
            Some(true)
        } else {
            separator(character).then_some(false)
        }
    }
}

/// The words of a text run in an inline formatting context; `spaced` on the first one is white space before it.
pub(crate) fn run_words<'a>(font: &'a Font, style: &'a TextStyle, text: &'a str) -> Words<'a, 'a> {
    Setter::new(font, style).words(text)
}

/// The content area of `font` set with `style`: its ascent above the baseline and its descent below, scaled.
pub(crate) fn content_area(font: &Font, style: &TextStyle) -> (f64, f64) {
    let metrics = font.metrics;
    let scale = style.font_size / metrics.pixel_size;
    (metrics.ascent * scale, -metrics.descent * scale)
}

/// The font's traits with `style`, their heights scaled.
pub(crate) fn scaled_traits(font: &Font, style: &TextStyle) -> FontTraits {
    let FontTraits { over, under, em_ascent, split_kerning, upright } = font.traits;
    let scale = style.font_size / font.metrics.pixel_size;
    FontTraits { over: over * scale, under: under * scale, em_ascent: em_ascent * scale, split_kerning, upright: upright * scale }
}

/// Its capitals' height with `style`: its ascent where the font does not say one (CSS Values 4 §6.1.1).
pub(crate) fn cap_height(font: &Font, style: &TextStyle) -> f64 {
    let metrics = font.metrics;
    let height = if metrics.cap_height > 0.0 { metrics.cap_height } else { metrics.ascent };
    height * style.font_size / metrics.pixel_size
}

/// The font's x-height with `style`: half the size where the font does not say one (CSS Values 4 §6.1.1).
pub(crate) fn x_height(font: &Font, style: &TextStyle) -> f64 {
    let scale = style.font_size / font.metrics.pixel_size;
    font.x_height().map_or(style.font_size / 2.0, |height| height * scale)
}

/// The kerning after `left` when `right` follows it in `font` with `style`, scaled.
pub(crate) fn kern(font: &Font, style: &TextStyle, left: char, right: char) -> f64 {
    Setter::new(font, style).kern(left, right)
}

/// `kern` without the room `text-autospace` puts between them.
pub(crate) fn kern_alone(font: &Font, style: &TextStyle, left: char, right: char) -> f64 {
    Setter::new(font, style).kerned(left, right)
}

/// How much of a word's `width`, `text` set in `style`, does not follow its font's size (`text-fit`): the spacings that are
/// lengths.
#[inline(never)]
pub(crate) fn unfitted_width(style: &TextStyle, text: &str) -> f64 {
    let letters = if style.fit.letters { 0.0 } else { style.letter_spacing };
    let words = if style.fit.words { 0.0 } else { style.word_spacing };
    if letters == 0.0 && words == 0.0 {
        return 0.0;
    }
    let of = |character: char| match character {
        ' ' | '\u{a0}' => letters + words,
        character if ignorable(character) || justify::cursive(character) => 0.0,
        _ => letters,
    };
    text.chars().map(of).sum()
}

/// A collapsed space's advance in `font` with `style`.
pub(crate) fn space_advance(font: &Font, style: &TextStyle) -> f64 {
    Setter::new(font, style).character(' ')
}

/// The width of kept white space `gap` that holds a tab (`Word::tabs`), `x` from its line's start; `stops`: its block
/// container's, its own when that has no font.
pub(crate) fn gap_width(font: &Font, style: &TextStyle, gap: &str, x: f64, stops: Option<Stops>) -> f64 {
    let setter = Setter::new(font, style);
    setter.gap_between(gap, x, stops.unwrap_or_else(|| setter.stops()))
}

#[cfg(test)]
thread_local! {
    /// How many bytes of words were measured (`Setter::measured`): what a test counts.
    pub(crate) static MEASURED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The width of `text` set as one word in `font` with `style`.
pub(crate) fn word_width(font: &Font, style: &TextStyle, text: &str) -> f64 {
    Setter::new(font, style).word_width(text)
}

/// Where a word of `text` breaks to fit `room` (`overflow-wrap`): the length in bytes of its start that stays
/// (`Setter::split_word`); `None` when it cannot break.
pub(crate) fn split_point(font: &Font, style: &TextStyle, text: &str, room: f64) -> Option<usize> {
    Setter::new(font, style).split_at(text, room)
}

/// The widths of the two parts of the word `text`, `width` wide, cut after its first `head` bytes (`Setter::cut_widths`).
pub(crate) fn cut_widths(font: &Font, style: &TextStyle, text: &str, width: f64, head: usize) -> (f64, f64) {
    Setter::new(font, style).cut_widths(text, width, head)
}

/// Whether `text` is nothing but white space and zero-width spaces: it may hold no word.
pub(crate) fn wordless(text: &str) -> bool {
    text.chars().all(|c| collapsible(c) || separator(c) || c == ZERO_WIDTH_SPACE)
}

/// Whether `text` holds collapsible white space.
pub(crate) fn has_space(text: &str) -> bool {
    text.chars().any(collapsible)
}

/// Whether `text` ends with collapsible white space.
pub(crate) fn ends_spaced(text: &str) -> bool {
    text.chars().next_back().is_some_and(collapsible)
}

/// A word of a justified line, in the parts `shares` give room around (`Setter::stretch`).
pub(crate) fn stretch_word<'t>(font: &Font, style: &TextStyle, word: &'t str, shares: &mut Shares, part: &mut dyn FnMut(&'t str, f64, f64, f64)) {
    Setter::new(font, style).stretch(false, word, shares, part);
}

/// Draws `word`'s glyphs from `x` (an inline formatting context sets runs word by word).
pub(crate) fn place_word(
    font: &Font,
    style: &TextStyle,
    word: &str,
    x: f64,
    sink: &mut impl LineSink,
) {
    let mut x = x;
    Setter::new(font, style).place(word, &mut x, sink);
}

/// U+200B ZERO WIDTH SPACE: a line break opportunity (UAX #14 class ZW) that takes no room and draws nothing.
pub(crate) const ZERO_WIDTH_SPACE: char = '\u{200B}';

/// Whether a character is default-ignorable (Unicode's `Default_Ignorable_Code_Point`: the bidi controls, the zero-width
/// joiners and spaces, the soft hyphen, the variation selectors, ...): it takes no room, letter spacing included,
/// whatever glyph the font has for it, as HarfBuzz hides it and Chromium spaces no zero-width character (Edge 158 sets
/// `&#x202E;xxxx` in Ahem as wide as `xxxx`, WPT CSS2 `text-align-bidi-011`). Hangul fillers are left out, as HarfBuzz
/// leaves them.
pub(crate) fn ignorable(character: char) -> bool {
    matches!(
        character as u32,
        0xAD | 0x34F
            | 0x61C
            | 0x17B4..=0x17B5
            | 0x180B..=0x180F
            | 0x200B..=0x200F
            | 0x202A..=0x202E
            | 0x2060..=0x206F
            | 0xFE00..=0xFE0F
            | 0xFEFF
            | 0xFFF0..=0xFFF8
            | 0x1BCA0..=0x1BCA3
            | 0x1D173..=0x1D17A
            | 0xE0000..=0xE0FFF
    )
}

/// Whether no break may go between `last` and `character` inside a word: they are of one cluster (UAX #29), a character
/// and its marks, the two consonants a virama joins, an emoji and its tone. (After a zero width joiner: `joined`.)
fn joins(last: char, character: char) -> bool {
    character >= '\u{300}' && (line_break::holds_on(character) || character == '\u{200C}' || conjunct(last, character))
}

/// Whether `virama` is one, and joins the consonant before it to `character`, of the same script.
fn conjunct(virama: char, character: char) -> bool {
    matches!(virama, '\u{94D}' | '\u{9CD}' | '\u{ACD}' | '\u{B4D}' | '\u{C4D}' | '\u{D4D}' | '\u{17D2}') && character as u32 >> 7 == virama as u32 >> 7
}

/// `joins` between `before`, that `last` ends, and `character`. A zero width joiner joins an emoji to an emoji, a consonant and its
/// virama to a consonant, and nothing else: `a`, a joiner and `a` are two clusters, the joiner with the first one (Chromium 152 and
/// Edge 159, probed; WPT css-text `line-break-anywhere-overrides-uax-behavior-015`).
fn joined(before: &str, last: char, character: char) -> bool {
    if joins(last, character) {
        return true;
    }
    last == '\u{200D}'
        && character >= '\u{A9}'
        && (before.chars().rev().find(|&c| c != last).is_some_and(|virama| conjunct(virama, character))
            || line_break::pictograph(character) && before.chars().rev().find(|&c| !line_break::holds_on(c)).is_some_and(line_break::pictograph))
}

fn collapsible(character: char) -> bool {
    // (Not a form feed, a control character drawn as the others are: CSS Text 3 §4.)
    matches!(character, ' ' | '\t' | '\n' | '\r')
}

/// The other space separators a line breaks after (CSS Text 3 §4.1, UAX #14 class BA; not the no-break ones, nor the
/// ogham space mark, which is drawn): they never collapse, and hang at a line's end.
fn separator(character: char) -> bool {
    character >= '\u{2000}'
        && matches!(character, '\u{2000}'..='\u{2006}' | '\u{2008}'..='\u{200A}' | '\u{205F}' | '\u{3000}')
}

/// White space or another space separator: what `white-space: break-spaces` breaks lines after.
fn white(character: char) -> bool {
    collapsible(character) || separator(character) || character == OGHAM_SPACE
}

/// U+1680 OGHAM SPACE MARK: a space that is drawn, a line breaking after it (UAX #14 class BA).
const OGHAM_SPACE: char = '\u{1680}';

/// Whether a line may break between two characters that touch for the white space `white-space: break-spaces` keeps
/// (`letters`), `None` when they say nothing of it. As Chromium 152 breaks a box of two letters: after each space and
/// each ideographic one (`xx_|_|xx`), after the last of the other separators in a row (`xx..|xx`, U+2000 two times), and
/// before none of them but with `line-break: anywhere`.
fn kept_break(letters: bool, character: char, next: char, wrap: TextWrap) -> Option<bool> {
    if !letters {
        return None;
    }
    if white(character) {
        return Some(collapsible(character) || character == '\u{3000}' || !white(next));
    }
    (white(next) && wrap.line_break != LineBreak::Anywhere).then_some(false)
}

/// Whether a line may break between `before`, that `character` ends, and `after`, that `next` starts, past ASCII (its own
/// pairs are `breaks_after`'s) or as the style has it.
fn breaks_touching(before: &str, after: &str, character: char, next: char, wrap: TextWrap) -> bool {
    if wrap.line_break == LineBreak::Anywhere {
        return !collapsible(next) && next != ZERO_WIDTH_SPACE && !ignorable(next) && !joined(before, character, next);
    }
    // Most of a text: words of Latin letters.
    if character < '\u{250}' && next < '\u{250}' && !wrap.breaks_all() {
        if character.is_ascii() && next.is_ascii() || character.is_alphanumeric() && next.is_alphanumeric() {
            return false;
        }
    } else if character.is_ascii() && next.is_ascii() {
        return line_break::breaks_letters(before, character, next);
    }
    line_break::breaks(before, after, wrap)
}

/// Whether a line may break between two ASCII characters of a word, `previous` before them: Blink's table, asked of
/// Chromium 152 for every pair in a box of no width (2026-12-23):
/// - after a hyphen, before a letter, another hyphen, an opening bracket, a quote or a symbol (`well-|known`, `a-|(b`), and
///   before a digit when an ASCII letter or digit comes before the hyphen (`2020-|11-|25`; a minus sign keeps its number);
///   not before closing punctuation, a slash or a dollar sign;
/// - after a question mark, before a letter, a digit, an opening bracket or a symbol (`?a=1&b` breaks after its `?`);
/// - before `(`, `<`, `[` and `{`, after a symbol or punctuation that closes something (`f()|(x)`, `a,|[b`), not after a
///   letter or a digit (`f(x)`, `a[0]`), an apostrophe, a slash, `$`, `@`, `^`, `_`, a backquote or an opening bracket;
/// - nowhere else: `and/or`, `km/h` and `http://example.com/path/file` stay whole.
fn breaks_after(previous: Option<char>, character: char, next: char) -> bool {
    match character {
        '-' if next.is_ascii_digit() => previous.is_some_and(|before| before.is_ascii_alphanumeric()),
        '-' => next.is_ascii_graphic() && !matches!(next, '.' | ',' | ':' | ';' | '!' | '?' | ')' | ']' | '}' | '/' | '$'),
        '?' => {
            next.is_ascii_graphic()
                && !matches!(next, '!' | '"' | '\'' | ')' | ',' | '.' | '/' | ':' | ';' | '?' | ']' | '}')
        }
        '!' | '"' | '#' | '%' | '&' | ')' | '*' | '+' | ',' | '.' | ':' | ';' | '=' | '>' | '\\' | ']' | '|' | '}' | '~' => {
            matches!(next, '(' | '<' | '[' | '{')
        }
        _ => false,
    }
}

/// Whether the walk over a word's letters (`Words::next`) stops between two that touch, `character` an ASCII one: at a
/// space, at what is past ASCII, or where a line may break (`may_break_after`).
#[inline]
fn parts(character: u8, next: u8) -> bool {
    const ENDS: u8 = 1;
    const STARTS: u8 = 2;
    const KIND: [u8; 256] = {
        let mut kind = [0; 256];
        let mut at = 128;
        while at < 256 {
            kind[at] = STARTS;
            at += 1;
        }
        let starts = b" \t\n\r(<[{";
        let mut at = 0;
        while at < starts.len() {
            kind[starts[at] as usize] = STARTS;
            at += 1;
        }
        kind[b'-' as usize] = ENDS;
        kind[b'?' as usize] = ENDS;
        kind
    };
    KIND[usize::from(character)] & ENDS != 0 || KIND[usize::from(next)] & STARTS != 0
}

/// Whether `breaks_after` may answer for a pair: a look at two characters, for each of a text.
fn may_break_after(character: char, next: char) -> bool {
    matches!(character, '-' | '?') || matches!(next, '(' | '<' | '[' | '{')
}

/// The soft hyphen: a line may break after it, a hyphen then drawn there.
pub(crate) const SOFT_HYPHEN: char = '\u{AD}';

/// What an atomic inline is to the text around it.
pub(crate) const OBJECT: &str = "\u{FFFC}";

/// Whether a line may break between two texts that touch, `before` then `after`: for what they are (`line_break`), as the
/// style has it (`word-break: break-all`, `line-break: anywhere`), after a hyphen, and around the white space the first
/// one's `break-spaces` keeps (`letters`). `earlier`: what touches `before` in the text before it.
pub(crate) fn breaks_across((earlier, before): (Option<char>, &str), after: &str, wrap: TextWrap, letters: bool) -> bool {
    // (One character is looked at with the one before it, both past any allocation.)
    let mut both = [0; 8];
    let before = match (earlier, before.chars().next()) {
        (Some(earlier), Some(only)) if only.len_utf8() == before.len() => {
            let at = earlier.encode_utf8(&mut both).len();
            let end = at + only.encode_utf8(&mut both[at..]).len();
            std::str::from_utf8(&both[..end]).unwrap_or(before)
        }
        _ => before,
    };
    let mut back = before.chars().rev();
    let (Some(character), Some(next)) = (back.next(), after.chars().next()) else { return false };
    let previous = back.next();
    if let Some(breaks) = kept_break(letters, character, next, wrap) {
        return breaks;
    }
    if breaks_after(previous, character, next) {
        return true;
    }
    if character < '\u{A0}' && next < '\u{A0}' && wrap.line_break != LineBreak::Anywhere && !wrap.breaks_all() {
        return false;
    }
    // A quote alone in its text: a closing one is taken as closing CJK text where such a text follows, an opening one as
    // opening it.
    let closing = previous.is_none() && matches!(character, '\u{2019}' | '\u{201D}');
    let opening = after.chars().nth(1).is_none() && matches!(next, '\u{2018}' | '\u{201C}');
    if closing || opening {
        let before = if closing { format!("漢{before}") } else { before.to_owned() };
        let after = if opening { format!("{after}漢") } else { after.to_owned() };
        return breaks_touching(&before, &after, character, next, wrap);
    }
    breaks_touching(before, after, character, next, wrap)
}

/// The room of the hyphen drawn where a line breaks at a soft hyphen.
pub(crate) fn hyphen_width(font: &Font, style: &TextStyle) -> f64 {
    Setter::new(font, style).hyphen()
}

/// `style` for the hyphen: its letters are not spaced (Chromium 152).
pub(crate) fn hyphen_style(style: &TextStyle) -> TextStyle {
    TextStyle { letter_spacing: 0.0, word_spacing: 0.0, ..*style }
}

impl<'a> Setter<'a> {
    fn new(font: &'a Font, style: &'a TextStyle) -> Self {
        let scale = style.font_size / font.metrics.pixel_size;
        let plain = font.set.as_deref().filter(|_| scale == 1.0 && style.orientation != TextOrientation::Upright);
        Setter { font, style, scale, plain }
    }

    fn scale(&self) -> f64 {
        self.scale
    }

    #[inline]
    fn character(&self, character: char) -> f64 {
        if let Some(set) = self.plain
            && let Some(&advance) = set.get(character as usize)
            && !matches!(character, ' ' | '\t')
        {
            return f64::from(advance) + self.style.letter_spacing;
        }
        self.any_character(character)
    }

    #[inline(never)]
    fn any_character(&self, character: char) -> f64 {
        if !character.is_ascii() && ignorable(character) {
            return 0.0;
        }
        let separator = match character {
            ' ' | '\u{a0}' => self.style.word_spacing,
            '\t' => return self.tab(0.0, self.stops()),
            _ => 0.0,
        };
        shaped(self.advance(character)) + self.spacing(character) + separator
    }

    /// How far `character` alone takes its line on: the font's advance, but where it stands upright on a vertical line.
    fn advance(&self, character: char) -> f64 {
        let advance = self.font.advance(character);
        let upright = self.font.traits.upright;
        let advance = if upright > 0.0 && advance > 0.0 && self.style.orientation.stands(character) { upright } else { advance };
        advance * self.scale()
    }

    /// The letter spacing after `character`: none after a letter that joins the next one, whose word it would part
    /// (CSS Text 3 §8.2, "cursive scripts"; Chromium 152).
    fn spacing(&self, character: char) -> f64 {
        if self.style.letter_spacing != 0.0 && justify::cursive(character) { 0.0 } else { self.style.letter_spacing }
    }

    /// The hyphen at a line's end, its letters not spaced (`hyphen_style`): a whole number of layout units, as Blink's
    /// (`HyphenResult`, snapped apart from its text).
    fn hyphen(&self) -> f64 {
        ceil_unit(match self.style.hyphen.text() {
            "-" => self.character('-') - self.style.letter_spacing,
            text => word_width(self.font, &hyphen_style(self.style), text),
        })
    }

    fn place_hyphen(&self, x: &mut f64, sink: &mut impl LineSink) {
        Setter::new(self.font, &hyphen_style(self.style)).place(self.style.hyphen.text(), x, sink);
    }

    /// A tab's advance `x` from its line's start: to the next tab stop, or the one after it when that is nearer than half
    /// a space (CSS Text 3 §4.2; Chromium's `Font::TabWidth`).
    fn tab(&self, x: f64, stops: Stops) -> f64 {
        let stop = match self.style.wrap.tab {
            TabSize::Spaces(spaces) => f64::from(spaces) * stops.space,
            TabSize::Pixels(pixels) => f64::from(pixels),
        };
        if stop <= 0.0 {
            return stops.letter;
        }
        let left = stop - x.rem_euclid(stop);
        if left < self.advance(' ') / 2.0 { left + stop } else { left }
    }

    /// The tab stops of a text alone in its container, which has its font.
    fn stops(&self) -> Stops {
        Stops { space: self.character(' '), letter: self.style.letter_spacing }
    }

    /// The width of kept white space `gap` (`Word::tabs`) that starts `x` from its line's start.
    pub(crate) fn gap_width(&self, gap: &str, x: f64) -> f64 {
        self.gap_between(gap, x, self.stops())
    }

    fn gap_between(&self, gap: &str, x: f64, stops: Stops) -> f64 {
        gap.chars().fold(x, |at, character| {
            at + if character == '\t' { self.tab(at, stops) } else { self.character(character) }
        }) - x
    }

    /// A word's joiner on a line `x` wide before it.
    fn joiner(&self, word: &Word<'_>, x: f64) -> f64 {
        if word.tabs.is_empty() { word.joiner } else { self.gap_width(word.tabs, x) }
    }

    /// The kept spaces after a paragraph's last word, on a line `x` wide before them with `room` for them: they take
    /// what they fill of it, and hang past it but where spaces take room (`counts_trailing`).
    fn trailing(&self, words: &Words<'_, '_>, x: f64, room: f64) -> f64 {
        let (lead, kept) = words.trailing();
        let tabs = words.trailing_tabs();
        let width = if !tabs.is_empty() {
            self.gap_width(tabs, x)
        } else if kept > 0.0 {
            lead + kept
        } else {
            return 0.0;
        };
        if self.style.white_space.counts_trailing() { width } else { width.min(room.max(0.0)) }
    }

    /// The kerning after `left` when `right` follows it, scaled.
    fn kern(&self, left: char, right: char) -> f64 {
        if self.style.autospace {
            return self.kerned(left, right) + autospace::between(left, right) * self.style.font_size;
        }
        self.kerned(left, right)
    }

    #[inline]
    fn kerned(&self, left: char, right: char) -> f64 {
        if self.font.apart(left, right) { 0.0 } else { self.pair(left, right) }
    }

    #[inline(never)]
    fn pair(&self, left: char, right: char) -> f64 {
        if self.style.kerning == FontKerning::None {
            return 0.0;
        }
        let adjustment = self.font.kern(left, right);
        // (Characters one under the other are not kerned.)
        if adjustment == 0.0 || self.style.orientation.stands(left) || self.style.orientation.stands(right) {
            0.0
        } else {
            adjustment * self.scale()
        }
    }

    fn line_height(&self) -> f64 {
        match self.style.line_height {
            LineHeight::Normal => {
                let metrics = self.font.metrics;
                (metrics.ascent - metrics.descent + metrics.line_gap) * self.scale()
            }
            // In Chromium's 1/64 px layout unit (`ComputedLineHeightAsFixed`), a length rounded. A number is a float
            // percent (`Length::Percent`, the number times 100) of the font size rounded to the unit
            // (`ComputedFontSizeAsFixed`), multiplied then divided by 100 in floats and truncated
            // (`MinimumValueForLength`). Edge 158: 1.2 at 16 px is 19.1875, 1.3 at 20 px 26, 2.5 at 20.8 px 51.984375
            // (of 20.796875); 19.2px is 19.203125.
            LineHeight::Number(multiple) => {
                let screen = screen();
                let size = ((self.style.font_size * screen) as f32 * 64.0).round() / 64.0;
                let height = size * (multiple * 100.0) as f32 / 100.0;
                (f64::from(height) * 64.0).trunc() / 64.0 / screen
            }
            LineHeight::Length(length) => of_units(in_units(length).round()),
        }
    }

    /// The words of `text`, in order.
    fn words<'t>(self, text: &'t str) -> Words<'a, 't> {
        Words {
            setter: self,
            text,
            at: 0,
            plain: self.plain.filter(|_| {
                self.style.white_space != WhiteSpace::BreakSpaces
                    && self.style.wrap.line_break != LineBreak::Anywhere
                    && !self.style.wrap.breaks_all()
            }),
            spaced: false,
            keeps: self.style.white_space.keeps_spaces(),
            gap: 0.0,
            space: self.character(' '),
            last: None,
            joined: false,
            from: 0,
            tabbed: false,
            lead: None,
            tail: 0.0,
            letters: self.style.white_space == WhiteSpace::BreakSpaces,
            whole: false,
            kerns: self.font.kerns() && self.style.kerning != FontKerning::None || self.style.autospace,
            zero: false,
            broke: false,
            counted: false,
            right_to_left: false,
            led: None,
            held: false,
        }
    }

    /// Whether `text` has neither a word nor white space that never collapses.
    fn blank(self, text: &str) -> bool {
        let mut words = self.words(text);
        words.next().is_none() && words.trailing().1 == 0.0
    }

    /// The paragraphs of `text` that make lines: the whole text when it has a word, when newlines collapse; else its
    /// segments between newlines, but the empty one after a final newline (an empty text is one empty line) and, in
    /// `pre-line`, a last one of white space only.
    pub(crate) fn paragraphs<'t>(self, text: &'t str) -> Paragraphs<'a, 't> {
        Paragraphs {
            setter: self,
            text,
            segments: segments(text),
            first: true,
        }
    }

    /// Where a line `room` narrower than its width goes, and the room each of its `spaces` takes when justified
    /// (`last`: a paragraph's last line, which `text-align-last` places).
    fn align(&self, room: f64, last: bool, spaces: usize) -> (f64, f64) {
        match self.style.align_last.of_line(self.style.align, last) {
            _ if room <= 0.0 => (0.0, 0.0),
            TextAlign::Start => (0.0, 0.0),
            TextAlign::End => (room, 0.0),
            TextAlign::Center => (half_unit(room), 0.0),
            TextAlign::Justify if spaces > 0 => (0.0, room / spaces as f64),
            TextAlign::Justify => (0.0, 0.0),
        }
    }

    /// Sets one paragraph's lines within `limit` (`set`); returns how many.
    fn set_paragraph(&self, text: &str, limit: f64, sink: &mut impl LineSink) -> usize {
        let white_space = self.style.white_space;
        let wraps = white_space.wraps();
        let mut words = self.words(text);
        let Some(mut first) = words.next() else {
            if !white_space.keeps_newlines() && words.trailing().1 == 0.0 {
                // Collapsible white space only: no line.
                return 0;
            }
            // A line of white space only: kept spaces, or nothing between two newlines.
            let width = self.trailing(&words, 0.0, limit).max(0.0);
            let (offset, _) = self.align(limit - width, true, 0);
            sink.end_line(offset, width);
            return 1;
        };
        // Kept spaces before a paragraph's first word indent it; a wrapped line starts at its first word.
        let mut indent = if first.tabs.is_empty() { first.kept } else { self.gap_width(first.tabs, 0.0) };
        let mut lines = 0;
        let breaks = self.style.wrap.breaks_overflowing() && wraps;
        // A text leaf set alone (a field's value or placeholder, a flex item's text) with right-to-left text: its base
        // direction is its first strong character's (UAX #9 P2 and P3, as `dir=auto`), its lines reordered.
        let reorders = !text.is_ascii() && crate::bidi::has_right_to_left(text);
        let level = u8::from(reorders && matches!(crate::bidi::text_class(text), crate::bidi::Class::R | crate::bidi::Class::Al));
        let shares_out = (self.style.align == TextAlign::Justify || self.style.align_last == TextAlignLast::Justify)
            && (self.style.justify == TextJustify::None || stretches(self.style.justify, text));
        loop {
            // A first word too wide for the line breaks where it overflows: the rest starts the next line.
            let mut next = None;
            if breaks
                && ceil_unit(indent + first.width) > limit + unit() + FIT_EPSILON
                && let Some((head, rest)) = self.split_word(&first, limit - indent)
            {
                (first, next) = (head, Some(rest));
            }
            // The line: its first word, then those that fit after it.
            let rest = words.clone();
            let (mut width, mut count, mut spaces) = (indent + first.width, 0usize, 0usize);
            for word in words.by_ref().take(if next.is_some() { 0 } else { usize::MAX }) {
                let joiner = self.joiner(&word, width);
                if wraps && ceil_unit(width + joiner + word.width) > limit + unit() + FIT_EPSILON {
                    next = Some(word);
                    break;
                }
                width += joiner + word.width;
                count += 1;
                spaces += usize::from(word.spaced);
            }
            if next.is_none() {
                width += self.trailing(&words, width, limit - width);
            }
            // The hyphen of the soft one it breaks at, after its last word.
            let hyphen = next.is_some() && rest.clone().take(count).last().map_or(first.text, |word| word.text).ends_with(SOFT_HYPHEN);
            if hyphen {
                width += self.hyphen();
            }
            let width = ceil_unit(width.max(0.0));
            let (mut offset, mut share) = self.align(limit - width, next.is_none(), spaces);
            let mut x = offset + indent;
            // Room between its characters too.
            let line = || std::iter::once(first).chain(rest.clone().take(count));
            if shares_out && !reorders && limit > width && self.style.align_last.of_line(self.style.align, next.is_none()) == TextAlign::Justify {
                let mut counted = Shares::count(self.style.justify);
                for word in line() {
                    self.stretch(word.spaced, word.text, &mut counted, &mut |_, _, _, _| {});
                }
                let given = counted.met();
                (offset, share) = (0.0, if given > 0 { (limit - width) / given as f64 } else { 0.0 });
                let mut shares = Shares::give(counted, share);
                x = indent;
                let mut before = false;
                for word in line() {
                    if std::mem::replace(&mut before, true) {
                        x += self.joiner(&word, x);
                    }
                    self.stretch(word.spaced, word.text, &mut shares, &mut |part, room, _, after| {
                        x += room;
                        self.place(part, &mut x, sink);
                        x += after;
                    });
                }
                if hyphen {
                    self.place_hyphen(&mut x, sink);
                }
            } else
            // A line with right-to-left text goes where the bidi algorithm puts it; any other, or one too long or
            // without the memory to reorder, word after word.
            if !(reorders && self.place_reordered(&first, rest.clone().take(count), share, level, x, sink)) {
                self.place(first.text, &mut x, sink);
                for word in rest.take(count) {
                    x += self.joiner(&word, x - offset);
                    if word.spaced {
                        x += share;
                    }
                    self.place(word.text, &mut x, sink);
                }
                if hyphen {
                    self.place_hyphen(&mut x, sink);
                }
            }
            sink.end_line(offset, if share > 0.0 { limit } else { width });
            lines += 1;
            match next {
                Some(word) => {
                    first = word;
                    indent = 0.0;
                }
                None => return lines,
            }
        }
    }

    /// A word of a justified line in parts, each to the next room `shares` give: its text, the room before it, its width
    /// and the room after it. After the space before the word (`spaced`), which takes room of its own.
    pub(crate) fn stretch<'t>(&self, spaced: bool, word: &'t str, shares: &mut Shares, part: &mut dyn FnMut(&'t str, f64, f64, f64)) {
        let mut space = if spaced { shares.cluster(' ').1 } else { 0.0 };
        let (mut start, mut width, mut last) = (0, 0.0, None);
        let mut room = 0.0;
        for (at, character) in word.char_indices() {
            let holds = last.is_some_and(|last| joined(&word[..at], last, character));
            if !holds {
                let (before, after) = shares.cluster(character);
                // What comes before goes, up to the room between the two.
                if at > 0 && (room > 0.0 || before > 0.0) {
                    part(&word[start..at], std::mem::take(&mut space), width, room);
                    (start, width, last) = (at, 0.0, None);
                }
                space += before;
                room = after;
            }
            width += last.map_or(0.0, |last| self.kern(last, character)) + self.character(character);
            last = Some(last.map_or(character, |last| self.passed(last, character)));
        }
        if start < word.len() {
            part(&word[start..], space, width, room);
        }
    }

    /// Draws `word`'s glyphs from `x`, which it leaves after them.
    fn place(&self, word: &str, x: &mut f64, sink: &mut impl LineSink) {
        if (!self.font.kerns() || self.style.kerning == FontKerning::None) && !self.style.autospace {
            for character in word.chars() {
                // (A tab is a letter in `break-spaces`, with no glyph.)
                if character != '\t' {
                    sink.glyph(character, *x);
                }
                *x += self.character(character);
            }
            return;
        }
        let mut characters = word.chars().peekable();
        let mut last = None;
        while let Some(character) = characters.next() {
            if character != '\t' {
                sink.glyph(character, *x);
            }
            *x += self.character(character);
            last = last.map_or(Some(character), |last| Some(self.passed(last, character)));
            if let (Some(last), Some(&next)) = (last, characters.peek()) {
                *x += self.kern(last, next);
            }
        }
    }

    /// Places a line's words from `x` in the order the bidi algorithm gives their characters in a paragraph of base
    /// level `level` (`crate::bidi`, character by character, each with the marks that hold to it; a space between
    /// two words is a neutral as wide as their joiner, `share` more when justified), right-to-left characters
    /// mirrored (UAX #9 L4). No kerning across what is reordered. False, nothing placed, for a line past
    /// `inline::CHARACTER_UNITS` characters or without the memory to reorder it.
    fn place_reordered<'w>(
        &self,
        first: &Word<'w>,
        rest: impl Iterator<Item = Word<'w>> + Clone,
        share: f64,
        level: u8,
        x: f64,
        sink: &mut impl LineSink,
    ) -> bool {
        use crate::bidi::{self, Class};
        use crate::inline::{CHARACTER_UNITS, holds_to_previous, mirrored, with_room};
        // A unit: a cluster of a word (its bytes), or the space before a word (its width).
        enum Unit<'w> {
            Cluster(&'w str),
            Space(f64),
        }
        let words = std::iter::once((first.text, 0.0, false)).chain(rest.map(|word| (word.text, word.joiner, word.spaced)));
        let mut count = 0usize;
        for (text, _, _) in words.clone() {
            count = count.saturating_add(text.chars().take(CHARACTER_UNITS + 1).count() + 1);
            if count > CHARACTER_UNITS {
                return false;
            }
        }
        let (Some(mut units), Some(mut classes)) = (with_room::<Unit<'w>>(count), with_room::<Class>(count)) else {
            return false;
        };
        for (index, (text, joiner, spaced)) in words.enumerate() {
            let gap = joiner + if spaced { share } else { 0.0 };
            if index > 0 && gap != 0.0 {
                units.push(Unit::Space(gap));
            }
            let mut start = 0;
            for (at, character) in text.char_indices().skip(1) {
                if !holds_to_previous(character) {
                    units.push(Unit::Cluster(&text[start..at]));
                    start = at;
                }
            }
            units.push(Unit::Cluster(&text[start..]));
        }
        for unit in &units {
            classes.push(match unit {
                Unit::Cluster(cluster) => cluster.chars().next().map_or(Class::N, bidi::char_class),
                Unit::Space(_) => Class::N,
            });
        }
        let (Some(mut embedding), Some(mut levels), Some(mut order)) =
            (with_room::<u8>(units.len()), with_room::<u8>(units.len()), with_room::<usize>(units.len()))
        else {
            return false;
        };
        embedding.resize(units.len(), level);
        if !bidi::resolve(&classes, &embedding, level, &mut levels) {
            return false;
        }
        bidi::visual_order(&levels, &mut order);
        let mut x = x;
        for &unit in &order {
            match units[unit] {
                Unit::Space(width) => x += width,
                Unit::Cluster(cluster) => {
                    for character in cluster.chars() {
                        sink.glyph(if levels[unit] % 2 == 1 { mirrored(character) } else { character }, x);
                        x += self.character(character);
                    }
                }
            }
        }
        true
    }

    /// The width of `text` as a word: its characters' advances and the kerning between them.
    pub(crate) fn word_width(&self, text: &str) -> f64 {
        self.measured(text).0
    }

    /// `word_width`, and the character the one after `text` is beside.
    fn measured(&self, text: &str) -> (f64, Option<char>) {
        #[cfg(test)]
        MEASURED.set(MEASURED.get() + text.len());
        let mut characters = text.chars();
        let Some(mut last) = characters.next() else {
            return (0.0, None);
        };
        let mut width = self.character(last);
        for character in characters {
            width += self.kern(last, character) + self.character(character);
            last = self.passed(last, character);
        }
        (width, Some(last))
    }

    /// The widths of the two parts of `word`, `width` wide, cut at `at`: its start's, and the rest's, which keeps what the
    /// word's width has past its characters (the kerning with the next text). The rest is what the start leaves, not
    /// measured: a word of many lines is cut at each, and was measured to its end each time.
    fn cut_widths(&self, word: &str, width: f64, at: usize) -> (f64, f64) {
        let (head, rest) = word.split_at(at);
        let (before, last) = self.measured(head);
        let between = last.zip(rest.chars().next()).map_or(0.0, |(last, next)| self.kern(last, next));
        (before, width - before - between)
    }

    /// The character the one after `character` is beside, `last` being before it: `character`, or with `text-autospace` the
    /// one its mark is on.
    fn passed(&self, last: char, character: char) -> char {
        if self.style.autospace && crate::inline::holds_to_previous(character) { last } else { character }
    }

    /// A word wider than `room` broken where it overflows (`overflow-wrap`, CSS Text 3 §5.5): its longest start that
    /// fits (at least its first character, never before a combining mark nor around a joiner), and the rest (`cut_widths`).
    /// `None` when it cannot break.
    pub(crate) fn split_word<'t>(&self, word: &Word<'t>, room: f64) -> Option<(Word<'t>, Word<'t>)> {
        let at = self.split_at(word.text, room)?;
        let (head, rest) = word.text.split_at(at);
        let (before, after) = self.cut_widths(word.text, word.width, at);
        Some((
            Word {
                text: head,
                width: before,
                ..*word
            },
            Word {
                text: rest,
                width: after,
                joiner: 0.0,
                spaced: false,
                kept: 0.0,
                tabs: "",
            },
        ))
    }

    /// Where `split_word` cuts `word`.
    fn split_at(&self, word: &str, room: f64) -> Option<usize> {
        let fits = |width: f64| ceil_unit(width) <= room + unit() + FIT_EPSILON;
        let mut characters = word.char_indices();
        let (_, mut last) = characters.next()?;
        // The width of the start before `character`, and the last place a break may go whose start fits (the first
        // place at all when none does).
        let mut width = self.character(last);
        let mut cut: Option<usize> = None;
        for (index, character) in characters {
            if !joined(&word[..index], last, character) {
                if fits(width) || cut.is_none() {
                    cut = Some(index);
                }
                if !fits(width) {
                    break;
                }
            }
            width += self.kern(last, character) + self.character(character);
            last = character;
        }
        cut
    }

    /// The widest of a word's clusters (`joins`), each on a line of its own.
    fn widest_cluster(&self, word: &str) -> f64 {
        let (mut widest, mut cluster, mut last) = (f64::NEG_INFINITY, 0.0, None);
        for (at, character) in word.char_indices() {
            let width = self.character(character);
            cluster = if last.is_some_and(|last| joined(&word[..at], last, character)) { cluster + width } else { width };
            widest = widest.max(cluster);
            last = Some(character);
        }
        widest
    }

    /// (widest paragraph on one line, widest word, paragraph count).
    fn scan(&self, text: &str) -> (f64, f64, usize) {
        let white_space = self.style.white_space;
        // `overflow-wrap: anywhere` and `word-break: break-word`: min-content breaks between any two letters.
        let anywhere = self.style.wrap.breaks_anywhere() && white_space.wraps();
        let (mut one_line, mut widest, mut paragraphs) =
            (f64::NEG_INFINITY, f64::NEG_INFINITY, 0usize);
        for paragraph in self.paragraphs(text) {
            let mut words = self.words(paragraph);
            let mut line = 0.0;
            for (count, word) in words.by_ref().enumerate() {
                line = if count == 0 && word.tabs.is_empty() {
                    word.kept + word.width
                } else {
                    line + self.joiner(&word, line) + word.width
                };
                widest = widest.max(if anywhere {
                    self.widest_cluster(word.text)
                } else {
                    word.width
                });
            }
            let trailing = self.trailing(&words, line, f64::INFINITY);
            line += trailing;
            if !white_space.keeps_newlines() && widest == f64::NEG_INFINITY && trailing == 0.0 {
                // Collapsible white space only: no line.
                continue;
            }
            one_line = one_line.max(line);
            paragraphs += 1;
        }
        (one_line, widest, paragraphs)
    }

    /// Greedy lines within `limit`, paragraph by paragraph: (widest line, line count). A word wider than `limit` has
    /// a line of its own.
    fn wrap(&self, text: &str, limit: f64) -> (f64, usize) {
        let white_space = self.style.white_space;
        let breaks = self.style.wrap.breaks_overflowing() && white_space.wraps();
        let (mut widest, mut lines) = (f64::NEG_INFINITY, 0usize);
        for paragraph in self.paragraphs(text) {
            let mut words = self.words(paragraph);
            let Some(first) = words.next() else {
                let width = self.trailing(&words, 0.0, limit);
                if !white_space.keeps_newlines() && words.trailing().1 == 0.0 {
                    // Collapsible white space only: no line.
                    continue;
                }
                lines += 1;
                widest = widest.max(width);
                continue;
            };
            let indent = if first.tabs.is_empty() { first.kept } else { self.gap_width(first.tabs, 0.0) };
            // The line so far (`None` before its first word), and a word waiting to start a line.
            let mut line: Option<f64> = None;
            let mut start = indent;
            let mut waiting = Some(first);
            lines += 1;
            while let Some(word) = waiting.take().or_else(|| words.next()) {
                match line {
                    None if breaks && ceil_unit(start + word.width) > limit + unit() + FIT_EPSILON => {
                        if let Some((head, rest)) = self.split_word(&word, limit - start) {
                            widest = widest.max(ceil_unit(start + head.width));
                            lines += 1;
                            start = 0.0;
                            waiting = Some(rest);
                        } else {
                            line = Some(start + word.width);
                        }
                    }
                    None => line = Some(start + word.width),
                    Some(width) if ceil_unit(width + self.joiner(&word, width) + word.width) <= limit + unit() + FIT_EPSILON => {
                        line = Some(width + self.joiner(&word, width) + word.width);
                    }
                    Some(width) => {
                        widest = widest.max(ceil_unit(width));
                        lines += 1;
                        (line, start, waiting) = (None, 0.0, Some(word));
                    }
                }
            }
            let mut line = line.unwrap_or(start);
            line += self.trailing(&words, line, limit - line);
            widest = widest.max(ceil_unit(line));
        }
        if lines == 0 {
            (0.0, 0)
        } else {
            (widest, lines)
        }
    }
}

pub(crate) mod autospace;
mod hyphen;
pub use hyphen::Hyphen;
mod ideographs;
mod justify;
mod line_break;
mod line_class;
pub(crate) mod script;
mod spaced_scripts;
mod upright;

#[cfg(test)]
mod tests;
