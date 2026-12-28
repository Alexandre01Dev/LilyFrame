//! CSS Grid layout (CSS Grid 1, as Chromium lays it out): the explicit grid from the container's strings (track lists
//! with their line names and repeats, automatic repeats counted in its definite or maximum size, template areas and
//! the lines they name), the items' placement (lines by number or name, spans, then auto-placement in rows or
//! columns, sparse or dense, the implicit grid growing on either side), the track sizing algorithm (§11: intrinsic
//! contributions by span, items crossing flexible tracks, maximizing, `fr`, stretching auto tracks), content
//! distribution, and each item laid out in its area with its self-alignment and auto margins.
//!
//! The grid pools hold everything with stack discipline: an item's own grid lays out above its container's entries
//! and truncates back to them.

use super::*;
use crate::flex::GridLine;
use crate::grid::{self as strings, Breadth, Repeat, TrackSink, TrackSize};

/// Tracks of the grid being laid out (CSS Grid 1 §11.4): `count` alike ones, which the sizing treats as one, each
/// getting what one of them gets (a set of a range, as Chromium's). A template track is one.
#[derive(Clone, Copy, Debug)]
pub(super) struct GridTrack {
    /// Its sizing function as the template gives it, and as this sizing resolves it (percentages).
    template: TrackSize,
    min: Breadth,
    max: Breadth,
    base: f64,
    limit: f64,
    /// What distributing the current group of items plans for it (§11.5.1).
    planned: f64,
    /// What the item being distributed gives it.
    increase: f64,
    /// Its growth limit was infinite until the current group's intrinsic maximums gave it one (§11.5.1).
    growable: bool,
    /// An item of the current group affects it (§11.5.1: an infinite growth limit then becomes its base size).
    touched: bool,
    /// An empty track of an `auto-fit` repeat (§7.2.3.2): no size, no gutter.
    collapsed: bool,
    /// Of an axis whose list is `subgrid` in a box that is no subgrid: its growth limit is its base size (`build_tracks`).
    lone: bool,
    /// How many tracks it stands for.
    count: u32,
}

impl GridTrack {
    fn new(size: TrackSize) -> GridTrack {
        GridTrack {
            template: size,
            min: size.min,
            max: size.max,
            base: 0.0,
            limit: 0.0,
            planned: 0.0,
            increase: 0.0,
            growable: false,
            touched: false,
            collapsed: false,
            lone: false,
            count: 1,
        }
    }

    /// Its tracks, as a float.
    fn tracks(&self) -> f64 {
        f64::from(self.count)
    }

    fn flex(&self) -> Option<f64> {
        match self.max {
            Breadth::Fr(factor) => Some(factor),
            _ => None,
        }
    }

    fn intrinsic_max(&self) -> bool {
        matches!(
            self.max,
            Breadth::MinContent
                | Breadth::MaxContent
                | Breadth::Auto
                | Breadth::FitContentLength(_)
                | Breadth::FitContentPercent(_)
                | Breadth::FitContentMath(_)
        )
    }

    fn max_content_max(&self) -> bool {
        matches!(
            self.max,
            Breadth::MaxContent
                | Breadth::Auto
                | Breadth::FitContentLength(_)
                | Breadth::FitContentPercent(_)
                | Breadth::FitContentMath(_)
        )
    }
}

/// A grid item (§8).
#[derive(Clone, Copy, Debug)]
pub(super) struct GridItem {
    node: u32,
    /// Its index among its container's children.
    index: u32,
    /// Its area's lines, columns then rows: origin-zero lines while it is placed (an automatic axis holds `(0, span)`),
    /// track indexes after (the grid's first track 0).
    lines: [(i32, i32); 2],
    /// The ranges its area covers, per axis (indexes among the axis's ranges, end exclusive), once the tracks are built.
    spans: [(u32, u32); 2],
    /// An axis still to be placed automatically.
    automatic: [bool; 2],
    /// Its contributions, columns then rows, NaN until asked: minimum, min-content, max-content (margin box).
    contributions: [[f64; 3]; 2],
    /// Baseline alignment per axis (columns, rows; CSS Box Alignment 3 §9.3, CSS Grid 1 §10.6 and §11.5 step 1, as
    /// Chromium's `GridItemData`). `group`: 0 when its self-alignment there is no baseline (or it has an automatic
    /// margin, or the axis is subgridded), 1 for the group at its first track's start, 2 for the one at its last
    /// track's end. `bits`: [`BASE_LAST`], [`BASE_OWN`], [`BASE_FLIPPED`]. `lead`: its margin (and its subgrids' edges)
    /// on its baseline's side. `total`: its baseline from that margin's edge, NaN while it takes no part (not
    /// measured, or fallen back to its group's edge). `delta`: how far its border box is from its area's edge on its
    /// group's side once the baseline is shared (NaN when it is not aligned on one). `shim`: what that adds to its
    /// contributions.
    group: [u8; 2],
    bits: [u8; 2],
    lead: [f64; 2],
    total: [f64; 2],
    delta: [f64; 2],
    shim: [f64; 2],
    /// Per axis, what clamps its automatic minimum (the fixed maximums it spans, at least its padding and border),
    /// NaN when nothing does: applied once the shim is added.
    clamp: [(f64, f64); 2],
    /// Its rows' height once they are sized, for the columns sized again (NaN before).
    row_height: f64,
    /// The axes this grid sizes its tracks with it in (bit 0 columns, bit 1 rows): not a subgrid's subgridded ones,
    /// where its own items are instead (CSS Grid 2 §9), carried up as entries of this grid.
    axes: u8,
    /// A subgrid item's subgridded axes (bit 0 columns, bit 1 rows), 0 for any other.
    subgrid: u8,
    /// A subgrid's item carried up: its entry in `grid_carried` (`NONE` for this grid's own items).
    carried: u32,
    /// A hypothetical empty item at a subgrid's edge no item of its touches, which carries its edge (CSS Grid 2 §9.3).
    empty: bool,
}

/// [`GridItem::bits`]: aligned on its last baseline; its baseline is its own, read once it is laid out (else it is
/// synthesized from its size in the axis, which is its inline size); a synthesized one is at its start edge (the
/// baseline's writing mode is `vertical-lr`, whose lines are flipped), not at its end edge; it fell back to its group's
/// edge (`Pass::baseline_cycle`).
const BASE_LAST: u8 = 1;
const BASE_OWN: u8 = 2;
const BASE_FLIPPED: u8 = 4;
const BASE_FALLBACK: u8 = 8;
/// A baseline synthesized is the central one: a vertical grid whose text is not `sideways`.
const BASE_CENTRAL: u8 = 16;

/// A subgrid's item carried up into a grid (CSS Grid 2 §9.3): the index (from the frame's first item) of the grid's
/// subgrid item it comes through and its index among that subgrid's entries, its parent box, what its subgrids'
/// margins, borders and paddings add before and after it per axis and their gaps' differences from their parents'
/// (half each at a gutter; with its size, never below nothing, as Edge), and its width in its subgrid's own columns (NaN
/// until asked).
#[derive(Clone, Copy, Debug)]
pub(super) struct GridCarried {
    owner: u32,
    source: u32,
    container: u32,
    extra: [(f64, f64); 2],
    gutter: [(f64, f64); 2],
    width: f64,
}

/// A subgrid its parent is placing or laying out (CSS Grid 2 §9): its node, its span in each axis it is subgridded in
/// (0 in the others), its parent's gaps, and per subgridded axis once its parent's tracks are sized, where each of its
/// tracks starts and ends in its content box (a range of `grid_subgrid_lines`, empty before). All in its own axes and
/// directions, which may not be its parent's (see [`SubgridTurn`]).
#[derive(Clone, Copy, Debug)]
pub(super) struct Subgrid {
    node: u32,
    span: [u32; 2],
    gaps: [f64; 2],
    lines: [(u32, u32); 2],
    /// Its parent's line names and areas (ranges of the pools) and its first line among its parent's explicit lines
    /// (in its parent's axes).
    names: (u32, u32),
    areas: (u32, u32),
    start: [i32; 2],
    turn: SubgridTurn,
}

/// How a subgrid's own axes lie in its parent's (CSS Grid 2 §9: a subgrid in another writing mode or direction maps
/// its axes to its parent's): `swap` when its columns are its parent's rows (orthogonal writing modes); per own axis,
/// `flip` when it runs against its parent's axis there (its line 0 is its parent's last line of its span); `names` when
/// its direction differs from its parent's, which numbers its parent's line names from the far end in both axes.
/// Chromium 158: `grid_item.cc` (`GridItemData`: `is_parallel_with_root_grid`,
/// `is_opposite_direction_in_root_grid_columns` / `_rows`), `grid_line_resolver.cc` (`GridLineResolver`'s
/// `is_opposite_direction_to_parent`, which compares the directions only).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct SubgridTurn {
    swap: bool,
    flip: [bool; 2],
    names: bool,
}

impl SubgridTurn {
    /// The parent's axis an own axis lies along.
    fn parent(self, axis: usize) -> usize {
        axis ^ usize::from(self.swap)
    }

    /// Axis bits (bit 0 columns, bit 1 rows) of one grid in the other's (the mapping is its own inverse).
    fn bits(self, bits: u8) -> u8 {
        if self.swap {
            ((bits & 1) << 1) | ((bits >> 1) & 1)
        } else {
            bits
        }
    }
}

/// Where a subgrid's track starts and ends in its content box, and the first and last baselines its parent's row
/// shares there (from the track's start and from its end; NaN for none).
#[derive(Clone, Copy, Debug)]
pub(super) struct SubgridLine {
    low: f64,
    high: f64,
    first: f64,
    last: f64,
}

/// The most tracks a subgrid spans; one spanning more is laid out as a grid of its own (`subgrid` as `none`).
const MAX_SUBGRID_SPAN: u32 = 1000;

/// A name of lines of the explicit grid: its axis, the lines (from 0) it names, `times` of them `period` apart from
/// `line` (a name in a repeat names a line of each repetition; outside one, `period` 0 and one line), and its byte
/// range in the string of `node` (the container's, or a parent grid's for a subgrid's lines). Lines past the explicit
/// grid are not named.
#[derive(Clone, Copy, Debug)]
pub(super) struct GridName {
    column: bool,
    /// Of a `subgrid` list in a box that is no subgrid: it names no line of its own, only those of the subgrids in it.
    handed: bool,
    line: u32,
    period: u32,
    times: u32,
    start: u32,
    end: u32,
    node: u32,
}

impl GridName {
    /// The last line it names.
    fn last(&self) -> u64 {
        u64::from(self.line) + u64::from(self.period) * u64::from(self.times - 1)
    }

    /// Whether it names `line`.
    fn names(&self, line: u64) -> bool {
        let first = u64::from(self.line);
        if line < first || line > self.last() {
            return false;
        }
        self.period == 0 || (line - first).is_multiple_of(u64::from(self.period))
    }

    /// How many lines up to `line` it names.
    fn up_to(&self, line: u64) -> u64 {
        let first = u64::from(self.line);
        if line < first {
            0
        } else if self.period == 0 {
            1
        } else {
            ((line - first) / u64::from(self.period) + 1).min(u64::from(self.times))
        }
    }
}

/// A run of a track list: `size` template tracks from `first`, repeated from line `line` of the explicit grid up to
/// the next run's (or the template's end); a track outside any repeat is a run of one. `fit` for an `auto-fit` repeat.
/// Lines past `u32::MAX` are `u32::MAX`, past the explicit grid.
#[derive(Clone, Copy, Debug)]
pub(super) struct GridRepeat {
    first: u32,
    size: u32,
    line: u32,
    fit: bool,
}

/// Tracks of an axis between two lines where something starts or ends (an item, a repeat, the explicit grid), which
/// the sizing treats alike: `tracks` from line `line` (a track index), their sizes `period` apart (a repeat's size, the
/// auto tracks' count), held as one [`GridTrack`] per distinct size, from `first` (in the axis's tracks) in the order
/// they first come in. Once placed: where its first track starts and its last ends, and the room from a track's end
/// to the next one's start.
#[derive(Clone, Copy, Debug)]
pub(super) struct GridRange {
    line: i32,
    tracks: u32,
    period: u32,
    first: u32,
    runs: u32,
    collapsed: bool,
    position: f64,
    end: f64,
    step: f64,
    /// The baselines its items share (NaN for none): the group's at its first track's start, from that start, and the
    /// group's at its last track's end, from that end (Chromium's major and minor baselines of a set).
    major: f64,
    minor: f64,
}

/// A named template area: its name's byte range in the string of `node` (the container's, or a parent grid's for a
/// subgrid's lines), the axes whose lines it names (a parent's area names a subgrid's subgridded axes only) and its
/// lines there (`u32::MAX` for an edge not among them).
#[derive(Clone, Copy, Debug)]
pub(super) struct GridArea {
    start: u32,
    end: u32,
    lines: [(u32, u32); 2],
    node: u32,
    axes: u8,
}

/// A grid as the containing block of absolute boxes: its frame, padding and padding box (less its scrollbars).
#[derive(Clone, Copy, Debug)]
pub(super) struct GridBlock<'s> {
    frame: GridFrame<'s>,
    padding: Edges,
    padding_box: [f64; 2],
}

/// A grid being laid out: where its parts are in the pools.
#[derive(Clone, Copy, Debug)]
pub(super) struct GridFrame<'s> {
    /// The container.
    node: u32,
    /// The container's grid strings (empty without any).
    text: &'s str,
    /// The template and auto tracks (the repeats' sizes once): template columns, template rows, auto columns, auto
    /// rows, one after the other.
    templates: usize,
    counts: [usize; 4],
    /// The template's runs, columns from `repeats`, rows after them, and the tracks they make per axis.
    repeats: usize,
    repeat_count: [usize; 2],
    template_tracks: [u32; 2],
    /// Explicit tracks per axis (the templates, widened by the areas).
    explicit: [u32; 2],
    names: (usize, usize),
    areas: (usize, usize),
    items: (usize, usize),
    cells: usize,
    order: usize,
    /// The tracks (one per distinct size of each range): columns from `tracks`, rows after them.
    tracks: usize,
    count: [usize; 2],
    /// The ranges: columns from `ranges`, rows after them.
    ranges: usize,
    range_count: [usize; 2],
    /// Tracks per axis, and the implicit ones before the explicit grid.
    size: [i32; 2],
    leading: [i32; 2],
    /// Per axis, its span in its parent grid when it is a subgrid there (0 when not), and where its tracks start and
    /// end once its parent's are sized (a range of `grid_subgrid_lines`, empty before).
    subgrid: [u32; 2],
    subgrid_lines: [(u32, u32); 2],
    /// Per axis, whether its list is `subgrid` though it is no subgrid there.
    lone: [bool; 2],
    /// Its carried items' entries, from `carried` in `grid_carried`.
    carried: usize,
}

impl GridFrame<'_> {
    /// The container.
    pub(super) fn node(&self) -> u32 {
        self.node
    }

    /// Per axis, how many tracks are before the explicit grid's first line, and how many are in it.
    pub(super) fn edges(&self) -> ([u32; 2], [u32; 2]) {
        (self.leading.map(|n| n.max(0) as u32), self.explicit)
    }

    /// An axis's tracks: their first index in the pool and their count.
    fn axis(&self, axis: usize) -> (usize, usize) {
        if axis == 0 {
            (self.tracks, self.count[0])
        } else {
            (self.tracks + self.count[0], self.count[1])
        }
    }

    /// An axis's ranges: their first index in the pool and their count.
    fn range_axis(&self, axis: usize) -> (usize, usize) {
        if axis == 0 {
            (self.ranges, self.range_count[0])
        } else {
            (self.ranges + self.range_count[0], self.range_count[1])
        }
    }

    /// An axis's repeats in the pool.
    fn repeat_axis(&self, axis: usize) -> (usize, usize) {
        if axis == 0 {
            (self.repeats, self.repeat_count[0])
        } else {
            (self.repeats + self.repeat_count[0], self.repeat_count[1])
        }
    }
}

/// The space a track sizing runs in.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Space {
    Definite(f64),
    MinContent,
    MaxContent,
}

/// A step of the intrinsic track sizing (§11.5 step 3): which tracks it grows, which of their sizes, and with which
/// contribution.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Step {
    IntrinsicMinimums,
    ContentMinimums,
    MaxContentMinimums,
    IntrinsicMaximums,
    MaxContentMaximums,
}

const STEPS: [Step; 5] = [
    Step::IntrinsicMinimums,
    Step::ContentMinimums,
    Step::MaxContentMinimums,
    Step::IntrinsicMaximums,
    Step::MaxContentMaximums,
];

impl Step {
    fn limits(self) -> bool {
        matches!(self, Step::IntrinsicMaximums | Step::MaxContentMaximums)
    }

    /// Which contribution: the minimum (0), min-content (1) or max-content (2) one.
    fn contribution(self) -> usize {
        match self {
            Step::IntrinsicMinimums => 0,
            Step::ContentMinimums | Step::IntrinsicMaximums => 1,
            Step::MaxContentMinimums | Step::MaxContentMaximums => 2,
        }
    }

    fn affects(self, track: &GridTrack) -> bool {
        match self {
            Step::IntrinsicMinimums => matches!(
                track.min,
                Breadth::MinContent | Breadth::MaxContent | Breadth::Auto
            ),
            Step::ContentMinimums => {
                matches!(track.min, Breadth::MinContent | Breadth::MaxContent)
            }
            Step::MaxContentMinimums => track.min == Breadth::MaxContent,
            Step::IntrinsicMaximums => track.intrinsic_max() && !track.lone,
            Step::MaxContentMaximums => track.max_content_max() && !track.lone,
        }
    }
}

/// The grid strings of a container, by part (empty for none).
fn parts(text: &str) -> [&str; 9] {
    let mut parts = [""; 9];
    for (index, part) in text.split('\0').enumerate().take(9) {
        parts[index] = part;
    }
    parts
}

/// A part's byte offset in the container's string.
fn offset_in(text: &str, part: &str) -> usize {
    if part.is_empty() {
        0
    } else {
        part.as_ptr() as usize - text.as_ptr() as usize
    }
}

/// A line past `u32::MAX` as `u32::MAX` (past the explicit grid either way).
fn line_u32(line: u64) -> u32 {
    u32::try_from(line).unwrap_or(u32::MAX)
}

/// Collects a track list into the pools without repeating anything: its tracks once, its runs, its names.
struct Collect<'w> {
    tracks: &'w mut Vec<GridTrack>,
    repeats: &'w mut Vec<GridRepeat>,
    names: &'w mut Vec<GridName>,
    column: bool,
    /// The list's byte offset in the container's string, and the list itself.
    offset: usize,
    list: &'w str,
    /// The next track's line.
    line: u64,
    /// A repeat being read: its count and where its tracks and names start (its names hold their offset in it).
    repeat: Option<(Repeat, usize, usize)>,
    /// The automatic repeat's repetitions.
    repetitions: u32,
    failed: bool,
    /// The container.
    node: u32,
    /// A subgrid's list: each `[...]` names a line of its own and there are no tracks; `named` when the grid is a
    /// subgrid in this axis (else the list is `none` to it, and its names go to the subgrids in it alone, as Edge 159
    /// does: WPT css-grid `grid-lanes/subgrid/…/column-line-names-012`); the lists the current repeat has.
    subgrid: bool,
    named: bool,
    lists: u32,
}

impl Collect<'_> {
    fn text(&self, entry: &GridName) -> &str {
        &self.list[entry.start as usize - self.offset..entry.end as usize - self.offset]
    }
}

impl TrackSink for Collect<'_> {
    fn name(&mut self, name: &str) {
        let start = name.as_ptr() as usize - self.list.as_ptr() as usize + self.offset;
        let line = match self.repeat {
            Some(_) if self.subgrid => self.lists,
            Some((_, tracks, _)) => (self.tracks.len() - tracks) as u32,
            None => line_u32(self.line),
        };
        let entry = GridName {
            column: self.column,
            handed: self.subgrid && !self.named,
            line,
            period: 0,
            times: 1,
            start: start as u32,
            end: (start + name.len()) as u32,
            node: self.node,
        };
        self.failed |= push(self.names, entry).is_err();
    }

    fn track(&mut self, size: TrackSize) {
        if self.repeat.is_none() {
            let run = GridRepeat {
                first: self.tracks.len() as u32,
                size: 1,
                line: line_u32(self.line),
                fit: false,
            };
            self.failed |= push(self.repeats, run).is_err();
            self.line += 1;
        }
        self.failed |= push(self.tracks, GridTrack::new(size)).is_err();
    }

    fn subgrid(&mut self) {
        self.subgrid = true;
    }

    fn end_names(&mut self) {
        if self.subgrid {
            if self.repeat.is_some() {
                self.lists += 1;
            } else {
                self.line += 1;
            }
        }
    }

    fn repeat(&mut self, count: Repeat) {
        self.repeat = Some((count, self.tracks.len(), self.names.len()));
        self.lists = 0;
    }

    fn end_repeat(&mut self) {
        let Some((count, tracks, names)) = self.repeat.take() else {
            return;
        };
        let size = if self.subgrid {
            self.lists
        } else {
            (self.tracks.len() - tracks) as u32
        };
        // A count past the most tracks there are makes as many as one at it.
        let times = match count {
            Repeat::Count(times) => times.min(strings::MAX_GRID_LINE),
            Repeat::AutoFill | Repeat::AutoFit if self.subgrid && !self.named => 0,
            Repeat::AutoFill | Repeat::AutoFit => self.repetitions,
        };
        if times == 0 {
            // An automatic repeat of a subgrid's names that does not fit names nothing.
            self.names.truncate(names);
            return;
        }
        if !self.subgrid {
            let run = GridRepeat {
                first: tracks as u32,
                size,
                line: line_u32(self.line),
                fit: count == Repeat::AutoFit,
            };
            self.failed |= push(self.repeats, run).is_err();
        }
        // Each name of the repeat names its line in every repetition. A name twice at one offset names its lines once;
        // one at the end of the repetition and at its start names one more line than either.
        // (Names come in the order of their offsets: the same offset's are together, the start's first.)
        const AGAIN: u32 = u32::MAX;
        for index in names..self.names.len() {
            let entry = self.names[index];
            let text = self.text(&entry);
            let again = (names..index)
                .rev()
                .take_while(|&other| self.names[other].line == entry.line)
                .any(|other| self.text(&self.names[other]) == text);
            if again {
                self.names[index].period = AGAIN;
            }
        }
        let mut kept = names;
        for index in names..self.names.len() {
            let entry = self.names[index];
            if entry.period == AGAIN {
                continue;
            }
            let text = self.text(&entry);
            if entry.line == size
                && let Some(start) = (names..kept)
                    .take_while(|&other| self.names[other].line == 0)
                    .find(|&other| self.text(&self.names[other]) == text)
            {
                self.names[start].times += 1;
                continue;
            }
            self.names[kept] = GridName { times, ..entry };
            kept += 1;
        }
        self.names.truncate(kept);
        for entry in &mut self.names[names..] {
            entry.line = line_u32(self.line + u64::from(entry.line));
            entry.period = size;
        }
        self.line += u64::from(size) * u64::from(times);
    }
}

/// Collects auto tracks into the pool.
struct Sizes<'w> {
    tracks: &'w mut Vec<GridTrack>,
    failed: bool,
}

impl TrackSink for Sizes<'_> {
    fn track(&mut self, size: TrackSize) {
        self.failed |= push(self.tracks, GridTrack::new(size)).is_err();
    }
}

/// Collects template areas into the pool.
struct Areas<'w> {
    areas: &'w mut Vec<GridArea>,
    node: u32,
    offset: usize,
    list: &'w str,
    size: (u32, u32),
    failed: bool,
}

impl strings::AreaSink for Areas<'_> {
    fn size(&mut self, rows: u32, columns: u32) {
        self.size = (rows, columns);
    }

    fn area(&mut self, name: &str, rows: (u32, u32), columns: (u32, u32)) {
        let start = name.as_ptr() as usize - self.list.as_ptr() as usize + self.offset;
        let area = GridArea {
            start: start as u32,
            end: (start + name.len()) as u32,
            lines: [columns, rows],
            node: self.node,
            axes: 0b11,
        };
        self.failed |= push(self.areas, area).is_err();
    }
}

/// How an end of an item's placement resolves on its own.
#[derive(Clone, Copy, Debug)]
enum End {
    Line(i64),
    Span(i64, bool),
    Auto,
}

impl<'s, S: LayoutSource> Pass<'s, '_, '_, S> {
    /// A node's grid strings: its source's, or none.
    fn grid_text(&self, node: u32) -> &'s str {
        let source: &'s S = self.source;
        source.grid_text(self.source_of(node)).unwrap_or("")
    }

    /// Lay a grid container out (CSS Grid 1).
    pub(super) fn grid(
        &mut self,
        node: u32,
        depth: usize,
        sizes: Sizing,
        limit_width: Option<f64>,
    ) -> Result<u32, PassError> {
        let Sizing {
            cb_width,
            cb_height,
            width,
            height,
            padding,
            margin,
            extra_width,
            extra_height,
            gutter_width,
            gutter_height,
            indefinite_height,
            ratio_height,
            ..
        } = sizes;
        let style = self.style(node);
        let synthesized = self.synthesized_part(node);
        let (inset_width, inset_height) =
            (extra_width + gutter_width, extra_height + gutter_height);
        // Its width: given, else fit-content within the line it is in.
        let used_width = match width {
            Some(width) => width,
            None => {
                let max = self.intrinsic(node, depth, true, false, cb_width, cb_height)?;
                let min = self.intrinsic(node, depth, true, true, cb_width, cb_height)?;
                let fit = limit_width.map_or(max, |limit| max.min(limit.max(min)));
                clamp_dimension(fit, &style, true, cb_width, extra_width)
            }
        };
        let inner_width = (used_width - inset_width).max(0.0);
        // A grid under block-size containment with a `contain-intrinsic-size` height sizes its rows in that height,
        // within its minimum and maximum, as if it were its own (CSS Contain 2 §3.1; Chromium's `GridLayoutAlgorithm`
        // constructor and `ComputeIntrinsicBlockSizeIgnoringChildren`; Edge 158, WPT css-sizing
        // `contain-intrinsic-size/contain-intrinsic-size-023`: `1fr 2fr` rows with a gap of 5 share 80 - 5 as 25 and
        // 50).
        let height = height.or_else(|| match style.contain_intrinsic_height {
            Length::Points(_) => contained(&style, false).map(|content| {
                clamp_dimension(content + inset_height, &style, false, cb_height, extra_height)
            }),
            _ => None,
        });
        // Without one, in the height its tracks alone give it.
        let height = match height {
            None if style.contain & contain::BLOCK_SIZE != 0 => {
                let rows = self.grid_without_items(node, depth, 1, Space::MaxContent, [Some(inner_width), None], (cb_width, cb_height))?;
                Some(clamp_dimension(rows + inset_height, &style, false, cb_height, extra_height))
            }
            height => height,
        };
        let inner_height = height.map(|height| (height - inset_height).max(0.0));
        let percent_height = inner_height.filter(|_| !indefinite_height);
        let mut gaps = self.grid_gaps(node, &style, Some(inner_width), percent_height);
        let limits = self.grid_limits(&style, cb_width, cb_height, extra_width, extra_height);
        let (child_base, child_count) = self.push_children(node)?;
        let frame = self.grid_frame(
            node,
            (child_base, child_count),
            [Some(inner_width), inner_height],
            limits,
            gaps,
        )?;
        self.baselines(&frame, 0, gaps, depth, false)?;
        self.size_axis(
            &frame,
            0,
            Space::Definite(inner_width),
            gaps,
            Some(inner_width),
            depth,
        )?;
        // The rows are sized with the columns' areas as `justify-content` spreads them (Edge 158, WPT css-grid
        // `grid-content-distribution-must-account-for-track-sizing-001`: an item spanning two 50 px columns spread
        // across 200 by space-between wraps in 200).
        let justify = Distribute::from_justify(style.justify_content);
        let mut row_gaps = [self.distributed_gap(&frame, 0, inner_width, gaps[0], justify), gaps[1]];
        self.baselines(&frame, 1, row_gaps, depth, false)?;
        let row_space = inner_height.map_or(Space::MaxContent, Space::Definite);
        self.size_axis(&frame, 1, row_space, row_gaps, percent_height, depth)?;
        // Items whose widths follow their rows' height: the columns again, then the rows (CSS Grid 2 §12.1).
        if self.rows_known(&frame, gaps, inner_height, depth)? {
            let space = Space::Definite(inner_width);
            self.size_axis(&frame, 0, space, gaps, Some(inner_width), depth)?;
            self.forget_rows(&frame);
            row_gaps[0] = self.distributed_gap(&frame, 0, inner_width, gaps[0], justify);
            self.baselines(&frame, 1, row_gaps, depth, false)?;
            self.size_axis(&frame, 1, row_space, row_gaps, percent_height, depth)?;
        }
        let rows_height = self.axis_size(&frame, 1, gaps[1]);
        let used_height = match height {
            // The automatic minimum height of a grid whose height comes from its ratio is its rows', within its
            // maximum (CSS Sizing 4 §5.1; Edge 158, WPT css-sizing `aspect-ratio/grid-aspect-ratio-039`: a grid 100
            // wide, `aspect-ratio: 2/1`, around a 100 high item is 100 high).
            Some(height) if ratio_height => height.max(clamp_dimension(
                rows_height + inset_height,
                &style,
                false,
                cb_height,
                extra_height,
            )),
            Some(height) => height,
            None => {
                let used = clamp_dimension(
                    rows_height + inset_height,
                    &style,
                    false,
                    cb_height,
                    extra_height,
                );
                // The rows are sized again in the height they give (or a minimum height they do not fill), their
                // percentages resolved against it (§7.2.1), their fractions in it; a maximum height smaller than they
                // are leaves them as they are (they overflow, as Chromium).
                let inner = (used - inset_height).max(0.0);
                // Rows that depend on the available size (a fraction or a percentage) are sized in the height the
                // grid has, a maximum height included (CSS Grid 2 §12.7.1; Edge 158, WPT css-grid
                // `layout-algorithm/flex-sizing-rows-min-max-height-001`: `minmax(10px, 1fr) minmax(10px, 4fr)` with
                // a gap of 33 under `max-height: 70px` are 10 and 27).
                let (first_row, row_count) = frame.axis(1);
                let dependent = self.ws.grid_tracks[first_row..first_row + row_count].iter().any(|track| {
                    track.flex().is_some()
                        || [track.template.min, track.template.max].iter().any(|breadth| {
                            matches!(
                                breadth,
                                Breadth::Percent(_)
                                    | Breadth::Math(_)
                                    | Breadth::FitContentPercent(_)
                                    | Breadth::FitContentMath(_)
                            )
                        })
                });
                let space = if dependent { inner } else { inner.max(rows_height) };
                self.size_axis(&frame, 1, Space::Definite(space), row_gaps, Some(inner), depth)?;
                used
            }
        };
        let inner_height = (used_height - inset_height).max(0.0);
        // A percentage row gap without a definite height to resolve against: none for the grid's height, then that
        // height's between the rows, which may overflow (Edge 158, WPT css-grid
        // `alignment/grid-gutters-014`: 15% in a grid 100 high opens 15 between its rows).
        if percent_height.is_none() && style.row_gap.has_percent() {
            gaps[1] = style.row_gap.resolve(Some(inner_height)).unwrap_or(0.0);
        }
        self.align_tracks(
            &frame,
            0,
            inner_width,
            gaps[0],
            Distribute::from_justify(style.justify_content),
            style.justify_content_safe,
        );
        self.align_tracks(
            &frame,
            1,
            inner_height,
            gaps[1],
            Distribute::from_content(style.align_content),
            style.align_content_safe,
        );
        self.tell_grid(&frame, (used_width, used_height));
        // The baselines the items share once they are laid out in their areas (Chromium's
        // `GridLayoutAlgorithm::CompleteFinalBaselineAlignment`).
        self.baselines(&frame, 0, row_gaps, depth, true)?;
        self.baselines(&frame, 1, row_gaps, depth, true)?;
        // The items in their areas.
        let result_base = self.ws.results.len();
        for _ in 0..child_count {
            push(&mut self.ws.results, NONE)?;
        }
        let (content_left, content_top) = (
            style.border.left + padding.left,
            style.border.top + padding.top,
        );
        let mut first: Option<(i32, f64)> = None;
        let mut last: Option<(i32, f64)> = None;
        let mut aligned: [Option<f64>; 4] = [None; 4];
        // The rows the baselines come from: the first and the last that hold items (CSS Grid 1 §10.8, as Edge 158).
        let own = || {
            self.ws.grid_items[frame.items.0..frame.items.0 + frame.items.1]
                .iter()
                .filter(|entry| entry.carried == NONE)
        };
        let first_row = own().map(|entry| entry.lines[1].0).min().unwrap_or(0);
        let last_row = own()
            .map(|entry| entry.lines[1].1)
            .max()
            .unwrap_or(frame.size[1]);
        for item in frame.items.0..frame.items.0 + frame.items.1 {
            let entry = self.ws.grid_items[item];
            // A subgrid's items are laid out by it.
            if entry.carried != NONE {
                continue;
            }
            let (x, area_width) = self.area(&frame, entry, 0);
            let (y, area_height) = self.area(&frame, entry, 1);
            let record = self.item_record(&frame, item, area_width, Some(area_height), depth)?;
            let laid = self.ws.records[record as usize];
            let child_style = self.style(entry.node);
            let margins = child_style.margin.resolve(Some(area_width));
            let (dx, dy) = self.self_alignment(
                &style,
                &child_style,
                (area_width, area_height),
                &laid,
                margins,
            );
            // A subgrid fills its area in its subgridded axes (CSS Grid 2 §9).
            let dx = if entry.subgrid & 1 != 0 { 0.0 } else { dx };
            let dy = if entry.subgrid & 2 != 0 { 0.0 } else { dy };
            // Baseline-aligned: its border box as far from its area's edge on its group's side as its baseline is from
            // the shared one; one that fell back, at that edge (Chromium's `ComputeBaselineOffset`,
            // `GridItemData::SetAlignmentFallback`).
            let on_baseline = |axis: usize, area: f64, size: f64, start: f64, end: f64, other: f64| {
                match (entry.group[axis], entry.delta[axis]) {
                    (0, _) => other,
                    (1, delta) if !delta.is_nan() => delta - start,
                    (_, delta) if !delta.is_nan() => area - delta - size - start,
                    (1, _) => 0.0,
                    _ => area - size - start - end,
                }
            };
            let dx = on_baseline(0, area_width, laid.width, margins.left, margins.right, dx);
            let dy = on_baseline(1, area_height, laid.height, margins.top, margins.bottom, dy);
            let top = content_top + y + margins.top + dy;
            let placed = self.place(
                record,
                content_left + x + margins.left + dx,
                top,
                margins,
                Some(area_width),
                Some(area_height),
            )?;
            self.ws.results[result_base + entry.index as usize] = placed;
            // The grid's baselines come from where its items are before their relative offsets.
            let placed = BoxRecord {
                y: top,
                ..self.ws.records[placed as usize]
            };
            // Baselines: the first row's first item's, the last row's last item's (synthesized from its border box).
            // A first row's baseline-aligned items give the grid's baseline before any other item.
            // (Chromium's `GridBaselineAccumulator`: the first row's group at its start, else the one at its end; for
            // the last baseline the last row's group at its end, else the one at its start.)
            if !entry.delta[1].is_nan() {
                let own = if entry.bits[1] & BASE_LAST != 0 {
                    self.ws.last_baseline(&placed)
                } else {
                    placed.first_baseline()
                };
                let baseline = placed.y + own.unwrap_or(placed.height * synthesized);
                let major = entry.group[1] == 1;
                let slots = [
                    (major && entry.lines[1].0 == first_row, 0),
                    (!major && entry.lines[1].1 - 1 == first_row, 1),
                    (!major && entry.lines[1].1 == last_row, 2),
                    (major && entry.lines[1].0 == last_row - 1, 3),
                ];
                for (fits, slot) in slots {
                    if fits && aligned[slot].is_none() {
                        aligned[slot] = Some(baseline);
                    }
                }
            }
            if entry.lines[1].0 == first_row
                && first.is_none_or(|(column, _)| entry.lines[0].0 < column)
            {
                let baseline = placed.y + placed.first_baseline().unwrap_or(placed.height * synthesized);
                first = Some((entry.lines[0].0, baseline));
            }
            if entry.lines[1].1 == last_row
                && last.is_none_or(|(column, _)| entry.lines[0].0 >= column)
            {
                let baseline = placed.y + self.ws.last_baseline(&placed).unwrap_or(placed.height * synthesized);
                last = Some((entry.lines[0].0, baseline));
            }
        }
        // Absolutely positioned children: in the areas their lines name when the grid contains them (§9).
        if self.contains_absolutes(node, &style) {
            self.grid_absolute(
                &frame,
                depth,
                (child_base, child_count, result_base),
                (used_width, used_height),
                padding,
                (gutter_width, gutter_height),
            )?;
        }
        // Fixed children (and absolute ones when the grid does not contain them): the root's, or pending.
        let contains = self.contains_absolutes(node, &style);
        self.position_absolute(
            node,
            depth,
            child_base,
            child_count,
            result_base,
            used_width,
            used_height,
            padding,
            None,
            (gutter_width, gutter_height),
            contains,
        )?;
        if contains {
            let grid = GridBlock {
                frame,
                padding,
                padding_box: [
                    (used_width - style.border.horizontal() - gutter_width).max(0.0),
                    (used_height - style.border.vertical() - gutter_height).max(0.0),
                ],
            };
            self.keep_fixed_areas(&grid, (child_base, child_count, result_base), (used_width, used_height));
        }
        self.finish(depth, child_base, child_count, result_base)?;
        // Absolute descendants whose containing block it is take the areas their lines name: the frame lives until
        // they are laid out.
        let areas_at = self.ws.pending_areas.len();
        if self.contains_absolutes(node, &style) {
            let grid = GridBlock {
                frame,
                padding,
                padding_box: [
                    (used_width - style.border.horizontal() - gutter_width).max(0.0),
                    (used_height - style.border.vertical() - gutter_height).max(0.0),
                ],
            };
            self.resolve_escaping(
                node,
                depth,
                result_base,
                child_count,
                (used_width, used_height),
                (gutter_width, gutter_height),
                padding,
                Some(grid),
            )?;
        }
        let contained = self.contains_absolutes(node, &style).then(|| GridBlock {
            frame,
            padding,
            padding_box: [
                (used_width - style.border.horizontal() - gutter_width).max(0.0),
                (used_height - style.border.vertical() - gutter_height).max(0.0),
            ],
        });
        let rows = self.keep_grid_rows(&frame, content_top, (child_base, child_count), contained.as_ref());
        self.end_grid_frame(&frame);
        let record = self.new_box(
            node,
            Size {
                width: used_width,
                height: used_height,
            },
            padding,
            margin,
            result_base,
            child_count,
        )?;
        let clip = |baseline: f64| {
            if style.overflow_y() != Overflow::Visible {
                baseline.min(used_height)
            } else {
                baseline
            }
        };
        let first = aligned[0].or(aligned[1]).or(first.map(|(_, baseline)| baseline));
        let last = aligned[2].or(aligned[3]).or(last.map(|(_, baseline)| baseline));
        self.ws.records[record as usize].baseline = first.map_or(f64::NAN, clip);
        self.set_last_baseline(record, last.map(clip))?;
        if let Some(rows) = rows {
            let children = self.ws.records[record as usize].children;
            self.ws.grid_rows[rows].children = children;
            self.keep_contained_areas(children, areas_at);
        }
        self.ws.pending_areas.truncate(areas_at);
        self.ws.results.truncate(result_base);
        self.ws.children.truncate(child_base);
        Ok(record)
    }

    /// Keeps the rows of a grid laid out inside columns, its items' areas from its border box's top (`multicol::RowArea`),
    /// for the columns to break it by them. Where they are kept; none outside columns or when there is no room for them
    /// (the columns then go by its items alone).
    /// With `contained`, the areas of the absolute children it contains too, as their lines name them,
    /// for them to follow what the columns make of the rows (`Pass::absolute_in_broken`).
    fn keep_grid_rows(&mut self, frame: &GridFrame<'s>, content_top: f64, (child_base, child_count): (usize, usize), contained: Option<&GridBlock<'s>>) -> Option<usize> {
        if self.columns_depth == 0 || child_count == 0 || self.ws.row_areas.try_reserve(child_count).is_err() || self.ws.grid_rows.try_reserve(1).is_err() {
            return None;
        }
        let start = self.ws.row_areas.len();
        let (Ok(first), Ok(count)) = (u32::try_from(start), u32::try_from(child_count)) else {
            return None;
        };
        self.ws.row_areas.resize(start + child_count, super::multicol::RowArea::NONE);
        for item in frame.items.0..frame.items.0 + frame.items.1 {
            let entry = self.ws.grid_items[item];
            if entry.carried != NONE {
                continue;
            }
            let (top, height) = self.area(frame, entry, 1);
            let runs = self.runs_of(frame, 1, &entry);
            // (A subgrid's own rows are its grid's.)
            let fixed = frame.subgrid[1] == 0 && self.ws.grid_tracks[runs.0..runs.1].iter().all(|track| track.min.fixed() && track.max.fixed());
            let area = super::multicol::RowArea {
                top: content_top + top,
                bottom: content_top + top + height,
                grows: !fixed && entry.lines[1].1 - entry.lines[1].0 == 1,
                line: false,
                gap: if entry.lines[1].0 > 0 { (top - self.line_end(frame, 1, entry.lines[1].0)).max(0.0) } else { 0.0 },
            };
            self.ws.row_areas[start + entry.index as usize] = area;
        }
        if let Some(grid) = contained {
            let border = self.style(frame.node).border;
            for index in 0..child_count {
                let child = self.ws.children[child_base + index];
                if self.own_style(child).position != Position::Absolute || self.own_style(child).display == Display::None {
                    continue;
                }
                let area = self.absolute_area(grid, child);
                self.keep_contained_area(child, area, (border.left, border.top));
            }
        }
        let empty = self.keep_empty_rows(frame, content_top);
        self.ws.grid_rows.push(super::multicol::GridRows { children: NONE, start: first, count, empty });
        Some(self.ws.grid_rows.len() - 1)
    }

    /// Keeps the area `area` (across and down, each its start and its size) that the lines of `child` name in the grid that
    /// contains it, whose padding box starts at `(left, top)` in its border box, for its record (`keep_contained_areas`): inside columns only.
    /// None when there is no room for it (it then stays as it is laid out).
    pub(super) fn keep_contained_area(&mut self, child: u32, [(x, width), (y, height)]: [(f64, f64); 2], (left, top): (f64, f64)) {
        if self.columns_depth > 0 && self.ws.pending_areas.try_reserve(1).is_ok() {
            self.ws.pending_areas.push((child, [[left + x, width], [top + y, top + y + height]]));
        }
    }

    /// Keeps the areas pending from `from` with the layout of the grid they are in, whose record's children start at
    /// `children`, past those of every grid before (`Workspace::contained_areas`): laid out at another width, it has others.
    fn keep_contained_areas(&mut self, children: u32, from: usize) {
        let super::Workspace { pending_areas, contained_areas, .. } = &mut *self.ws;
        let areas = &mut pending_areas[from..];
        if areas.is_empty() || contained_areas.last().is_some_and(|last| last.children >= children) || contained_areas.try_reserve(areas.len()).is_err() {
            return;
        }
        areas.sort_by_key(|&(node, _)| node);
        contained_areas.extend(areas.iter().map(|&(node, area)| super::multicol::ContainedArea { children, node, area }));
    }

    /// Keeps the rows of a grid that no item is in, from the top, after its items' (`keep_grid_rows`): how many. Rows with
    /// no room between them are one, and so are more than `MOST` alike. None when there is no room for them.
    fn keep_empty_rows(&mut self, frame: &GridFrame<'s>, content_top: f64) -> u32 {
        const MOST: u32 = 1000;
        let (ranges, range_count) = frame.range_axis(1);
        let start = self.ws.row_areas.len();
        // How many more items are in each range than in the one before it.
        let mut items: Vec<i32> = Vec::new();
        if items.try_reserve_exact(range_count + 1).is_err() {
            return 0;
        }
        items.resize(range_count + 1, 0);
        for entry in &self.ws.grid_items[frame.items.0..frame.items.0 + frame.items.1] {
            if entry.carried == NONE {
                items[entry.spans[1].0 as usize] += 1;
                items[entry.spans[1].1 as usize] -= 1;
            }
        }
        let mut inside = 0;
        for (range, more) in self.ws.grid_ranges[ranges..ranges + range_count].iter().zip(items) {
            inside += more;
            let height = range.end - range.position;
            if inside > 0 || range.collapsed || height <= 0.0 {
                continue;
            }
            let parts = if range.step > 0.0 && range.tracks <= MOST { range.tracks } else { 1 };
            if self.ws.row_areas.try_reserve(parts as usize).is_err() {
                self.ws.row_areas.truncate(start);
                return 0;
            }
            let tracks = &self.ws.grid_tracks[frame.axis(1).0 + range.first as usize..][..range.runs as usize];
            let mut top = content_top + range.position;
            for part in 0..parts {
                let own = if tracks.len() > 1 && parts > 1 {
                    tracks[(part % range.period) as usize].base
                } else {
                    (height - range.step * f64::from(parts - 1)) / f64::from(parts)
                };
                match self.ws.row_areas[start..].last_mut() {
                    Some(before) if top <= before.bottom + 1e-6 => before.bottom = top + own,
                    _ => self.ws.row_areas.push(super::multicol::RowArea { top, bottom: top + own, grows: false, line: false, gap: 0.0 }),
                }
                top += own + range.step;
            }
        }
        u32::try_from(self.ws.row_areas.len() - start).unwrap_or(0)
    }

    /// The content size of a size-contained grid along `axis`: its explicit tracks' and their gaps', as if it held no item
    /// (CSS Containment 2 §3.1; Chromium's `ComputeIntrinsicBlockSizeIgnoringChildren`; Edge 159, WPT css-contain
    /// `contain-size-grid-002` to `-006`).
    fn grid_without_items(
        &mut self,
        node: u32,
        depth: usize,
        axis: usize,
        space: Space,
        inner: [Option<f64>; 2],
        (cb_width, cb_height): (Option<f64>, Option<f64>),
    ) -> Result<f64, PassError> {
        let style = self.style(node);
        let (extra_width, extra_height) = (extra_of(&style, true, cb_width), extra_of(&style, false, cb_width));
        let gaps = self.grid_gaps(node, &style, inner[0], inner[1]);
        let limits = self.grid_limits(&style, cb_width, cb_height, extra_width, extra_height);
        let frame = self.grid_frame(node, (self.ws.children.len(), 0), inner, limits, gaps)?;
        self.size_axis(&frame, axis, space, gaps, inner[axis], depth)?;
        let size = self.axis_size(&frame, axis, gaps[axis]);
        self.end_grid_frame(&frame);
        Ok(size)
    }

    /// The content width of a size-contained grid that gives none of its own (`contain-intrinsic-width`).
    pub(super) fn contained_grid_width(
        &mut self,
        node: u32,
        depth: usize,
        minimum: bool,
        cbs: (Option<f64>, Option<f64>),
    ) -> Result<f64, PassError> {
        let space = if minimum { Space::MinContent } else { Space::MaxContent };
        self.grid_without_items(node, depth, 0, space, [None, None], cbs)
    }

    /// A grid container's content width (`row`; its columns' under a min- or max-content constraint) or height.
    pub(super) fn grid_content(
        &mut self,
        node: u32,
        depth: usize,
        row: bool,
        minimum: bool,
        cb_width: Option<f64>,
        cb_height: Option<f64>,
    ) -> Result<f64, PassError> {
        let style = self.style(node);
        if !row {
            // (At the width it has when it fills its container, not the narrower one of its content: three columns around
            // `container-type: inline-size` boxes, which are 0 wide by their content, were each one word wide and forty
            // lines high there; stripe.com 7,000 px too long.)
            let width = self.filled_width(node, &style, cb_width);
            let record = self.compute(
                node, depth, cb_width, cb_height, width, None, cb_width, None, false, false,
            )?;
            let extra = extra_of(&style, false, cb_width) + scroll_gutter_block(&style);
            return Ok((self.ws.records[record as usize].height - extra).max(0.0));
        }
        let (extra_width, extra_height) = (
            extra_of(&style, true, cb_width),
            extra_of(&style, false, cb_width),
        );
        let gaps = self.grid_gaps(node, &style, None, None);
        let limits = self.grid_limits(&style, cb_width, cb_height, extra_width, extra_height);
        let (child_base, child_count) = self.push_children(node)?;
        // A definite height counts the rows' automatic repeats, as it does in layout (Edge 158, WPT css-grid
        // `grid-definition/grid-auto-repeat-rows-dynamic-height-001`: `height: 100%` of 200 repeats 100 px rows
        // twice, so four items flowing in columns are two columns wide).
        let inner_height = dimension(style.height, cb_height, extra_height, &style).map(|height| {
            let height = clamp_dimension(height, &style, false, cb_height, extra_height);
            (height - extra_height - scroll_gutter(&style)).max(0.0)
        });
        let frame =
            self.grid_frame(node, (child_base, child_count), [None, inner_height], limits, gaps)?;
        self.baselines(&frame, 0, gaps, depth, false)?;
        let space = if minimum {
            Space::MinContent
        } else {
            Space::MaxContent
        };
        self.size_axis(&frame, 0, space, gaps, None, depth)?;
        // Items whose widths follow their rows' height: the rows, then the columns again (CSS Grid 2 §12.1).
        if self.width_follows_rows(&frame) {
            // The rows are sized as in a layout, in the grid's height when it has one (Chromium's
            // `GridTrackSizingAlgorithm::DetermineFreeSpace`: the sizing constraint is the columns' only).
            let own = dimension(style.height, cb_height, extra_height, &style).map(|height| {
                let height = clamp_dimension(height, &style, false, cb_height, extra_height);
                (height - extra_height - scroll_gutter(&style)).max(0.0)
            });
            let rows = own.map_or(Space::MaxContent, Space::Definite);
            self.size_axis(&frame, 1, rows, gaps, own, depth)?;
            if self.rows_known(&frame, gaps, own, depth)? {
                self.size_axis(&frame, 0, space, gaps, None, depth)?;
            }
        }
        let width = self.axis_size(&frame, 0, gaps[0]);
        self.end_grid_frame(&frame);
        self.ws.children.truncate(child_base);
        Ok(width)
    }

    /// The content box's minimum and maximum sizes per axis, which count automatic repeats when its size is not
    /// definite.
    fn grid_limits(
        &self,
        style: &Style,
        cb_width: Option<f64>,
        cb_height: Option<f64>,
        extra_width: f64,
        extra_height: f64,
    ) -> [(Option<f64>, Option<f64>); 2] {
        // (`stretch`: its containing block's size less its margins. Edge 159, WPT css-grid
        // `grid-container-auto-fill-max-width-stretch-orthogonal-002`.)
        let margins = style.margin.resolve(cb_width);
        let inner = |length: Length, reference: Option<f64>, extra: f64, margins: f64| {
            let filled = reference.filter(|_| length == Length::Stretch).map(|room| room - margins);
            filled.or_else(|| dimension(length, reference, extra, style)).map(|value| (value - extra).max(0.0))
        };
        let (across, down) = (margins.horizontal(), margins.vertical());
        let mut limits = [
            (
                inner(style.min_width, cb_width, extra_width, across),
                inner(style.max_width, cb_width, extra_width, across),
            ),
            (
                inner(style.min_height, cb_height, extra_height, down),
                inner(style.max_height, cb_height, extra_height, down),
            ),
        ];
        // A ratio transfers the other axis's minimum to an axis without one (CSS Sizing 4 §5.2.1; Edge 158, WPT
        // css-grid `grid-definition/grid-auto-repeat-aspect-ratio-001`: `aspect-ratio: 1/1; min-height: 60px` repeats
        // `auto-fill` 50 px columns twice, to fill 60 across).
        if let Some(ratio) = style.aspect_ratio {
            for (axis, row, reference, other, extra) in [
                (0, true, cb_height, extra_height, extra_width),
                (1, false, cb_width, extra_width, extra_height),
            ] {
                let minimum = transferred_limits(style, row, ratio, reference, other, extra).minimum;
                if limits[axis].0.is_none() && minimum.is_finite() {
                    limits[axis].0 = Some((minimum - extra).max(0.0));
                }
            }
        }
        limits
    }

    /// Truncate the grid pools back to before `frame`.
    fn end_grid_frame(&mut self, frame: &GridFrame<'s>) {
        self.end_grid_pools(frame);
        self.ws.grid_items.truncate(frame.items.0);
    }

    /// Truncate the grid pools but the items back to before `frame`.
    fn end_grid_pools(&mut self, frame: &GridFrame<'s>) {
        self.ws.grid_ranges.truncate(frame.ranges);
        self.ws.grid_carried.truncate(frame.carried);
        self.ws.grid_repeats.truncate(frame.repeats);
        self.ws.grid_tracks.truncate(frame.tracks);
        self.ws.grid_order.truncate(frame.order);
        self.ws.grid_cells.truncate(frame.cells);
        self.ws.grid_areas.truncate(frame.areas.0);
        self.ws.grid_names.truncate(frame.names.0);
        self.ws.grid_templates.truncate(frame.templates);
    }

    // ───────────────────────────── the explicit grid and placement ─────────────────────────────

    /// A subgrid without a span of its own spans its line names' tracks (CSS Grid 2 §9.1): its `lines` in each axis
    /// where its `ends` give no span and not both lines.
    fn span_subgrid_lines(&self, child: u32, ends: [(GridLine, GridLine); 2], lines: &mut [(i32, i32); 2]) {
        for (axis, (start, end)) in ends.into_iter().enumerate() {
            let spanned = matches!(start, GridLine::Span { .. })
                || matches!(end, GridLine::Span { .. })
                || (start != GridLine::Auto && end != GridLine::Auto);
            if spanned {
                continue;
            }
            let own = parts(self.grid_text(child));
            if let Some(span) = subgrid_span(own[axis]) {
                let (first, last) = lines[axis];
                lines[axis] = if end != GridLine::Auto { (last - span, last) } else { (first, first + span) };
            }
        }
    }

    /// Build a grid: its templates (automatic repeats counted in `inner`, the content box's definite sizes, or in
    /// its limits), its names and areas, its items placed, and its tracks, explicit and implicit.
    fn grid_frame(
        &mut self,
        node: u32,
        children: (usize, usize),
        inner: [Option<f64>; 2],
        limits: [(Option<f64>, Option<f64>); 2],
        gaps: [f64; 2],
    ) -> Result<GridFrame<'s>, PassError> {
        let text = self.grid_text(node);
        let parts = parts(text);
        // A subgrid's span in its parent in each subgridded axis, and its tracks once its parent's are sized.
        let context = self.subgrid_of(node);
        let (subgrid, subgrid_lines) = context.map_or(([0; 2], [(0, 0); 2]), |context| {
            (context.span, context.lines)
        });
        let templates = self.ws.grid_templates.len();
        let repeats = self.ws.grid_repeats.len();
        let names = self.ws.grid_names.len();
        let mut counts = [0usize; 4];
        let mut repeat_count = [0usize; 2];
        let mut template_tracks = [0u32; 2];
        for axis in 0..2 {
            let list = parts[axis];
            // A minimum size above the maximum one wins (CSS 2.1 §10.4, §10.7; Edge 158, WPT css-grid
            // `grid-definition/grid-auto-fill-rows-001`: `max-height: 90px; min-height: 130px` repeats 30 px rows
            // with gaps of 20 three times).
            let available = inner[axis]
                .or(limits[axis].1.map(|max| max.max(limits[axis].0.unwrap_or(0.0))));
            let repetitions = if subgrid[axis] > 0 {
                subgrid_repetitions(list, subgrid[axis])
            } else {
                auto_repetitions(list, available, limits[axis].0, gaps[axis])
            };
            (template_tracks[axis], counts[axis], repeat_count[axis]) =
                self.read_track_list(node, (text, list), axis, repetitions, subgrid[axis] > 0)?;
        }
        for axis in 0..2 {
            let start = self.ws.grid_templates.len();
            let mut sizes = Sizes {
                tracks: &mut self.ws.grid_templates,
                failed: false,
            };
            let _ = strings::auto_tracks(parts[3 + axis], &mut sizes);
            if sizes.failed {
                return Err(allocation_failed());
            }
            counts[2 + axis] = self.ws.grid_templates.len() - start;
        }
        if let Some(context) = context {
            self.inherit_names(context)?;
        }
        let areas = self.ws.grid_areas.len();
        let list = parts[2];
        let mut collect = Areas {
            areas: &mut self.ws.grid_areas,
            node,
            offset: offset_in(text, list),
            list,
            size: (0, 0),
            failed: false,
        };
        let _ = strings::areas(list, &mut collect, &mut self.ws.grid_area_scratch);
        if collect.failed {
            return Err(allocation_failed());
        }
        let (area_rows, area_columns) = collect.size;
        clamp_subgrid_areas(&mut self.ws.grid_areas[areas..], subgrid);
        if let Some(context) = context {
            self.inherit_areas(context)?;
        }
        let mut frame = GridFrame {
            node,
            text,
            templates,
            counts,
            repeats,
            repeat_count,
            template_tracks,
            explicit: [
                explicit_tracks(subgrid[0], template_tracks[0], area_columns),
                explicit_tracks(subgrid[1], template_tracks[1], area_rows),
            ],
            names: (names, self.ws.grid_names.len() - names),
            areas: (areas, self.ws.grid_areas.len() - areas),
            items: (self.ws.grid_items.len(), 0),
            cells: self.ws.grid_cells.len(),
            order: self.ws.grid_order.len(),
            tracks: self.ws.grid_tracks.len(),
            count: [0, 0],
            ranges: self.ws.grid_ranges.len(),
            range_count: [0, 0],
            size: [0, 0],
            leading: [0, 0],
            subgrid,
            subgrid_lines,
            lone: std::array::from_fn(|axis| subgrid[axis] == 0 && strings::is_subgrid(parts[axis])),
            carried: self.ws.grid_carried.len(),
        };
        let style = self.style(node);
        self.place_items(
            &mut frame,
            children,
            (style.grid.flow_column, style.grid.dense),
        )?;
        let (items, count) = frame.items;
        clamp_items_to_subgrid(&mut self.ws.grid_items[items..items + count], subgrid);
        self.carry_subgrid_items(&mut frame, gaps)?;
        self.build_tracks(&mut frame)?;
        Ok(frame)
    }

    /// Reads a grid's template track list `list` (in `text`, the container's string) for one axis, adding its tracks,
    /// repeats and line names to the workspace; `named` when the grid is a subgrid in that axis. Returns its explicit
    /// tracks (none for a subgrid's list: its explicit grid is its span), and how many tracks and repeats it added.
    fn read_track_list(
        &mut self,
        node: u32,
        (text, list): (&'s str, &'s str),
        axis: usize,
        repetitions: u32,
        named: bool,
    ) -> Result<(u32, usize, usize), PassError> {
        let (start, runs) = (self.ws.grid_templates.len(), self.ws.grid_repeats.len());
        let mut collect = Collect {
            tracks: &mut self.ws.grid_templates,
            repeats: &mut self.ws.grid_repeats,
            names: &mut self.ws.grid_names,
            column: axis == 0,
            offset: offset_in(text, list),
            list,
            line: 0,
            repeat: None,
            repetitions,
            failed: false,
            node,
            subgrid: false,
            named,
            lists: 0,
        };
        // The list was checked when the batch was applied.
        let _ = strings::track_list(list, &mut collect);
        if collect.failed {
            return Err(allocation_failed());
        }
        let explicit = if collect.subgrid {
            0
        } else {
            line_u32(collect.line).min(strings::MAX_GRID_LINE)
        };
        Ok((explicit, self.ws.grid_templates.len() - start, self.ws.grid_repeats.len() - runs))
    }

    /// How many lines of an axis from 0 to `line` (within the explicit grid) are named `name` with `suffix` (an area's
    /// `-start` or `-end`): each name's lines and each area edge so named, a line several of them name once. Those are
    /// the ends of names' lines (a name in a repeat is never twice at one offset, see `Collect`) and area edges.
    fn named_up_to(
        &self,
        frame: &GridFrame<'s>,
        axis: usize,
        (name, suffix): (&str, &str),
        line: i64,
    ) -> i64 {
        if line < 0 {
            return 0;
        }
        let line = line.min(i64::from(frame.explicit[axis])) as u64;
        let entries = &self.ws.grid_names[frame.names.0..frame.names.0 + frame.names.1];
        let areas = &self.ws.grid_areas[frame.areas.0..frame.areas.0 + frame.areas.1];
        let areas = areas.iter().filter(|area| area.axes & (1 << axis) != 0);
        // A name is in its grid's string, a parent's for a subgrid's inherited ones.
        let text_of = |node: u32| {
            if node == frame.node {
                frame.text
            } else {
                self.grid_text(node)
            }
        };
        let named = |entry: &&GridName| {
            let found = &text_of(entry.node)[entry.start as usize..entry.end as usize];
            entry.column == (axis == 0)
                && !entry.handed
                && found.len() == name.len() + suffix.len()
                && found.starts_with(name)
                && found.ends_with(suffix)
        };
        let edges = |area: &GridArea| {
            let area_name = &text_of(area.node)[area.start as usize..area.end as usize];
            let (start, end) = area.lines[axis];
            [
                found_is(name, suffix, area_name, "-start").then_some(u64::from(start)),
                found_is(name, suffix, area_name, "-end").then_some(u64::from(end)),
            ]
        };
        let specials = || {
            entries
                .iter()
                .filter(named)
                .flat_map(|entry| [u64::from(entry.line), entry.last()])
                .chain(areas.clone().flat_map(edges).flatten())
        };
        let mut count: u64 = entries
            .iter()
            .filter(named)
            .map(|entry| entry.up_to(line))
            .sum();
        count += areas
            .clone()
            .flat_map(edges)
            .flatten()
            .filter(|&edge| edge <= line)
            .count() as u64;
        for (index, point) in specials().enumerate() {
            if point > line || specials().take(index).any(|other| other == point) {
                continue;
            }
            let many = entries
                .iter()
                .filter(named)
                .filter(|entry| entry.names(point))
                .count()
                + areas
                    .clone()
                    .flat_map(edges)
                    .flatten()
                    .filter(|&edge| edge == point)
                    .count();
            count -= many.saturating_sub(1) as u64;
        }
        count as i64
    }

    /// The `count`-th line named `name` with `suffix` after line `after`, or how many there are after it when they are
    /// too few.
    fn named_after(
        &self,
        frame: &GridFrame<'s>,
        axis: usize,
        names: (&str, &str),
        count: i64,
        after: i64,
    ) -> Result<i64, i64> {
        let last = i64::from(frame.explicit[axis]);
        let before = self.named_up_to(frame, axis, names, after);
        let found = self.named_up_to(frame, axis, names, last) - before;
        if found < count {
            return Err(found);
        }
        let (mut low, mut high) = ((after + 1).max(0), last);
        while low < high {
            let middle = low + (high - low) / 2;
            if self.named_up_to(frame, axis, names, middle) - before >= count {
                high = middle;
            } else {
                low = middle + 1;
            }
        }
        Ok(low)
    }

    /// The `count`-th line named `name` before line `before` (backwards), or how many there are before it when they
    /// are too few.
    fn named_before(
        &self,
        frame: &GridFrame<'s>,
        axis: usize,
        name: &str,
        count: i64,
        before: i64,
    ) -> Result<i64, i64> {
        let last = i64::from(frame.explicit[axis]);
        let upper = (before - 1).min(last);
        let found = self.named_up_to(frame, axis, (name, ""), upper);
        if found < count {
            return Err(found);
        }
        // The largest line with `count` named lines from it to `upper`.
        let (mut low, mut high) = (0, upper);
        while low < high {
            let middle = low + (high - low + 1) / 2;
            if found - self.named_up_to(frame, axis, (name, ""), middle - 1) >= count {
                low = middle;
            } else {
                high = middle - 1;
            }
        }
        Ok(low)
    }

    /// The `count`-th line named `name` from the start (positive) or the end (negative), lines past the explicit
    /// grid counting as named when there are too few (CSS Grid 1 §8.3.1).
    fn nth_named(&self, frame: &GridFrame<'s>, axis: usize, name: &str, count: i64) -> i64 {
        let last = i64::from(frame.explicit[axis]);
        if count > 0 {
            self.named_after(frame, axis, (name, ""), count, -1)
                .unwrap_or_else(|found| last + (count - found))
        } else {
            self.named_before(frame, axis, name, -count, last + 1)
                .unwrap_or_else(|found| -(-count - found))
        }
    }

    /// The line a span named `name` reaches from `from`: the `count`-th line so named after it (`forward`) or before
    /// it, lines past the explicit grid on that side counting as named.
    fn span_named(
        &self,
        frame: &GridFrame<'s>,
        axis: usize,
        name: &str,
        from: i64,
        count: i64,
        forward: bool,
    ) -> i64 {
        let last = i64::from(frame.explicit[axis]);
        if forward {
            self.named_after(frame, axis, (name, ""), count, from)
                .unwrap_or_else(|found| from.max(last) + (count - found))
        } else {
            self.named_before(frame, axis, name, count, from)
                .unwrap_or_else(|found| from.min(0) - (count - found))
        }
    }

    /// An end of an item's placement on its own: a line, a span or automatic.
    fn grid_end(
        &self,
        frame: &GridFrame<'s>,
        axis: usize,
        line: GridLine,
        name: &str,
        end: bool,
    ) -> End {
        let last = i64::from(frame.explicit[axis]);
        match line {
            GridLine::Auto => End::Auto,
            GridLine::Line {
                number,
                named: false,
            } => End::Line(if number > 0 {
                i64::from(number) - 1
            } else {
                last + 1 + i64::from(number)
            }),
            GridLine::Line {
                number: 0,
                named: true,
            } => {
                // `<custom-ident>`: an area's edge (`<name>-start`, `<name>-end`), else the first line so named.
                let suffix = if end { "-end" } else { "-start" };
                match self.named_after(frame, axis, (name, suffix), 1, -1) {
                    Ok(line) => End::Line(line),
                    Err(_) => End::Line(self.nth_named(frame, axis, name, 1)),
                }
            }
            GridLine::Line {
                number,
                named: true,
            } => End::Line(self.nth_named(frame, axis, name, i64::from(number))),
            GridLine::Span { count, named } => End::Span(i64::from(count.max(1)), named),
        }
    }

    /// An item's placement in one axis (CSS Grid 1 §8.3): definite lines, or automatic with a span; lines within
    /// `MAX_GRID_LINE` of the explicit grid's first line, spans at most that many tracks (as Chromium's `GridSpan`).
    fn grid_axis(
        &self,
        frame: &GridFrame<'s>,
        axis: usize,
        (start, end): (GridLine, GridLine),
        (start_name, end_name): (&str, &str),
    ) -> ((i32, i32), bool) {
        let first = self.grid_end(frame, axis, start, start_name, false);
        let second = self.grid_end(frame, axis, end, end_name, true);
        let most = i64::from(strings::MAX_GRID_LINE);
        let definite = |(a, b): (i64, i64)| {
            let start = a.clamp(-most, most - 1);
            let end = b.clamp(start + 1, most);
            ((start as i32, end as i32), false)
        };
        match (first, second) {
            (End::Line(a), End::Line(b)) => {
                if a == b {
                    definite((a, a + 1))
                } else {
                    definite((a.min(b), a.max(b)))
                }
            }
            (End::Line(a), End::Span(count, false)) => definite((a, a + count)),
            (End::Line(a), End::Span(count, true)) => {
                definite((a, self.span_named(frame, axis, end_name, a, count, true)))
            }
            (End::Span(count, false), End::Line(b)) => definite((b - count, b)),
            (End::Span(count, true), End::Line(b)) => {
                definite((self.span_named(frame, axis, start_name, b, count, false), b))
            }
            (End::Line(a), End::Auto) => definite((a, a + 1)),
            (End::Auto, End::Line(b)) => definite((b - 1, b)),
            // Automatic: a span alone (a named span counts as 1).
            (End::Span(count, named), _) | (End::Auto, End::Span(count, named)) => {
                ((0, if named { 1 } else { count.min(most) as i32 }), true)
            }
            (End::Auto, End::Auto) => ((0, 1), true),
        }
    }

    /// Place the in-flow children (CSS Grid 1 §8.5): definite positions first, then those locked to a row (or
    /// column), then the rest at the auto-placement cursor, sparse or dense.
    fn place_items(
        &mut self,
        frame: &mut GridFrame<'s>,
        (child_base, child_count): (usize, usize),
        flow: (bool, bool),
    ) -> Result<(), PassError> {
        let major = usize::from(!flow.0);
        let flow_base = self.ws.flow.len();
        for index in 0..child_count {
            let child = self.ws.children[child_base + index];
            if self.in_flow(child) && !self.white_space_only(child) {
                push(&mut self.ws.flow, (child, index as u32))?;
            }
        }
        self.sort_flow(flow_base);
        let items = self.ws.grid_items.len();
        for flow in flow_base..self.ws.flow.len() {
            let (child, index) = self.ws.flow[flow];
            let style = self.style(child);
            let names = parts(self.grid_text(child));
            let grid = style.grid;
            let (columns, auto_columns) = self.grid_axis(
                frame,
                0,
                (grid.column_start, grid.column_end),
                (names[7], names[8]),
            );
            let (rows, auto_rows) = self.grid_axis(
                frame,
                1,
                (grid.row_start, grid.row_end),
                (names[5], names[6]),
            );
            let mut lines = [columns, rows];
            let ends = [
                (grid.column_start, grid.column_end),
                (grid.row_start, grid.row_end),
            ];
            if style.display == Display::Grid {
                self.span_subgrid_lines(child, ends, &mut lines);
            }
            hold_in_subgrid(&mut lines, [auto_columns, auto_rows], frame.subgrid, major);
            let [columns, rows] = lines;
            push(
                &mut self.ws.grid_items,
                GridItem {
                    node: child,
                    index,
                    lines: [columns, rows],
                    spans: [(0, 0); 2],
                    automatic: [auto_columns, auto_rows],
                    contributions: [[f64::NAN; 3]; 2],
                    group: [0; 2],
                    bits: [0; 2],
                    lead: [0.0; 2],
                    total: [f64::NAN; 2],
                    delta: [f64::NAN; 2],
                    shim: [0.0; 2],
                    clamp: [(f64::NAN, 0.0); 2],
                    row_height: f64::NAN,
                    axes: 0b11,
                    subgrid: 0,
                    carried: NONE,
                    empty: false,
                },
            )?;
        }
        self.ws.flow.truncate(flow_base);
        let count = self.ws.grid_items.len() - items;
        frame.items = (items, count);
        self.auto_place(frame, flow)
    }
}

impl<'s, S: LayoutSource> Pass<'s, '_, '_, S> {
    /// Whether `node` is a subgrid its parent is placing or laying out.
    pub(super) fn subgridded(&self, node: u32) -> bool {
        self.ws
            .grid_subgrids
            .iter()
            .any(|subgrid| subgrid.node == node)
    }

    /// The axes (columns, rows) `node` is a subgrid in for the parent grid placing or laying it out.
    pub(super) fn subgridded_axes(&self, node: u32) -> [bool; 2] {
        self.subgrid_of(node)
            .map_or([false; 2], |context| [context.span[0] > 0, context.span[1] > 0])
    }

    /// The context `node`'s parent grid placed or lays it out in, when it is a subgrid there.
    fn subgrid_of(&self, node: u32) -> Option<Subgrid> {
        self.ws
            .grid_subgrids
            .iter()
            .rev()
            .find(|subgrid| subgrid.node == node)
            .copied()
    }

    /// A grid's gaps; in an axis it is a subgrid in, a `normal` one (`auto`) is its parent's (CSS Grid 2 §9).
    fn grid_gaps(
        &self,
        node: u32,
        style: &Style,
        width: Option<f64>,
        height: Option<f64>,
    ) -> [f64; 2] {
        let context = self.subgrid_of(node);
        let gap = |axis: usize, length: Length, basis: Option<f64>| match context {
            Some(context) if context.span[axis] > 0 && length == Length::Auto => context.gaps[axis],
            _ => length.resolve_gap(basis),
        };
        [
            gap(0, style.column_gap, width),
            gap(1, style.row_gap, height),
        ]
    }

    /// The axes a grid item is a subgrid in (bit 0 columns, bit 1 rows; CSS Grid 2 §9.1): a grid container whose
    /// track list there is `subgrid`; this grid's axes, one across its writing mode in the other one.
    pub(super) fn subgrid_axes(&self, child: u32) -> u8 {
        let style = self.style(child);
        if style.display != Display::Grid {
            return 0;
        }
        let own = parts(self.grid_text(child));
        let bits = u8::from(strings::is_subgrid(own[0])) | (u8::from(strings::is_subgrid(own[1])) << 1);
        let turn = self.subgrid_turn(child);
        turn.bits(bits)
    }

    /// How a child grid's own axes lie in this grid's (see [`SubgridTurn`]): its inline axis along this grid's inline
    /// or block one, each own axis's physical direction against this grid's there.
    fn subgrid_turn(&self, child: u32) -> SubgridTurn {
        if self.uniform {
            return SubgridTurn::default();
        }
        let (outer, inner) = (self.frame, self.frame_of(child));
        // An axis's physical direction: vertical or not, reversed (right to left, bottom to top) or not.
        let physical = |of: frame::Frame, axis: usize| {
            if axis == 0 {
                (of.is_vertical(), of.inline_reversed())
            } else {
                (!of.is_vertical(), of.block_reversed())
            }
        };
        let swap = outer.is_vertical() != inner.is_vertical();
        let turn = SubgridTurn {
            swap,
            flip: [false; 2],
            names: outer.rtl != inner.rtl,
        };
        SubgridTurn {
            flip: [0, 1].map(|axis| physical(inner, axis).1 != physical(outer, turn.parent(axis)).1),
            ..turn
        }
    }

    /// A subgrid item's edges in an axis: its margin, border and padding before and after its content box.
    fn subgrid_edges(&self, node: u32, axis: usize, basis: Option<f64>) -> (f64, f64) {
        let style = self.style(node);
        let margins = style.margin.resolve(basis);
        let padding = style.padding.resolve(basis);
        let border = style.border;
        if axis == 0 {
            (
                margins.left + border.left + padding.left,
                margins.right + border.right + padding.right,
            )
        } else {
            (
                margins.top + border.top + padding.top,
                margins.bottom + border.bottom + padding.bottom,
            )
        }
    }

    /// `enter_subgrid`'s step for one subgridded axis of `frame` whose tracks are sized: pushes where each of the
    /// subgrid's tracks there starts and ends in its content box, with its row's shared baselines, and returns where
    /// they start in `grid_subgrid_lines`. `gap`: the subgrid's own gap in that axis, and whether it is `normal` (its
    /// parent's gutters as they are).
    fn push_subgrid_tracks(
        &mut self,
        frame: &GridFrame<'s>,
        entry: &GridItem,
        axis: usize,
        turn: SubgridTurn,
        (gap, normal): (f64, bool),
        width: Option<f64>,
    ) -> Result<usize, PassError> {
        let axis_own = turn.parent(axis);
        let (start, end) = entry.lines[axis];
        let (before, after) = self.subgrid_edges(entry.node, axis, width);
        let area_start = self.line_start(frame, axis, start);
        let area_end = self.line_end(frame, axis, end);
        let origin = area_start + before;
        // (Below 0 where its edges take more than its area: its last line is then before its first, as Edge has it.)
        let content = area_end - area_start - before - after;
        let base = self.ws.grid_subgrid_lines.len();
        for track in start..end {
            let low = if track == start {
                0.0
            } else if normal {
                self.line_start(frame, axis, track) - origin
            } else {
                (self.line_end(frame, axis, track) + self.line_start(frame, axis, track)) / 2.0
                    + gap / 2.0
                    - origin
            };
            let high = if track + 1 == end {
                content
            } else if normal {
                self.line_end(frame, axis, track + 1) - origin
            } else {
                (self.line_end(frame, axis, track + 1)
                    + self.line_start(frame, axis, track + 1))
                    / 2.0
                    - gap / 2.0
                    - origin
            };
            // Its first and last lines are its content box's, the others where its parent has them, in that box or not: a
            // track its edges cover has no size, and starts at its own line (Edge 159, probed with paddings wider than a
            // track; WPT css-grid `subgrid/abs-pos-002`).
            // Its row's or column's shared baselines, from where this track starts and ends.
            let (shared_first, shared_last) = self.shared_baselines(frame, axis, track);
            let (first, last) = (
                shared_first - (origin + low - self.line_start(frame, axis, track)),
                shared_last - (self.line_end(frame, axis, track + 1) - origin - high),
            );
            push(
                &mut self.ws.grid_subgrid_lines,
                SubgridLine {
                    low,
                    high,
                    first,
                    last,
                },
            )?;
        }
        if turn.flip[axis_own] {
            flip_subgrid_lines(&mut self.ws.grid_subgrid_lines[base..], content);
        }
        Ok(base)
    }

    /// Push the context a subgrid item of `frame` is placed or laid out in (CSS Grid 2 §9): its span, this grid's
    /// gaps and, in each subgridded axis whose tracks are sized (`sized`), where its tracks start and end in its
    /// content box: this grid's tracks it spans, the first from its content edge, the last to its other one, each of
    /// its own gutters centered in this grid's. `gaps` are this grid's (zeros: read from its style). What to pop
    /// with [`Self::leave_subgrid`]; none for another item.
    fn enter_subgrid(
        &mut self,
        frame: &GridFrame<'s>,
        item: usize,
        gaps: [f64; 2],
        sized: [bool; 2],
        width: Option<f64>,
    ) -> Result<Option<(usize, usize)>, PassError> {
        let entry = self.ws.grid_items[item];
        if entry.subgrid == 0 || entry.carried != NONE {
            return Ok(None);
        }
        let mark = (
            self.ws.grid_subgrids.len(),
            self.ws.grid_subgrid_lines.len(),
        );
        let gaps = if gaps == [0.0; 2] {
            let style = self.style(frame.node);
            let width = self.axis_size(frame, 0, 0.0);
            self.grid_gaps(frame.node, &style, Some(width), None)
        } else {
            gaps
        };
        let span = subgridded_spans(&entry);
        // In its own axes from here on (the axes above are this grid's).
        let turn = self.subgrid_turn(entry.node);
        let own_span = [span[turn.parent(0)], span[turn.parent(1)]];
        // Its own gaps, a `normal` one its parent's.
        push(
            &mut self.ws.grid_subgrids,
            Subgrid {
                node: entry.node,
                span: own_span,
                gaps: [gaps[turn.parent(0)], gaps[turn.parent(1)]],
                lines: [(0, 0); 2],
                names: (frame.names.0 as u32, frame.names.1 as u32),
                areas: (frame.areas.0 as u32, frame.areas.1 as u32),
                start: [
                    entry.lines[0].0 - frame.leading[0],
                    entry.lines[1].0 - frame.leading[1],
                ],
                turn,
            },
        )?;
        let style = self.style(entry.node);
        // Its own gaps, percentages of its content box where its tracks are sized.
        let mut content = [None; 2];
        for (axis, content) in content.iter_mut().enumerate() {
            if span[axis] > 0 && sized[axis] {
                let (start, end) = entry.lines[axis];
                let (before, after) = self.subgrid_edges(entry.node, axis, width);
                let area = self.line_end(frame, axis, end) - self.line_start(frame, axis, start);
                *content = Some((area - before - after).max(0.0));
            }
        }
        let own = if turn.swap {
            let own = self.grid_gaps(entry.node, &style, content[1], content[0].or(width));
            [own[1], own[0]]
        } else {
            self.grid_gaps(entry.node, &style, content[0].or(width), content[1])
        };
        let mut lines = [(0u32, 0u32); 2];
        for axis in 0..2 {
            if span[axis] == 0 || !sized[axis] {
                continue;
            }
            // Its own axis along this one; a `normal` gap: its parent's gutters as they are, room its content
            // distribution gives included (as Edge).
            let axis_own = turn.parent(axis);
            let normal = [style.column_gap, style.row_gap][axis_own] == Length::Auto;
            let base = self.push_subgrid_tracks(frame, &entry, axis, turn, (own[axis], normal), width)?;
            lines[axis_own] = (base as u32, span[axis]);
        }
        if let Some(context) = self.ws.grid_subgrids.last_mut() {
            context.lines = lines;
        }
        Ok(Some(mark))
    }

    /// A subgrid's lines take its parent's names on them in its subgridded axes (CSS Grid 2 §9.2), renumbered.
    fn inherit_names(&mut self, context: Subgrid) -> Result<(), PassError> {
        let (first, count) = (context.names.0 as usize, context.names.1 as usize);
        for index in first..first + count {
            let name = self.ws.grid_names[index];
            let axis = usize::from(!name.column);
            // The subgrid's own axis along that one.
            let own = context.turn.parent(axis);
            if context.span[own] == 0 {
                continue;
            }
            let (low, high) = (
                i64::from(context.start[axis]),
                i64::from(context.start[axis]) + i64::from(context.span[own]),
            );
            let (line, period) = (i64::from(name.line), i64::from(name.period));
            let last = name.last() as i64;
            if last < low || line > high {
                continue;
            }
            // Its first and last repetition on the subgrid's lines.
            let (skip, end) = if period == 0 {
                (0, 0)
            } else {
                (
                    ((low - line).max(0) + period - 1) / period,
                    (high.min(last) - line) / period,
                )
            };
            if skip > end || line + skip * period > high {
                continue;
            }
            // In the other direction, numbered from its parent's last line of its span (Chromium's
            // `MergeNamedGridLinesWithParent`): the last of them comes first.
            let line = if context.turn.names {
                high - (line + end * period)
            } else {
                line + skip * period - low
            };
            let renamed = GridName {
                column: own == 0,
                handed: false,
                line: line as u32,
                times: (end - skip + 1) as u32,
                ..name
            };
            push(&mut self.ws.grid_names, renamed)?;
        }
        Ok(())
    }

    /// A subgrid's lines take its parent's areas' edges on them in its subgridded axes (CSS Grid 2 §9.2).
    fn inherit_areas(&mut self, context: Subgrid) -> Result<(), PassError> {
        let (first, count) = (context.areas.0 as usize, context.areas.1 as usize);
        // In its own axes; in its parent's order even in the other direction, as Chromium's
        // `MergeAndClampGridAreasWithParent` (it only transposes them).
        let axes = u8::from(context.span[0] > 0) | (u8::from(context.span[1] > 0) << 1);
        for index in first..first + count {
            let area = self.ws.grid_areas[index];
            let axes = axes & context.turn.bits(area.axes);
            if axes == 0 {
                continue;
            }
            let mut lines = [area.lines[context.turn.parent(0)], area.lines[context.turn.parent(1)]];
            // The span of the subgrid in an own axis, among its parent's lines.
            let range = |own: usize| {
                let low = i64::from(context.start[context.turn.parent(own)]);
                (low, low + i64::from(context.span[own]))
            };
            // An area only partly over the subgrid is cut to it (CSS Grid 2 §9.2 note; Chromium's
            // `MergeAndClampGridAreasWithParent`); one over none of its subgridded tracks is left out.
            let over = (0..2).any(|own| {
                let (low, high) = range(own);
                axes & (1 << own) != 0
                    && i64::from(lines[own].0) < high
                    && i64::from(lines[own].1) >= low
            });
            if !over {
                continue;
            }
            for (own, lines) in lines.iter_mut().enumerate() {
                let (low, high) = range(own);
                let edge = |line: u32| {
                    let line = i64::from(line);
                    if axes & (1 << own) != 0 {
                        (line.clamp(low, high) - low) as u32
                    } else if (low..=high).contains(&line) {
                        (line - low) as u32
                    } else {
                        u32::MAX
                    }
                };
                *lines = (edge(lines.0), edge(lines.1));
            }
            push(
                &mut self.ws.grid_areas,
                GridArea {
                    lines,
                    axes,
                    ..area
                },
            )?;
        }
        Ok(())
    }

    /// The first and last baselines a row of `frame` shares (the largest ascents of its baseline-aligned items that
    /// start there, from its start and from its end; NaN for none).
    fn shared_baselines(&self, frame: &GridFrame<'s>, axis: usize, row: i32) -> (f64, f64) {
        let (ranges, range_count) = frame.range_axis(axis);
        let axis_ranges = &self.ws.grid_ranges[ranges..ranges + range_count];
        let at = axis_ranges.partition_point(|range| range.line <= row);
        let Some(range) = at.checked_sub(1).and_then(|at| axis_ranges.get(at)) else {
            return (f64::NAN, f64::NAN);
        };
        let last = i64::from(range.line) + i64::from(range.tracks) - 1;
        // A subgrid's own subgrids share with its parent too, through it (Edge 159, probed two levels down; WPT css-grid
        // `subgrid/subgrid-baseline-007`).
        let (lines, line_count) = frame.subgrid_lines[axis];
        let (first_above, last_above) = match u32::try_from(row) {
            Ok(row) if row < line_count => {
                let line = self.ws.grid_subgrid_lines[lines as usize + row as usize];
                (line.first, line.last)
            }
            _ => (f64::NAN, f64::NAN),
        };
        // (`f64::max` leaves a NaN out.)
        (
            if range.line == row { range.major } else { f64::NAN }.max(first_above),
            if last == i64::from(row) { range.minor } else { f64::NAN }.max(last_above),
        )
    }

    fn leave_subgrid(&mut self, mark: Option<(usize, usize)>) {
        if let Some((subgrids, lines)) = mark {
            self.ws.grid_subgrids.truncate(subgrids);
            self.ws.grid_subgrid_lines.truncate(lines);
        }
    }

    /// Carry `frame`'s subgrid items' own items into it (CSS Grid 2 §9.3): each subgrid's grid is placed, and its
    /// items (and those its own subgrids carried) become entries of this grid in the axes it is subgridded in, on this
    /// grid's lines, its margin, border and padding (or half the difference of its gap from this grid's) an extra
    /// margin on each side; this grid sizes those axes' tracks with them, not with the subgrid.
    fn carry_subgrid_items(
        &mut self,
        frame: &mut GridFrame<'s>,
        gaps: [f64; 2],
    ) -> Result<(), PassError> {
        let (items, count) = frame.items;
        for item in items..items + count {
            let entry = self.ws.grid_items[item];
            let axes = self.subgrid_axes(entry.node);
            if axes == 0 {
                continue;
            }
            let mut span = [0u32; 2];
            for (axis, span) in span.iter_mut().enumerate() {
                if axes & (1 << axis) != 0 {
                    let (start, end) = entry.lines[axis];
                    *span = (end - start) as u32;
                }
            }
            if span.iter().any(|&span| span > MAX_SUBGRID_SPAN) {
                continue;
            }
            self.ws.grid_items[item].subgrid = axes;
            self.ws.grid_items[item].axes &= !axes;
            let marks = (
                self.ws.grid_subgrids.len(),
                self.ws.grid_subgrid_lines.len(),
            );
            // Placed in its own axes and directions (CSS Grid 2 §9), its items' lines then taken into this grid's.
            let turn = self.subgrid_turn(entry.node);
            push(
                &mut self.ws.grid_subgrids,
                Subgrid {
                    node: entry.node,
                    span: [span[turn.parent(0)], span[turn.parent(1)]],
                    gaps: [gaps[turn.parent(0)], gaps[turn.parent(1)]],
                    lines: [(0, 0); 2],
                    names: (frame.names.0 as u32, frame.names.1 as u32),
                    areas: (frame.areas.0 as u32, frame.areas.1 as u32),
                    start: [entry.lines[0].0, entry.lines[1].0],
                    turn,
                },
            )?;
            let outer = self.frame;
            if !self.uniform {
                self.frame = self.frame_of(entry.node);
            }
            let style = self.style(entry.node);
            let own_gaps = self.grid_gaps(entry.node, &style, None, None);
            let sub = self.push_children(entry.node).and_then(|(child_base, child_count)| {
                let limits = self.grid_limits(&style, None, None, 0.0, 0.0);
                let sub = self.grid_frame(
                    entry.node,
                    (child_base, child_count),
                    [None, None],
                    limits,
                    own_gaps,
                );
                self.ws.children.truncate(child_base);
                sub
            });
            self.frame = outer;
            let sub = sub?;
            self.leave_subgrid(Some(marks));
            // Its gaps along this grid's axes.
            let own = [own_gaps[turn.parent(0)], own_gaps[turn.parent(1)]];
            let (first, sub_count) = sub.items;
            let mut kept = first;
            for index in first..first + sub_count {
                let mut carried = self.ws.grid_items[index];
                carried.axes = turn.bits(carried.axes) & axes;
                carried.subgrid = turn.bits(carried.subgrid);
                if carried.axes == 0 {
                    continue;
                }
                let mut data = match carried.carried {
                    NONE => GridCarried {
                        owner: 0,
                        source: 0,
                        container: entry.node,
                        extra: [(0.0, 0.0); 2],
                        gutter: [(0.0, 0.0); 2],
                        width: f64::NAN,
                    },
                    at => self.ws.grid_carried[at as usize],
                };
                // Its lines and its subgrids' edges along this grid's axes, from this grid's start.
                let lines = carried.lines;
                let (extra, gutter) = (data.extra, data.gutter);
                for axis in 0..2 {
                    let own_axis = turn.parent(axis);
                    let (start, end) = lines[own_axis];
                    let (extra, gutter) = (extra[own_axis], gutter[own_axis]);
                    if turn.flip[own_axis] {
                        carried.lines[axis] = (span[axis] as i32 - end, span[axis] as i32 - start);
                        data.extra[axis] = (extra.1, extra.0);
                        data.gutter[axis] = (gutter.1, gutter.0);
                    } else {
                        carried.lines[axis] = (start, end);
                        data.extra[axis] = extra;
                        data.gutter[axis] = gutter;
                    }
                }
                for axis in 0..2 {
                    if axes & (1 << axis) == 0 {
                        carried.lines[axis] = entry.lines[axis];
                        continue;
                    }
                    let (start, end) = carried.lines[axis];
                    let (before, after) = self.subgrid_edges(entry.node, axis, None);
                    let half = (own[axis] - gaps[axis]) / 2.0;
                    if start == 0 {
                        data.extra[axis].0 += before;
                    } else {
                        data.gutter[axis].0 += half;
                    }
                    if end == span[axis] as i32 {
                        data.extra[axis].1 += after;
                    } else {
                        data.gutter[axis].1 += half;
                    }
                    carried.lines[axis] = (entry.lines[axis].0 + start, entry.lines[axis].0 + end);
                }
                data.owner = (item - items) as u32;
                data.source = (index - first) as u32;
                data.width = if carried.empty { 0.0 } else { f64::NAN };
                // Its entry, once the subgrid's own are dropped.
                carried.carried = (sub.carried + self.ws.grid_carried_scratch.len()) as u32;
                push(&mut self.ws.grid_carried_scratch, data)?;
                carried.automatic = [false; 2];
                carried.spans = [(0, 0); 2];
                carried.contributions = [[f64::NAN; 3]; 2];
                carried.group = [0; 2];
                carried.bits = [0; 2];
                carried.lead = [0.0; 2];
                carried.total = [f64::NAN; 2];
                carried.delta = [f64::NAN; 2];
                carried.shim = [0.0; 2];
                carried.clamp = [(f64::NAN, 0.0); 2];
                carried.row_height = f64::NAN;
                self.ws.grid_items[kept] = carried;
                kept += 1;
            }
            self.ws.grid_items.truncate(kept);
            self.end_grid_pools(&sub);
            for index in 0..self.ws.grid_carried_scratch.len() {
                let data = self.ws.grid_carried_scratch[index];
                push(&mut self.ws.grid_carried, data)?;
            }
            self.ws.grid_carried_scratch.clear();
            // An edge no item touches: an empty item in its track carries the edge.
            for (axis, &axis_span) in span.iter().enumerate() {
                if axes & (1 << axis) == 0 || axis_span == 0 {
                    continue;
                }
                let (start, end) = entry.lines[axis];
                let (before, after) = self.subgrid_edges(entry.node, axis, None);
                let carried = &self.ws.grid_items[first..];
                let touches = |line: i32| {
                    carried.iter().any(|other| {
                        other.axes & (1 << axis) != 0
                            && (other.lines[axis].0 == line || other.lines[axis].1 == line)
                    })
                };
                let (at_start, at_end) = (touches(start), touches(end));
                // A track that is both edges, neither touched: one empty item carries both.
                let single = end - start == 1 && !at_start && !at_end;
                let edges = if single {
                    [
                        (false, (start, end), (before, after)),
                        (true, (start, end), (0.0, 0.0)),
                    ]
                } else {
                    [
                        (at_start, (start, start + 1), (before, 0.0)),
                        (at_end, (end - 1, end), (0.0, after)),
                    ]
                };
                for (edge, lines, extra) in edges {
                    if edge || (extra.0 == 0.0 && extra.1 == 0.0) {
                        continue;
                    }
                    let mut empty = entry;
                    empty.lines[axis] = lines;
                    empty.axes = 1 << axis;
                    empty.subgrid = 0;
                    empty.automatic = [false; 2];
                    empty.contributions = [[0.0; 3]; 2];
                    empty.empty = true;
                    empty.carried = self.ws.grid_carried.len() as u32;
                    let mut extras = [(0.0, 0.0); 2];
                    extras[axis] = extra;
                    push(
                        &mut self.ws.grid_carried,
                        GridCarried {
                            owner: (item - items) as u32,
                            source: NONE,
                            container: entry.node,
                            extra: extras,
                            gutter: [(0.0, 0.0); 2],
                            width: 0.0,
                        },
                    )?;
                    push(&mut self.ws.grid_items, empty)?;
                }
            }
        }
        frame.items.1 = self.ws.grid_items.len() - items;
        Ok(())
    }

    /// The width an item is laid out at for its row contributions: its area's (less a subgrid's edges); a subgrid's
    /// item not in this grid's columns, its area's in its subgrid's own columns, sized in the subgrid's content box.
    fn item_width(
        &mut self,
        frame: &GridFrame<'s>,
        item: usize,
        gaps: [f64; 2],
        depth: usize,
    ) -> Result<f64, PassError> {
        let entry = self.ws.grid_items[item];
        let carried = self.carried_of(&entry);
        let carried = match carried {
            Some(carried) if entry.axes & 1 == 0 => carried,
            _ => {
                let ((before, after), (start, end)) = carried
                    .map_or(((0.0, 0.0), (0.0, 0.0)), |carried| {
                        (carried.extra[0], carried.gutter[0])
                    });
                let area = self.area_size(frame, entry, 0, gaps[0]);
                return Ok((area - before - after - start - end).max(0.0));
            }
        };
        if !carried.width.is_nan() {
            return Ok(carried.width);
        }
        let owner = frame.items.0 + carried.owner as usize;
        let subgrid = self.ws.grid_items[owner];
        let area = self.item_width(frame, owner, gaps, depth)?;
        let style = self.style(subgrid.node);
        let margins = style.margin.resolve(Some(area));
        let inner = (area
            - margins.horizontal()
            - extra_of(&style, true, Some(area))
            - scroll_gutter(&style))
        .max(0.0);
        let mark = self.enter_subgrid(frame, owner, gaps, [false, false], Some(area))?;
        let own = self.grid_gaps(subgrid.node, &style, Some(inner), None);
        let (child_base, child_count) = self.push_children(subgrid.node)?;
        let limits = self.grid_limits(&style, Some(area), None, 0.0, 0.0);
        // The subgrid in its own writing mode and direction (its columns along this grid's).
        let outer = self.frame;
        if !self.uniform {
            self.frame = self.frame_of(subgrid.node);
        }
        let sub = self.grid_frame(
            subgrid.node,
            (child_base, child_count),
            [Some(inner), None],
            limits,
            own,
        );
        let sub = match sub {
            Ok(sub) => sub,
            Err(error) => {
                self.frame = outer;
                return Err(error);
            }
        };
        // Every item of that subgrid this grid has not measured yet, from the one sizing of its columns.
        let widths = self
            .size_axis(&sub, 0, Space::Definite(inner), own, Some(inner), depth + 1)
            .and_then(|()| {
                // (One after the other: `place_items` adds those of a subgrid at once.)
                let (items, count) = frame.items;
                let of_owner = |pass: &Self, other: usize| {
                    #[cfg(test)]
                    GRID_STEPS.set(GRID_STEPS.get() + 1);
                    pass.carried_of(&pass.ws.grid_items[other]).filter(|data| data.owner == carried.owner)
                };
                let first = (items..item).rev().take_while(|&other| of_owner(self, other).is_some()).last().unwrap_or(item);
                for other in first..items + count {
                    let other_entry = self.ws.grid_items[other];
                    let Some(data) = of_owner(self, other) else {
                        break;
                    };
                    if other_entry.axes & 1 == 0
                        && !other_entry.empty
                        && data.width.is_nan()
                    {
                        let width = self.item_width(
                            &sub,
                            sub.items.0 + data.source as usize,
                            own,
                            depth + 1,
                        )?;
                        self.ws.grid_carried[other_entry.carried as usize].width = width;
                    }
                }
                Ok(())
            });
        self.frame = outer;
        self.end_grid_frame(&sub);
        self.ws.children.truncate(child_base);
        self.leave_subgrid(mark);
        widths?;
        Ok(self.ws.grid_carried[entry.carried as usize].width)
    }

    /// A carried item's entry; none for a grid's own items.
    fn carried_of(&self, entry: &GridItem) -> Option<GridCarried> {
        (entry.carried != NONE).then(|| self.ws.grid_carried[entry.carried as usize])
    }
}

/// How many times a subgrid's `repeat(auto-fill, ...)` names its lines: as often as all its names fit in its
/// `span + 1` lines (CSS Grid 2 §9.1), none when they do not.
fn subgrid_repetitions(list: &str, span: u32) -> u32 {
    let lines = subgrid_lines(list);
    if lines.2 == 0 {
        return 0;
    }
    let room = (u64::from(span) + 1).saturating_sub(lines.0);
    u32::try_from(room / lines.2).unwrap_or(u32::MAX)
}

/// A subgrid list's line names: the lists outside an automatic repeat (repeats counted), whether it has any, and the
/// lists in its automatic repeat.
fn subgrid_lines(list: &str) -> (u64, bool, u64) {
    #[derive(Default)]
    struct Lines {
        subgrid: bool,
        fixed: u64,
        in_repeat: u64,
        count: Option<Repeat>,
        auto: u64,
    }
    impl TrackSink for Lines {
        fn subgrid(&mut self) {
            self.subgrid = true;
        }
        fn end_names(&mut self) {
            if self.count.is_some() {
                self.in_repeat += 1;
            } else {
                self.fixed += 1;
            }
        }
        fn repeat(&mut self, count: Repeat) {
            self.count = Some(count);
            self.in_repeat = 0;
        }
        fn end_repeat(&mut self) {
            match self.count.take() {
                Some(Repeat::Count(times)) => {
                    self.fixed = self.fixed.saturating_add(self.in_repeat * u64::from(times));
                }
                Some(_) => self.auto = self.in_repeat,
                None => {}
            }
        }
    }
    let mut lines = Lines::default();
    let _ = strings::track_list(list, &mut lines);
    (lines.fixed, lines.subgrid, lines.auto)
}

/// A subgrid's span from its line names (CSS Grid 2 §9.1): one less than the lines they name, when they name two
/// or more (an automatic repeat counts once); none for another list.
fn subgrid_span(list: &str) -> Option<i32> {
    let (fixed, subgrid, auto) = subgrid_lines(list);
    let lines = fixed + auto;
    (subgrid && lines >= 2).then(|| {
        i32::try_from(lines - 1)
            .unwrap_or(i32::MAX)
            .min(MAX_SUBGRID_SPAN as i32)
    })
}

/// Whether `name` with `suffix` is an area's edge line, `area` with `edge`.
fn found_is(name: &str, suffix: &str, area: &str, edge: &str) -> bool {
    // `name` + `suffix` == `area` + `edge`, without building either.
    let left = name.len() + suffix.len();
    let right = area.len() + edge.len();
    if left != right {
        return false;
    }
    let joined = |index: usize, first: &str, second: &str| {
        if index < first.len() {
            first.as_bytes()[index]
        } else {
            second.as_bytes()[index - first.len()]
        }
    };
    (0..left).all(|index| joined(index, name, suffix) == joined(index, area, edge))
}

/// The repetitions of a list's automatic repeat in `available` (or at least `minimum`), CSS Grid 1 §7.2.3.2: as many
/// as fit, at least one; 1 when neither is definite.
fn auto_repetitions(list: &str, available: Option<f64>, minimum: Option<f64>, gap: f64) -> u32 {
    struct Measure {
        others: f64,
        other_count: f64,
        repeated: f64,
        repeated_count: u32,
        inside: bool,
        /// How many times the repeat being read repeats its tracks (1 outside one).
        times: f64,
        reference: Option<f64>,
    }
    impl TrackSink for Measure {
        fn track(&mut self, size: TrackSize) {
            // Each track as its maximum when that is definite, else as its minimum.
            let fixed = |breadth: Breadth| match breadth {
                Breadth::Length(value) => Some(value),
                Breadth::Percent(value) => self.reference.map(|reference| track_percent(reference, value)),
                Breadth::Math(length) => length.resolve(self.reference),
                _ => None,
            };
            // A maximum smaller than the minimum is the minimum (as `minmax()` sizes, and Chromium counts).
            let size = match (fixed(size.max), fixed(size.min)) {
                (Some(max), Some(min)) => max.max(min),
                (max, min) => max.or(min).unwrap_or(0.0),
            };
            if self.inside {
                self.repeated += size;
                self.repeated_count += 1;
            } else {
                // A track of a `repeat(<count>, ...)` counts as often as it repeats.
                self.others += size * self.times;
                self.other_count += self.times;
            }
        }
        fn repeat(&mut self, count: Repeat) {
            self.inside = matches!(count, Repeat::AutoFill | Repeat::AutoFit);
            if let Repeat::Count(times) = count {
                self.times = f64::from(times.min(strings::MAX_GRID_LINE));
            }
        }
        fn end_repeat(&mut self) {
            self.inside = false;
            self.times = 1.0;
        }
    }
    if !list.contains("auto-fill") && !list.contains("auto-fit") {
        return 1;
    }
    let mut measure = Measure {
        others: 0.0,
        other_count: 0.0,
        repeated: 0.0,
        repeated_count: 0,
        inside: false,
        times: 1.0,
        reference: available.or(minimum),
    };
    let _ = strings::track_list(list, &mut measure);
    if measure.repeated_count == 0 {
        return 1;
    }
    // f(n) = others + n * repeated + (other_count + n * repeated_count - 1) * gap, within `available`.
    let per = measure.repeated + gap * measure.repeated_count as f64;
    let fixed = measure.others + (measure.other_count - 1.0) * gap;
    let most = (strings::MAX_GRID_LINE / measure.repeated_count).max(1);
    let count = match (available, minimum) {
        (Some(available), _) if per > 0.0 => ((available - fixed) / per + 1e-9).floor(),
        (None, Some(minimum)) if per > 0.0 => ((minimum - fixed) / per - 1e-9).ceil(),
        _ => 1.0,
    };
    (count.max(1.0) as u32).min(most)
}

/// Whether cells of the occupancy grid are taken: `rows` from the grid's first major line, `columns` from its first
/// minor line, cells past the rows held so far free.
fn occupied(cells: &[u8], width: usize, rows: (usize, usize), columns: (usize, usize)) -> bool {
    let held = cells.len() / width.max(1);
    (rows.0..rows.1.min(held))
        .any(|row| (columns.0..columns.1.min(width)).any(|column| cells[row * width + column] != 0))
}

/// The most cells an auto-placement's occupancy grid may have: a grid that takes more (a huge explicit grid, lines far
/// apart) is placed against its items instead, as Chromium's, which holds no cells.
const MAX_CELLS: i64 = 1 << 20;

#[cfg(test)]
thread_local! {
    /// Tests: fewer cells than `MAX_CELLS`, for a grid to be placed against its items, all of them or the last.
    pub(crate) static MOST_CELLS: std::cell::Cell<i64> = const { std::cell::Cell::new(MAX_CELLS) };
    /// How many places, items against which a place is held, and tracks against one another, grids looked at.
    pub(crate) static GRID_STEPS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn most_cells() -> i64 {
    #[cfg(test)]
    return MOST_CELLS.get();
    #[cfg(not(test))]
    MAX_CELLS
}

/// How an auto-placement knows the places taken.
#[derive(Clone, Copy, Debug)]
enum Occupancy {
    /// An occupancy grid in `grid_cells` from `base`, `width` minor lines from `lo`, rows from `major_lo`, as many as taken.
    Cells {
        base: usize,
        width: usize,
        lo: i32,
        major_lo: i32,
    },
    /// The placed items.
    Items,
}

impl<'s, S: LayoutSource> Pass<'s, '_, '_, S> {
    /// Take cells of the occupancy grid (it grows by whole rows).
    fn occupy(
        &mut self,
        base: usize,
        width: usize,
        rows: (usize, usize),
        columns: (usize, usize),
    ) -> Result<(), PassError> {
        while self.ws.grid_cells.len() < base + rows.1 * width {
            push(&mut self.ws.grid_cells, 0)?;
        }
        for row in rows.0..rows.1 {
            for column in columns.0..columns.1.min(width) {
                self.ws.grid_cells[base + row * width + column] = 1;
            }
        }
        Ok(())
    }

    /// Mark an item placed in `rows` (major lines) and `columns` (minor lines). An occupancy grid that would then have too
    /// many cells gives way to the items, for this one and the next.
    fn taken_by(
        &mut self,
        how: &mut Occupancy,
        rows: (i32, i32),
        columns: (i32, i32),
    ) -> Result<(), PassError> {
        match *how {
            Occupancy::Cells { base, width, major_lo, .. } if (i64::from(rows.1) - i64::from(major_lo)) * width as i64 > most_cells() => {
                self.ws.grid_cells.truncate(base);
                *how = Occupancy::Items;
                Ok(())
            }
            Occupancy::Cells {
                base,
                width,
                lo,
                major_lo,
            } => {
                let cell = |line: (i32, i32), from: i32| {
                    ((line.0 - from) as usize, (line.1 - from) as usize)
                };
                self.occupy(base, width, cell(rows, major_lo), cell(columns, lo))
            }
            Occupancy::Items => Ok(()),
        }
    }

    /// Whether `rows` × `columns` (major and minor lines) is taken: if so, the next minor line and the next major line
    /// worth trying (one on in an occupancy grid; past the furthest item that takes it otherwise: every place before
    /// overlaps that item too).
    fn taken(
        &self,
        how: Occupancy,
        (items, count): (usize, usize),
        major: usize,
        rows: (i32, i32),
        columns: (i32, i32),
    ) -> Option<(i32, i32)> {
        #[cfg(test)]
        GRID_STEPS.set(GRID_STEPS.get() + if matches!(how, Occupancy::Items) { count } else { 1 });
        match how {
            Occupancy::Cells {
                base,
                width,
                lo,
                major_lo,
            } => {
                let cell = |line: (i32, i32), from: i32| {
                    ((line.0 - from) as usize, (line.1 - from) as usize)
                };
                occupied(
                    &self.ws.grid_cells[base..],
                    width,
                    cell(rows, major_lo),
                    cell(columns, lo),
                )
                .then_some((columns.0 + 1, rows.0 + 1))
            }
            Occupancy::Items => {
                let minor = 1 - major;
                let mut found: Option<(i32, i32)> = None;
                for entry in &self.ws.grid_items[items..items + count] {
                    if entry.automatic[0] || entry.automatic[1] {
                        continue;
                    }
                    let (taken_rows, taken_columns) = (entry.lines[major], entry.lines[minor]);
                    if taken_rows.0 < rows.1
                        && taken_rows.1 > rows.0
                        && taken_columns.0 < columns.1
                        && taken_columns.1 > columns.0
                    {
                        found = Some(
                            found.map_or((taken_columns.1, taken_rows.1), |(next, below)| {
                                (next.max(taken_columns.1), below.max(taken_rows.1))
                            }),
                        );
                    }
                }
                found
            }
        }
    }

    /// The nearest major end of the placed items that overlap `rows` (major lines): a row full from its start stays
    /// full until then.
    fn nearest_end(
        &self,
        (items, count): (usize, usize),
        major: usize,
        rows: (i32, i32),
    ) -> Option<i32> {
        #[cfg(test)]
        GRID_STEPS.set(GRID_STEPS.get() + count);
        self.ws.grid_items[items..items + count]
            .iter()
            .filter(|entry| !entry.automatic[0] && !entry.automatic[1])
            .map(|entry| entry.lines[major])
            .filter(|taken| taken.0 < rows.1 && taken.1 > rows.0)
            .map(|taken| taken.1)
            .min()
    }

    /// How far past the minor axis's end the items locked to a major line may go, at most: each comes no further than the
    /// ones before it in the lines it is in, and its span. (By lines, `lines` the first and last of them; by all the spans
    /// together when there are too many: tens of thousands of items in a few hundred rows then asked for a place each in
    /// the width of an occupancy grid.)
    fn locked_reach(&mut self, (items, count): (usize, usize), major: usize, lines: (i32, i32)) -> Result<i64, PassError> {
        let Workspace { grid_items, grid_order, .. } = &mut *self.ws;
        let locked = |entry: &&GridItem| entry.automatic[1 - major] && !entry.automatic[major];
        let entries = grid_items[items..items + count].iter().filter(locked);
        let span = |entry: &GridItem| i64::from(entry.lines[1 - major].1);
        let (mut all, mut crossed) = (0i64, i64::from(lines.1) - i64::from(lines.0));
        for entry in entries.clone() {
            all = all.saturating_add(span(entry));
            crossed += i64::from(entry.lines[major].1) - i64::from(entry.lines[major].0);
        }
        if all == 0 || all > i64::from(strings::MAX_GRID_LINE) || crossed > MAX_CELLS {
            return Ok(all);
        }
        let reached = grid_order.len();
        let count = (lines.1 - lines.0) as usize;
        grid_order.try_reserve(count).map_err(|_| allocation_failed())?;
        grid_order.resize(reached + count, 0);
        let mut most = 0;
        for entry in entries {
            let (from, to) = entry.lines[major];
            let own = &mut grid_order[reached..][(from - lines.0) as usize..(to - lines.0) as usize];
            let end = own.iter().max().map_or(0, |end| *end) + entry.lines[1 - major].1 as u32;
            own.fill(end);
            most = most.max(end);
        }
        grid_order.truncate(reached);
        Ok(i64::from(most))
    }

    /// For each item to place, by item from the index returned in `grid_order`, the last one before it that it goes after,
    /// [`NONE`] without one: sparse, among those locked to a major line, the one that starts in the same line; dense, the one
    /// of the same lines and spans (places only fill up: none before that one's is free since).
    fn placed_before(&mut self, (items, count): (usize, usize), (major, minor): (usize, usize), dense: bool) -> Result<usize, PassError> {
        let Workspace { grid_items, grid_order, .. } = &mut *self.ws;
        let order = grid_order.len();
        grid_order.try_reserve(2 * count).map_err(|_| allocation_failed())?;
        let alike = |item: u32| {
            let entry = &grid_items[item as usize];
            if dense { (entry.automatic, entry.lines) } else { ([false; 2], [(entry.lines[major].0, 0), (0, 0)]) }
        };
        let to_place = |item: &usize| {
            let automatic = grid_items[*item].automatic;
            automatic[minor] && !automatic[major] || dense && automatic[major]
        };
        grid_order.extend((items..items + count).filter(to_place).map(|item| item as u32));
        let before = grid_order.len();
        grid_order[order..].sort_unstable_by_key(|&item| (alike(item), item));
        grid_order.resize(before + count, NONE);
        for at in order + 1..before {
            let (previous, item) = (grid_order[at - 1], grid_order[at]);
            if alike(previous) == alike(item) {
                grid_order[before + item as usize - items] = previous;
            }
        }
        Ok(before)
    }

    /// Auto-placement (CSS Grid 1 §8.5) in rows (or columns, `flow.0`), sparse (or dense, `flow.1`).
    fn auto_place(
        &mut self,
        frame: &mut GridFrame<'s>,
        (column_flow, dense): (bool, bool),
    ) -> Result<(), PassError> {
        let (items, count) = frame.items;
        let (major, minor) = if column_flow { (0, 1) } else { (1, 0) };
        // The minor axis: the explicit grid, the definite placements and the widest automatic span.
        let (mut lo, mut hi, mut major_lo) = (0i32, frame.explicit[minor] as i32, 0i32);
        for item in items..items + count {
            let entry = self.ws.grid_items[item];
            if !entry.automatic[minor] {
                lo = lo.min(entry.lines[minor].0);
                hi = hi.max(entry.lines[minor].1);
            }
            if !entry.automatic[major] {
                major_lo = major_lo.min(entry.lines[major].0);
            }
        }
        let mut major_hi = major_lo;
        for item in items..items + count {
            let entry = self.ws.grid_items[item];
            if entry.automatic[minor] {
                hi = hi.max(lo + entry.lines[minor].1);
            }
            if !entry.automatic[major] {
                major_hi = major_hi.max(entry.lines[major].1);
            }
        }
        // The items locked to a major line go past the minor axis's end when their line is full, and the implicit
        // grid grows with them (§8.5 step 2, then step 3 counts the columns).
        let locked = self.locked_reach(frame.items, major, (major_lo, major_hi))?;
        let reach = (i64::from(hi).saturating_add(locked))
            .min(i64::from(hi).max(i64::from(strings::MAX_GRID_LINE))) as i32;
        let width = (reach - lo).max(1) as usize;
        let base = frame.cells;
        let against_items = width as i64 > most_cells();
        let mut how = if against_items {
            Occupancy::Items
        } else {
            Occupancy::Cells {
                base,
                width,
                lo,
                major_lo,
            }
        };
        let placed = (items, count);
        // 1. Definite positions.
        for item in items..items + count {
            let entry = self.ws.grid_items[item];
            if !entry.automatic[major] && !entry.automatic[minor] {
                self.taken_by(&mut how, entry.lines[major], entry.lines[minor])?;
            }
        }
        let order = self.ws.grid_order.len();
        let before = if dense || locked > 0 { Some(self.placed_before(frame.items, (major, minor), dense)?) } else { None };
        let previous_of = |ws: &Workspace, item: usize| {
            let previous = ws.grid_order[before? + item - items];
            (previous != NONE).then(|| ws.grid_items[previous as usize].lines)
        };
        // 2. Locked to a major line: the first free minor place, after the previous one in that line when sparse.
        for item in items..items + count {
            let entry = self.ws.grid_items[item];
            if entry.automatic[major] || !entry.automatic[minor] {
                continue;
            }
            let rows = entry.lines[major];
            let span = entry.lines[minor].1;
            let mut column = previous_of(self.ws, item).map_or(lo, |previous| previous[minor].1);
            while column + span <= reach {
                match self.taken(how, placed, major, rows, (column, column + span)) {
                    Some((next, _)) => column = next.min(reach - span + 1).max(column + 1),
                    None => break,
                }
            }
            hi = hi.max(column.saturating_add(span));
            let entry = &mut self.ws.grid_items[item];
            entry.lines[minor] = (column, column + span);
            entry.automatic[minor] = false;
            self.taken_by(&mut how, rows, (column, column + span))?;
        }
        // 3. The rest, at the cursor.
        let (mut cursor_major, mut cursor_minor) = (major_lo, lo);
        for item in items..items + count {
            let entry = self.ws.grid_items[item];
            if !entry.automatic[major] {
                continue;
            }
            let major_span = entry.lines[major].1;
            let (row, columns) = if !entry.automatic[minor] {
                let columns = entry.lines[minor];
                if dense {
                    cursor_major = previous_of(self.ws, item).map_or(major_lo, |previous| previous[major].1);
                } else if columns.0 < cursor_minor {
                    cursor_major += 1;
                }
                let mut row = cursor_major;
                while let Some((_, below)) =
                    self.taken(how, placed, major, (row, row + major_span), columns)
                {
                    row = below.max(row + 1);
                }
                if !dense {
                    cursor_major = row;
                    cursor_minor = columns.0;
                }
                (row, columns)
            } else {
                let span = entry.lines[minor].1;
                if dense {
                    (cursor_major, cursor_minor) =
                        previous_of(self.ws, item).map_or((major_lo, lo), |previous| (previous[major].0, previous[minor].1));
                }
                // Whether the row is tried from its start.
                let mut whole = cursor_minor == lo;
                loop {
                    if cursor_minor + span > hi {
                        let rows = (cursor_major, cursor_major + major_span);
                        let next = match how {
                            Occupancy::Items if whole => self
                                .nearest_end(placed, major, rows)
                                .unwrap_or(cursor_major + 1),
                            _ => cursor_major + 1,
                        };
                        cursor_major = next.max(cursor_major + 1);
                        cursor_minor = lo;
                        whole = true;
                        continue;
                    }
                    let rows = (cursor_major, cursor_major + major_span);
                    match self.taken(
                        how,
                        placed,
                        major,
                        rows,
                        (cursor_minor, cursor_minor + span),
                    ) {
                        Some((next, _)) => {
                            cursor_minor = next.min(hi - span + 1).max(cursor_minor + 1)
                        }
                        None => break,
                    }
                }
                let spot = (cursor_major, (cursor_minor, cursor_minor + span));
                if !dense {
                    cursor_minor += span;
                }
                spot
            };
            let rows = (row, row + major_span);
            let entry = &mut self.ws.grid_items[item];
            entry.lines[major] = rows;
            entry.lines[minor] = columns;
            entry.automatic = [false, false];
            self.taken_by(&mut how, rows, columns)?;
        }
        self.ws.grid_order.truncate(order);
        self.ws.grid_cells.truncate(base);
        Ok(())
    }

    /// The tracks of both axes: the explicit ones and the implicit ones the items reach, before (cycling the auto
    /// tracks backwards) and after the explicit grid, in ranges cut wherever an item, a repeat or the explicit grid
    /// starts or ends, so that an item spans whole ranges and a range's tracks repeat its sizes: each range holds one
    /// [`GridTrack`] per distinct size, with how many tracks it stands for (as Chromium's ranges and sets). The items'
    /// lines become track indexes. An auto-fit repeat's tracks no item spans stay collapsed.
    fn build_tracks(&mut self, frame: &mut GridFrame<'s>) -> Result<(), PassError> {
        let (items, count) = frame.items;
        let auto_base = [
            frame.templates + frame.counts[0] + frame.counts[1],
            frame.templates + frame.counts[0] + frame.counts[1] + frame.counts[2],
        ];
        let mut fits = [false; 2];
        for axis in 0..2 {
            let (mut lo, mut hi) = (0i32, frame.explicit[axis] as i32);
            let mut last = i32::MIN;
            for item in items..items + count {
                let lines = self.ws.grid_items[item].lines[axis];
                lo = lo.min(lines.0);
                hi = hi.max(lines.1);
                last = last.max(lines.1);
            }
            // Without an explicit track, the grid ends where its last item does, before the first line too: no track is
            // left empty after it (Edge 159, probed; WPT css-grid
            // `grid-lanes/subgrid/grid-subgridded-to-grid-lanes/line-names/column-line-names-001`).
            if frame.explicit[axis] == 0 && last < 0 && count > 0 {
                hi = last;
            }
            frame.leading[axis] = -lo;
            frame.size[axis] = hi - lo;
            let templates = frame.template_tracks[axis] as i32;
            let (repeats, repeat_count) = frame.repeat_axis(axis);
            // Where ranges start, as track indexes (scratch above the item orders).
            let cuts = self.ws.grid_order.len();
            let cut = |pass: &mut Self, line: i32| -> Result<(), PassError> {
                if line > lo && line < hi {
                    push(&mut pass.ws.grid_order, (line - lo) as u32)?;
                }
                Ok(())
            };
            if hi > lo {
                push(&mut self.ws.grid_order, 0)?;
            }
            cut(self, 0)?;
            cut(self, frame.explicit[axis] as i32)?;
            cut(self, templates)?;
            // A subgridded axis's tracks are its parent's, each its own size.
            for line in 1..frame.subgrid[axis] as i32 {
                cut(self, line)?;
            }
            for index in repeats..repeats + repeat_count {
                let repeat = self.ws.grid_repeats[index];
                fits[axis] |= repeat.fit;
                if (repeat.line as i64) < i64::from(templates) {
                    cut(self, repeat.line as i32)?;
                }
            }
            for item in items..items + count {
                let lines = self.ws.grid_items[item].lines[axis];
                cut(self, lines.0)?;
                cut(self, lines.1)?;
            }
            self.ws.grid_order[cuts..].sort_unstable();
            let mut kept = cuts;
            for index in cuts..self.ws.grid_order.len() {
                if kept == cuts || self.ws.grid_order[kept - 1] != self.ws.grid_order[index] {
                    self.ws.grid_order[kept] = self.ws.grid_order[index];
                    kept += 1;
                }
            }
            self.ws.grid_order.truncate(kept);
            // The ranges, each with its tracks.
            let (track_base, range_base) = (self.ws.grid_tracks.len(), self.ws.grid_ranges.len());
            for index in cuts..kept {
                let start = self.ws.grid_order[index] as i32;
                let end = if index + 1 < kept {
                    self.ws.grid_order[index + 1] as i32
                } else {
                    hi - lo
                };
                let line = start + lo;
                let tracks = (end - start) as u32;
                // The sizes it cycles through and where in them it starts: its repeat's (the last one starting at or
                // before it), else the auto tracks', backwards before the explicit grid.
                let (pattern, period, phase, fit) = if (0..templates).contains(&line) {
                    let (mut low, mut high) = (repeats, repeats + repeat_count);
                    while high - low > 1 {
                        let middle = low + (high - low) / 2;
                        if self.ws.grid_repeats[middle].line as i64 <= i64::from(line) {
                            low = middle;
                        } else {
                            high = middle;
                        }
                    }
                    let repeat = self.ws.grid_repeats[low];
                    let phase = (line as u32 - repeat.line) % repeat.size;
                    (repeat.first as usize, repeat.size, phase, repeat.fit)
                } else {
                    let autos = frame.counts[2 + axis].max(1) as u32;
                    let phase = if line >= templates {
                        (line - templates) as u32 % autos
                    } else {
                        (autos - line.unsigned_abs() % autos) % autos
                    };
                    (auto_base[axis], autos, phase, false)
                };
                let runs = period.min(tracks);
                let first = (self.ws.grid_tracks.len() - track_base) as u32;
                // A `subgrid` list of a box that is no subgrid makes no track, and no `grid-auto-rows` or `-columns` sizes
                // those its items make: each is `auto`, no larger than its items' minimum contributions but for what it is
                // stretched by (Edge 159, probed on 600 cases; WPT css-grid
                // `row-auto-placed-subgrid-standalone-columns-001`).
                let lone = frame.lone[axis];
                for offset in 0..runs {
                    let mut track =
                        self.ws.grid_templates[pattern + ((phase + offset) % period) as usize];
                    if lone {
                        track = GridTrack::new(TrackSize { min: Breadth::Auto, max: Breadth::Auto });
                        track.lone = true;
                    }
                    track.count = (tracks - offset).div_ceil(period);
                    track.collapsed = fit;
                    push(&mut self.ws.grid_tracks, track)?;
                }
                let range = GridRange {
                    line: start,
                    tracks,
                    period,
                    first,
                    runs,
                    collapsed: fit,
                    position: 0.0,
                    end: 0.0,
                    step: 0.0,
                    major: f64::NAN,
                    minor: f64::NAN,
                };
                push(&mut self.ws.grid_ranges, range)?;
            }
            frame.count[axis] = self.ws.grid_tracks.len() - track_base;
            frame.range_count[axis] = self.ws.grid_ranges.len() - range_base;
            self.ws.grid_order.truncate(cuts);
        }
        // The items' lines as track indexes and the ranges they span, which they keep from collapsing.
        for item in items..items + count {
            for (axis, fit) in fits.into_iter().enumerate() {
                let (ranges, range_count) = frame.range_axis(axis);
                let leading = frame.leading[axis];
                let lines = &mut self.ws.grid_items[item].lines[axis];
                lines.0 += leading;
                lines.1 += leading;
                let (start, end) = *lines;
                let axis_ranges = &self.ws.grid_ranges[ranges..ranges + range_count];
                let first = axis_ranges.partition_point(|range| range.line <= start) - 1;
                let last = axis_ranges.partition_point(|range| range.line < end);
                self.ws.grid_items[item].spans[axis] = (first as u32, last as u32);
                if fit {
                    for range in &mut self.ws.grid_ranges[ranges + first..ranges + last] {
                        range.collapsed = false;
                    }
                }
            }
        }
        for (axis, fit) in fits.into_iter().enumerate() {
            if fit {
                let (ranges, range_count) = frame.range_axis(axis);
                let (first, _) = frame.axis(axis);
                for index in ranges..ranges + range_count {
                    let range = self.ws.grid_ranges[index];
                    let runs = first + range.first as usize;
                    for track in &mut self.ws.grid_tracks[runs..runs + range.runs as usize] {
                        track.collapsed = range.collapsed;
                    }
                }
            }
        }
        Ok(())
    }

    // ───────────────────────────── track sizing ─────────────────────────────

    /// The gutters between the tracks `runs` (indexes in the pool) that are not collapsed.
    fn gutters(&self, runs: (usize, usize), gap: f64) -> f64 {
        let live: u64 = self.ws.grid_tracks[runs.0..runs.1]
            .iter()
            .filter(|track| !track.collapsed)
            .map(|track| u64::from(track.count))
            .sum();
        gap * live.saturating_sub(1) as f64
    }

    /// The tracks (indexes in the pool) an item's area spans in an axis.
    fn runs_of(&self, frame: &GridFrame<'s>, axis: usize, entry: &GridItem) -> (usize, usize) {
        let (first, _) = frame.axis(axis);
        let (ranges, _) = frame.range_axis(axis);
        let (start, end) = entry.spans[axis];
        let from = self.ws.grid_ranges[ranges + start as usize];
        let to = self.ws.grid_ranges[ranges + end as usize - 1];
        (
            first + from.first as usize,
            first + (to.first + to.runs) as usize,
        )
    }

    /// The sizes of the tracks `runs` and the gutters between them.
    fn runs_size(&self, runs: (usize, usize), gap: f64) -> f64 {
        let tracks: f64 = self.ws.grid_tracks[runs.0..runs.1]
            .iter()
            .map(|track| track.base * track.tracks())
            .sum();
        tracks + self.gutters(runs, gap)
    }

    /// An axis's size: its tracks' and the gutters between them.
    fn axis_size(&self, frame: &GridFrame<'s>, axis: usize, gap: f64) -> f64 {
        let (first, count) = frame.axis(axis);
        self.runs_size((first, first + count), gap)
    }

    /// The track sizing algorithm for one axis (CSS Grid 1 §11.3–§11.8), in `space`; `percent` is what percentages
    /// refer to (none: they are `auto`).
    fn size_axis(
        &mut self,
        frame: &GridFrame<'s>,
        axis: usize,
        space: Space,
        gaps: [f64; 2],
        percent: Option<f64>,
        depth: usize,
    ) -> Result<(), PassError> {
        let (first, count) = frame.axis(axis);
        let gap = gaps[axis];
        // A subgridded axis: its parent's tracks (CSS Grid 2 §9).
        let (lines, line_count) = frame.subgrid_lines[axis];
        if line_count as usize == count && count > 0 {
            for offset in 0..count {
                let SubgridLine { low, high, .. } =
                    self.ws.grid_subgrid_lines[lines as usize + offset];
                let track = &mut self.ws.grid_tracks[first + offset];
                track.base = (high - low).max(0.0);
                track.limit = track.base;
            }
            self.align_tracks(frame, axis, 0.0, gap, Distribute::Start, false);
            return Ok(());
        }
        let container = self.style(frame.node);
        let stretch = if axis == 0 {
            container.justify_content == JustifyContent::Stretch
        } else {
            container.align_content == AlignContent::Stretch
        };
        // 1. Initialize (§11.4): fixed sizes, intrinsic ones from 0 and infinity.
        for track in &mut self.ws.grid_tracks[first..first + count] {
            let resolve = |breadth: Breadth| match breadth {
                Breadth::Percent(value) => percent.map_or(Breadth::Auto, |basis| {
                    Breadth::Length(track_percent(basis, value))
                }),
                Breadth::FitContentPercent(value) => percent.map_or(Breadth::MaxContent, |basis| {
                    Breadth::FitContentLength(track_percent(basis, value))
                }),
                Breadth::Math(length) => length.resolve(percent).map_or(Breadth::Auto, Breadth::Length),
                Breadth::FitContentMath(length) => {
                    length.resolve(percent).map_or(Breadth::MaxContent, Breadth::FitContentLength)
                }
                other => other,
            };
            track.min = resolve(track.template.min);
            track.max = resolve(track.template.max);
            track.planned = 0.0;
            track.growable = false;
            if track.collapsed {
                track.base = 0.0;
                track.limit = 0.0;
                continue;
            }
            track.base = match track.min {
                Breadth::Length(value) => value,
                _ => 0.0,
            };
            track.limit = match track.max {
                Breadth::Length(value) => value,
                _ => f64::INFINITY,
            };
            if track.limit < track.base {
                track.limit = track.base;
            }
        }
        let (items, item_count) = frame.items;
        let order = self.ws.grid_order.len();
        let crosses_flex = |pass: &Self, item: usize| {
            let runs = pass.runs_of(frame, axis, &pass.ws.grid_items[item]);
            pass.ws.grid_tracks[runs.0..runs.1]
                .iter()
                .any(|track| track.flex().is_some())
        };
        let sized = |pass: &Self, item: usize| pass.ws.grid_items[item].axes & (1 << axis) != 0;
        // 2–3. Items crossing no flexible track, by span.
        for item in items..items + item_count {
            if sized(self, item) && !crosses_flex(self, item) {
                push(&mut self.ws.grid_order, item as u32)?;
            }
        }
        {
            let entries = &self.ws.grid_items;
            self.ws.grid_order[order..].sort_unstable_by_key(|&item| {
                let lines = entries[item as usize].lines[axis];
                (lines.1 - lines.0, item)
            });
        }
        let end = self.ws.grid_order.len();
        let span = |pass: &Self, index: usize| {
            let lines = pass.ws.grid_items[pass.ws.grid_order[index] as usize].lines[axis];
            lines.1 - lines.0
        };
        let mut group = order;
        while group < end {
            let mut group_end = group + 1;
            while group_end < end && span(self, group_end) == span(self, group) {
                group_end += 1;
            }
            for step in STEPS {
                if step == Step::IntrinsicMaximums {
                    for track in &mut self.ws.grid_tracks[first..first + count] {
                        track.growable = false;
                    }
                }
                self.distribute(
                    frame,
                    axis,
                    (group, group_end),
                    (step, space),
                    false,
                    gaps,
                    depth,
                )?;
            }
            group = group_end;
        }
        self.ws.grid_order.truncate(order);
        // 4. Items crossing flexible tracks, together: only those tracks' base sizes grow, by their factors.
        for item in items..items + item_count {
            if sized(self, item) && crosses_flex(self, item) {
                push(&mut self.ws.grid_order, item as u32)?;
            }
        }
        let end = self.ws.grid_order.len();
        if end > order {
            for step in [
                Step::IntrinsicMinimums,
                Step::ContentMinimums,
                Step::MaxContentMinimums,
            ] {
                self.distribute(frame, axis, (order, end), (step, space), true, gaps, depth)?;
            }
        }
        // 5. Growth limits still infinite are the base sizes.
        for track in &mut self.ws.grid_tracks[first..first + count] {
            if track.limit.is_infinite() {
                track.limit = track.base;
            }
        }
        // 6. Maximize (§11.6).
        match space {
            Space::Definite(available) => {
                let free = available - self.axis_size(frame, axis, gap);
                if free > 0.0 {
                    self.grow_bases(first, count, free)?;
                }
            }
            Space::MaxContent => {
                for track in &mut self.ws.grid_tracks[first..first + count] {
                    track.base = track.limit;
                }
            }
            Space::MinContent => {}
        }
        // 7. Flexible tracks (§11.7).
        let flexible = self.ws.grid_tracks[first..first + count]
            .iter()
            .any(|track| track.flex().is_some() && !track.collapsed);
        if flexible {
            let all = (first, first + count);
            let fraction = match space {
                Space::Definite(available) => self.find_fr(all, available - self.gutters(all, gap)),
                Space::MinContent => 0.0,
                Space::MaxContent => {
                    let mut fraction = 0.0f64;
                    for track in &self.ws.grid_tracks[first..first + count] {
                        if let Some(factor) = track.flex() {
                            fraction = fraction.max(if factor > 1.0 {
                                track.base / factor
                            } else {
                                track.base
                            });
                        }
                    }
                    for index in order..end {
                        let item = self.ws.grid_order[index] as usize;
                        let contribution = self.contribution(frame, item, axis, 2, gaps, depth)?;
                        let runs = self.runs_of(frame, axis, &self.ws.grid_items[item]);
                        let room = contribution - self.gutters(runs, gap);
                        fraction = fraction.max(self.find_fr(runs, room));
                    }
                    fraction
                }
            };
            self.expand_flexible(frame, axis, fraction);
        }
        self.ws.grid_order.truncate(order);
        // 8. Stretch auto tracks (§11.8).
        if let (true, Space::Definite(available)) = (stretch, space) {
            let free = available - self.axis_size(frame, axis, gap);
            let autos: f64 = self.ws.grid_tracks[first..first + count]
                .iter()
                .filter(|track| track.max == Breadth::Auto && !track.collapsed)
                .map(GridTrack::tracks)
                .sum();
            if free > 0.0 && autos > 0.0 {
                // In Chromium's layout unit: the share divides 64ths and truncates, and the 64ths left go one each
                // to the last auto tracks (Edge 158: three auto columns stretched to 200 are 4266, 4267 and 4267
                // 64ths wide).
                let share = super::unit_div(free, autos as usize);
                for track in &mut self.ws.grid_tracks[first..first + count] {
                    if track.max == Breadth::Auto && !track.collapsed {
                        track.base += share;
                    }
                }
                let left = crate::flex::in_units(free - share * autos).round();
                if left >= 1.0 {
                    self.stretch_last_autos(frame, axis, left as u64);
                }
            }
        }
        // Where the tracks are until they are aligned, for the subgrids laid out in them.
        let size = self.axis_size(frame, axis, gap);
        self.align_tracks(frame, axis, size, gap, Distribute::Start, false);
        Ok(())
    }

    /// One more 64th to each of the last `left` auto tracks of `axis` (tracks written out: a run that stands for
    /// several tracks shares what its own get).
    fn stretch_last_autos(&mut self, frame: &GridFrame<'s>, axis: usize, mut left: u64) {
        let (first, _) = frame.axis(axis);
        let (ranges, range_count) = frame.range_axis(axis);
        for index in (ranges..ranges + range_count).rev() {
            let range = self.ws.grid_ranges[index];
            if range.collapsed {
                continue;
            }
            let runs = first + range.first as usize;
            for offset in (0..range.tracks).rev() {
                if left == 0 {
                    return;
                }
                let track = &mut self.ws.grid_tracks[runs + (offset % range.period) as usize];
                if track.max == Breadth::Auto && !track.collapsed {
                    track.base += crate::text::unit() / track.tracks();
                    left -= 1;
                }
            }
        }
    }

    /// Give `free` to the base sizes, equally, each up to its growth limit (§11.6).
    fn grow_bases(&mut self, first: usize, count: usize, free: f64) -> Result<(), PassError> {
        // In 64ths as Chromium shares free space (`DistributeExtraSpaceToSetsEqually`): the tracks by their room, the
        // smallest first, each its part of what is left, truncated, at most its room.
        let span = (first, first + count);
        let room = |track: &GridTrack| track.limit - track.base;
        let open = |track: &GridTrack| !track.collapsed && room(track) > EPSILON;
        let ranked = self.rank_tracks(span, |track| open(track).then(|| room(track) * track.tracks()))?;
        let extra = if free.is_finite() { crate::flex::in_units(free).round() as i64 } else { 0 };
        self.deal(span, extra, Some(ranked), |track| {
            open(track).then(|| (track.tracks(), room(track) * track.tracks()))
        });
        self.ws.grid_order.truncate(ranked);
        for track in &mut self.ws.grid_tracks[first..first + count] {
            track.base += track.increase;
        }
        Ok(())
    }

    /// The tracks of `span` that `key` gives a key, the smallest key first, in order between equal ones (as Chromium sorts
    /// its sets by their growth potential), at the end of `grid_order` from the index returned; and clears the increases of
    /// all of `span`.
    fn rank_tracks(&mut self, span: (usize, usize), key: impl Fn(&GridTrack) -> Option<f64>) -> Result<usize, PassError> {
        let Workspace { grid_tracks, grid_order, .. } = &mut *self.ws;
        let ranked = grid_order.len();
        grid_order.try_reserve(span.1 - span.0).map_err(|_| allocation_failed())?;
        for (track, at) in grid_tracks[span.0..span.1].iter_mut().zip(span.0..) {
            track.increase = 0.0;
            if key(track).is_some() {
                grid_order.push(at as u32);
            }
        }
        // (A room of -0 is one of 0.)
        let key = |at: u32| key(&grid_tracks[at as usize]).unwrap_or_default() + 0.0;
        grid_order[ranked..].sort_unstable_by(|&a, &b| {
            #[cfg(test)]
            GRID_STEPS.set(GRID_STEPS.get() + 1);
            key(a).total_cmp(&key(b)).then(a.cmp(&b))
        });
        Ok(ranked)
    }

    /// Give the flexible tracks of `axis` their shares of `fraction` (the size of an `fr`, §11.7) in Chromium's layout
    /// unit, as `ExpandFlexibleTracks` sizes them: track by track in order, each share with what the tracks before it
    /// left over, through a float and truncated to 1/64 px, the rest carried on (Edge 158: three `1fr` columns of 200
    /// are 4266, 4267 and 4266 64ths wide, `1fr 2fr` 4266 and 8534). A track keeps its base size when that is more. A
    /// run that stands for several tracks gets their sizes' sum; a range of very many tracks one share per run.
    fn expand_flexible(&mut self, frame: &GridFrame<'s>, axis: usize, fraction: f64) {
        const WRITTEN_OUT: u32 = 4096;
        let (first, _) = frame.axis(axis);
        let (ranges, range_count) = frame.range_axis(axis);
        // In 64ths, in floats, as Chromium carries it.
        let mut leftover = 0.0f32;
        for index in ranges..ranges + range_count {
            let range = self.ws.grid_ranges[index];
            if range.collapsed {
                continue;
            }
            let runs = first + range.first as usize;
            leftover = if range.tracks > WRITTEN_OUT {
                self.expand_flexible_runs(runs, &range, fraction, leftover)
            } else {
                self.expand_flexible_tracks(runs, &range, fraction, leftover)
            };
        }
    }

    /// `expand_flexible` for a range of very many tracks (its runs from `runs` on): one share per run. Returns what
    /// the shares leave over.
    fn expand_flexible_runs(&mut self, runs: usize, range: &GridRange, fraction: f64, mut leftover: f32) -> f32 {
        for track in &mut self.ws.grid_tracks[runs..runs + range.runs as usize] {
            if let Some(factor) = track.flex() {
                match fr_share(fraction, factor, track.tracks(), track.base, leftover) {
                    Some((size, left)) => (track.base, leftover) = (size / track.tracks(), left),
                    None => track.base = track.base.max(fraction * factor),
                }
            }
        }
        leftover
    }

    /// `expand_flexible` for a range of tracks written out (its runs from `runs` on): each track in turn, a run's
    /// sizes adding up in its plan, then making its base size. Returns what the shares leave over.
    fn expand_flexible_tracks(&mut self, runs: usize, range: &GridRange, fraction: f64, mut leftover: f32) -> f32 {
        for track in &mut self.ws.grid_tracks[runs..runs + range.runs as usize] {
            track.planned = 0.0;
        }
        for offset in 0..range.tracks {
            let track = &mut self.ws.grid_tracks[runs + (offset % range.period) as usize];
            let Some(factor) = track.flex() else {
                continue;
            };
            match fr_share(fraction, factor, 1.0, track.base, leftover) {
                Some((size, left)) => {
                    track.planned += size;
                    leftover = left;
                }
                None => track.planned += track.base.max(fraction * factor),
            }
        }
        for track in &mut self.ws.grid_tracks[runs..runs + range.runs as usize] {
            if track.flex().is_some() {
                track.base = track.planned / track.tracks();
            }
            track.planned = 0.0;
        }
        leftover
    }

    /// The size of an `fr` filling `space` with the tracks `runs` (§11.7.1): a track a flexible share would leave
    /// below its base size counts as inflexible.
    fn find_fr(&self, runs: (usize, usize), space: f64) -> f64 {
        let tracks = &self.ws.grid_tracks[runs.0..runs.1];
        let mut fraction = f64::INFINITY;
        loop {
            let (mut leftover, mut factors) = (space, 0.0);
            for track in tracks.iter().filter(|track| !track.collapsed) {
                match track.flex() {
                    Some(factor) if fraction * factor >= track.base => {
                        factors += factor * track.tracks()
                    }
                    _ => leftover -= track.base * track.tracks(),
                }
            }
            if factors == 0.0 {
                return 0.0;
            }
            let next = leftover / f64::max(factors, 1.0);
            let changed = tracks.iter().any(|track| {
                track.flex().is_some_and(|factor| {
                    fraction * factor >= track.base && next * factor < track.base
                })
            });
            fraction = next;
            if !changed {
                return fraction.max(0.0);
            }
        }
    }

    /// Distribute the extra space one step of the intrinsic sizing needs (§11.5.1) for the items `group` (indexes of
    /// `grid_order`): to the base sizes or growth limits of the tracks the step affects (only flexible ones, by their
    /// factors, when `flex`), up to their limits, then beyond.
    #[allow(clippy::too_many_arguments)]
    fn distribute(
        &mut self,
        frame: &GridFrame<'s>,
        axis: usize,
        group: (usize, usize),
        (step, space_kind): (Step, Space),
        flex: bool,
        gaps: [f64; 2],
        depth: usize,
    ) -> Result<(), PassError> {
        let (first, count) = frame.axis(axis);
        let gap = gaps[axis];
        let limits = step.limits();
        for track in &mut self.ws.grid_tracks[first..first + count] {
            track.planned = 0.0;
            track.touched = false;
        }
        let affected = |track: &GridTrack| {
            !track.collapsed && step.affects(track) && (!flex || track.flex().is_some())
        };
        for index in group.0..group.1 {
            let item = self.ws.grid_order[index] as usize;
            let span = self.runs_of(frame, axis, &self.ws.grid_items[item]);
            if !self.ws.grid_tracks[span.0..span.1].iter().any(affected) {
                continue;
            }
            for track in &mut self.ws.grid_tracks[span.0..span.1] {
                track.touched |= affected(track);
            }
            let scroller = scrolls_along(&self.style(self.ws.grid_items[item].node), axis == 0);
            let mut contribution =
                self.contribution(frame, item, axis, step.contribution(), gaps, depth)?;
            // Under a min- or max-content constraint, an intrinsic minimum takes the item's limited min-content
            // contribution: its min-content one within the fixed maximums it spans, at least its minimum one; across
            // flexible tracks, the part beyond its inflexible tracks scaled by their factors (at most 1). Browsers keep
            // a scroll container's minimum (CSS Grid 1 §11.5, as Chromium). Not across flexible tracks under a
            // min-content constraint: there Chromium keeps the minimum contribution, none for an item that spans a
            // flexible track and another (Edge 158, WPT css-grid `grid-flex-spanning-items-001`: a `min-content` grid
            // of `1fr 30px` around an item 300 wide across both is 30 wide).
            if step == Step::IntrinsicMinimums
                && !matches!(space_kind, Space::Definite(_))
                && !(flex && matches!(space_kind, Space::MinContent))
                && !scroller
                && !frame.lone[axis]
            {
                let min_content = self.contribution(frame, item, axis, 1, gaps, depth)?;
                let limited = match self.fixed_limit(span, gap) {
                    Some(limit) => min_content.min(limit),
                    None => min_content,
                }
                .max(contribution);
                contribution = if flex {
                    let tracks = &self.ws.grid_tracks[span.0..span.1];
                    let inflexible: f64 = tracks
                        .iter()
                        .filter(|track| track.flex().is_none())
                        .map(|track| track.base * track.tracks())
                        .sum();
                    let factors: f64 = tracks
                        .iter()
                        .filter_map(|track| track.flex().map(|factor| factor * track.tracks()))
                        .sum();
                    let excess = (limited - inflexible).max(0.0);
                    contribution.max(inflexible + excess * factors.min(1.0))
                } else {
                    limited
                };
            }
            let sizes: f64 = self.ws.grid_tracks[span.0..span.1]
                .iter()
                .map(|track| {
                    let size = if limits && track.limit.is_finite() {
                        track.limit
                    } else {
                        track.base
                    };
                    size * track.tracks()
                })
                .sum();
            let space = contribution - sizes - self.gutters(span, gap);
            if space <= 0.0 {
                continue;
            }
            let all_zero = flex
                && self.ws.grid_tracks[span.0..span.1]
                    .iter()
                    .filter(|track| affected(track))
                    .all(|track| track.flex().unwrap_or(0.0) == 0.0);
            let weight = |track: &GridTrack| {
                if flex && !all_zero {
                    track.flex().unwrap_or(0.0)
                } else {
                    1.0
                }
            };
            // Up to the limits: a base size up to its growth limit (a fit-content track's argument), a growth limit
            // not at all unless it is infinitely growable.
            let room = |track: &GridTrack| {
                if limits {
                    if track.growable || track.limit.is_infinite() {
                        f64::INFINITY
                    } else {
                        0.0
                    }
                } else {
                    // A fit-content track's argument caps it only for a scroll container (as Chromium).
                    let cap = match track.max {
                        Breadth::FitContentLength(argument) if scroller => {
                            track.limit.min(argument.max(track.base))
                        }
                        _ => track.limit,
                    };
                    (cap - track.base - track.increase).max(0.0)
                }
            };
            // Shared out in 64ths as Chromium shares it (`DistributeExtraSpaceToSets`): when equally, the tracks in
            // order of their room, the smallest first and the unlimited ones last (by their factors, in order).
            let equal = !flex || all_zero;
            let ranked = self.rank_tracks(span, |track| {
                affected(track).then(|| if equal { room(track) * track.tracks() } else { 0.0 })
            })?;
            let extra = if space.is_finite() { crate::flex::in_units(space).round() as i64 } else { 0 };
            let extra = self.deal(span, extra, Some(ranked), |track| {
                (affected(track) && room(track) > EPSILON && weight(track) > 0.0)
                    .then(|| (weight(track) * track.tracks(), room(track) * track.tracks()))
            });
            // Beyond the limits: to the tracks whose maximum is intrinsic too (max-content for max-content
            // contributions), in order, else to every affected one, in the order above; for a growth limit step, to
            // every affected one.
            if extra > 0 {
                let beyond = |track: &GridTrack| match step {
                    Step::IntrinsicMinimums | Step::ContentMinimums => track.intrinsic_max(),
                    Step::MaxContentMinimums => track.max_content_max(),
                    _ => true,
                };
                let special = !flex
                    && self.ws.grid_tracks[span.0..span.1]
                        .iter()
                        .any(|track| affected(track) && beyond(track));
                let target = |track: &GridTrack| affected(track) && (!special || beyond(track));
                self.deal(span, extra, (!special).then_some(ranked), |track| {
                    (target(track) && weight(track) > 0.0)
                        .then(|| (weight(track) * track.tracks(), f64::INFINITY))
                });
            }
            self.ws.grid_order.truncate(ranked);
            for track in &mut self.ws.grid_tracks[span.0..span.1] {
                track.planned = track.planned.max(track.increase);
            }
        }
        for track in &mut self.ws.grid_tracks[first..first + count] {
            if limits {
                if track.touched && track.limit.is_infinite() {
                    track.limit = track.base + track.planned;
                    track.growable = step == Step::IntrinsicMaximums;
                } else if track.planned > 0.0 {
                    track.limit += track.planned;
                }
                if let Breadth::FitContentLength(argument) = track.max
                    && track.limit.is_finite()
                {
                    track.limit = track.limit.min(argument.max(track.base));
                }
            } else {
                track.base += track.planned;
                if track.limit.is_finite() && track.limit < track.base {
                    track.limit = track.base;
                }
            }
        }
        Ok(())
    }

    /// Deals `extra` 64ths out to the tracks of `span` that `take` gives a share ratio and a room (px, for all their
    /// tracks), in the order `rank_tracks` left from `ranked` or in theirs, as Chromium's `DistributeExtraSpaceToSets`:
    /// each its ratio's part of what is left, truncated, at most its room; the last the rest. Returns what is left. Edge 158: 20 px over three
    /// tracks is 426, 427 and 427 64ths (WPT css-grid `grid-template-columns-fit-content-001`).
    fn deal(
        &mut self,
        span: (usize, usize),
        mut extra: i64,
        ranked: Option<usize>,
        take: impl Fn(&GridTrack) -> Option<(f64, f64)>,
    ) -> i64 {
        let mut sum: f64 = self.ws.grid_tracks[span.0..span.1]
            .iter()
            .filter_map(&take)
            .map(|(ratio, _)| ratio)
            .sum();
        let steps = ranked.map_or(span.1 - span.0, |ranked| self.ws.grid_order.len() - ranked);
        for step in 0..steps {
            if extra <= 0 || sum <= 0.0 {
                break;
            }
            let at = ranked.map_or(span.0 + step, |ranked| self.ws.grid_order[ranked + step] as usize);
            let Some((ratio, room)) = take(&self.ws.grid_tracks[at]) else {
                continue;
            };
            let mut share = if sum - ratio <= 1e-6 * sum {
                extra
            } else {
                (extra as f64 * ratio / sum) as i64
            };
            if room.is_finite() {
                share = share.min(crate::flex::in_units(room).round() as i64);
            }
            let share = share.max(0);
            extra -= share;
            sum -= ratio;
            let track = &mut self.ws.grid_tracks[at];
            track.increase += crate::flex::of_units(share as f64) / track.tracks();
        }
        extra
    }

    /// The tracks `runs`' fixed maximums and the gutters between them, when they all have one.
    fn fixed_limit(&self, runs: (usize, usize), gap: f64) -> Option<f64> {
        let mut limit = 0.0;
        for track in &self.ws.grid_tracks[runs.0..runs.1] {
            match track.max {
                Breadth::Length(value) => limit += value * track.tracks(),
                _ => return None,
            }
        }
        Some(limit + self.gutters(runs, gap))
    }

    /// An item's area in an axis from its tracks' sizes (before they are placed): its tracks' sizes and the gutters
    /// between them.
    fn area_size(&self, frame: &GridFrame<'s>, entry: GridItem, axis: usize, gap: f64) -> f64 {
        // Between its lines in a subgridded axis, whose first and last tracks its edges can cover.
        if frame.subgrid_lines[axis].1 > 0 {
            let (start, end) = entry.lines[axis];
            return (self.line_end(frame, axis, end) - self.line_start(frame, axis, start)).max(0.0);
        }
        self.runs_size(self.runs_of(frame, axis, &entry), gap)
    }

    /// An item's contribution to an axis (`kind`: its minimum, min-content or max-content one, margin box), kept once
    /// asked. Its row contributions are its height laid out at its columns' width.
    fn contribution(
        &mut self,
        frame: &GridFrame<'s>,
        item: usize,
        axis: usize,
        kind: usize,
        gaps: [f64; 2],
        depth: usize,
    ) -> Result<f64, PassError> {
        let value = self.raw_contribution(frame, item, axis, kind, gaps, depth)?;
        // A baseline-aligned item takes the room its shim moves it down by; an automatic minimum is clamped after.
        let entry = self.ws.grid_items[item];
        let shim = self.baseline_shim(frame, &entry, axis, value);
        let value = (value + shim).max(0.0);
        let (limit, floor) = entry.clamp[axis];
        let value = if kind == 0 && !limit.is_nan() {
            value.min(limit.max(floor + shim))
        } else {
            value
        };
        // A subgrid's item: its subgrids' gap differences and edges as extra margins (CSS Grid 2 §9.3).
        Ok(match self.carried_of(&entry) {
            // A nested subgrid's edge no item touches: its margin, border and padding are margins like its
            // ancestors' gutter differences, a narrower gutter taking from them (CSS Grid 2 §9, subgrid item
            // contribution; Edge 158, WPT css-grid `row-subgrid-extra-margin-009`: an empty subgrid with 13 of padding
            // in a subgrid whose gap is 5 narrower and whose padding is 10 makes its row 20.5 high).
            Some(carried) if entry.empty => {
                let (before, after) = carried.extra[axis];
                let (start, end) = carried.gutter[axis];
                (value + start + end + before + after).max(0.0)
            }
            Some(carried) => {
                let (before, after) = carried.extra[axis];
                let (start, end) = carried.gutter[axis];
                (value + start + end).max(0.0) + before + after
            }
            None => value,
        })
    }

    /// [`Self::contribution`] without the baseline shim, kept once asked.
    fn raw_contribution(
        &mut self,
        frame: &GridFrame<'s>,
        item: usize,
        axis: usize,
        kind: usize,
        gaps: [f64; 2],
        depth: usize,
    ) -> Result<f64, PassError> {
        let entry = self.ws.grid_items[item];
        if entry.empty {
            return Ok(0.0);
        }
        let cached = entry.contributions[axis][kind];
        if !cached.is_nan() {
            return Ok(cached);
        }
        let style = self.style(entry.node);
        let preferred = if axis == 0 { style.width } else { style.height };
        let value = if kind == 0 && matches!(preferred, Length::Points(_) | Length::MinContent | Length::MaxContent) {
            // A preferred size that needs no track size (a length, min-content or max-content, in either axis as in
            // Chromium): the minimum contribution is the min-content one (§6.6).
            self.raw_contribution(frame, item, axis, 1, gaps, depth)?
        } else if kind == 0 {
            self.minimum_contribution(frame, item, axis, &style, gaps, depth)?
        } else if axis == 0 {
            self.width_contribution(frame, item, kind, &style, gaps, depth)?
        } else if self.orthogonal_item(&entry)
            || (style.height.is_auto() && entry.subgrid == 0 && self.orthogonal(entry.node))
        {
            // An orthogonal item's inline size is along the rows: its own min-content and max-content inline sizes
            // (Chromium's `ContributionSizeForGridItem`: `MinContentSize` and `MaxContentSize` when the item is
            // parallel with the track direction).
            // (A subgrid's item carried into this grid counts too, its height automatic: lot C, WPT css-grid
            // `subgrid/standalone-axis-size-010` to `-013`.)
            let width = self.item_width(frame, item, gaps, depth)?;
            let margins = style.margin.resolve(Some(width));
            self.intrinsic(entry.node, depth + 1, false, kind == 1, Some(width), None)? + margins.vertical()
        } else {
            let width = self.item_width(frame, item, gaps, depth)?;
            let record = self.item_record(frame, item, width, None, depth)?;
            let margins = style.margin.resolve(Some(width));
            self.ws.records[record as usize].height + margins.vertical()
        };
        self.ws.grid_items[item].contributions[axis][kind] = value;
        Ok(value)
    }

    /// The minimum contribution of an item whose preferred size needs a track size (§6.6): its minimum size; with an
    /// automatic one (not a scroll container), its content's, when it spans an auto-minimum track and no flexible one
    /// beside others.
    fn minimum_contribution(
        &mut self,
        frame: &GridFrame<'s>,
        item: usize,
        axis: usize,
        style: &Style,
        gaps: [f64; 2],
        depth: usize,
    ) -> Result<f64, PassError> {
        let entry = self.ws.grid_items[item];
        let minimum = [style.min_width, style.min_height][axis];
        let reference = (axis == 1).then(|| self.area_size(frame, entry, 0, gaps[0]));
        let margins = style.margin.resolve(reference);
        let outer = [margins.horizontal(), margins.vertical()][axis];
        if axis == 0 && matches!(minimum, Length::MinContent | Length::MaxContent | Length::FitContent) {
            // A content keyword as minimum width: that contribution (Chromium resolves the minimum length with
            // the item's content sizes; Edge 158, WPT css-grid `grid-items/grid-item-min-width-margin-box-001`:
            // `min-width: min-content` around a 75 px word in `minmax(auto, 0px)` makes the column 75).
            let kind = if minimum == Length::MinContent { 1 } else { 2 };
            return self.raw_contribution(frame, item, axis, kind, gaps, depth);
        }
        let extra = extra_of(style, axis == 0, reference);
        if !minimum.is_auto() {
            // A percentage has nothing to resolve against yet: none, the padding and border stay (same page:
            // `min-width: 50%` with 41 of padding and border and 24 of margins makes the column 65).
            return Ok(dimension(minimum, None, extra, style).unwrap_or(extra) + outer);
        }
        // An automatic minimum of nothing is of the content: the padding and border stay (Chromium 152).
        if scrolls_along(style, axis == 0) {
            return Ok(outer + extra);
        }
        let runs = self.runs_of(frame, axis, &entry);
        let tracks = &self.ws.grid_tracks[runs.0..runs.1];
        let spans_auto = tracks.iter().any(|track| track.min == Breadth::Auto);
        let spans_flex = tracks.iter().any(|track| track.flex().is_some());
        let lines = entry.lines[axis];
        if !spans_auto || (lines.1 - lines.0 > 1 && spans_flex) {
            return Ok(outer + extra);
        }
        // Its content-based minimum, within the fixed maximums it spans (§6.6), never below its own padding and
        // border (clamped by `contribution`, after any shim).
        if let Some(limit) = self.fixed_limit(runs, gaps[axis]) {
            self.ws.grid_items[item].clamp[axis] = (limit, outer + extra);
        }
        self.raw_contribution(frame, item, axis, 1, gaps, depth)
    }

    /// The min-content (`kind` 1) or max-content (`kind` 2) contribution of an item to the columns.
    fn width_contribution(
        &mut self,
        frame: &GridFrame<'s>,
        item: usize,
        kind: usize,
        style: &Style,
        gaps: [f64; 2],
        depth: usize,
    ) -> Result<f64, PassError> {
        let entry = self.ws.grid_items[item];
        let margins = style.margin.resolve(None);
        let height = (!entry.row_height.is_nan()).then_some(entry.row_height);
        // An orthogonal item: its block size at the inline size its rows give it, the rows as sized or, before,
        // when each is one length; else at its max-content inline size, below (Chromium's
        // `ContributionSizeForGridItem`: `BlockContributionSize` for every kind of contribution, the measure's
        // space from `CreateConstraintSpaceForMeasure`; Edge 158, WPT css-grid
        // `layout-algorithm/grid-item-sizing-orthogonal-flows-001`: six words 10 high down an 80 high row make
        // their column 20 wide).
        if self.orthogonal_item(&entry)
            && let Some(rows) = height.or_else(|| self.definite_rows(frame, &entry, gaps[1]))
        {
            let outer = (rows - margins.vertical()).max(0.0);
            let stretched = self.stretched_height(frame, &entry) && style.aspect_ratio.is_none();
            let record = self.compute(
                entry.node,
                depth + 1,
                None,
                Some(rows),
                None,
                stretched.then_some(outer),
                None,
                Some(outer),
                false,
                false,
            )?;
            let value = self.ws.records[record as usize].width + margins.horizontal();
            return Ok(value);
        }
        // A ratio stretched to its rows: the width its stretched height gives.
        if let (Some(height), Some(ratio)) = (height, style.aspect_ratio)
            && !percent_of_height(style)
            && self.stretched_ratio(frame, &entry)
        {
            let margins = style.margin.resolve(None);
            let from = extra_of(style, false, None);
            let to = extra_of(style, true, None);
            let outer = (height - margins.vertical()).max(0.0);
            let width = transfer(outer, from, to, ratio, false, style.ratio_box());
            let value = clamp_dimension(width, style, true, None, to) + margins.horizontal();
            return Ok(value);
        }
        // An item stretched to its rows whose content's width follows its height: that content at the height they
        // stretch it to (CSS Grid 2 §12.1 step 3; WPT css-grid `grid-items/grid-item-inline-contribution-003`).
        if let Some(height) = height
            && style.aspect_ratio.is_none()
            && style.width.is_auto()
            && !style.min_width.is_keyword()
            && !style.max_width.is_keyword()
            && !scroll_container(style)
            && entry.subgrid == 0
            && self.carried_of(&entry).is_none()
            && !self.orthogonal(entry.node)
            && self.stretched_height(frame, &entry)
        {
            let extra_height = extra_of(style, false, None);
            let extra_width = extra_of(style, true, None);
            let outer = (height - margins.vertical()).max(0.0);
            let inner =
                (clamp_dimension(outer, style, false, Some(height), extra_height) - extra_height).max(0.0);
            let content =
                self.intrinsic_content(entry.node, depth + 1, true, kind == 1, None, Some(height), Some(inner))?;
            let value =
                clamp_dimension(content + extra_width, style, true, None, extra_width) + margins.horizontal();
            return Ok(value);
        }
        // A subgrid whose width follows its rows has them from this grid once they are sized.
        let mark = self.enter_subgrid(frame, item, gaps, [false, height.is_some()], None)?;
        let width = self.intrinsic(entry.node, depth + 1, true, kind == 1, None, height);
        self.leave_subgrid(mark);
        Ok(width? + margins.horizontal())
    }

    /// Where line `line` (a track index; the axis's size is past the last track) starts a span and where it ends one,
    /// in the content box: the start of its track after it, the end of its track before it (the gutters stay out).
    fn line_start(&self, frame: &GridFrame<'s>, axis: usize, line: i32) -> f64 {
        let (ranges, range_count) = frame.range_axis(axis);
        let axis_ranges = &self.ws.grid_ranges[ranges..ranges + range_count];
        let Some(last) = axis_ranges.last() else {
            return 0.0;
        };
        if line >= frame.size[axis] {
            return last.end;
        }
        let range = axis_ranges[axis_ranges.partition_point(|range| range.line <= line) - 1];
        if range.collapsed || line == range.line {
            return range.position;
        }
        // Within its range: the tracks before it there, each size as often as it comes in them.
        let (first, _) = frame.axis(axis);
        let before = (line - range.line) as u32;
        let runs = first + range.first as usize;
        let sizes: f64 = self.ws.grid_tracks[runs..runs + range.runs as usize]
            .iter()
            .zip(0u32..)
            .filter(|&(_, offset)| before > offset)
            .map(|(track, offset)| f64::from((before - offset).div_ceil(range.period)) * track.base)
            .sum();
        range.position + sizes + f64::from(before) * range.step
    }

    fn line_end(&self, frame: &GridFrame<'s>, axis: usize, line: i32) -> f64 {
        let (ranges, range_count) = frame.range_axis(axis);
        let axis_ranges = &self.ws.grid_ranges[ranges..ranges + range_count];
        let Some(first) = axis_ranges.first() else {
            return 0.0;
        };
        if line <= 0 {
            return first.position;
        }
        let line = line.min(frame.size[axis]);
        // The range holding the track before it.
        let range = axis_ranges[axis_ranges.partition_point(|range| range.line < line) - 1];
        if range.collapsed || line == range.line + range.tracks as i32 {
            range.end
        } else {
            self.line_start(frame, axis, line) - range.step
        }
    }

    /// The absolutely positioned children of a grid that contains them (CSS Grid 1 §9): each in the area its lines
    /// name, an `auto` line (or one past the grid's lines) the padding edge; its static position in that area, as
    /// its self-alignment places it.
    fn grid_absolute(
        &mut self,
        frame: &GridFrame<'s>,
        depth: usize,
        (child_base, child_count, result_base): (usize, usize, usize),
        (width, height): (f64, f64),
        padding: Edges,
        gutters: (f64, f64),
    ) -> Result<(), PassError> {
        let style = self.style(frame.node);
        let grid = GridBlock {
            frame: *frame,
            padding,
            padding_box: [
                (width - style.border.horizontal() - gutters.0).max(0.0),
                (height - style.border.vertical() - gutters.1).max(0.0),
            ],
        };
        // (Anchor boxes found for an earlier layout of it are not this one's: `Pass::position_absolute`.)
        let anchor_mark = self.anchor_mark();
        self.end_anchor_scope(frame.node, result_base, anchor_mark);
        for index in 0..child_count {
            self.resolve_in_order(frame.node, depth, (result_base, child_count, index), (width, height), gutters, padding, Some(grid))?;
            let child = self.ws.children[child_base + index];
            let child_style = self.style(child);
            if child_style.position != Position::Absolute || child_style.display == Display::None {
                continue;
            }
            let area = self.absolute_area(&grid, child);
            let static_frame = StaticFrame {
                x: 0.0,
                y: 0.0,
                width: area[0].1,
                height: area[1].1,
                block_y: None,
                inline_x: None,
                rooms: None,
            };
            let site = super::anchor::AnchorSite {
                cb: frame.node,
                result_base: result_base as u32,
                count: child_count as u32,
                child: index as u32,
                origin: (style.border.left + area[0].0, style.border.top + area[1].0),
                padding,
                size: (grid.padding_box[0], grid.padding_box[1]),
            };
            let (record, x, y, margins, unseen) = match self.placing_anchoring(child) {
                Some(anchoring) => {
                    let (record, x, y, margins, _, unseen) = self.anchored_box(child, depth, (area[0].1, area[1].1), &style, static_frame, site, anchoring)?;
                    (record, x, y, margins, unseen)
                }
                None => {
                    let (record, x, y, margins) = self.absolute_box(child, depth, area[0].1, area[1].1, &style, static_frame)?;
                    (record, x, y, margins, false)
                }
            };
            let laid_out = self.ws.records[record as usize];
            let placed = self.push_record(BoxRecord {
                x: style.border.left + area[0].0 + x,
                y: style.border.top + area[1].0 + y,
                margins,
                ..laid_out.marked(super::UNSEEN, unseen)
            })?;
            self.ws.results[result_base + index] = placed;
            self.note_anchor_box(site, placed, None, true)?;
        }
        Ok(())
    }

    /// The fixed children a grid that contains absolute boxes leaves to the root: their static position is in the area
    /// their lines name, as an absolute one's (Chromium 152, WPT css-grid
    /// `abspos/grid-fixedpos-static-position-not-containing-block`: in the second row and column, not at the content
    /// box's start; an `auto` line is the padding edge). Said in the pending record as a column's place is
    /// ([`COLUMN_X`](super::COLUMN_X)), here in both axes.
    fn keep_fixed_areas(&mut self, grid: &GridBlock<'s>, (child_base, child_count, result_base): (usize, usize, usize), (width, height): (f64, f64)) {
        for index in 0..child_count {
            let pending = self.ws.results[result_base + index];
            if pending == NONE || self.ws.records[pending as usize].flags & super::PENDING == 0 {
                continue;
            }
            let [(x, across), (y, down)] = self.absolute_area(grid, self.ws.children[child_base + index]);
            let record = &mut self.ws.records[pending as usize];
            (record.x, record.y) = (x - grid.padding.left, y - grid.padding.top);
            (record.width, record.height) =
                (width - grid.padding_box[0] + grid.padding.horizontal() + across, height - grid.padding_box[1] + grid.padding.vertical() + down);
            record.flags |= super::COLUMN_X;
        }
    }

    /// The area an absolute box whose containing block is the grid `grid` takes (CSS Grid 1 §9.1), whether a child of
    /// it or a descendant: per axis, where it starts in the grid's padding box and its size. Its lines resolve as an
    /// item's against the grid with its implicit tracks; an `auto` line, or one past the grid's lines, is the padding
    /// edge; a start line is where its track starts, an end line where the track before it ends.
    pub(super) fn absolute_area(&self, grid: &GridBlock<'s>, child: u32) -> [(f64, f64); 2] {
        let (frame, padding, padding_box) = (&grid.frame, grid.padding, grid.padding_box);
        let child_style = self.style(child);
        let names = parts(self.grid_text(child));
        let lines_of = child_style.grid;
        let mut area = [(0.0, padding_box[0]), (0.0, padding_box[1])];
        {
            let grid = lines_of;
            for (axis, (lines, line_names)) in [
                ((grid.column_start, grid.column_end), (names[7], names[8])),
                ((grid.row_start, grid.row_end), (names[5], names[6])),
            ]
            .into_iter()
            .enumerate()
            {
                let start = self.grid_end(frame, axis, lines.0, line_names.0, false);
                let end = self.grid_end(frame, axis, lines.1, line_names.1, true);
                let (a, b) = match (start, end) {
                    (End::Line(a), End::Line(b)) if a == b => (Some(a), Some(a + 1)),
                    (End::Line(a), End::Line(b)) => (Some(a.min(b)), Some(a.max(b))),
                    (End::Line(a), End::Span(count, false)) => (Some(a), Some(a + count)),
                    (End::Line(a), End::Span(count, true)) => (
                        Some(a),
                        Some(self.span_named(frame, axis, line_names.1, a, count, true)),
                    ),
                    (End::Span(count, false), End::Line(b)) => (Some(b - count), Some(b)),
                    (End::Span(count, true), End::Line(b)) => (
                        Some(self.span_named(frame, axis, line_names.0, b, count, false)),
                        Some(b),
                    ),
                    (End::Line(a), _) => (Some(a), None),
                    (_, End::Line(b)) => (None, Some(b)),
                    _ => (None, None),
                };
                let (leading, size) = (i64::from(frame.leading[axis]), i64::from(frame.size[axis]));
                let most = i64::from(strings::MAX_GRID_LINE);
                let line = |line: Option<i64>| {
                    line.map(|line| line.clamp(-most, most) + leading)
                        .filter(|line| (0..=size).contains(line))
                        .map(|line| line as i32)
                };
                let start_padding = if axis == 0 { padding.left } else { padding.top };
                let from = line(a).map_or(0.0, |line| {
                    start_padding + self.line_start(frame, axis, line)
                });
                let to = line(b).map_or(padding_box[axis], |line| {
                    start_padding + self.line_end(frame, axis, line)
                });
                area[axis] = (from, (to - from).max(0.0));
            }
        }
        // A grid that only keeps its absolute boxes because it is a frame root is not their containing block: at its
        // static position (both insets automatic), such a box is aligned in the grid's content box, not in the area
        // its lines name (as Blink: grid_layout_algorithm.cc `PlaceOutOfFlowItems` @158.0.8127.100, the area only
        // when the grid is the absolute container, else the border, scrollbar and padding offset and the content
        // size; WPT css-grid `abspos/grid-abspos-staticpos-align-self-vertWM-last-baseline-003`).
        let grid_style = self.style(frame.node);
        if grid_style.position == Position::Static
            && frame.node != self.root
            && !self.source.contains_positioned(self.source_of(frame.node))
        {
            let inset = child_style.inset;
            for (axis, (start, end), (before, after)) in [
                (0, (inset.left, inset.right), (padding.left, padding.right)),
                (1, (inset.top, inset.bottom), (padding.top, padding.bottom)),
            ] {
                if start.is_auto() && end.is_auto() {
                    area[axis] = (before, (padding_box[axis] - before - after).max(0.0));
                }
            }
        }
        area
    }

    /// Whether an item's width follows its rows' height: a ratio and a percentage height.
    fn width_follows_rows(&self, frame: &GridFrame<'s>) -> bool {
        let (items, count) = frame.items;
        self.ws.grid_items[items..items + count]
            .iter()
            .any(|entry| self.width_follows(frame, entry))
    }

    /// Whether an item's width follows its rows' height: a ratio and a percentage height, or a ratio stretched to its
    /// rows, its width and height automatic (Edge 158 transfers its rows' size to its columns).
    fn width_follows(&self, frame: &GridFrame<'s>, entry: &GridItem) -> bool {
        // An orthogonal item's block size (along the columns) follows the inline size its rows give it (Chromium's
        // `is_sizing_dependent_on_block_size`, set by `ContributionSizeForGridItem`).
        if self.orthogonal_item(entry) {
            return true;
        }
        let style = self.style(entry.node);
        if style.aspect_ratio.is_some() {
            return percent_of_height(&style) || self.stretched_ratio(frame, entry);
        }
        // A box whose block axis is this grid's inline one: its lines are as long as its rows are high, so its columns
        // are sized again once its rows are (Chromium's `ContributionSizeForGridItem`, `BlockContributionSize`: such
        // an item is `is_sizing_dependent_on_block_size`).
        if entry.subgrid == 0 && style.width.is_auto() && self.orthogonal(entry.node) {
            return true;
        }
        // Content whose width follows the item's height: a box with a ratio and a percentage height in an item whose
        // height its rows give (a percentage one, or stretched), once its rows are sized (CSS Grid 2 §12.1 step 3;
        // Edge 158, WPT css-grid `grid-items/grid-item-inline-contribution-002`: a 10 by 10 canvas `height: 100%` in
        // an item `height: 100%` of a 100 high row makes its column 100 wide).
        entry.subgrid == 0
            && self.carried_of(entry).is_none()
            && (self.uniform || self.frame_of(entry.node) == self.frame)
            && (percent_of_height(&style) || self.stretched_height(frame, entry))
            && self.content_follows_height(entry.node, 0)
    }

    /// An item without a ratio stretched to its rows: its height automatic, no automatic margin there, `align-self:
    /// stretch` or `normal`.
    fn stretched_height(&self, frame: &GridFrame<'s>, entry: &GridItem) -> bool {
        let style = self.style(entry.node);
        style.height.is_auto()
            && auto_count(&style.margin, false) == 0
            && match alignment(&self.style(frame.node), &style) {
                Align::Stretch => true,
                Align::Normal => !style.replaced,
                _ => false,
            }
    }

    /// An item of this grid's own whose writing mode is across the grid's: its block size is along the columns, so
    /// its column contribution is the block size it has at the inline size its rows give it (Chromium's
    /// `GridLayoutAlgorithm::ContributionSizeForGridItem`, `BlockContributionSize`).
    fn orthogonal_item(&self, entry: &GridItem) -> bool {
        !self.uniform
            && entry.subgrid == 0
            && entry.carried == NONE
            && !entry.empty
            && self.orthogonal(entry.node)
    }

    /// The size of the rows an item spans before they are sized, when each is one length (Chromium's
    /// `GridLayoutTrackCollection::CalculateSetSpanSize`: indefinite when it spans an indefinite set).
    fn definite_rows(&self, frame: &GridFrame<'s>, entry: &GridItem, gap: f64) -> Option<f64> {
        let runs = self.runs_of(frame, 1, entry);
        let mut size = 0.0;
        for track in &self.ws.grid_tracks[runs.0..runs.1] {
            match (track.template.min, track.template.max) {
                (Breadth::Length(min), Breadth::Length(max)) if min == max && !track.collapsed => {
                    size += max * track.tracks();
                }
                _ => return None,
            }
        }
        Some(size + self.gutters(runs, gap))
    }

    /// Whether a box's in-flow content has a width that follows the box's height: a child with a percentage height
    /// and a ratio (its own or a replaced box's), or a child with a percentage height whose content does, a few levels
    /// down at most.
    fn content_follows_height(&self, node: u32, depth: usize) -> bool {
        if depth > 3 || node & VARIANT != 0 || self.is_measured(node) {
            return false;
        }
        let source = self.source;
        let mut child = source.first_child(self.source_of(node));
        let mut budget = source.capacity();
        while let Some(index) = child {
            if budget == 0 {
                return false;
            }
            budget -= 1;
            let style = source.style(index);
            if style.display != Display::None
                && !matches!(style.position, Position::Absolute | Position::Fixed)
                && percent_of_height(style)
                && (style.aspect_ratio.is_some()
                    || source.is_replaced(index)
                    || self.content_follows_height(index, depth + 1))
            {
                return true;
            }
            child = source.next_sibling(index);
        }
        false
    }

    /// A ratio stretched to its rows: its width and height automatic, no automatic margin there, `align-self: stretch`.
    fn stretched_ratio(&self, frame: &GridFrame<'s>, entry: &GridItem) -> bool {
        let style = self.style(entry.node);
        let container = self
            .carried_of(entry)
            .map_or(frame.node, |carried| carried.container);
        style.aspect_ratio.is_some()
            && style.width.is_auto()
            && style.height.is_auto()
            && auto_count(&style.margin, false) == 0
            && match alignment(&self.style(container), &style) {
                Align::Stretch => true,
                Align::Normal => !style.replaced,
                _ => false,
            }
    }

    /// Give the items whose widths follow their rows' height that height, forgetting their column contributions;
    /// whether there is any.
    fn rows_known(
        &mut self,
        frame: &GridFrame<'s>,
        mut gaps: [f64; 2],
        height: Option<f64>,
        depth: usize,
    ) -> Result<bool, PassError> {
        if let Some(height) = height {
            let align = Distribute::from_content(self.style(frame.node).align_content);
            gaps[1] = self.distributed_gap(frame, 1, height, gaps[1], align);
        }
        let (items, count) = frame.items;
        let mut any = false;
        for item in items..items + count {
            let entry = self.ws.grid_items[item];
            if self.width_follows(frame, &entry) && self.give_known_rows(frame, item, gaps, depth)? {
                any = true;
            }
        }
        Ok(any)
    }

    /// `rows_known` for one item whose width follows its rows' height: gives it (or the subgrid it is carried in)
    /// that height, forgetting its column contributions; whether it did.
    fn give_known_rows(
        &mut self,
        frame: &GridFrame<'s>,
        item: usize,
        gaps: [f64; 2],
        depth: usize,
    ) -> Result<bool, PassError> {
        let entry = self.ws.grid_items[item];
        if entry.axes == 1 && self.carried_of(&entry).is_some() && self.orthogonal(entry.node) {
            // A subgrid's item in this grid's columns, its rows a subgrid's own: its area there, now that this grid's
            // rows give that subgrid its height (Chromium's `ComputeGridGeometry` sizes the columns again when a
            // subgrid's standalone tracks were not definite and an item's contribution depends on its block size).
            let height = self.carried_row_height(frame, item, gaps, depth)?;
            self.give_row_height(item, height);
            return Ok(true);
        }
        if let Some(carried) = self.carried_of(&entry).filter(|_| entry.axes & 1 != 0) {
            // A subgrid's item in this grid's columns and rows: its rows less its subgrids' edges, when they are fixed
            // (Edge 158 sizes its columns before its other rows).
            let runs = self.runs_of(frame, 1, &entry);
            let fixed = self.ws.grid_tracks[runs.0..runs.1].iter().all(|track| {
                matches!(track.template.min, Breadth::Length(_)) && matches!(track.template.max, Breadth::Length(_))
            });
            if entry.axes & 2 == 0 || !fixed {
                return Ok(false);
            }
            let ((before, after), (start, end)) = (carried.extra[1], carried.gutter[1]);
            let height = self.area_size(frame, entry, 1, gaps[1]) - before - after - start - end;
            self.give_row_height(item, height.max(0.0));
            return Ok(true);
        }
        if let Some(carried) = self.carried_of(&entry) {
            // A subgrid's item: its subgrid's width follows the rows it takes from this grid.
            let owner = frame.items.0 + carried.owner as usize;
            let subgrid = self.ws.grid_items[owner];
            if subgrid.subgrid & 2 == 0 || subgrid.axes & 1 == 0 {
                return Ok(false);
            }
            let height = self.area_size(frame, subgrid, 1, gaps[1]);
            self.give_row_height(owner, height);
            return Ok(true);
        }
        let height = self.area_size(frame, entry, 1, gaps[1]);
        self.give_row_height(item, height);
        Ok(true)
    }

    /// An item's (or subgrid's) height from its rows, its column contributions forgotten: they follow that height.
    fn give_row_height(&mut self, item: usize, height: f64) {
        let entry = &mut self.ws.grid_items[item];
        entry.row_height = height;
        entry.contributions[0] = [f64::NAN; 3];
    }

    /// The height of an item's area (less its subgrids' edges): its rows' in `frame`; a subgrid's item not in this
    /// grid's rows, its area's in its subgrid's own rows, sized in the height this grid's rows give that subgrid (its
    /// own, or its area's when it stretches there; else its content's).
    fn carried_row_height(
        &mut self,
        frame: &GridFrame<'s>,
        item: usize,
        gaps: [f64; 2],
        depth: usize,
    ) -> Result<f64, PassError> {
        if depth > MAX_FLEX_DEPTH {
            return Err(self.fail(frame.node, FlexError::DepthLimit));
        }
        let entry = self.ws.grid_items[item];
        let carried = match self.carried_of(&entry) {
            Some(carried) if entry.axes & 2 == 0 && carried.source != NONE => carried,
            carried => {
                let ((before, after), (start, end)) = carried
                    .map_or(((0.0, 0.0), (0.0, 0.0)), |carried| {
                        (carried.extra[1], carried.gutter[1])
                    });
                let area = self.area_size(frame, entry, 1, gaps[1]);
                return Ok((area - before - after - start - end).max(0.0));
            }
        };
        let owner = frame.items.0 + carried.owner as usize;
        let subgrid = self.ws.grid_items[owner];
        let area = self.item_width(frame, owner, gaps, depth)?;
        let style = self.style(subgrid.node);
        let margins = style.margin.resolve(Some(area));
        let extra_height = extra_of(&style, false, Some(area));
        let inner = (area
            - margins.horizontal()
            - extra_of(&style, true, Some(area))
            - scroll_gutter(&style))
        .max(0.0);
        // Its height: its own, or its area's in this grid's rows when it fills it.
        let rows = self.area_size(frame, subgrid, 1, gaps[1]);
        let outer = match dimension(style.height, Some(rows), extra_height, &style) {
            Some(height) => Some(height),
            None if subgrid.subgrid & 2 != 0 || self.stretched_height(frame, &subgrid) => {
                Some((rows - margins.vertical()).max(0.0))
            }
            None => None,
        };
        let inner_height = outer.map(|outer| {
            (clamp_dimension(outer, &style, false, Some(rows), extra_height) - extra_height).max(0.0)
        });
        let mark = self.enter_subgrid(frame, owner, gaps, [true, true], Some(area))?;
        let own = self.grid_gaps(subgrid.node, &style, Some(inner), inner_height);
        let (child_base, child_count) = self.push_children(subgrid.node)?;
        let limits = self.grid_limits(&style, Some(area), Some(rows), 0.0, 0.0);
        // Across this grid, its columns are along this grid's rows: the item's height here is its area's width there.
        let turned = !self.uniform && self.orthogonal(subgrid.node);
        let (own, limits, sizes) = if turned {
            ([own[1], own[0]], [limits[1], limits[0]], [inner_height, Some(inner)])
        } else {
            (own, limits, [Some(inner), inner_height])
        };
        // The subgrid in its own writing mode and direction (its rows along this grid's).
        let outer = self.frame;
        if !self.uniform {
            self.frame = self.frame_of(subgrid.node);
        }
        let sub = match self.grid_frame(
            subgrid.node,
            (child_base, child_count),
            sizes,
            limits,
            own,
        ) {
            Ok(sub) => sub,
            Err(error) => {
                self.frame = outer;
                return Err(error);
            }
        };
        let space = |axis: usize| sizes[axis].map_or(Space::MaxContent, Space::Definite);
        let height = self
            .size_axis(&sub, 0, space(0), own, sizes[0], depth + 1)
            .and_then(|()| if turned { Ok(()) } else { self.size_axis(&sub, 1, space(1), own, sizes[1], depth + 1) })
            .and_then(|()| {
                let source = sub.items.0 + carried.source as usize;
                if source < sub.items.0 + sub.items.1 && turned {
                    self.item_width(&sub, source, own, depth + 1)
                } else if source < sub.items.0 + sub.items.1 {
                    self.carried_row_height(&sub, source, own, depth + 1)
                } else {
                    Ok(0.0)
                }
            });
        self.frame = outer;
        self.end_grid_frame(&sub);
        self.ws.children.truncate(child_base);
        self.leave_subgrid(mark);
        height
    }

    /// Forget every item's row contributions and baseline (their widths changed).
    fn forget_rows(&mut self, frame: &GridFrame<'s>) {
        let (items, count) = frame.items;
        for entry in &mut self.ws.grid_items[items..items + count] {
            entry.contributions[1] = [f64::NAN; 3];
            entry.total[1] = f64::NAN;
            entry.delta[1] = f64::NAN;
            entry.shim[1] = 0.0;
            entry.clamp[1] = (f64::NAN, 0.0);
        }
        for index in items..items + count {
            let entry = self.ws.grid_items[index];
            if entry.carried != NONE && !entry.empty {
                self.ws.grid_carried[entry.carried as usize].width = f64::NAN;
            }
        }
    }

    /// How an item takes part in baseline alignment in an axis, when its self-alignment there is `baseline` or `last
    /// baseline` (CSS Box Alignment 3 §9.3; Chromium's `GridItemData`, `DetermineBaselineWritingMode` and
    /// `DetermineBaselineGroup` of `baseline_utils.h`): its bits and whether its group is the one at its last track's
    /// end, then the baseline's writing mode. Its baseline is its own where that mode is its own writing mode: in
    /// the rows for an item parallel to the grid, in the columns for an orthogonal one. Elsewhere it is synthesized
    /// in the grid's writing mode (rows), or in the mode orthogonal to the item's (columns; `vertical-lr` for a
    /// horizontal item in a left-to-right grid, `vertical-rl` in a right-to-left one). A first baseline's group is
    /// at the start when that mode is the grid's (rows), or when it runs with the grid's direction (columns);
    /// a last baseline's is the other one. None for an item with an automatic margin there (it wins), a subgrid in
    /// its subgridded axis, and a subgrid's item outside the axes it is carried in.
    fn baseline_group(
        &self,
        frame: &GridFrame<'s>,
        entry: &GridItem,
        axis: usize,
    ) -> Option<(u8, bool, WritingMode)> {
        if entry.empty || entry.subgrid & (1 << axis) != 0 {
            return None;
        }
        let carried = self.carried_of(entry);
        if carried.is_some() && entry.axes & (1 << axis) == 0 {
            return None;
        }
        let style = self.style(entry.node);
        let container = self.style(carried.map_or(frame.node, |carried| carried.container));
        // In its own grid's axes, across this one's in a turned subgrid.
        let turned = carried.is_some_and(|carried| !self.uniform && self.orthogonal(carried.container));
        let last = aligned_to_last_baseline(&container, &style, axis ^ usize::from(turned))?;
        if auto_count(&style.margin, axis == 0) > 0 {
            return None;
        }
        let (mut bits, start, mode) = self.baseline_mode(frame.node, entry.node, axis == 1, last);
        // A synthesized one is of its own grid's kind here too: alone, it does not move.
        if let Some(carried) = carried.filter(|_| turned) {
            let strut = self.measurer.as_deref().and_then(|m| m.strut(NodeId(self.source_of(carried.container))));
            let sideways = strut.is_some_and(|strut| strut.sideways);
            let vertical = self.frame_of(carried.container).is_vertical() && !sideways;
            bits = if vertical { bits | BASE_CENTRAL } else { bits & !BASE_CENTRAL };
        }
        Some((bits, start == last, mode))
    }

    /// The writing mode the baseline of `node`, an item of the flex or grid container `container`, is read in along
    /// the axis the container's lines stack in (`block`) or the other one, with its `BASE_*` bits and whether that mode
    /// starts the axis where the container does (Chromium's `DetermineBaselineWritingMode` and `DetermineBaselineGroup`).
    pub(super) fn baseline_mode(
        &self,
        container: u32,
        node: u32,
        block: bool,
        last: bool,
    ) -> (u8, bool, WritingMode) {
        let grid = self.frame;
        let own = if self.uniform { grid } else { self.frame_of(node) };
        let parallel = grid.is_vertical() == own.is_vertical();
        let mode = match (block, parallel) {
            (true, true) | (false, false) => own.mode,
            (true, false) => grid.mode,
            (false, true) if own.mode != WritingMode::HorizontalTb => WritingMode::HorizontalTb,
            (false, true) if grid.rtl => WritingMode::VerticalRl,
            (false, true) => WritingMode::VerticalLr,
        };
        let start = if block {
            mode == grid.mode
        } else {
            matches!(mode, WritingMode::VerticalRl | WritingMode::SidewaysRl) == grid.rtl
        };
        let mut bits = 0;
        if last {
            bits |= BASE_LAST;
        }
        if mode == own.mode {
            bits |= BASE_OWN;
        }
        if mode == WritingMode::VerticalLr {
            bits |= BASE_FLIPPED;
        }
        if self.synthesized_part(container) == 0.5 {
            bits |= BASE_CENTRAL;
        }
        (bits, start, mode)
    }

    /// A baseline synthesized from a box `size` long in the baseline's block axis, as far from the edge its
    /// alignment measures from (the block start for a first baseline, the block end for a last one): the
    /// alphabetic one, at the block end, or at the block start where lines are flipped; the central one, its middle, in a
    /// vertical grid (Chromium's `LogicalBoxFragment::SynthesizedBaseline`).
    fn synthesized_baseline(bits: u8, size: f64) -> f64 {
        if bits & BASE_CENTRAL != 0 {
            size / 2.0
        } else if (bits & BASE_FLIPPED != 0) == (bits & BASE_LAST != 0) {
            size
        } else {
            0.0
        }
    }

    /// A laid out item's baseline in an axis, from its border box's edge on the side its alignment measures from,
    /// and whether it had to be synthesized (it has no first baseline in the baseline's writing mode; Chromium's
    /// `GetLogicalBaseline`). `turned`: its own baselines when its writing mode is not the grid's (`Pass::turned`).
    pub(super) fn baseline_value(
        &self,
        node: u32,
        bits: u8,
        block: bool,
        record: &BoxRecord,
        turned: [f64; 2],
    ) -> (f64, bool) {
        let size = if block {
            record.height
        } else {
            record.width
        };
        let (mut first, mut last) = (None, None);
        if bits & BASE_OWN != 0 {
            let style = self.style(node);
            let grid = self.frame;
            let own = if self.uniform { grid } else { self.frame_of(node) };
            if own.mode == grid.mode {
                first = record.first_baseline();
                last = self.ws.last_baseline(record);
            } else {
                first = (!turned[0].is_nan()).then_some(turned[0]);
                last = (!turned[1].is_nan()).then_some(turned[1]);
            }
            // A scroll container's baselines stay in its box (Chromium's `LogicalBoxFragment::FirstBaseline`).
            if scroll_container(&style) {
                first = first.map(|first| first.clamp(0.0, size.max(0.0)));
                last = last.map(|last| last.clamp(0.0, size.max(0.0)));
            }
        }
        let value = if bits & BASE_LAST != 0 {
            last.map_or_else(|| Self::synthesized_baseline(bits, size), |last| size - last)
        } else {
            first.unwrap_or_else(|| Self::synthesized_baseline(bits, size))
        };
        (value, first.is_none())
    }

    /// Whether an item whose baseline is synthesized cannot take part in baseline alignment in an axis: it spans an
    /// intrinsic or flexible track there and its size, minimum or maximum in that axis is a percentage, so it
    /// depends on the track its baseline would size (CSS Grid 2 §10.6; Chromium's
    /// `GridItemData::SetAlignmentFallback`). It then goes to its group's edge.
    fn baseline_cycle(&self, frame: &GridFrame<'s>, entry: &GridItem, axis: usize) -> bool {
        let style = self.style(entry.node);
        let sizes = if axis == 0 {
            [style.width, style.min_width, style.max_width]
        } else {
            [style.height, style.min_height, style.max_height]
        };
        if !sizes.iter().any(|size| size.has_percent()) {
            return false;
        }
        let runs = self.runs_of(frame, axis, entry);
        self.ws.grid_tracks[runs.0..runs.1].iter().any(|track| {
            track.flex().is_some()
                || track.intrinsic_max()
                || matches!(track.min, Breadth::Auto | Breadth::MinContent | Breadth::MaxContent)
        })
    }

    /// Baseline alignment in an axis (CSS Box Alignment 3 §9.3, CSS Grid 1 §10.6 and §11.5 step 1; Chromium's
    /// `GridLayoutAlgorithm::ComputeGridItemBaselines`, `StoreItemBaseline` and `ComputeBaselineOffset`): the items
    /// whose self-alignment there is a baseline share one per group, the group at their first track's start or the
    /// one at their last track's end, the largest distance among them from their margin edge on that side to their
    /// baseline; each one's shim is how far that is past its own. Before the axis's tracks are sized (`placed`
    /// false) the items are measured as their contributions are: in the rows at their columns' width; in the
    /// columns, an orthogonal item with no room given, a parallel one (its baseline synthesized from its width)
    /// only when its width needs no track (the others take the shared baseline in their contributions,
    /// `baseline_shim`). Once both are sized, every item is laid out in its area.
    fn baselines(
        &mut self,
        frame: &GridFrame<'s>,
        axis: usize,
        gaps: [f64; 2],
        depth: usize,
        placed: bool,
    ) -> Result<(), PassError> {
        let (items, count) = frame.items;
        let (ranges, range_count) = frame.range_axis(axis);
        let mut any = false;
        for item in items..items + count {
            let entry = self.ws.grid_items[item];
            let Some((bits, minor, mode)) = self.baseline_group(frame, &entry, axis) else {
                continue;
            };
            if !any {
                for range in &mut self.ws.grid_ranges[ranges..ranges + range_count] {
                    range.major = f64::NAN;
                    range.minor = f64::NAN;
                }
            }
            any = true;
            {
                let slot = &mut self.ws.grid_items[item];
                slot.group[axis] = if minor { 2 } else { 1 };
                slot.bits[axis] = bits;
                slot.total[axis] = f64::NAN;
                slot.delta[axis] = f64::NAN;
                slot.shim[axis] = 0.0;
            }
            let entry = self.ws.grid_items[item];
            let style = self.style(entry.node);
            let carried = self.carried_of(&entry);
            // Its size and baseline in the axis.
            self.turned = [f64::NAN; 2];
            let (basis, measured) = if placed && carried.is_none() {
                let (_, width) = self.area(frame, entry, 0);
                let (_, height) = self.area(frame, entry, 1);
                let record = self.item_record(frame, item, width, Some(height), depth)?;
                (Some(width), Some(record))
            } else if axis == 1 {
                let width = self.item_width(frame, item, gaps, depth)?;
                let record = self.item_record(frame, item, width, None, depth)?;
                (Some(width), Some(record))
            } else if bits & BASE_OWN != 0 {
                // Orthogonal, its lines as long as its rows are high once they are known (as its contribution).
                let height = (!entry.row_height.is_nan()).then_some(entry.row_height);
                let record = self.compute(
                    entry.node,
                    depth + 1,
                    None,
                    height,
                    None,
                    None,
                    None,
                    None,
                    false,
                    false,
                )?;
                (None, Some(record))
            } else {
                (None, None)
            };
            let turned = self.turned;
            let margins = style.margin.resolve(basis);
            // The margin on its baseline's side, in the baseline's writing mode, and its subgrids' edges and gutters on
            // its group's side.
            let sides = frame::reframe(margins, self.frame, frame::Frame { mode, rtl: false });
            let margin = if bits & BASE_LAST != 0 {
                sides.bottom
            } else {
                sides.top
            };
            let extra = carried.map_or(0.0, |carried| {
                if minor {
                    carried.extra[axis].1 + carried.gutter[axis].1
                } else {
                    carried.extra[axis].0 + carried.gutter[axis].0
                }
            });
            self.ws.grid_items[item].lead[axis] = extra + margin;
            let (value, synthesized) = match measured {
                Some(record) => {
                    let record = self.ws.records[record as usize];
                    self.baseline_value(entry.node, bits, axis == 1, &record, turned)
                }
                None => {
                    // A width that needs no track: a length, or its content's (an automatic one, which no baseline
                    // alignment stretches, fits its content with no room given: max-content). A percentage has none yet.
                    let kind = match style.width {
                        Length::MinContent => 1,
                        width if width.has_percent() => continue,
                        _ => 2,
                    };
                    let outer = self.raw_contribution(frame, item, 0, kind, gaps, depth)?;
                    let size = (outer - margins.horizontal()).max(0.0);
                    (Self::synthesized_baseline(bits, size), true)
                }
            };
            if synthesized && self.baseline_cycle(frame, &entry, axis) {
                // Out of the alignment: at its group's edge.
                self.ws.grid_items[item].bits[axis] |= BASE_FALLBACK;
                continue;
            }
            let total = extra + margin + value;
            let slot = &mut self.ws.grid_items[item];
            slot.total[axis] = total;
            // Until it is shared: its own.
            slot.delta[axis] = value;
            let (start, end) = entry.spans[axis];
            let range = if minor {
                end.checked_sub(1).map(|end| end as usize)
            } else {
                Some(start as usize)
            };
            if let Some(range) = range.filter(|range| *range < range_count) {
                let range = &mut self.ws.grid_ranges[ranges + range];
                let shared = if minor {
                    &mut range.minor
                } else {
                    &mut range.major
                };
                *shared = if shared.is_nan() {
                    total
                } else {
                    shared.max(total)
                };
            }
        }
        if !any {
            return Ok(());
        }
        for item in items..items + count {
            let entry = self.ws.grid_items[item];
            if entry.group[axis] == 0 || entry.total[axis].is_nan() {
                continue;
            }
            let shared = self.shared_baseline(frame, &entry, axis);
            if shared.is_nan() {
                self.ws.grid_items[item].delta[axis] = f64::NAN;
                continue;
            }
            let slot = &mut self.ws.grid_items[item];
            // `delta` held its own baseline from its border box's edge.
            slot.delta[axis] = shared - slot.delta[axis];
            slot.shim[axis] = shared - entry.total[axis];
        }
        Ok(())
    }

    /// The baseline an item's group shares in an axis, from its area's edge on the group's side (NaN for none): its
    /// range's, and in a subgrid's subgridded rows its parent's there.
    fn shared_baseline(&self, frame: &GridFrame<'s>, entry: &GridItem, axis: usize) -> f64 {
        let (ranges, range_count) = frame.range_axis(axis);
        let minor = entry.group[axis] == 2;
        let (start, end) = entry.spans[axis];
        let range = if minor {
            end.checked_sub(1).map(|end| end as usize)
        } else {
            Some(start as usize)
        };
        let shared = range
            .filter(|range| *range < range_count)
            .map_or(f64::NAN, |range| {
                let range = &self.ws.grid_ranges[ranges + range];
                if minor { range.minor } else { range.major }
            });
        // A subgrid's track shares its parent's baseline there.
        let (lines, line_count) = frame.subgrid_lines[axis];
        let row = if minor {
            i64::from(entry.lines[axis].1) - 1
        } else {
            i64::from(entry.lines[axis].0)
        };
        if line_count == 0 || row < 0 || row >= i64::from(line_count) {
            return shared;
        }
        let line = self.ws.grid_subgrid_lines[lines as usize + row as usize];
        let parent = if minor { line.last } else { line.first };
        if parent.is_nan() {
            shared
        } else if shared.is_nan() {
            parent
        } else {
            shared.max(parent)
        }
    }

    /// What baseline alignment adds to an item's contribution `outer` (margin box) in an axis (Chromium's
    /// `CalculateBaselineShim` in `GridLayoutAlgorithm::ContributionSizeForGridItem`): for an item laid out to be
    /// measured, how far the shared baseline is past its own; for one whose baseline is synthesized from the size
    /// it contributes (its inline size is in that axis), how far the shared baseline is past that size's.
    fn baseline_shim(&self, frame: &GridFrame<'s>, entry: &GridItem, axis: usize, outer: f64) -> f64 {
        let bits = entry.bits[axis];
        if entry.group[axis] == 0 || bits & BASE_FALLBACK != 0 {
            return 0.0;
        }
        if bits & BASE_OWN != 0 || entry.empty {
            return entry.shim[axis];
        }
        let shared = self.shared_baseline(frame, entry, axis);
        if shared.is_nan() {
            return 0.0;
        }
        let style = self.style(entry.node);
        let reference = (axis == 1).then(|| self.area_size(frame, *entry, 0, 0.0));
        let margins = style.margin.resolve(reference);
        let size = if axis == 0 {
            outer - margins.horizontal()
        } else {
            outer - margins.vertical()
        };
        shared - Self::synthesized_baseline(bits, size.max(0.0)) - entry.lead[axis]
    }

    // ───────────────────────────── alignment and the items ─────────────────────────────

    /// Place an axis's tracks in `space` (§10.5): `justify-content` or `align-content` distributes what they leave.
    /// The gap between an axis's tracks once `alignment` spreads them in `space` (`align_tracks`'s step): `gap`
    /// and a distribution's share of the free space.
    fn distributed_gap(&self, frame: &GridFrame<'s>, axis: usize, space: f64, gap: f64, alignment: Distribute) -> f64 {
        let (_, line_count) = frame.subgrid_lines[axis];
        let (ranges, range_count) = frame.range_axis(axis);
        if line_count as usize == range_count && range_count > 0 {
            return gap;
        }
        let free = space - self.axis_size(frame, axis, gap);
        let live: u64 = self.ws.grid_ranges[ranges..ranges + range_count]
            .iter()
            .filter(|range| !range.collapsed)
            .map(|range| u64::from(range.tracks))
            .sum();
        gap + distribution(alignment, free, live as usize).1.share()
    }

    fn align_tracks(
        &mut self,
        frame: &GridFrame<'s>,
        axis: usize,
        space: f64,
        gap: f64,
        alignment: Distribute,
        safe: bool,
    ) {
        let (first, _) = frame.axis(axis);
        let (ranges, range_count) = frame.range_axis(axis);
        // A subgridded axis: where its parent's tracks are.
        let (lines, line_count) = frame.subgrid_lines[axis];
        if line_count as usize == range_count && range_count > 0 {
            for offset in 0..range_count {
                let SubgridLine { low, high, .. } =
                    self.ws.grid_subgrid_lines[lines as usize + offset];
                let range = &mut self.ws.grid_ranges[ranges + offset];
                range.position = low;
                range.end = high;
                range.step = gap;
            }
            return;
        }
        // `safe` content alignment: tracks that overflow start where the content box does (Chromium 158,
        // grid_track_sizing_algorithm.cc `ComputeFirstSetGeometry`: the free space clamped to zero).
        let free = space - self.axis_size(frame, axis, gap);
        let free = if safe { free.max(0.0) } else { free };
        let live: u64 = self.ws.grid_ranges[ranges..ranges + range_count]
            .iter()
            .filter(|range| !range.collapsed)
            .map(|range| u64::from(range.tracks))
            .sum();
        let (start, between) = distribution(alignment, free, live as usize);
        let between = between.share();
        let step = gap + between;
        let mut position = start;
        let mut started = false;
        for index in ranges..ranges + range_count {
            let range = self.ws.grid_ranges[index];
            let runs = first + range.first as usize;
            let sizes: f64 = self.ws.grid_tracks[runs..runs + range.runs as usize]
                .iter()
                .map(|track| track.base * track.tracks())
                .sum();
            let range = &mut self.ws.grid_ranges[index];
            range.step = step;
            if range.collapsed {
                range.position = position;
                range.end = position;
                continue;
            }
            if started {
                position += step;
            }
            started = true;
            range.position = position;
            position += sizes + f64::from(range.tracks - 1) * step;
            range.end = position;
        }
        // A collapsed track's lines start what follows where the next track starts, past the gutter, and end what comes
        // before where the previous one ends (as Chromium).
        let mut next = position;
        for range in self.ws.grid_ranges[ranges..ranges + range_count]
            .iter_mut()
            .rev()
        {
            if range.collapsed {
                range.position = next;
            } else {
                next = range.position;
            }
        }
    }

    /// Each track of an axis once they are placed, where it starts and ends in the content box, as long as `take` goes on.
    pub(super) fn each_track(&self, frame: &GridFrame<'s>, axis: usize, mut take: impl FnMut(f64, f64) -> bool) {
        let ((ranges, range_count), (first, _)) = (frame.range_axis(axis), frame.axis(axis));
        for range in &self.ws.grid_ranges[ranges..ranges + range_count] {
            let sizes = &self.ws.grid_tracks[first + range.first as usize..][..range.runs as usize];
            let mut at = range.position;
            for track in 0..range.tracks {
                // (A subgrid's are its parent's: one each, as its range says.)
                let end = match sizes {
                    _ if range.collapsed => at,
                    _ if range.tracks == 1 => range.end,
                    _ => at + sizes[(track % range.period) as usize].base,
                };
                if !take(at, end) {
                    return;
                }
                at = if range.collapsed { end } else { end + range.step };
            }
        }
    }

    /// The lines of each axis the items of a grid are between, its own alone.
    pub(super) fn item_lines(&self, frame: &GridFrame<'s>) -> impl Iterator<Item = [[u32; 2]; 2]> + '_ {
        let of = |(start, end): (i32, i32)| [start.max(0) as u32, end.max(0) as u32];
        self.ws.grid_items[frame.items.0..frame.items.0 + frame.items.1].iter().filter(|entry| entry.carried == NONE).map(move |entry| entry.lines.map(of))
    }

    /// An item's area in an axis once its tracks are placed: its start in the content box and its size.
    fn area(&self, frame: &GridFrame<'s>, entry: GridItem, axis: usize) -> (f64, f64) {
        let (ranges, _) = frame.range_axis(axis);
        let (start, end) = entry.spans[axis];
        let from = self.ws.grid_ranges[ranges + start as usize];
        let to = self.ws.grid_ranges[ranges + end as usize - 1];
        (from.position, to.end - from.position)
    }

    /// Lay an item out for an area `width` wide (and `height` high once rows are sized): stretched when its
    /// self-alignment stretches and its size is automatic, else at fit-content in the area's width.
    fn item_record(
        &mut self,
        frame: &GridFrame<'s>,
        item: usize,
        width: f64,
        height: Option<f64>,
        depth: usize,
    ) -> Result<u32, PassError> {
        let mark =
            self.enter_subgrid(frame, item, [0.0; 2], [true, height.is_some()], Some(width))?;
        let container = self
            .carried_of(&self.ws.grid_items[item])
            .map_or(frame.node, |carried| carried.container);
        let automatic = height.and_then(|_| self.ratio_minimum(frame, item, width));
        let record = self.item_record_in(container, item, width, height, automatic, depth);
        self.leave_subgrid(mark);
        record
    }

    /// Whether an item with a ratio has an automatic minimum width its stretched height gives (CSS Grid 1 §6.6: an
    /// automatic `min-width`, not a scroll container, an automatic width, spanning a column with an automatic
    /// minimum and no flexible one when it spans several), and what bounds it: its area `width` when every column it
    /// spans has a fixed maximum, else nothing (infinity).
    fn ratio_minimum(&self, frame: &GridFrame<'s>, item: usize, width: f64) -> Option<f64> {
        let entry = self.ws.grid_items[item];
        let style = self.style(entry.node);
        if style.aspect_ratio.is_none()
            || entry.subgrid != 0
            || !style.width.is_auto()
            || !style.min_width.is_auto()
            || scrolls_along(&style, true)
        {
            return None;
        }
        let runs = self.runs_of(frame, 0, &entry);
        let tracks = &self.ws.grid_tracks[runs.0..runs.1];
        let lines = entry.lines[0];
        if !tracks.iter().any(|track| track.min == Breadth::Auto)
            || (lines.1 - lines.0 > 1 && tracks.iter().any(|track| track.flex().is_some()))
        {
            return None;
        }
        let fixed = tracks.iter().all(|track| matches!(track.max, Breadth::Length(_)));
        Some(if fixed { width } else { f64::INFINITY })
    }

    /// `automatic`: what bounds the automatic minimum width the item's stretched height gives through its ratio, when it
    /// has one (`ratio_minimum`).
    fn item_record_in(
        &mut self,
        container: u32,
        item: usize,
        width: f64,
        height: Option<f64>,
        automatic: Option<f64>,
        depth: usize,
    ) -> Result<u32, PassError> {
        let entry = self.ws.grid_items[item];
        let container = self.style(container);
        let style = self.style(entry.node);
        let margins = style.margin.resolve(Some(width));
        let available = (width - margins.horizontal()).max(0.0);
        let justify = justification(&container, &style);
        // `normal` stretches a box's height unless it has a ratio, and its width unless it is replaced or its width comes
        // from its height through its ratio (a height of its own, a percentage once the rows are sized, or a stretched
        // one); `stretch` any (CSS Box Alignment 3 §6.1, as Edge 158: a 1/1 box in a 50 wide column and a 100 high row is
        // 50 × 50, with `align-self: stretch` 100 × 100, 100 high in a 984 wide column 100 × 100, 100% high in an
        // automatic row as wide as its column).
        let ratio = style.aspect_ratio.is_some();
        let replaced = style.replaced;
        let align = alignment(&container, &style);
        let stretch_height = height.is_some() && stretches_height(&entry, &style, align);
        // A subgrid fills its area in its subgridded axes (CSS Grid 2 §9).
        let stretch_width = entry.subgrid & 1 != 0
            || style.width.is_auto()
                && auto_count(&style.margin, true) == 0
                && match justify.value {
                    Justify::Stretch => true,
                    Justify::Auto | Justify::Normal => {
                        !replaced && !(ratio && (stretch_height || has_own_height(&style, height.is_some())))
                    }
                    _ => false,
                };
        let forced_width = if stretch_width {
            Some(available)
        } else if style.width.is_auto() && ratio && stretch_height {
            // Its width from its stretched height, through its ratio.
            None
        } else if style.width.is_auto() {
            let max = self.intrinsic(entry.node, depth + 1, true, false, Some(width), height)?;
            let min = self.intrinsic(entry.node, depth + 1, true, true, Some(width), height)?;
            Some(max.min(available.max(min)))
        } else {
            None
        };
        // A ratio whose height stretches (`normal` or `stretch`): at least the width that height gives through the
        // ratio, its automatic minimum, within its maximum width and an area of fixed columns (Edge 158: `aspect-ratio:
        // 2` in a 100 wide `auto` column and a 300 high row is 600 x 300 whatever its `justify-self`, 50 x 25 with
        // `max-width: 50px`, 150 x 75 with `min-width: 150px`; a 1/1 box in a `50px` column 100 high 50 x 50, in a
        // `1fr` one 100 x 100; Taffy `xgrid_aspect_ratio_fill_child_min_width`).
        let forced_width = match (forced_width, automatic, height, style.aspect_ratio) {
            (Some(laid), Some(bound), Some(area), Some(ratio))
                if style.height.is_auto()
                    && auto_count(&style.margin, false) == 0
                    && matches!(align, Align::Normal | Align::Stretch) =>
            {
                let from = extra_of(&style, false, Some(width));
                let to = extra_of(&style, true, Some(width));
                let stretched = clamp_dimension(
                    (area - margins.vertical()).max(0.0),
                    &style,
                    false,
                    Some(area),
                    from,
                );
                let maximum = dimension(style.max_width, Some(width), to, &style).unwrap_or(f64::INFINITY);
                let minimum = transfer(stretched, from, to, ratio, false, style.ratio_box())
                    .min(maximum)
                    .min((bound - margins.horizontal()).max(0.0));
                Some(laid.max(minimum))
            }
            (forced_width, ..) => forced_width,
        };
        let forced_height = match height {
            Some(height) if stretch_height => Some((height - margins.vertical()).max(0.0)),
            _ => None,
        };
        self.compute(
            entry.node,
            depth + 1,
            Some(width),
            height,
            forced_width,
            forced_height,
            Some(available),
            None,
            false,
            false,
        )
    }

    /// Where an item laid out in its area goes in it: auto margins take the free room, else its `justify-self` and
    /// `align-self` (start, end, center; stretched items already fill their area).
    fn self_alignment(
        &self,
        container: &Style,
        style: &Style,
        (width, height): (f64, f64),
        laid: &BoxRecord,
        margins: Edges,
    ) -> (f64, f64) {
        let free_x = width - laid.width - margins.horizontal();
        let free_y = height - laid.height - margins.vertical();
        let by_margins =
            |start: Length, end: Length, free: f64| match (start.is_auto(), end.is_auto()) {
                (true, true) => Some(super::unit_div(free.max(0.0), 2)),
                (true, false) => Some(free.max(0.0)),
                (false, true) => Some(0.0),
                (false, false) => None,
            };
        let dx = by_margins(style.margin.left, style.margin.right, free_x).unwrap_or_else(|| {
            let justify = justification(container, style);
            // An absolute box shares no baseline: `last baseline` falls back to the end (as Edge 158, past the start
            // too), `baseline` to the start.
            let offset = match justify.value {
                Justify::End | Justify::LastBaseline => free_x,
                Justify::Center => super::unit_div(free_x, 2),
                _ => 0.0,
            };
            if justify.safe && free_x < 0.0 {
                0.0
            } else {
                offset
            }
        });
        // `safe`: an item too big for its area starts at its start (Chromium 158, layout_utils.cc `AlignmentOffset`).
        let dy = by_margins(style.margin.top, style.margin.bottom, free_y).unwrap_or_else(|| {
            if free_y < 0.0 && safely_aligned(container, style) {
                return 0.0;
            }
            match alignment(container, style) {
                Align::FlexEnd => free_y,
                Align::Center => super::unit_div(free_y, 2),
                _ => 0.0,
            }
        });
        (dx, dy)
    }
}

/// A track's percentage of `basis` in Chromium's layout unit, the percentage taken in floats as `MinimumValueForLength`
/// takes it, as a box's (Edge 158 makes a `20%` column of 322 64.390625 wide, Taffy
/// `grid_span_13_most_non_flex_with_minmax_indefinite`).
/// A subgrid item's span in each axis of its parent it subgrids, 0 in the others.
fn subgridded_spans(entry: &GridItem) -> [u32; 2] {
    let mut span = [0u32; 2];
    for (axis, span) in span.iter_mut().enumerate() {
        if entry.subgrid & (1 << axis) != 0 {
            let (start, end) = entry.lines[axis];
            *span = (end - start) as u32;
        }
    }
    span
}

/// A subgrid's track lines in an axis against its parent grid's (`content` long): its first track is the parent's
/// last one of its span, each from its far end.
fn flip_subgrid_lines(lines: &mut [SubgridLine], content: f64) {
    lines.reverse();
    for track in lines {
        *track = SubgridLine {
            low: content - track.high,
            high: content - track.low,
            first: track.last,
            last: track.first,
        };
    }
}

/// A subgrid's own areas end at its last line in its subgridded axes (`subgrid`: its span in each, 0 for an axis it
/// does not subgrid; Chromium 158 `grid_line_resolver.cc`, `ClampSubgridAreas`).
fn clamp_subgrid_areas(areas: &mut [GridArea], subgrid: [u32; 2]) {
    for area in areas {
        for axis in 0..2 {
            if subgrid[axis] > 0 && area.axes & (1 << axis) != 0 {
                let (start, end) = area.lines[axis];
                area.lines[axis] = (start.min(subgrid[axis]), end.min(subgrid[axis]));
            }
        }
    }
}

/// A grid's explicit tracks in an axis: a subgrid's span there (`subgrid`, 0 when it does not subgrid it), else its
/// template's tracks or its template areas', the more.
fn explicit_tracks(subgrid: u32, template: u32, areas: u32) -> u32 {
    if subgrid > 0 { subgrid } else { template.max(areas) }
}

/// A subgrid's items stay in its explicit grid in its subgridded axes (CSS Grid 2 §9.2; `subgrid`: its span in each,
/// 0 for an axis it does not subgrid): their lines clamped into it once all are placed.
fn clamp_items_to_subgrid(items: &mut [GridItem], subgrid: [u32; 2]) {
    for (axis, &span) in subgrid.iter().enumerate() {
        let span = span as i32;
        if span > 0 {
            for entry in &mut *items {
                let (start, end) = entry.lines[axis];
                let start = start.clamp(0, span - 1);
                entry.lines[axis] = (start, end.clamp(start + 1, span));
            }
        }
    }
}

/// An item's `lines` in a subgrid's subgridded axes (`subgrid`: its span in each, 0 for an axis it does not subgrid),
/// before any item is placed automatically: its explicit grid holds them (CSS Grid 2 §9.2), a definite area clamped
/// into it, an `automatic` span no longer than it. In the axis the items flow along (`major`), a definite area stays
/// where its lines put it: an item locked to a line outside the subgrid takes the first place of that line, and is
/// clamped once all are placed (Chromium's `GridPlacement::RunAutoPlacementAlgorithm` clamps after its steps 1 and
/// 2; Edge 158, WPT css-grid `subgrid/parent-repeat-auto-fit-002`: five items on five lines past a subgrid's last row
/// all end in its last row's first column).
fn hold_in_subgrid(lines: &mut [(i32, i32); 2], automatic: [bool; 2], subgrid: [u32; 2], major: usize) {
    for (axis, (lines, automatic)) in lines.iter_mut().zip(automatic).enumerate() {
        let span = subgrid[axis] as i32;
        if span == 0 {
            continue;
        }
        let (start, end) = *lines;
        *lines = if automatic {
            (start, start + (end - start).min(span))
        } else if axis == major {
            (start, end)
        } else {
            let start = start.clamp(0, span - 1);
            (start, end.clamp(start + 1, span))
        };
    }
}

/// The next share of `fraction` (an `fr`'s size) for a track of flex `factor` standing for `tracks` tracks, and what
/// it leaves over: (size, leftover), or none for a track that keeps its base size `base`. In 64ths, in floats, as
/// Chromium carries it: `LayoutUnit::FromRawValue(fr_share + kFloatEpsilon)`, then the leftover floored at 0.
fn fr_share(fraction: f64, factor: f64, tracks: f64, base: f64, leftover: f32) -> Option<(f64, f32)> {
    let fr = crate::flex::in_units(fraction) as f32;
    let share = fr * (factor * tracks) as f32 + leftover;
    if !share.is_finite() {
        return None;
    }
    let raw = (share + f32::EPSILON).trunc();
    let size = crate::flex::of_units(f64::from(raw));
    (size >= base * tracks).then_some((size, (share - raw).max(0.0)))
}

/// Whether a grid item is aligned to its last baseline along `axis` (1: in its row, by `align-self`; 0: in its column,
/// by `justify-self`), or its first; none when it is not aligned to a baseline.
fn aligned_to_last_baseline(container: &Style, style: &Style, axis: usize) -> Option<bool> {
    if axis == 1 {
        return match alignment(container, style) {
            Align::Baseline => Some(false),
            Align::LastBaseline => Some(true),
            _ => None,
        };
    }
    match justification(container, style).value {
        Justify::Baseline => Some(false),
        Justify::LastBaseline => Some(true),
        _ => None,
    }
}

/// Whether a grid item stretches to its area's height, the area's height being known: a subgrid in its subgridded
/// rows, else an item with an automatic height and no automatic margin across, aligned `stretch`, or `normal` without
/// a ratio. A replaced box keeps its natural height under `normal` (CSS Grid 2 §6.2; Edge 158: an `<svg>` in a 250
/// high row is 150 high, 250 with `align-self: stretch`).
fn stretches_height(entry: &GridItem, style: &Style, align: Align) -> bool {
    entry.subgrid & 2 != 0
        || style.height.is_auto()
            && auto_count(&style.margin, false) == 0
            && match align {
                Align::Stretch => true,
                Align::Normal => style.aspect_ratio.is_none() && !style.replaced,
                _ => false,
            }
}

/// Whether a grid item's height is its own, not its area's: a length, or a percentage once the rows are sized
/// (`rows_sized`).
fn has_own_height(style: &Style, rows_sized: bool) -> bool {
    match style.height {
        Length::Points(_) => true,
        Length::Percent(_) => rows_sized,
        Length::Calc { .. } | Length::Bounded { .. } => !style.height.has_percent() || rows_sized,
        _ => false,
    }
}

fn track_percent(basis: f64, value: f64) -> f64 {
    crate::flex::style::percent_unit(basis, value)
}
