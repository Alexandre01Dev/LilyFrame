//! Text measurement for measured leaves: line breaking over a font's glyph metrics, the same rules on every host.
//!
//! The host owns fonts and their rasterizer (FrogEngine: FreeType, integer pixel advances, no shaping); this module
//! owns the rules that turn a string and a [`MeasureRequest`] into a content box:
//!
//! - `white-space: normal`: runs of spaces, tabs, line feeds, carriage returns and form feeds collapse into one space,
//!   and a space at the start or end of a line takes no room;
//! - break opportunities are those spaces only (no hyphenation, no break inside a word: a word wider than the line
//!   overflows it, as `overflow-wrap: normal` does);
//! - a line is filled greedily, word after word, while it fits;
//! - a character's advance is the font's advance scaled from the font's pixel size to the style's font size, plus the
//!   letter spacing (after every character, spaces included, as browsers do);
//! - a line's height is the style's line height times the font size, or, for `normal` (0), the font's ascent minus its
//!   descent plus its line gap, scaled.
//!
//! For one line without letter spacing at the font's own size, the width is the sum of the glyph advances, which is
//! what FrogEngine's `font_measure_text` returns (a glyph the font lacks counts `missing_advance`, 0 to match it).
//! Requests: max-content (`Undefined`) is one line; min-content is the widest word, with as many lines as that width
//! needs; `Exactly` and `AtMost` wrap at their size. The height axis is ignored: text takes the height its lines need.
#![forbid(unsafe_code)]

use crate::flex::{MeasureMode, MeasureRequest, Size};

/// A line accepts another word while it stays within this much of the available width (rounding of sums).
const FIT_EPSILON: f64 = 1e-7;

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
    AllocationFailed,
}

/// Glyph advances by codepoint: a direct table for ASCII, a sorted list for the rest.
#[derive(Clone, Debug)]
pub struct Font {
    metrics: FontMetrics,
    /// ASCII advances; NaN where the font has no glyph.
    ascii: [f64; 128],
    /// Other codepoints, strictly increasing.
    others: Vec<(u32, f64)>,
}

impl Font {
    /// A font from its metrics and its glyphs, given in strictly increasing codepoint order.
    pub fn new(metrics: FontMetrics, glyphs: &[(u32, f64)]) -> Result<Font, FontError> {
        let finite_nonnegative = |value: f64| value.is_finite() && value >= 0.0;
        if !(metrics.pixel_size.is_finite() && metrics.pixel_size > 0.0)
            || !finite_nonnegative(metrics.ascent)
            || !(metrics.descent.is_finite() && metrics.descent <= 0.0)
            || !finite_nonnegative(metrics.line_gap)
            || !finite_nonnegative(metrics.missing_advance)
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
        Ok(Font {
            metrics,
            ascii,
            others,
        })
    }

    pub fn metrics(&self) -> FontMetrics {
        self.metrics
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

/// How a text is set: its font size, line height and letter spacing.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TextStyle {
    pub font_size: f64,
    /// A multiple of the font size; 0 means `normal`, the font's own line metrics.
    pub line_height: f64,
    /// Added after every character; negative spacing is not supported yet.
    pub letter_spacing: f64,
}

/// What is wrong with a measurement's input.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextError {
    /// A non-finite or out-of-range style value (font size not positive, negative line height or letter spacing).
    InvalidStyle,
    /// A request size is non-finite or negative.
    InvalidRequest,
}

impl TextStyle {
    /// Whether every value is in range: a positive finite font size, a finite line height and letter spacing, both
    /// zero or positive.
    pub fn is_valid(&self) -> bool {
        self.font_size.is_finite()
            && self.font_size > 0.0
            && self.line_height.is_finite()
            && self.line_height >= 0.0
            && self.letter_spacing.is_finite()
            && self.letter_spacing >= 0.0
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
    let setter = Setter { font, style };
    let (one_line, widest_word, words) = setter.scan(text);
    if words == 0 {
        // Only collapsible white space: no line box at all.
        return Ok(Size::default());
    }
    let (width, lines) = match request.width.mode {
        MeasureMode::Undefined => (one_line, 1),
        MeasureMode::MinContent => {
            let (_, lines) = setter.wrap(text, widest_word);
            (widest_word, lines)
        }
        MeasureMode::Exactly => {
            let (_, lines) = setter.wrap(text, request.width.size);
            (request.width.size, lines)
        }
        MeasureMode::AtMost => setter.wrap(text, request.width.size),
    };
    Ok(Size {
        width,
        height: lines as f64 * setter.line_height(),
    })
}

/// The vertical metrics of a set line: its height, and where its baseline is from its top.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LineMetrics {
    pub height: f64,
    /// From the top of the line box: half the leading, then the scaled ascent (CSS's inline box model).
    pub baseline: f64,
}

/// The line box of `style` in `font`. The style must be valid ([`TextStyle::is_valid`]).
pub fn line_metrics(font: &Font, style: &TextStyle) -> LineMetrics {
    let setter = Setter { font, style };
    let height = setter.line_height();
    let metrics = font.metrics;
    let scale = setter.scale();
    let content = (metrics.ascent - metrics.descent) * scale;
    LineMetrics {
        height,
        baseline: (height - content) / 2.0 + metrics.ascent * scale,
    }
}

/// The first baseline of `text` set in `font` with `style`, from the top of its content box: its first line's, or
/// `None` when it has no word (no line box). The style must be valid.
pub fn first_baseline(font: &Font, text: &str, style: &TextStyle) -> Option<f64> {
    let mut words = false;
    Setter { font, style }.word_spans(text, |_, _, _| words = true);
    words.then(|| line_metrics(font, style).baseline)
}

/// Receives the lines of a set text: each line's glyphs, in order, then the end of that line.
pub trait LineSink {
    /// A character that is drawn, at `x` from the start of its line. Collapsible white space has no glyph.
    fn glyph(&mut self, character: char, x: f64);
    /// The glyphs since the previous line end make a line of this width.
    fn end_line(&mut self, width: f64);
}

/// Sets `text` in lines within `limit`, as [`measure`] breaks them for `Exactly` and `AtMost` requests (a word
/// wider than `limit` has a line of its own), and returns the line count. Each glyph is placed after the advances,
/// letter spacing included, of the characters before it on its line. The style must be valid.
pub fn set(
    font: &Font,
    text: &str,
    style: &TextStyle,
    limit: f64,
    sink: &mut impl LineSink,
) -> usize {
    let setter = Setter { font, style };
    let (mut line, mut lines, mut started) = (0.0, 0usize, false);
    setter.word_spans(text, |word, width, joiner| {
        let start = if !started {
            started = true;
            line = width;
            0.0
        } else if line + joiner + width <= limit + FIT_EPSILON {
            let start = line + joiner;
            line += joiner + width;
            start
        } else {
            sink.end_line(line);
            lines += 1;
            line = width;
            0.0
        };
        let mut x = start;
        for character in word.chars() {
            sink.glyph(character, x);
            x += setter.character(character);
        }
    });
    if started {
        sink.end_line(line);
        lines += 1;
    }
    lines
}

struct Setter<'a> {
    font: &'a Font,
    style: &'a TextStyle,
}

/// U+200B ZERO WIDTH SPACE: a line break opportunity (UAX #14 class ZW) that takes no room and draws nothing.
const ZERO_WIDTH_SPACE: char = '\u{200B}';

fn collapsible(character: char) -> bool {
    matches!(character, ' ' | '\t' | '\n' | '\r' | '\x0C')
}

impl Setter<'_> {
    fn scale(&self) -> f64 {
        self.style.font_size / self.font.metrics.pixel_size
    }

    fn character(&self, character: char) -> f64 {
        self.font.advance(character) * self.scale() + self.style.letter_spacing
    }

    fn line_height(&self) -> f64 {
        if self.style.line_height == 0.0 {
            let metrics = self.font.metrics;
            (metrics.ascent - metrics.descent + metrics.line_gap) * self.scale()
        } else {
            self.style.line_height * self.style.font_size
        }
    }

    /// Calls `word` with the width of each word and the room it takes after the previous word on the same line, in
    /// order (see [`Self::word_spans`]).
    fn words(&self, text: &str, mut word: impl FnMut(f64, f64)) {
        self.word_spans(text, |_, width, joiner| word(width, joiner));
    }

    /// Calls `word` with each word (the text between break opportunities), its width, and the room it takes after
    /// the previous word on the same line: a space's advance when collapsible white space came between them, nothing
    /// when only zero-width spaces did.
    fn word_spans(&self, text: &str, mut word: impl FnMut(&str, f64, f64)) {
        let space = self.character(' ');
        let mut start = None;
        let mut width = 0.0;
        let mut spaced = false;
        let mut joiner = 0.0;
        for (index, character) in text.char_indices() {
            let collapses = collapsible(character);
            if collapses || character == ZERO_WIDTH_SPACE {
                if let Some(first) = start.take() {
                    word(&text[first..index], width, joiner);
                    width = 0.0;
                    spaced = false;
                }
                spaced |= collapses;
            } else {
                if start.is_none() {
                    start = Some(index);
                    joiner = if spaced { space } else { 0.0 };
                }
                width += self.character(character);
            }
        }
        if let Some(first) = start {
            word(&text[first..], width, joiner);
        }
    }

    /// (one-line width, widest word, word count).
    fn scan(&self, text: &str) -> (f64, f64, usize) {
        let (mut line, mut widest, mut words) = (0.0, 0.0f64, 0usize);
        self.words(text, |width, joiner| {
            line = if words == 0 {
                width
            } else {
                line + joiner + width
            };
            widest = widest.max(width);
            words += 1;
        });
        (line, widest, words)
    }

    /// Greedy lines within `limit`: (widest line, line count). A word wider than `limit` has a line of its own.
    fn wrap(&self, text: &str, limit: f64) -> (f64, usize) {
        let (mut line, mut widest, mut lines, mut started) = (0.0, 0.0f64, 0usize, false);
        self.words(text, |width, joiner| {
            if !started {
                line = width;
                started = true;
            } else if line + joiner + width <= limit + FIT_EPSILON {
                line += joiner + width;
            } else {
                widest = widest.max(line);
                lines += 1;
                line = width;
            }
        });
        if started {
            widest = widest.max(line);
            lines += 1;
        }
        (widest, lines)
    }
}

#[cfg(test)]
mod tests;
