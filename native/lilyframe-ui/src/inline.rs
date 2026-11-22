//! Inline formatting contexts (CSS 2.1 §9.4.2): a run of inline-level boxes laid out in line boxes.
//!
//! A block container lays each run of consecutive inline-level children in line boxes, as CSS's anonymous block boxes
//! do. A run's items are, in tree order: text runs (their words, as [`crate::text`] breaks them), inline boxes (their
//! content takes their place), atomic inlines (an `inline-block`, an `inline-flex`, measured content such as an image:
//! one unbreakable box), and forced breaks (`<br>`).
//!
//! - White space collapses across item boundaries: a collapsible space after another one takes no room, nor does one
//!   at the start or the end of a line.
//! - Lines break at the opportunities of each text run (spaces, zero-width spaces, after a hyphen or a slash before a
//!   letter), before and after an atomic inline, and after a forced break; words of two runs with nothing between
//!   them are one word. Lines fill greedily; what is wider than the line overflows it on a line of its own.
//! - A line box is as tall as what it holds, on a common baseline: each text run's line box (its line height, the
//!   glyphs centered in it), each atomic inline's margin box (its baseline, or its bottom margin edge), and the
//!   container's strut (its own font's line box) when it has one.
//! - The container's `text-align` places each line; justified lines but the last (and those a forced break ends)
//!   share their room among their collapsed spaces.
//!
//! The same walk measures (the layout pass) and places (the display list), allocating nothing: each line is walked
//! once to measure it and once to place it.
#![forbid(unsafe_code)]

use crate::text::{self, Font, LineMetrics, TextAlign, TextStyle, WhiteSpace, Words};

/// A line accepts another piece while it stays within this much of its width (rounding of sums).
const FIT_EPSILON: f64 = 1e-7;

/// What an inline-level node is, for the line breaker.
#[derive(Clone, Copy)]
pub(crate) enum Item<'a> {
    /// A text run: its words in `font` with `style`.
    Text {
        font: &'a Font,
        text: &'a str,
        style: &'a TextStyle,
    },
    /// One unbreakable box: its margin box's size, and its baseline from its margin box's top.
    Atomic {
        width: f64,
        height: f64,
        baseline: f64,
    },
    /// A forced line break.
    Break,
    /// An inline box: its children are items in its place.
    Inline,
    /// Not on the line (out of flow, not displayed, empty).
    Skip,
}

/// The tree of a run, as the line breaker reads it.
pub(crate) trait Source {
    fn item(&self, node: u32) -> Item<'_>;
    fn first_child(&self, node: u32) -> Option<u32>;
    fn next_sibling(&self, node: u32) -> Option<u32>;
    fn parent(&self, node: u32) -> Option<u32>;
}

/// A run: the children of `container` from `first` up to `end` (exclusive; `None` is its last child).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Run {
    pub container: u32,
    pub first: u32,
    pub end: Option<u32>,
}

/// Where the line breaker puts things.
pub(crate) trait Sink {
    /// A word of a text run: its glyphs start at `x` on the line, on `baseline` (from the run's top).
    fn word(&mut self, _node: u32, _text: &str, _x: f64, _width: f64, _baseline: f64) {}
    /// An atomic inline's margin box, its top-left corner at (`x`, `top`).
    fn atomic(&mut self, _node: u32, _x: f64, _top: f64) {}
    /// A line box: its top, height and baseline (from the run's top).
    fn line(&mut self, _top: f64, _height: f64, _baseline: f64) {}
}

/// What laying a run out gave.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Lines {
    pub height: f64,
    /// The first line's baseline, from the run's top; `None` without a line.
    pub first_baseline: Option<f64>,
    pub count: usize,
    /// The widest line's content.
    pub widest: f64,
}

/// A piece of a line.
#[derive(Clone, Copy)]
enum Piece<'s> {
    Word {
        node: u32,
        text: &'s str,
        width: f64,
        ascent: f64,
        descent: f64,
    },
    /// Collapsible white space (`breaks` false in a `nowrap` run, where it joins what is around it).
    Space {
        width: f64,
        breaks: bool,
    },
    /// A break opportunity that takes no room (a zero-width space, after a hyphen).
    Opportunity,
    Atomic {
        node: u32,
        width: f64,
        height: f64,
        baseline: f64,
    },
    Break,
}

/// A text run being read.
#[derive(Clone)]
struct Reading<'s> {
    node: u32,
    words: Words<'s, 's>,
    space: f64,
    breaks: bool,
    metrics: LineMetrics,
    first: bool,
    trailing: bool,
}

/// The run's pieces, in order.
struct Cursor<'s, S: Source> {
    source: &'s S,
    run: Run,
    /// The next node to read, or `None` at the run's end.
    node: Option<u32>,
    reading: Option<Reading<'s>>,
    queued: Option<Piece<'s>>,
    /// The last piece given was collapsible white space (the next one collapses).
    spaced: bool,
}

impl<S: Source> Clone for Cursor<'_, S> {
    fn clone(&self) -> Self {
        Cursor {
            source: self.source,
            run: self.run,
            node: self.node,
            reading: self.reading.clone(),
            queued: self.queued,
            spaced: self.spaced,
        }
    }
}

impl<'s, S: Source> Cursor<'s, S> {
    fn new(source: &'s S, run: Run) -> Self {
        Cursor {
            source,
            run,
            node: Some(run.first),
            reading: None,
            queued: None,
            spaced: false,
        }
    }

    /// The next node after `node` in tree order within the run, not entering `node`.
    fn after(&self, node: u32) -> Option<u32> {
        let mut current = node;
        loop {
            if let Some(next) = self.source.next_sibling(current) {
                return (Some(next) != self.run.end).then_some(next);
            }
            let parent = self.source.parent(current)?;
            if parent == self.run.container {
                return None;
            }
            current = parent;
        }
    }

    fn next(&mut self) -> Option<Piece<'s>> {
        loop {
            let piece = self.next_raw()?;
            // Collapsible white space after white space takes no room.
            if let Piece::Space { .. } = piece {
                if self.spaced {
                    continue;
                }
                self.spaced = true;
            } else if !matches!(piece, Piece::Opportunity) {
                self.spaced = false;
            }
            return Some(piece);
        }
    }

    fn next_raw(&mut self) -> Option<Piece<'s>> {
        if let Some(piece) = self.queued.take() {
            return Some(piece);
        }
        loop {
            if let Some(reading) = self.reading.as_mut() {
                if let Some(word) = reading.words.next() {
                    let first = std::mem::replace(&mut reading.first, false);
                    let piece = Piece::Word {
                        node: reading.node,
                        text: word.text,
                        width: word.width,
                        ascent: reading.metrics.baseline,
                        descent: reading.metrics.height - reading.metrics.baseline,
                    };
                    if word.spaced {
                        self.queued = Some(piece);
                        return Some(Piece::Space {
                            width: reading.space,
                            breaks: reading.breaks,
                        });
                    }
                    if !first {
                        self.queued = Some(piece);
                        return Some(Piece::Opportunity);
                    }
                    return Some(piece);
                }
                let (trailing, space, breaks) = (reading.trailing, reading.space, reading.breaks);
                let node = reading.node;
                self.reading = None;
                self.node = self.after(node);
                if trailing {
                    return Some(Piece::Space {
                        width: space,
                        breaks,
                    });
                }
                continue;
            }
            let node = self.node?;
            match self.source.item(node) {
                Item::Text { font, text, style } => {
                    // A text run with nothing but white space is one collapsible space.
                    let words = text::run_words(font, style, text);
                    let blank = words.clone().next().is_none() && !text.is_empty();
                    self.reading = Some(Reading {
                        node,
                        words,
                        space: text::space_advance(font, style),
                        breaks: style.white_space == WhiteSpace::Normal,
                        metrics: text::line_metrics(font, style),
                        first: true,
                        trailing: text::ends_spaced(text) || blank,
                    });
                }
                Item::Atomic {
                    width,
                    height,
                    baseline,
                } => {
                    self.node = self.after(node);
                    return Some(Piece::Atomic {
                        node,
                        width,
                        height,
                        baseline,
                    });
                }
                Item::Break => {
                    self.node = self.after(node);
                    return Some(Piece::Break);
                }
                Item::Inline => {
                    self.node = self.source.first_child(node).or_else(|| self.after(node));
                }
                Item::Skip => self.node = self.after(node),
            }
        }
    }
}

/// One line, as measured: where it starts, how many pieces it takes, and what it holds.
struct Line<'s, S: Source> {
    start: Cursor<'s, S>,
    end: Cursor<'s, S>,
    width: f64,
    ascent: f64,
    descent: f64,
    /// Collapsed spaces between its content (justification opportunities).
    spaces: usize,
    /// A forced break ends it.
    forced: bool,
}

/// The vertical extent a line's pieces give it.
#[derive(Clone, Copy)]
struct Extent {
    ascent: f64,
    descent: f64,
}

impl Extent {
    const NONE: Extent = Extent {
        ascent: f64::NEG_INFINITY,
        descent: f64::NEG_INFINITY,
    };

    fn of(strut: Option<LineMetrics>) -> Extent {
        strut.map_or(Extent::NONE, |strut| Extent {
            ascent: strut.baseline,
            descent: strut.height - strut.baseline,
        })
    }

    fn with(self, ascent: f64, descent: f64) -> Extent {
        Extent {
            ascent: self.ascent.max(ascent),
            descent: self.descent.max(descent),
        }
    }

    /// (ascent, descent), zero when nothing gave any.
    fn finish(self) -> (f64, f64) {
        if self.ascent == f64::NEG_INFINITY {
            (0.0, 0.0)
        } else {
            (self.ascent, self.descent)
        }
    }
}

/// A run's line breaker over `width`.
pub(crate) struct Breaker<'s, S: Source> {
    pub source: &'s S,
    pub run: Run,
    pub width: f64,
    pub strut: Option<LineMetrics>,
    pub align: TextAlign,
}

impl<'s, S: Source> Breaker<'s, S> {
    /// The pieces from `from` that cannot be broken apart: a word (with the words of other runs it touches), or an
    /// atomic inline. Returns its width, its extent and the cursor after it.
    fn segment(&self, from: &Cursor<'s, S>) -> (f64, Extent, Cursor<'s, S>, usize) {
        let mut cursor = from.clone();
        let mut width = 0.0;
        let mut extent = Extent::NONE;
        let mut pieces = 0;
        loop {
            let before = cursor.clone();
            match cursor.next() {
                Some(Piece::Word {
                    width: word,
                    ascent,
                    descent,
                    ..
                }) => {
                    width += word;
                    extent = extent.with(ascent, descent);
                }
                Some(Piece::Atomic {
                    width: atomic,
                    height,
                    baseline,
                    ..
                }) if pieces == 0 => {
                    width += atomic;
                    extent = extent.with(baseline, height - baseline);
                    pieces += 1;
                    break;
                }
                // A nowrap run's space joins what is around it.
                Some(Piece::Space {
                    width: space,
                    breaks: false,
                }) if pieces > 0 => width += space,
                _ => {
                    cursor = before;
                    break;
                }
            }
            pieces += 1;
        }
        (width, extent, cursor, pieces)
    }

    /// Measure the line from `from`, or with `place`, put its pieces in `sink` from `offset`, `share` added at each
    /// collapsed space, on `baseline`. `None` when nothing is left but white space.
    fn walk(
        &self,
        from: &Cursor<'s, S>,
        place: Option<(&mut dyn Sink, f64, f64, f64)>,
    ) -> Option<Line<'s, S>> {
        let mut cursor = from.clone();
        // White space and opportunities at a line's start take no room.
        loop {
            let before = cursor.clone();
            match cursor.next() {
                Some(Piece::Space { .. } | Piece::Opportunity) => {}
                Some(_) => {
                    cursor = before;
                    break;
                }
                None => return None,
            }
        }
        let start = cursor.clone();
        let mut place = place;
        let mut width = 0.0;
        let mut extent = Extent::of(self.strut);
        let mut spaces = 0;
        let mut pending: Option<f64> = None;
        let mut placed = false;
        let mut forced = false;
        loop {
            let before = cursor.clone();
            match cursor.next() {
                None => break,
                Some(Piece::Space { width: space, .. }) => {
                    pending = pending.or(Some(space));
                }
                Some(Piece::Opportunity) => {}
                Some(Piece::Break) => {
                    forced = true;
                    break;
                }
                Some(Piece::Word { .. } | Piece::Atomic { .. }) => {
                    let (segment, piece_extent, after, pieces) = self.segment(&before);
                    let space = if placed { pending.unwrap_or(0.0) } else { 0.0 };
                    if placed && width + space + segment > self.width + FIT_EPSILON {
                        cursor = before;
                        break;
                    }
                    let spaced = placed && pending.is_some();
                    if let Some((sink, offset, share, baseline)) = place.as_mut() {
                        // Each collapsed space so far, this one's included, takes its share of a justified line.
                        let shares = (spaces + usize::from(spaced)) as f64;
                        let x = *offset + width + space + *share * shares;
                        self.emit(&before, pieces, x, *baseline, &mut **sink);
                    }
                    width += space + segment;
                    spaces += usize::from(spaced);
                    extent = extent.with(piece_extent.ascent, piece_extent.descent);
                    placed = true;
                    pending = None;
                    cursor = after;
                }
            }
        }
        let (ascent, descent) = extent.finish();
        Some(Line {
            start,
            end: cursor,
            width,
            ascent,
            descent,
            spaces,
            forced,
        })
    }

    /// Put `pieces` pieces from `from` at `x` on `baseline`.
    fn emit(
        &self,
        from: &Cursor<'s, S>,
        pieces: usize,
        x: f64,
        baseline: f64,
        sink: &mut dyn Sink,
    ) {
        let mut cursor = from.clone();
        let mut x = x;
        for _ in 0..pieces {
            match cursor.next() {
                Some(Piece::Word {
                    node, text, width, ..
                }) => {
                    sink.word(node, text, x, width, baseline);
                    x += width;
                }
                Some(Piece::Atomic {
                    node,
                    width,
                    baseline: own,
                    ..
                }) => {
                    sink.atomic(node, x, baseline - own);
                    x += width;
                }
                Some(Piece::Space { width, .. }) => x += width,
                _ => {}
            }
        }
    }

    /// Lay the run out in lines into `sink`.
    pub(crate) fn lay_out(&self, sink: &mut dyn Sink) -> Lines {
        let mut lines = Lines::default();
        let mut next = self.walk(&Cursor::new(self.source, self.run), None);
        while let Some(line) = next {
            next = self.walk(&line.end, None);
            let room = self.width - line.width;
            let last = next.is_none() || line.forced;
            let (offset, share) = match self.align {
                _ if room <= 0.0 || !room.is_finite() => (0.0, 0.0),
                TextAlign::Start => (0.0, 0.0),
                TextAlign::End => (room, 0.0),
                TextAlign::Center => (room / 2.0, 0.0),
                TextAlign::Justify if !last && line.spaces > 0 => (0.0, room / line.spaces as f64),
                TextAlign::Justify => (0.0, 0.0),
            };
            let top = lines.height;
            let baseline = top + line.ascent;
            self.walk(&line.start, Some((sink, offset, share, baseline)));
            let height = line.ascent + line.descent;
            sink.line(top, height, baseline);
            lines.first_baseline.get_or_insert(baseline);
            lines.height += height;
            lines.count += 1;
            lines.widest = lines.widest.max(line.width);
        }
        lines
    }

    /// The widest piece that cannot be broken (the run's min-content width).
    pub(crate) fn widest_segment(&self) -> f64 {
        let mut cursor = Cursor::new(self.source, self.run);
        let mut widest = 0.0f64;
        loop {
            let before = cursor.clone();
            match cursor.next() {
                None => return widest,
                Some(Piece::Word { .. } | Piece::Atomic { .. }) => {
                    let (width, _, after, _) = self.segment(&before);
                    widest = widest.max(width);
                    cursor = after;
                }
                Some(_) => {}
            }
        }
    }
}

#[cfg(test)]
mod tests;
