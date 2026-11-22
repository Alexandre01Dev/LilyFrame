//! Text measurement for measured leaves: line breaking over a font's glyph metrics, the same rules on every host.
//!
//! The host owns fonts and their rasterizer (FrogEngine: FreeType, integer pixel advances, no shaping); this module
//! owns the rules that turn a string and a [`MeasureRequest`] into a content box:
//!
//! - `white-space: normal`: runs of spaces, tabs, line feeds, carriage returns and form feeds collapse into one space,
//!   and a space at the start or end of a line takes no room; `nowrap` collapses them the same way but never breaks;
//! - break opportunities are those spaces, zero-width spaces, and two of UAX #14's inside a word: after a hyphen or
//!   a slash that does not start the word, before a letter (`well-known`, `and/or`, a URL's path), as browsers
//!   break; no hyphenation, and no other break inside a word (a word wider than the line overflows it, as
//!   `overflow-wrap: normal` does);
//! - a line is filled greedily, word after word, while it fits;
//! - a character's advance is the font's advance scaled from the font's pixel size to the style's font size, plus the
//!   letter spacing (after every character, spaces included, as browsers do; negative spacing narrows, and a width
//!   that would be negative is 0);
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
    pub white_space: WhiteSpace,
    /// Paint only: where each line goes in the width it is set in.
    pub align: TextAlign,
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

/// CSS `white-space`, of the values that collapse white space.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WhiteSpace {
    /// Lines break at collapsed spaces.
    #[default]
    Normal,
    /// One line: no break.
    NoWrap,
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

impl TextStyle {
    /// The same style but for its alignment, which only paint reads: two texts that differ only there measure the
    /// same.
    pub fn same_layout(&self, other: &TextStyle) -> bool {
        TextStyle {
            align: other.align,
            ..*self
        } == *other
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
    /// A non-finite or out-of-range style value (font size not positive, a negative line height, NaN or infinite
    /// letter spacing).
    InvalidStyle,
    /// A request size is non-finite or negative.
    InvalidRequest,
}

impl TextStyle {
    /// Whether every value is in range: a positive finite font size, a finite line height, zero or positive, and a
    /// finite letter spacing.
    pub fn is_valid(&self) -> bool {
        let line_height = self.line_height_value();
        self.font_size.is_finite()
            && self.font_size > 0.0
            && line_height.is_finite()
            && line_height >= 0.0
            && self.letter_spacing.is_finite()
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
    // Negative letter spacing can make a word or a line narrower than nothing: it takes no room.
    let (one_line, widest_word) = (one_line.max(0.0), widest_word.max(0.0));
    let wraps = style.white_space == WhiteSpace::Normal;
    let (width, lines) = match request.width.mode {
        // No break: min-content, max-content and fit-content are all the one line.
        MeasureMode::Exactly if !wraps => (request.width.size, 1),
        _ if !wraps => (one_line, 1),
        MeasureMode::Undefined => (one_line, 1),
        MeasureMode::MinContent => {
            let (_, lines) = setter.wrap(text, widest_word);
            (widest_word, lines)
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
    let mut words = Setter { font, style }.words(text);
    words
        .next()
        .is_some()
        .then(|| line_metrics(font, style).baseline)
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
    let setter = Setter { font, style };
    let wraps = style.white_space == WhiteSpace::Normal;
    let mut words = setter.words(text);
    let Some(mut first) = words.next() else {
        return 0;
    };
    let mut lines = 0;
    loop {
        // The line: its first word, then those that fit after it.
        let rest = words.clone();
        let (mut width, mut count, mut spaces) = (first.width, 0usize, 0usize);
        let mut next = None;
        for word in words.by_ref() {
            if wraps && width + word.joiner + word.width > limit + FIT_EPSILON {
                next = Some(word);
                break;
            }
            width += word.joiner + word.width;
            count += 1;
            spaces += usize::from(word.spaced);
        }
        let width = width.max(0.0);
        let room = limit - width;
        let (offset, share) = match style.align {
            _ if room <= 0.0 => (0.0, 0.0),
            TextAlign::Start => (0.0, 0.0),
            TextAlign::End => (room, 0.0),
            TextAlign::Center => (room / 2.0, 0.0),
            TextAlign::Justify if next.is_some() && spaces > 0 => (0.0, room / spaces as f64),
            TextAlign::Justify => (0.0, 0.0),
        };
        let mut x = offset;
        setter.place(first.text, &mut x, sink);
        for word in rest.take(count) {
            x += word.joiner;
            if word.spaced {
                x += share;
            }
            setter.place(word.text, &mut x, sink);
        }
        sink.end_line(offset, if share > 0.0 { limit } else { width });
        lines += 1;
        match next {
            Some(word) => first = word,
            None => return lines,
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Setter<'a> {
    font: &'a Font,
    style: &'a TextStyle,
}

/// A word: the text between break opportunities.
pub(crate) struct Word<'t> {
    pub(crate) text: &'t str,
    pub(crate) width: f64,
    /// The room it takes after the previous word on the same line: a space's advance when collapsible white space
    /// came between them, nothing when only zero-width spaces did.
    joiner: f64,
    /// Collapsible white space came before it (a justification opportunity).
    pub(crate) spaced: bool,
}

/// The words of a text, in order.
#[derive(Clone)]
pub(crate) struct Words<'a, 't> {
    setter: Setter<'a>,
    text: &'t str,
    characters: std::str::CharIndices<'t>,
    /// The character that ended the previous word was collapsible white space.
    spaced: bool,
    space: f64,
}

impl<'t> Iterator for Words<'_, 't> {
    type Item = Word<'t>;

    fn next(&mut self) -> Option<Word<'t>> {
        let mut spaced = std::mem::take(&mut self.spaced);
        let (start, first) = loop {
            let (index, character) = self.characters.next()?;
            let collapses = collapsible(character);
            if !collapses && character != ZERO_WIDTH_SPACE {
                break (index, character);
            }
            spaced |= collapses;
        };
        let mut width = self.setter.character(first);
        let mut end = self.text.len();
        let (mut current, mut after, mut starts_word) = (first, start + first.len_utf8(), true);
        loop {
            // A break inside the word, after `current`: the word ends with it.
            if matches!(current, '-' | '/')
                && let Some(next) = self.text[after..].chars().next()
                && breaks_after(current, next, starts_word)
            {
                end = after;
                break;
            }
            let Some((index, character)) = self.characters.next() else {
                break;
            };
            let collapses = collapsible(character);
            if collapses || character == ZERO_WIDTH_SPACE {
                self.spaced = collapses;
                end = index;
                break;
            }
            width += self.setter.character(character);
            (current, after, starts_word) = (character, index + character.len_utf8(), false);
        }
        Some(Word {
            text: &self.text[start..end],
            width,
            joiner: if spaced { self.space } else { 0.0 },
            spaced,
        })
    }
}

/// The words of a text run in an inline formatting context; `spaced` on the first one is white space before it.
pub(crate) fn run_words<'a>(font: &'a Font, style: &'a TextStyle, text: &'a str) -> Words<'a, 'a> {
    Setter { font, style }.words(text)
}

/// The content area of `font` set with `style`: its ascent above the baseline and its descent below, scaled.
pub(crate) fn content_area(font: &Font, style: &TextStyle) -> (f64, f64) {
    let metrics = font.metrics;
    let scale = style.font_size / metrics.pixel_size;
    (metrics.ascent * scale, -metrics.descent * scale)
}

/// A collapsed space's advance in `font` with `style`.
pub(crate) fn space_advance(font: &Font, style: &TextStyle) -> f64 {
    Setter { font, style }.character(' ')
}

/// Whether `text` ends with collapsible white space.
pub(crate) fn ends_spaced(text: &str) -> bool {
    text.chars().next_back().is_some_and(collapsible)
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
    Setter { font, style }.place(word, &mut x, sink);
}

/// U+200B ZERO WIDTH SPACE: a line break opportunity (UAX #14 class ZW) that takes no room and draws nothing.
const ZERO_WIDTH_SPACE: char = '\u{200B}';

fn collapsible(character: char) -> bool {
    matches!(character, ' ' | '\t' | '\n' | '\r' | '\x0C')
}

/// UAX #14 breaks after a hyphen (HY) or a solidus (SY) inside a word when a letter follows: not before a digit
/// (LB25) nor before another hyphen or solidus (LB21 and LB13 forbid a break before them), and not after one that
/// starts the word (LB20.1), so that it never makes a line of its own.
fn breaks_after(character: char, next: char, starts_word: bool) -> bool {
    matches!(character, '-' | '/') && !starts_word && next.is_alphabetic()
}

impl<'a> Setter<'a> {
    fn scale(&self) -> f64 {
        self.style.font_size / self.font.metrics.pixel_size
    }

    fn character(&self, character: char) -> f64 {
        self.font.advance(character) * self.scale() + self.style.letter_spacing
    }

    fn line_height(&self) -> f64 {
        match self.style.line_height {
            LineHeight::Normal => {
                let metrics = self.font.metrics;
                (metrics.ascent - metrics.descent + metrics.line_gap) * self.scale()
            }
            LineHeight::Number(multiple) => multiple * self.style.font_size,
            LineHeight::Length(length) => length,
        }
    }

    /// The words of `text`, in order.
    fn words<'t>(self, text: &'t str) -> Words<'a, 't> {
        Words {
            setter: self,
            text,
            characters: text.char_indices(),
            spaced: false,
            space: self.character(' '),
        }
    }

    /// Draws `word`'s glyphs from `x`, which it leaves after them.
    fn place(&self, word: &str, x: &mut f64, sink: &mut impl LineSink) {
        for character in word.chars() {
            sink.glyph(character, *x);
            *x += self.character(character);
        }
    }

    /// (one-line width, widest word, word count).
    fn scan(&self, text: &str) -> (f64, f64, usize) {
        let (mut line, mut widest, mut words) = (0.0, f64::NEG_INFINITY, 0usize);
        for word in self.words(text) {
            line = if words == 0 {
                word.width
            } else {
                line + word.joiner + word.width
            };
            widest = widest.max(word.width);
            words += 1;
        }
        (line, widest, words)
    }

    /// Greedy lines within `limit`: (widest line, line count). A word wider than `limit` has a line of its own.
    fn wrap(&self, text: &str, limit: f64) -> (f64, usize) {
        let mut words = self.words(text);
        let Some(first) = words.next() else {
            return (0.0, 0);
        };
        let (mut line, mut widest, mut lines) = (first.width, f64::NEG_INFINITY, 1usize);
        for word in words {
            if line + word.joiner + word.width <= limit + FIT_EPSILON {
                line += word.joiner + word.width;
            } else {
                widest = widest.max(line);
                lines += 1;
                line = word.width;
            }
        }
        (widest.max(line), lines)
    }
}

#[cfg(test)]
mod tests;
