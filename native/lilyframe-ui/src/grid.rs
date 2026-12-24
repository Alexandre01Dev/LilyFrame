//! CSS grid strings (document ABI 16): what a host writes in a batch's text for a grid container's
//! `grid-template-columns`/`-rows`, `grid-auto-columns`/`-rows` and `grid-template-areas`, and for a grid item's
//! named lines. A subset of CSS's syntax, with lengths resolved to pixels:
//!
//! - a track list: `none` (or nothing), else line names (`[a b]`), track sizes and `repeat()`s, separated by white
//!   space: `[full-start] minmax(100px, 1fr) repeat(auto-fill, [col] 200px) 25% [full-end]`;
//! - a track size: a breadth (`<number>px`, `<number>%`, `<number>fr`, a math function, `auto`, `min-content`,
//!   `max-content`; `0` is `0px`), `minmax(<min>, <max>)` (the minimum not in `fr`) or `fit-content(<length, percentage
//!   or math function>)`;
//! - a math function (document ABI 51), of a percentage and lengths, each number with a sign or none, never below 0 as a
//!   track: `calc(<number>% + <number>px)`, `min(<number>% + <number>px, <number>px)`, `max()` of the same, or
//!   `clamp(<number>px, <number>%, <number>px)`;
//! - `repeat(<count>, <line names and track sizes>)`, `<count>` a positive integer (any: the explicit grid stops at
//!   [`MAX_GRID_LINE`] tracks), `auto-fill` or `auto-fit`: at most
//!   one automatic repeat in a list, whose sizes (and every other size of that list) are then fixed (a length or a
//!   percentage at least at one end, never `fr` as the minimum);
//! - a subgrid's (CSS Grid 2 §9): `subgrid`, then line names for its lines in order, one `[...]` per line, and
//!   `repeat()`s of them (`<count>` a positive integer or `auto-fill`, at most one `auto-fill`): `subgrid [a] repeat(2, [b] [c])`;
//! - auto tracks: one or more track sizes, no names and no repeat;
//! - template areas: `none` (or nothing), else one or more double-quoted rows of the same number of cells, each cell a
//!   name or one or more dots (`.`, no area), every name covering a rectangle: `"head head" "nav main"`;
//! - a name: a CSS identifier (a letter, `_`, a non-ASCII character or `-` followed by one of those or by `-`, then
//!   letters, digits, `_`, `-` or non-ASCII characters), not `span` nor `auto`.
//!
//! Numbers are decimal (`12`, `1.5`, `.5`), never negative but in a math function, never in exponent form. Parsing reports to a
//! [`TrackSink`], so that checking a string allocates nothing.

use crate::flex::{Bound, Length};

/// One end of a track's sizing function.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Breadth {
    Length(f64),
    Percent(f64),
    /// A flexible breadth (`fr`); only a maximum.
    Fr(f64),
    Auto,
    MinContent,
    MaxContent,
    /// `fit-content(<length>)`; only a maximum (its minimum is `auto`).
    FitContentLength(f64),
    /// `fit-content(<percentage>)`.
    FitContentPercent(f64),
    /// A math function of a percentage and lengths ([`Length::Calc`] or [`Length::Bounded`], never below 0).
    Math(Length),
    /// `fit-content()` of one.
    FitContentMath(Length),
}

impl Breadth {
    pub(crate) fn fixed(self) -> bool {
        matches!(self, Breadth::Length(_) | Breadth::Percent(_) | Breadth::Math(_))
    }
}

/// A track's sizing function: `minmax(min, max)`; a single breadth is both (`auto`'s minimum is `auto`, an `fr`'s is
/// `auto`), `fit-content()` is `minmax(auto, fit-content())`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TrackSize {
    pub min: Breadth,
    pub max: Breadth,
}

impl TrackSize {
    /// A fixed size (CSS Grid §7.2): a length or percentage at one end, the other not flexible as a minimum.
    fn fixed(self) -> bool {
        self.min.fixed() || (self.max.fixed() && !matches!(self.min, Breadth::Fr(_)))
    }
}

/// A `repeat()`'s count (a count past `u32::MAX` is `u32::MAX`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Repeat {
    Count(u32),
    AutoFill,
    AutoFit,
}

/// The most tracks an explicit grid has, and how far from its first line a placement reaches on either side (CSS
/// leaves the limit to the user agent; this is Chromium's `kGridMaxTracks`): tracks and lines past it are clamped.
pub const MAX_GRID_LINE: u32 = 10_000_000;

/// Why a grid string was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GridError {
    /// Not in the grammar: an unknown word, a missing parenthesis or bracket, a bad number.
    Syntax,
    /// Two automatic repeats, or an automatic repeat beside a size that is not fixed.
    AutoRepeat,
    /// Areas: rows of different lengths, or a name that does not cover a rectangle.
    Areas,
}

/// Receives a track list in order.
pub trait TrackSink {
    /// A list of line names (`[a b]`): each name, then the end of the list.
    fn name(&mut self, _name: &str) {}
    fn end_names(&mut self) {}
    fn track(&mut self, _size: TrackSize) {}
    /// A `repeat()` starts; its names and tracks follow, then [`TrackSink::end_repeat`].
    fn repeat(&mut self, _count: Repeat) {}
    fn end_repeat(&mut self) {}
    /// The list is a subgrid's: its names follow, each `[...]` a line of its own, and no tracks.
    fn subgrid(&mut self) {}
}

/// Checks a string and discards it.
pub struct Check;

impl TrackSink for Check {}

/// Parse a track list (`grid-template-columns` or `-rows`).
pub fn track_list(text: &str, sink: &mut impl TrackSink) -> Result<(), GridError> {
    let mut scan = Scan::new(text);
    scan.space();
    if scan.done() || scan.keyword("none") && scan.end() {
        return Ok(());
    }
    let mut scan = Scan::new(text);
    scan.space();
    if scan.keyword("subgrid") {
        sink.subgrid();
        return subgrid_names(&mut scan, sink);
    }
    let mut scan = Scan::new(text);
    let mut auto_repeat = false;
    let mut all_fixed = true;
    loop {
        scan.space();
        if scan.done() {
            break;
        }
        if scan.peek() == Some('[') {
            scan.names(sink)?;
        } else if scan.function("repeat") {
            scan.space();
            let count = if scan.keyword("auto-fill") {
                Repeat::AutoFill
            } else if scan.keyword("auto-fit") {
                Repeat::AutoFit
            } else {
                let count = scan.integer()?;
                if count == 0 {
                    return Err(GridError::Syntax);
                }
                Repeat::Count(count)
            };
            if matches!(count, Repeat::AutoFill | Repeat::AutoFit) {
                if auto_repeat {
                    return Err(GridError::AutoRepeat);
                }
                auto_repeat = true;
            }
            scan.space();
            scan.expect(',')?;
            sink.repeat(count);
            let mut tracks = 0;
            loop {
                scan.space();
                match scan.peek() {
                    Some(')') => {
                        scan.bump();
                        break;
                    }
                    Some('[') => scan.names(sink)?,
                    Some(_) => {
                        let size = scan.track_size()?;
                        all_fixed &= size.fixed();
                        tracks += 1;
                        sink.track(size);
                    }
                    None => return Err(GridError::Syntax),
                }
            }
            if tracks == 0 {
                return Err(GridError::Syntax);
            }
            sink.end_repeat();
        } else {
            let size = scan.track_size()?;
            all_fixed &= size.fixed();
            sink.track(size);
        }
    }
    if auto_repeat && !all_fixed {
        return Err(GridError::AutoRepeat);
    }
    Ok(())
}

/// Whether a track list is a subgrid's.
pub fn is_subgrid(text: &str) -> bool {
    let mut scan = Scan::new(text);
    scan.space();
    scan.keyword("subgrid")
}

/// A subgrid's line names after `subgrid`: `[...]` per line, and `repeat()`s of them.
fn subgrid_names(scan: &mut Scan<'_>, sink: &mut impl TrackSink) -> Result<(), GridError> {
    let mut auto_repeat = false;
    loop {
        scan.space();
        if scan.done() {
            return Ok(());
        }
        if scan.peek() == Some('[') {
            scan.names(sink)?;
            continue;
        }
        if !scan.function("repeat") {
            return Err(GridError::Syntax);
        }
        scan.space();
        let count = if scan.keyword("auto-fill") {
            if auto_repeat {
                return Err(GridError::AutoRepeat);
            }
            auto_repeat = true;
            Repeat::AutoFill
        } else {
            let count = scan.integer()?;
            if count == 0 {
                return Err(GridError::Syntax);
            }
            Repeat::Count(count)
        };
        scan.space();
        scan.expect(',')?;
        sink.repeat(count);
        let mut lines = 0;
        loop {
            scan.space();
            match scan.peek() {
                Some(')') => {
                    scan.bump();
                    break;
                }
                Some('[') => {
                    scan.names(sink)?;
                    lines += 1;
                }
                _ => return Err(GridError::Syntax),
            }
        }
        if lines == 0 {
            return Err(GridError::Syntax);
        }
        sink.end_repeat();
    }
}

/// Parse auto tracks (`grid-auto-columns` or `-rows`): one or more track sizes; nothing is `auto`.
pub fn auto_tracks(text: &str, sink: &mut impl TrackSink) -> Result<(), GridError> {
    let mut scan = Scan::new(text);
    scan.space();
    if scan.done() {
        sink.track(TrackSize {
            min: Breadth::Auto,
            max: Breadth::Auto,
        });
        return Ok(());
    }
    loop {
        scan.space();
        if scan.done() {
            return Ok(());
        }
        let size = scan.track_size()?;
        sink.track(size);
    }
}

/// Receives template areas: their grid's size, then each name with the cells it covers (end exclusive).
pub trait AreaSink {
    fn size(&mut self, _rows: u32, _columns: u32) {}
    fn area(&mut self, _name: &str, _rows: (u32, u32), _columns: (u32, u32)) {}
}

impl AreaSink for Check {}

/// The most cells template areas may have.
pub const MAX_AREA_CELLS: usize = 10_000;

/// Room [`areas`] works in, kept between calls.
#[derive(Default)]
pub struct AreaScratch {
    /// Each cell's name as a byte range of the string, empty for a run of dots; row after row.
    cells: Vec<(usize, usize)>,
    /// Each name found: its first cell, its rectangle (rows, columns, end exclusive) and how many cells it has.
    found: Vec<Found>,
}

#[derive(Clone, Copy)]
struct Found {
    cell: (usize, usize),
    rows: (u32, u32),
    columns: (u32, u32),
    count: u32,
}

/// Parse template areas (`grid-template-areas`): their rows and columns, then each named area once, in the order
/// their first cells come.
pub fn areas(
    text: &str,
    sink: &mut impl AreaSink,
    scratch: &mut AreaScratch,
) -> Result<(), GridError> {
    scratch.cells.clear();
    scratch.found.clear();
    let mut scan = Scan::new(text);
    scan.space();
    if scan.done() || scan.keyword("none") && scan.end() {
        sink.size(0, 0);
        return Ok(());
    }
    // The rows' cells, every row as long as the first.
    let mut scan = Scan::new(text);
    let (mut rows, mut columns) = (0u32, 0u32);
    loop {
        scan.space();
        if scan.done() {
            break;
        }
        let row = scan.quoted()?;
        let offset = row.as_ptr() as usize - text.as_ptr() as usize;
        let before = scratch.cells.len();
        let mut cells = Scan::new(row);
        loop {
            cells.space();
            let start = cells.at;
            match cells.peek() {
                None => break,
                Some('.') => {
                    while cells.peek() == Some('.') {
                        cells.bump();
                    }
                    scratch.cells.push((offset + start, offset + start));
                }
                Some(_) => {
                    cells.ident()?;
                    scratch.cells.push((offset + start, offset + cells.at));
                }
            }
            if scratch.cells.len() > MAX_AREA_CELLS {
                return Err(GridError::Areas);
            }
        }
        let count = (scratch.cells.len() - before) as u32;
        if count == 0 || rows > 0 && count != columns {
            return Err(GridError::Areas);
        }
        columns = count;
        rows += 1;
    }
    sink.size(rows, columns);
    // Each cell belongs to its name's rectangle, found where the name first comes: as wide as the name runs along
    // that row and as tall as it runs down that column; every cell of the name must be in it, and fill it.
    let name = |cell: (usize, usize)| &text[cell.0..cell.1];
    for index in 0..scratch.cells.len() {
        let cell = scratch.cells[index];
        if cell.0 == cell.1 {
            continue;
        }
        let (row, column) = ((index as u32) / columns, (index as u32) % columns);
        if let Some(found) = scratch
            .found
            .iter_mut()
            .find(|found| name(found.cell) == name(cell))
        {
            if !(found.rows.0..found.rows.1).contains(&row)
                || !(found.columns.0..found.columns.1).contains(&column)
            {
                return Err(GridError::Areas);
            }
            found.count += 1;
            continue;
        }
        let at = |row: u32, column: u32| scratch.cells[(row * columns + column) as usize];
        let mut right = column + 1;
        while right < columns && name(at(row, right)) == name(cell) {
            right += 1;
        }
        let mut bottom = row + 1;
        while bottom < rows && name(at(bottom, column)) == name(cell) {
            bottom += 1;
        }
        scratch.found.push(Found {
            cell,
            rows: (row, bottom),
            columns: (column, right),
            count: 1,
        });
    }
    for found in &scratch.found {
        if found.count != (found.rows.1 - found.rows.0) * (found.columns.1 - found.columns.0) {
            return Err(GridError::Areas);
        }
        sink.area(name(found.cell), found.rows, found.columns);
    }
    Ok(())
}

/// Whether `text` is a name a line or an area may have (see the module documentation).
pub fn is_name(text: &str) -> bool {
    let mut scan = Scan::new(text);
    scan.ident().is_ok_and(|name| name.len() == text.len())
}

/// A cursor over a grid string.
struct Scan<'s> {
    text: &'s str,
    at: usize,
}

impl<'s> Scan<'s> {
    fn new(text: &'s str) -> Self {
        Scan { text, at: 0 }
    }

    fn peek(&self) -> Option<char> {
        self.text[self.at..].chars().next()
    }

    fn bump(&mut self) {
        if let Some(character) = self.peek() {
            self.at += character.len_utf8();
        }
    }

    fn done(&self) -> bool {
        self.at >= self.text.len()
    }

    /// Nothing but white space is left.
    fn end(&mut self) -> bool {
        self.space();
        self.done()
    }

    fn space(&mut self) {
        while matches!(self.peek(), Some(' ' | '\t' | '\n' | '\r' | '\x0c')) {
            self.bump();
        }
    }

    fn expect(&mut self, character: char) -> Result<(), GridError> {
        if self.peek() == Some(character) {
            self.bump();
            Ok(())
        } else {
            Err(GridError::Syntax)
        }
    }

    /// `word` as a whole keyword (not followed by a name character, nor by `(`).
    fn keyword(&mut self, word: &str) -> bool {
        let rest = &self.text[self.at..];
        if !rest.starts_with(word) {
            return false;
        }
        let next = rest[word.len()..].chars().next();
        if next.is_some_and(|next| name_char(next) || next == '(') {
            return false;
        }
        self.at += word.len();
        true
    }

    /// `name(`: a function's name and its opening parenthesis.
    fn function(&mut self, name: &str) -> bool {
        let rest = &self.text[self.at..];
        if rest.starts_with(name) && rest[name.len()..].starts_with('(') {
            self.at += name.len() + 1;
            true
        } else {
            false
        }
    }

    /// `[a b]`: line names.
    fn names(&mut self, sink: &mut impl TrackSink) -> Result<(), GridError> {
        self.expect('[')?;
        loop {
            self.space();
            if self.peek() == Some(']') {
                self.bump();
                sink.end_names();
                return Ok(());
            }
            let name = self.ident()?;
            sink.name(name);
        }
    }

    /// A CSS identifier, not `span` nor `auto`.
    fn ident(&mut self) -> Result<&'s str, GridError> {
        let start = self.at;
        let mut chars = self.text[start..].chars();
        let first = chars.next().ok_or(GridError::Syntax)?;
        let second = chars.next();
        let starts = match first {
            '-' => second.is_some_and(|second| second == '-' || name_start(second)),
            _ => name_start(first),
        };
        if !starts {
            return Err(GridError::Syntax);
        }
        self.bump();
        while self.peek().is_some_and(name_char) {
            self.bump();
        }
        let name = &self.text[start..self.at];
        if name == "span" || name == "auto" {
            return Err(GridError::Syntax);
        }
        Ok(name)
    }

    /// `"..."`: a quoted string's contents (no escapes; no quote inside).
    fn quoted(&mut self) -> Result<&'s str, GridError> {
        self.expect('"')?;
        let start = self.at;
        let end = self.text[start..].find('"').ok_or(GridError::Syntax)?;
        self.at = start + end + 1;
        Ok(&self.text[start..start + end])
    }

    /// A nonnegative decimal number, without sign or exponent.
    fn number(&mut self) -> Result<f64, GridError> {
        let start = self.at;
        while self
            .peek()
            .is_some_and(|character| character.is_ascii_digit())
        {
            self.bump();
        }
        if self.peek() == Some('.') {
            self.bump();
            let fraction = self.at;
            while self
                .peek()
                .is_some_and(|character| character.is_ascii_digit())
            {
                self.bump();
            }
            if self.at == fraction {
                return Err(GridError::Syntax);
            }
        }
        if self.at == start {
            return Err(GridError::Syntax);
        }
        let value: f64 = self.text[start..self.at]
            .parse()
            .map_err(|_| GridError::Syntax)?;
        if value.is_finite() {
            Ok(value)
        } else {
            Err(GridError::Syntax)
        }
    }

    /// A positive decimal integer (a repeat's count).
    /// Decimal digits, saturating at `u32::MAX`.
    fn integer(&mut self) -> Result<u32, GridError> {
        let start = self.at;
        let mut value = 0u32;
        while let Some(digit) = self.peek().and_then(|character| character.to_digit(10)) {
            value = value.saturating_mul(10).saturating_add(digit);
            self.bump();
        }
        if self.at == start {
            return Err(GridError::Syntax);
        }
        Ok(value)
    }

    /// A number and its unit: `px`, `%` or `fr` (a bare `0` is `0px`).
    fn dimension(&mut self) -> Result<Breadth, GridError> {
        let value = self.number()?;
        let rest = &self.text[self.at..];
        let (breadth, unit) = if rest.starts_with("px") {
            (Breadth::Length(value), 2)
        } else if rest.starts_with('%') {
            (Breadth::Percent(value), 1)
        } else if rest.starts_with("fr") {
            (Breadth::Fr(value), 2)
        } else if value == 0.0 {
            (Breadth::Length(0.0), 0)
        } else {
            return Err(GridError::Syntax);
        };
        self.at += unit;
        if self.peek().is_some_and(name_char) {
            return Err(GridError::Syntax);
        }
        Ok(breadth)
    }

    /// A math function's number, its sign before it, and its unit.
    fn term(&mut self, unit: &str) -> Result<f32, GridError> {
        self.space();
        let sign = if self.peek() == Some('-') {
            self.bump();
            -1.0
        } else {
            1.0
        };
        let value = (sign * self.number()?) as f32;
        if !self.text[self.at..].starts_with(unit) || !value.is_finite() {
            return Err(GridError::Syntax);
        }
        self.at += unit.len();
        self.space();
        Ok(value)
    }

    /// A math function (see the module documentation), or None when there is none here.
    fn math(&mut self) -> Result<Option<Length>, GridError> {
        let nonnegative = true;
        let length = if self.function("calc") {
            let percent = self.term("%")?;
            self.expect('+')?;
            Length::Calc { px: self.term("px")?, percent, nonnegative }
        } else if self.function("clamp") {
            let px = self.term("px")?;
            self.expect(',')?;
            let percent = self.term("%")?;
            self.expect(',')?;
            Length::Bounded { bound: Bound::Clamp, px, percent, limit: self.term("px")?, nonnegative }
        } else {
            let bound = if self.function("min") {
                Bound::Min
            } else if self.function("max") {
                Bound::Max
            } else {
                return Ok(None);
            };
            let percent = self.term("%")?;
            self.expect('+')?;
            let px = self.term("px")?;
            self.expect(',')?;
            Length::Bounded { bound, px, percent, limit: self.term("px")?, nonnegative }
        };
        self.expect(')')?;
        Ok(Some(length))
    }

    /// A breadth: a dimension, a math function or a keyword.
    fn breadth(&mut self) -> Result<Breadth, GridError> {
        if self.keyword("auto") {
            Ok(Breadth::Auto)
        } else if self.keyword("min-content") {
            Ok(Breadth::MinContent)
        } else if self.keyword("max-content") {
            Ok(Breadth::MaxContent)
        } else if let Some(length) = self.math()? {
            Ok(Breadth::Math(length))
        } else {
            self.dimension()
        }
    }

    fn track_size(&mut self) -> Result<TrackSize, GridError> {
        if self.function("minmax") {
            self.space();
            let min = self.breadth()?;
            self.space();
            self.expect(',')?;
            self.space();
            let max = self.breadth()?;
            self.space();
            self.expect(')')?;
            if matches!(min, Breadth::Fr(_)) {
                return Err(GridError::Syntax);
            }
            return Ok(TrackSize { min, max });
        }
        if self.function("fit-content") {
            self.space();
            let max = match self.breadth()? {
                Breadth::Length(value) => Breadth::FitContentLength(value),
                Breadth::Percent(value) => Breadth::FitContentPercent(value),
                Breadth::Math(length) => Breadth::FitContentMath(length),
                _ => return Err(GridError::Syntax),
            };
            self.space();
            self.expect(')')?;
            return Ok(TrackSize {
                min: Breadth::Auto,
                max,
            });
        }
        let breadth = self.breadth()?;
        // A flexible track's minimum is `auto`.
        let min = if matches!(breadth, Breadth::Fr(_)) {
            Breadth::Auto
        } else {
            breadth
        };
        Ok(TrackSize { min, max: breadth })
    }
}

fn name_start(character: char) -> bool {
    character.is_ascii_alphabetic() || character == '_' || !character.is_ascii()
}

fn name_char(character: char) -> bool {
    name_start(character) || character.is_ascii_digit() || character == '-'
}

#[cfg(test)]
mod tests;
