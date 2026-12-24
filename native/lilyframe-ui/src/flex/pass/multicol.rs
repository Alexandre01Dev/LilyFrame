//! Multi-column layout (CSS Multi-column Layout 1, document ABI 44): a multi-column container's in-flow block-level
//! children are laid out at the width of a column, then shared out between the columns, balanced as Blink balances
//! them. Step 2a (CSS Fragmentation 3, as Edge 158 breaks): a block is split between its block children, and an empty
//! block with a height anywhere; a split box is the union of its fragments, as Edge's `getBoundingClientRect`. Step
//! 2b: a block whose content is one run of text and inline boxes is split between its lines, as its `orphans` and
//! `widows` allow (document ABI 45; 2 before); the painter breaks its lines again in its first fragment and moves each
//! one to its column. Step 2c: a box with a background, a border or padding is split too, its border and padding sliced
//! at the breaks (`box-decoration-break: slice`: its block-start edge in its first fragment, its block-end edge in its
//! last), and the painter draws its background and border once in each fragment (`Workspace::box_fragments`).
//!
//! As Blink: `third_party/blink/renderer/core/layout/column_layout_algorithm.cc` and `length_utils.cc`
//! (`ResolveUsedColumnCount`, `ResolveUsedColumnInlineSize`) @158.0.8127.100, read and reimplemented; the splitting
//! (step 2a) after `fragmentation_utils.cc` (`CalculateBreakAppealBefore`, `CalculateBreakAppealInside`),
//! `block_layout_algorithm.cc` (breaking between children and lines) and `break_appeal.h`, same version, all BSD; the
//! block-end border and padding of a split box (step 2c) after `fragmentation_utils.cc`'s `FinishFragmentation`.
//!
//! Not yet: lines of a run with an atomic inline inside an inline box (an inline-block, an image: painted from its own
//! box, which would move line by line; one right in the run moves with its line) or a float, a box with a transformation other than a translation (it stays whole), `orphans` and `widows` other than 2 (`column-span: all` splits the columns into rows, `share_columns`, from a
//! container's own children or deeper in the blocks they split), floats with content beside them (they stay where the single
//! column puts them; one alone in its band moves as a block), absolute boxes in rows of columns between spanners or with `column-height` (they move with the box that laid them out;
//! in one row, `Pass::share_absolutes` breaks them on their own), in a vertical writing mode the painter's part of a
//! right-to-left frame's lines (set from the column's start, not the box's), of its column rules and of its fragments'
//! sliced edges (laid out in the frame's terms, `Pass::columns_mode`, then turned onto the page: `painted`), a container
//! whose content is inline-level (laid out as one column);
//! `column-height` and `column-wrap` (CSS Multi-column 2, `share_wrapped`) with spanners or inline-level content (their
//! columns as without them).

use super::*;
use crate::flex::style::layout_unit;
use crate::flex::{ColumnWrap, Multicol, Rect, multicol_flags, text_box};

#[cfg(test)]
thread_local! {
    /// Tests only: a walk budget for [`Pass::move_run_boxes`] in place of its own (twice the columns and the children),
    /// so that a few boxes reach the path past it; an inline box's content area covers too few lines for real ones to.
    pub(crate) static RUN_BOX_WALK_BUDGET: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
    /// Tests only: the boxes and pieces [`Pass::empty_grid`] has looked at, for the tests of its cost.
    pub(crate) static GRID_LOOKS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// Tests only: a budget for a fill's steps in place of its own (`fill_flows`), so that a few pieces reach what is
    /// done past it; without one, a fill that reaches its own fails the test.
    pub(crate) static FILL_BUDGET: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
    /// Tests only: how many times a piece that overflows its column was read for the fragments of a box (`Pass::place_pieces`).
    pub(crate) static OVERFLOWS_READ: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// Tests only: how many times [`Pass::share_columns`] shared columns out, for the tests of nested ones' cost.
    pub(crate) static COLUMN_LAYOUTS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// Tests only: the children [`Pass::kept_before`] has looked at, for the test of its cost.
    pub(crate) static KEPT_LOOKS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// How many siblings `Pass::float_stands_alone` may read for the floats of one parent, besides four per child.
const FLOAT_BAND_BUDGET: usize = 4096;

/// A multi-column container nested in another's columns whose end cuts it: laid out again in rows that go on in the
/// outer container's next columns, as Blink 158 goes on with a nested multicol's rows of columns in the next outer
/// fragmentainer (WPT css-multicol `multicol-nested-013`, probed with Chromium 152: in outer columns 100 high, a nested
/// container 50 down has a first row of columns 50 high, then one 100 high in the next outer column). The outer container
/// lays its content out a second time for it (`Pass::compute_core`): the first time it is cut where it reaches its
/// column's end (`BAND_PROBE`), which gives the room its first row has, from its content box's top; the second, it is
/// laid out in those rows (`Pass::share_banded`) and the outer columns move each row as a piece (`Fragmentation`
/// `Bands`). `outer` and `node`, that room, the outer columns' height and pitch; once laid out, how many rows it took and
/// how high its last is (`rows` 0 before), and whether its first piece did not fit that room (`pushed`: the outer columns
/// break before it, its first row a column high but for its block-start border and padding).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Band {
    pub(crate) outer: u32,
    pub(crate) node: u32,
    pub(crate) room: f64,
    pub(crate) height: f64,
    pub(crate) pitch: f64,
    pub(crate) rows: u32,
    pub(crate) last: f64,
    pub(crate) pushed: bool,
}

impl Workspace {
    /// Sorts the bands' places by their nested containers' nodes and by their outer ones' (`band_nodes`, `band_outers`),
    /// after bands were asked for or dropped: each lookup is then a binary search (10,000 nested containers in one
    /// outer's columns, each looking its band up in a walk over all, grew with their square).
    pub(super) fn index_bands(&mut self) -> Result<(), FlexError> {
        let count = self.bands.len();
        for list in [&mut self.band_nodes, &mut self.band_outers] {
            list.clear();
            list.try_reserve(count).map_err(|_| FlexError::AllocationFailed)?;
        }
        for (at, band) in self.bands.iter().enumerate() {
            self.band_nodes.push((band.node, at as u32));
            self.band_outers.push((band.outer, at as u32));
        }
        self.band_nodes.sort_unstable();
        self.band_outers.sort_unstable();
        Ok(())
    }

    /// The last band asked for of the container `node` nested in columns (in `outer`'s when given).
    pub(super) fn band_of_node(&self, node: u32, outer: Option<u32>) -> Option<usize> {
        let start = self.band_nodes.partition_point(|&(of, _)| of < node);
        let end = start + self.band_nodes[start..].partition_point(|&(of, _)| of == node);
        self.band_nodes[start..end].iter().rev().map(|&(_, at)| at as usize).find(|&at| outer.is_none_or(|outer| self.bands[at].outer == outer))
    }

    /// Whether the columns of `outer` asked for bands.
    pub(super) fn holds_bands(&self, outer: u32) -> bool {
        let at = self.band_outers.partition_point(|&(of, _)| of < outer);
        self.band_outers.get(at).is_some_and(|&(of, _)| of == outer)
    }

    /// Drops the bands `outer`'s columns asked for (their rows are its own layout's).
    pub(super) fn drop_bands(&mut self, outer: u32) -> Result<(), FlexError> {
        if !self.holds_bands(outer) {
            return Ok(());
        }
        self.bands.retain(|band| band.outer != outer);
        self.index_bands()
    }
}

/// Whether a box's in-flow children stack in its block direction as blocks do: a block container's, or a single-line
/// column flex container's items (`Pass::fragmentation` breaks them as blocks). Chromium 152 lets a multi-column
/// container among them go on in rows in the columns around as in a block (probed; WPT
/// css-break `flexbox/single-line-column-flex-fragmentation-012`).
/// Whether the rows of a multi-column container nested in outer columns go on in them through this box of its ancestors
/// (`Band`): a block, a flex container or a grid.
pub(super) fn passes_columns(style: &Style) -> bool {
    stacks_blocks(style) || matches!(style.display, Display::Flex | Display::Grid) && style.writing_mode == WritingMode::HorizontalTb
}

pub(super) fn stacks_blocks(style: &Style) -> bool {
    style.display.is_block() || style.display == Display::Flex && style.direction == FlexDirection::Column && style.wrap == FlexWrap::NoWrap
}

/// The most multi-column containers around one that lays those nested in it out in rows (`Band`, `Pass::compute_core`):
/// each of its layouts is a pass of its own for the boxes in it that hold columns (`Pass::band_stamp`), so a box under
/// k of them may be laid out 2^k times as often as elsewhere; deeper ones stay as in one column (Chromium has no such
/// bound; WPT's css-multicol and css-break pages nest four levels at most).
pub(crate) const MAX_BAND_LEVELS: u32 = 3;

/// The same for those nested in items of flex rows and grids, which are laid out more times: to be measured unbroken, then for
/// their line or their row.
pub(crate) const MAX_ITEM_BAND_LEVELS: u32 = 2;

/// The most boxes below a nested multi-column container's spanners, or in it for its absolute boxes, that
/// `Pass::spanner_overflow` and `Pass::absolute_overflow` look at.
const SPANNER_OVERFLOW_WALK: usize = 4096;

/// `ColumnBox::band` of a multi-column container nested in columns whose rows are not known yet (`Band`): one piece the
/// fill may cut, which goes to the column it starts in.
const BAND_PROBE: u32 = NONE - 1;

/// Where the rows of a container laid out in rows that go on in the columns around it are (`Band`, `Placed::band`):
/// every row after the first `lift` below the first's top (above it: at the outer columns' top), each `pitch` right of
/// the one before, the first `first` high.
#[derive(Clone, Copy, Debug, PartialEq)]
struct BandRows {
    lift: f64,
    pitch: f64,
    first: f64,
    /// How far below the one before each is, with `column-height` (`Pass::share_wrapped_spans`): 0 in outer columns.
    down: f64,
}

/// A part of a row of columns `column-height` high in the columns around it (`Pass::share_banded_rows`): the outer column
/// it is in, how far down it (below the content box's top in the first) and how high it is.
#[derive(Clone, Copy, Debug, PartialEq)]
struct RowPart {
    outer: u32,
    top: f64,
    height: f64,
}

/// How far apart rows of columns `height` high (`column-height`) are, less their gap, and how much their columns take: at least
/// a pixel, so that content goes on in rows of no height (Edge 159, probed on 324 cases; WPT css-multicol
/// `column-height-021` and `-023`).
fn column_room(height: f64) -> (f64, f64) {
    (if height < crate::text::unit() { 0.0 } else { height }, height.max(1.0))
}

/// What `Pass::share_banded_rows` made: its rows of columns and spanners, those rows' parts (each content's last as high as it
/// goes there), how many outer columns the container takes and how high it is in the last, the room of the first and the most
/// columns that hold content.
struct BandedRows {
    rows: Vec<RowPlan>,
    parts: Vec<RowPart>,
    outers: u32,
    last: f64,
    room: f64,
    filled: u32,
}

/// A container's used columns: how many, how wide, and the gap between two.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Columns {
    pub count: u32,
    pub width: f64,
    pub gap: f64,
}

/// The used column count and width in `available` (the container's content width) with `gap` between columns
/// (CSS Multicol 1 §3.4, as Blink's `ResolveUsedColumnCount` and `ResolveUsedColumnInlineSize`): a `column-width`
/// gives as many columns as fit (at least one, at most `column-count`), every column the same width in 1/64 px.
pub(crate) fn used_columns(multicol: &Multicol, available: f64, gap: f64) -> Columns {
    let available = available.max(0.0);
    let gap = gap.max(0.0);
    let count = if multicol.width > 0.0 {
        let width = multicol.width.max(1.0);
        let fitting = ((available + gap) / (width + gap) + 1e-9).floor();
        let fitting = if fitting.is_finite() { fitting.clamp(1.0, f64::from(Multicol::MAX_COUNT)) as u32 } else { 1 };
        if multicol.count == 0 { fitting } else { multicol.count.min(fitting).max(1) }
    } else {
        multicol.count.max(1)
    };
    // LayoutUnit division by an integer truncates to 1/64 px.
    let width = (crate::flex::of_units((crate::flex::in_units(available + gap) / f64::from(count)).floor()) - gap).max(0.0);
    Columns { count, width, gap }
}

/// A container's used columns in its content width `available`, its gap a percentage of that width (Blink's
/// `ResolveColumnGapForMulticol`; the host resolves `normal`, 1em): what layout and the column rules use alike.
pub(crate) fn columns_for(multicol: &Multicol, style: &Style, available: f64) -> Columns {
    let gap = layout_unit(style.column_gap.resolve(Some(available)).unwrap_or(0.0).max(0.0));
    used_columns(multicol, available, gap)
}

/// A piece of the content placed in the single column, a box the columns do not split further: its border box's top (from the content box's top) and height, its bottom
/// margin, how it breaks, and whether it may be cut anywhere (an empty block with a height, CSS Fragmentation 3 §4.4:
/// Edge 158 cuts one 100 high in two columns into two 50 high).
/// A line of a block split between its lines is a piece too: `group` is its block (an index into the boxes), `line`
/// its index in the block's lines, `lines` how many the block has and `orphans` and `widows` the block's (`group` is
/// [`NONE`] for any other piece).
#[derive(Clone, Copy, Debug)]
pub(crate) struct ColumnItem {
    pub top: f64,
    pub height: f64,
    pub margin_after: f64,
    pub flags: u32,
    pub sliceable: bool,
    /// The block-start border and padding of a piece that may be cut, never cut: the piece goes to the next column
    /// when they do not fit in this one (Chromium 158 breaks before a box whose block-start border and padding would
    /// be split; WPT css-break `increase-fragmentainer-size-tall-border`: a 50 px top border 10 px from the column's end).
    pub head: f64,
    /// How far from its top the piece itself starts, under the block-start edges of the boxes that start with it
    /// (`Pass::lead_costs`).
    pub lead: f64,
    pub group: u32,
    pub line: u32,
    pub lines: u32,
    pub orphans: u16,
    pub widows: u16,
    /// The block-end border and padding of a box the columns split (step 2c): a break before it is a last resort, as
    /// Blink's `FinishFragmentation` has it, so the column takes the box's last piece along when it can (`fill`).
    pub tail: bool,
    /// The block-start border and padding of the `box-decoration-break: clone` boxes a break before the piece would be
    /// inside (`Pass::clone_costs`): each repeats them at the next column's top (CSS Fragmentation 3 §5.4).
    pub clone_head: f64,
    /// Their block-end border and padding when the piece is not one of theirs (theirs is their last fragment's):
    /// every fragment of theirs ends with them, so the piece's column holds them after it.
    pub clone_tail: f64,
    /// The block-end border and padding of its own `clone` box in the piece: at the end of one that may be cut, whose last
    /// cut needs none of `clone_tail` for them, or the piece itself, which no break comes before, as every fragment ends
    /// with them (Chromium 152, WPT css-break `box-decoration-break-clone-011`, `-018`).
    pub clone_end: f64,
    /// What `text-box-trim` takes over a line that is its column's first and under one that ends a column, off `clone_head`
    /// and `clone_tail` (`Pass::trim_costs`).
    pub trims: [f64; 2],
    /// The line is its block's first one, trimmed there already: its top is above the block's by `trims[0]`.
    pub trimmed: bool,
    /// It is the first piece of a box of a block size of its own that its content overflows: how far below its top that box
    /// ends (0: of none). A box that fits in its column does not leave it for the first of its content, which overflows it
    /// there (Edge 159, probed: in columns 75 high, 50 down, a box 25 high whose child is 50; WPT css-break
    /// `tall-content-inside-constrained-block-000`).
    pub held: f64,
}

/// A split box's height past its content (`rest_of`, or the end of a box of a definite height: `end_piece`), its box's
/// first piece in `line`: it ends as far below that piece as the box is high, the room breaks took before it counted
/// (`fill_flows`), as Blink's fragments of a box consume its block size (`FinishFragmentation`): a box does not grow
/// when its content moves on, and what follows it goes on from its end, over what overflows it (Chromium 152, probed:
/// a block 110 high in columns 100 high whose second child, 30 high, goes on in the next column ends 10 into it, the
/// block after it there).
const OWN_HEIGHT: u32 = 1 << 31;

/// With `OWN_HEIGHT`, a box whose block size is its maximum height (`Pass::holds_height`): it ends no further below its
/// first piece than it is high, and earlier when breaks took room from its content (gaps or margins truncated), as Blink
/// clamps what its content gives; without, it ends exactly that far below, as a definite or minimum height is consumed
/// whole (Chromium 152, WPT css-break `flexbox/multi-line-row-flex-fragmentation-094`: a wrapping row 184 high whose
/// gaps between lines are truncated at the breaks is in four columns 60 high all the same).
const OWN_HEIGHT_MOST: u32 = 1 << 27;

/// With `OWN_HEIGHT`, a box whose height is a least one (`min-height`, one stretched over its line or row): it ends as far
/// below its first piece as it is high, or where its content ends when breaks took that further (Chromium 152, probed: with
/// 110 in it that ends 30 into the second column, a box `min-height: 120px` ends there too, one `height: 120px` 20 into it).
const OWN_HEIGHT_LEAST: u32 = 1 << 26;

/// The border spacing under a table's last row (its last piece but for its border and padding): it goes no further than its
/// column, what is under it still in there (Chromium 152, probed: 30 of it under a row that ends at 90, in columns 100 high,
/// is 10 high, and 5 over a border of 5).
const SPACING: u32 = 1 << 25;

/// The first piece of a box with `break-inside: avoid` taller than its columns may be (`Pass::fragmentation`), which
/// they break inside all the same: a break before it when something is above it in its column, inside it only from a
/// column's top, as Blink breaks before a box rather than inside it against `avoid` (`MovePastBreakpoint`), and its
/// row of columns as tall as their limit, as Blink's first balancing pass takes it whole (Chromium 152: a box 150 high
/// that avoids breaks, 30 below the top of columns 100 high, is 100 high in the second column and 50 in the third).
const TALL_AVOID: u32 = 1 << 30;

/// What is kept whole under the block-start edges of the boxes that start with it, too high for a column with them, which are
/// the piece before (`Pass::collect_pieces`): a break before those when something is above them in the column, else between
/// the two (Chromium 152, probed: in columns 100 high, a block 90 high in a box of 20 of padding, 30 down the first, is in the
/// third column and the padding in the second; with that box at the first one's top, in the second and the first).
const UNDER_EDGES: u32 = 1 << 24;

/// A piece that ends below the rows its item is in: the grid ends with its rows, whatever overflows them.
const OVER_ROW: u32 = 1 << 23;

/// A piece that a box with `overflow: clip` ends sooner than the boxes in it (`clip_overflow`): those are as high as before.
const CLIPPED: u32 = 1 << 22;

/// A piece of an empty box that has borders or padding (`Pass::empty_pieces`): a break before those at its end leaves its height
/// where it is, as the last piece of a box's content is not, which goes along (Chromium 152, probed: a box 20 high over 60 of
/// padding, 70 down the first of columns 100 high, ends 90 down it, its padding at the second's top).
const EMPTY: u32 = 1 << 21;

/// A float kept whole (`Pass::float_stands_alone`), which fits in a column only with its block-end margin: Blink 158
/// lays out a float with its margins, not truncated at a break as a block's (WPT css-break `float-013`: a float 100
/// high with a margin of 1, 100 down columns 200 high, is at the second one's top).
const MARGIN_FITS: u32 = 1 << 29;

/// Follows, in a flex container whose items are one under another, nothing but its block-start edges and the room above its
/// first item, of which this is that room or that item (`Pass::collect_pieces`). An item kept whole (`MARGIN_FITS`) that fits
/// there but for its bottom margin is no break of the container: it goes on with all of it, and stays when nothing is above it
/// (Chromium 152, probed: 70 down columns 100 high, a container whose first item is 20 high with margins of 5 above it and 10
/// under it is whole in the second column, that item 5 down it; one 30 high goes on alone, at that column's top).
const AFTER_START: u32 = 1 << 20;

/// A piece of a float (`Pass::collect_pieces`): what overflows a box only by floats keeps, in the columns they reach,
/// the clearance the single column gave what follows (`Filling::resume_at`).
const IN_FLOAT: u32 = 1 << 28;

/// A piece's breaks before and after it (`ColumnItem::flags`): forced, or to avoid (`break-before` and `break-after:
/// avoid` or `avoid-column`, the ones of the boxes it starts or ends).
const BEFORE: u32 = multicol_flags::BREAK_BEFORE | multicol_flags::AVOID_BREAK_BEFORE;
const AFTER: u32 = multicol_flags::BREAK_AFTER | multicol_flags::AVOID_BREAK_AFTER;

/// What a piece asks of the break after it (`AFTER`) as what the next one asks of the break before it.
fn as_before(after: u32) -> u32 {
    let ask = |flag: u32, before: u32| if after & flag != 0 { before } else { 0 };
    ask(multicol_flags::BREAK_AFTER, multicol_flags::BREAK_BEFORE) | ask(multicol_flags::AVOID_BREAK_AFTER, multicol_flags::AVOID_BREAK_BEFORE)
}

/// Whether a break before piece `index` is one to avoid (its own `break-before: avoid`, the one before's `break-after:
/// avoid`): Blink's `kBreakAppealViolatingBreakAvoid`.
fn avoids_break_before(items: &[ColumnItem], index: usize) -> bool {
    items[index].flags & multicol_flags::AVOID_BREAK_BEFORE != 0
        || index > 0 && items[index - 1].flags & multicol_flags::AVOID_BREAK_AFTER != 0
}

/// The line boxes a block whose content is one run got inside columns (`Pass::keep_lines`): its record's children
/// (its layout identity, [`NONE`] until the record is made) and its lines in `Workspace::line_boxes` (their tops
/// and baselines from its border box's top, and heights).
#[derive(Clone, Copy, Debug)]
pub(crate) struct LineSet {
    pub children: u32,
    pub start: u32,
    pub count: u32,
}

/// A run of a block that also holds blocks, laid out inside columns (`Pass::keep_run`): the block's record's children
/// (its layout identity; while the block is laid out, its node), the run's children `first..end` and its line boxes
/// (`Workspace::line_boxes`, `start` and `count`: their tops and baselines from the block's border box's top, and
/// heights). Blink
/// puts such a run in an anonymous block (`LayoutBlock::CreateAnonymousChild`, core/layout/layout_block.h, read),
/// whose lines the columns break between: its children go to their columns by the lines they are on, each piece as
/// tall as its lines, not as its text (Edge 158, WPT css-multicol `baseline-005`: a run of one line 18 high before a
/// spanner puts it 18 below; `multicol-span-000`: `A<br>B` before a spanner, a line in each of two columns). `lead` is
/// the run's first inline-level child (the painter's key, as `float::FloatLines::first`), `origin` where the run's own
/// coordinates start, from the block's border box's top.
#[derive(Clone, Copy, Debug)]
pub(crate) struct RunExtent {
    pub children: u32,
    pub first: u32,
    pub end: u32,
    pub start: u32,
    pub count: u32,
    pub lead: u32,
    pub origin: f64,
}

/// The rows a grid laid out inside columns put its items in (`Pass::keep_grid_rows`): its record's children (its layout
/// identity, [`NONE`] until the record is made) and where those of each child start and end, `count` of them from `start`
/// in `Workspace::row_areas`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct GridRows {
    pub children: u32,
    pub start: u32,
    pub count: u32,
    /// How many rows with no item in them come after those, from the top (`Pass::keep_empty_rows`).
    pub empty: u32,
}

/// The area an absolute box takes in the grid laid out inside columns that contains it, as its lines name it: the grid's record's
/// children (its layout identity), the box's node, and where the area starts across the grid's border box and its width, then
/// where it starts and ends down it (`Pass::absolute_in_broken`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ContainedArea {
    pub children: u32,
    pub node: u32,
    pub area: [[f64; 2]; 2],
}

/// Where the rows of a grid item start and end (NaN for a child in none), and whether what breaks make it taller by makes
/// them higher: not rows whose heights are lengths, nor those of an item that spans several (Chromium 152, probed).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct RowArea {
    pub top: f64,
    pub bottom: f64,
    pub grows: bool,
    /// It is a flex line (`Pass::keep_line_area`): an item below its top breaks there alone; a grid's takes its row along.
    pub line: bool,
    /// How far below the end of the track before it a grid item's first row starts.
    pub gap: f64,
}

impl RowArea {
    pub const NONE: Self = Self { top: f64::NAN, bottom: f64::NAN, grows: false, line: false, gap: 0.0 };

    fn from(self, origin: f64) -> Self {
        Self { top: self.top + origin, bottom: self.bottom + origin, ..self }
    }
}

/// A run between blocks the columns broke between its lines, for the painter: its block's placed record's children
/// (its layout identity, as `ColumnLines`, whose frame the block then has: the run's lines are broken again in it), the
/// run's first inline-level child (`RunExtent::lead`), where the run's own coordinates start once moved (from the
/// frame's top: its first line in its column), and how its lines moved from there (`Workspace::column_shifts`, from
/// line 0: the column of its first line, and from each line where the column changes).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ColumnRun {
    pub children: u32,
    pub lead: u32,
    pub top: f64,
    pub start: u32,
    pub count: u32,
}

/// A run `Pass::push_run` broke into a piece a line: its parent among the boxes (`NONE`: the container), its pieces
/// (`first..first + count`), its first inline-level child, where its own coordinates start in the single column,
/// from the container's border box's top, and its first line in `Workspace::line_boxes`.
#[derive(Clone, Copy, Debug)]
struct RunPiece {
    parent: u32,
    first: u32,
    count: u32,
    lead: u32,
    origin: f64,
    lines: u32,
}

/// A multi-column container's own runs between its blocks, broken between their lines (`Pass::share_columns`): the
/// frame the painter breaks them again in (its first column, from its content box: x, y, width, height, as
/// [`ColumnLines::frame`]) and the runs, whose `children` its record gives.
#[derive(Debug)]
pub(super) struct OwnRuns {
    pub(super) frame: [f64; 4],
    pub(super) runs: Vec<ColumnRun>,
}

/// A block the columns broke between its lines: its placed record's children (its layout identity), its first
/// fragment's content box from its own (x and y from its content box's origin, width, height: the frame its lines are
/// broken in again), and how its later lines moved (`Workspace::column_shifts`).
#[derive(Clone, Copy, Debug)]
pub(crate) struct ColumnLines {
    pub children: u32,
    pub frame: [f64; 4],
    pub start: u32,
    pub count: u32,
}

/// A box the columns placed in several fragments (step 2c): its placed record's children (its layout identity) and its
/// runs of fragments, one for each row of columns it is in (`Workspace::fragment_runs`, `start..start + count`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct BoxFragments {
    pub children: u32,
    pub start: u32,
    pub count: u32,
}

/// A box's fragments in one row of columns, from its border box (the union of all its fragments): `count` of them, the
/// first `x` from its left, each next one `step` further, all `width` wide; the
/// first from `top`, the last to `bottom`, the other ends at the row's `row_top` and `row_bottom`. The box's
/// block-start edge is in its first run's first fragment only, its block-end edge in its last run's last
/// (`box-decoration-break: slice`). In a frame other than horizontal-tb left to right (`turned`: it, and the box's
/// border box there, inline size then block size) all of it is in the frame's terms, which `fragment` turns onto the
/// page.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct FragmentRun {
    pub count: u32,
    pub x: f64,
    pub step: f64,
    pub width: f64,
    pub top: f64,
    pub bottom: f64,
    pub row_top: f64,
    pub row_bottom: f64,
    pub turned: Option<(super::frame::Frame, [f64; 2])>,
}

impl FragmentRun {
    /// Fragment `index`'s border box (x, y, width, height) from the box's, on the page.
    pub(crate) fn fragment(&self, index: u32) -> [f64; 4] {
        let top = if index == 0 { self.top } else { self.row_top };
        let bottom = if index + 1 == self.count { self.bottom } else { self.row_bottom };
        let rect = [self.x + f64::from(index) * self.step, top, self.width, (bottom - top).max(0.0)];
        match self.turned {
            Some((frame, size)) => painted(frame, rect, size),
            None => rect,
        }
    }
}

/// A line's move along its line, from the columns' frame, for the painter: it sets a right-to-left frame's lines
/// mirrored before they move (`paint::MirrorSink`), so back.
pub(crate) fn painted_dx(frame: super::frame::Frame, dx: f64) -> f64 {
    if frame.rtl { -dx } else { dx }
}

/// A rectangle in a frame's terms (x, y, width, height from a box `size` long in its inline then block direction,
/// from the box's origin) on the page, from the same box's top left corner, as the painter takes it
/// (`frame::physical_rect`); horizontal-tb left to right's as it is.
pub(crate) fn painted(frame: super::frame::Frame, rect: [f64; 4], size: [f64; 2]) -> [f64; 4] {
    if frame == super::frame::Frame::HORIZONTAL {
        return rect;
    }
    let parent = if frame.is_vertical() { (size[1], size[0]) } else { (size[0], size[1]) };
    let (x, y, width, height) = super::frame::physical_rect((rect[0], rect[1], rect[2], rect[3]), frame, parent);
    [x, y, width, height]
}

/// A multi-column container's own lines in its columns (`Pass::share_own_lines`): its first column from its content
/// box (x, y, width, height: the frame its lines are broken in again), and how its later lines moved. Its record
/// keeps them as [`ColumnLines`] once it is made.
#[derive(Clone, Debug)]
pub(crate) struct OwnLines {
    pub frame: [f64; 4],
    pub shifts: Vec<LineShift>,
}

impl OwnLines {
    /// The container's baselines once its lines are in their columns, from the single column's (`first` its first
    /// line's, `last` its last line's, from the content box's top; `lines` as given to `share_own_lines`): the highest
    /// of the columns' first baselines and the lowest of their last ones, as Blink keeps the least first and the
    /// greatest last baseline of its column fragments (`box_fragment_builder.cc` `PropagateBaselineFromChild`
    /// @158.0.8127.100; WPT css-multicol `multicol-rule-color-inherit-002`: three inline-block containers of eighteen
    /// lines in three columns sit on a line 120 high, not 360). Each column's first and last lines are taken to hold
    /// their baseline where the run's first and last lines hold theirs.
    pub(crate) fn baselines(&self, lines: &[[f64; 2]], first: Option<f64>, last: Option<f64>) -> (Option<f64>, Option<f64>) {
        let (Some(head), Some(tail)) = (lines.first(), lines.last()) else {
            return (first, last);
        };
        if self.shifts.is_empty() {
            return (first, last);
        }
        let (mut high, mut low) = (first, None::<f64>);
        let within_first = first.map(|first| first - head[0]);
        let within_last = last.map(|last| last - tail[0]);
        let (mut start, mut dy) = (0usize, 0.0);
        for at in 0..=self.shifts.len() {
            let end = self.shifts.get(at).map_or(lines.len(), |shift| (shift.from as usize).min(lines.len()));
            if end > start {
                if let Some(within) = within_first {
                    let baseline = lines[start][0] + dy + within;
                    high = Some(high.map_or(baseline, |high| high.min(baseline)));
                }
                if let Some(within) = within_last {
                    let baseline = lines[end - 1][0] + dy + within;
                    low = Some(low.map_or(baseline, |low| low.max(baseline)));
                }
            }
            if let Some(shift) = self.shifts.get(at) {
                (start, dy) = (end.max(start), shift.dy);
            }
        }
        (high, low.or(last))
    }
}

/// From line `from` on, a block's lines are `dx` and `dy` from where its first fragment's frame puts them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct LineShift {
    pub from: u32,
    pub dx: f64,
    pub dy: f64,
}

/// Where the column after a line of a block that does not fit starts, and whether that break violates the block's
/// `orphans` or `widows` (Blink's `kBreakAppealViolatingOrphansAndWidows`: the balancing makes the columns taller
/// then), as Blink's `BreakBeforeChildIfNeeded` and `FinalizeForFragmentation` break a block's lines
/// (`block_layout_algorithm.cc` @158.0.8127.100, BSD; read and reimplemented) with the block's CSS Fragmentation 3
/// §3.3 `orphans` and `widows` (0 taken as 1). Fewer of its lines here than `orphans` (on a later fragment, than
/// `widows` too): before its first line here when something comes before it, else before the line, violating them.
/// Enough, but fewer than `widows` lines from this one to the block's end: before its line `max(here + remaining -
/// widows, orphans)` here, a break Blink takes as perfect even when it leaves fewer than `widows` (Edge 158: seven
/// lines with `widows: 3` in three columns are 3 + 2 + 2, as with 2). Else before the line. `start` is the column's
/// first item.
fn line_break(items: &[ColumnItem], index: usize, start: usize) -> (usize, bool) {
    let item = items[index];
    let mut first = index;
    while first > start && items[first - 1].group == item.group {
        first -= 1;
    }
    let here = index - first;
    let (orphans, widows) = (usize::from(item.orphans.max(1)), usize::from(item.widows.max(1)));
    let need = if items[first].line == 0 { orphans } else { orphans.max(widows) };
    if here < need {
        return if first > start { (first, false) } else { (index, true) };
    }
    let remaining = (item.lines - item.line) as usize;
    if remaining < widows {
        // At least `orphans` (at most `here`, since `need` is at least `orphans`) and fewer than `here`: the column
        // keeps a line of the block and the break goes no later than the line.
        return (first + (here + remaining).saturating_sub(widows).max(orphans), false);
    }
    (index, false)
}

impl ColumnItem {
    /// A split box's block-end border and padding (`top` from the content box's top, `height` high), its bottom
    /// margin after it, and a forced or avoided break after the box on it (`flags`).
    fn tail(top: f64, height: f64, margin_after: f64, flags: u32) -> Self {
        ColumnItem {
            top,
            height,
            margin_after,
            flags: flags & AFTER,
            sliceable: false,
            head: 0.0,
            lead: 0.0,
            group: NONE,
            line: 0,
            lines: 0,
            orphans: 2,
            widows: 2,
            tail: true,
            clone_head: 0.0,
            clone_tail: 0.0,
            clone_end: 0.0,
            trims: [0.0; 2],
            trimmed: false,
            held: 0.0,
        }
    }

    fn bottom(&self) -> f64 {
        self.top + self.height
    }

    /// Whether it stays at `top` in a column that ends at `end` though it does not fit there (`held`).
    fn stays(&self, top: f64, end: f64) -> bool {
        self.held > 0.0 && top + self.held <= end + 1e-9
    }

    /// What of the line is above its block, trimmed there.
    fn trimmed_already(&self) -> f64 {
        if self.trimmed { self.trims[0] } else { 0.0 }
    }

    /// Trims the line by `over` when it is first in its column (or is already: `trimmed`), and by `under` when it ends one.
    fn trim(&mut self, over: f64, under: f64) {
        self.trims = [over, under];
        self.clone_head -= over;
        self.clone_tail -= under;
    }
}

/// The most runs of fragments a box keeps for the painter, one for each row of columns it is in
/// (`Workspace::fragment_runs`): a box in more rows is drawn over the union of its fragments.
const MAX_FRAGMENT_RUNS: usize = 64;

/// The runs of fragments a pass keeps for the painter in a document of `capacity` nodes: the fragments the painter
/// draws at most (four a node and 256, `retained::paint`'s budget); a box past them is drawn over the union of its
/// fragments, as one in more than `MAX_FRAGMENT_RUNS` rows.
pub(crate) fn run_budget(capacity: usize) -> usize {
    capacity.saturating_mul(4).saturating_add(256)
}

/// The passes' worth of runs an era holds before it ends (`Workspace::prepare`).
pub(crate) const RUN_PASSES_AN_ERA: usize = 2;

/// The most columns sliced items run on into: past them, the rest of an item overflows its last column (a column
/// 1/64 px high would otherwise cut a box 1e9 high 6.4e10 times).
const MAX_SLICED_COLUMNS: u32 = 2 * Multicol::MAX_COUNT;

/// Boxes the columns break side by side (CSS Fragmentation 3 §2, parallel flows): the items of a flex line or of a
/// grid row, the lines of a multi-line column flex container. Each flow (an item, or a column flex line) is broken on
/// its own from where the set starts; what follows the set goes on below the flow that ends lowest, as Blink's
/// `FlexLayoutAlgorithm` and `GridLayoutAlgorithm` place the next row after the tallest item's fragments (WPT css-break
/// `flexbox/multi-line-row-flex-fragmentation-007`: an item grows as its child moves to the next column, and so do its
/// line and its container). Items `first..join`, `join` a piece with no height where the set ends in the single column.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ParallelSet {
    pub first: u32,
    pub join: u32,
    /// Its flows' first items: `Flows::starts[flows..flows + count]`.
    pub flows: u32,
    pub count: u32,
    /// How many sets after it are nested in its flows.
    pub inner: u32,
    /// The room a flex container's set keeps before it past a break (`Pass::kept_before`): when the end of the column
    /// the fill is in falls in it, the set goes on in the column its offset reaches (`Filling::parallel`). For the first line of
    /// one in rows, what `align-content` leaves above it, the piece before it: the container goes on whole, that room kept, when
    /// the line does not fit under it, and is cut only at a column's top (Chromium 152, probed: 70 down columns 100 high, one 260
    /// high around a centered line 30 high starts the second column, the line 15 down the third). There each item of the line
    /// that does not fit goes on by itself (one 180 high at the top, items 30 and 20 high 75 down it: the second stays).
    pub kept: f64,
    /// The rows its flows are in when it is of a grid's items and they are known: `Flows::rows[rows..rows + count]`, in
    /// the order they start in; [`NONE`] otherwise.
    pub rows: u32,
    /// Where its flows start in the single column when they are the lines of a column flex container (NaN otherwise): one whose
    /// first item is lower has that room above it, to break after.
    pub line: f64,
}

/// The parallel sets among a fill's items (`ParallelSet`), in the order of their first items, their indices counted
/// from `base`; and where the fill resumes after a box whose content overflows it (`resumes`: the first item after
/// it, counted as the sets', its end in the single column, `lift` above where the fill's items are, and whether only
/// floats overflow it).
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Flows<'a> {
    pub sets: &'a [ParallelSet],
    pub starts: &'a [u32],
    pub base: u32,
    pub resumes: &'a [(u32, f64, bool)],
    pub lift: f64,
    /// The flows (their indices in `starts`, in order) of table cells that span rows: beside their row and those after it,
    /// they do not say where their row ends (`Filling::parallel`).
    pub spans: &'a [u32],
    /// Where the content of each flow (as `starts`) ends in the single column when its item is stretched to the end of its
    /// line or row; infinite when it is not (`Filling::line_end`).
    pub naturals: &'a [f64],
    /// The rows of the flows of grids' sets (`ParallelSet::rows`), in the single column.
    pub rows: &'a [RowArea],
    /// When given, the last pieces of the stretched items of the rows a break made higher, in order, and by how much
    /// (`Filling::grid_rows`, `grow_pieces`).
    pub grown: Option<&'a std::cell::RefCell<Vec<(u32, f64)>>>,
}

impl Flows<'_> {
    /// The sets whose first items are in `range` (the items of a row of columns), counted from its start; so are the
    /// resumes.
    fn within(&self, range: std::ops::Range<usize>) -> Flows<'_> {
        let low = self.sets.partition_point(|set| (set.first as usize) < range.start);
        let high = self.sets.partition_point(|set| (set.first as usize) < range.end);
        let (from, to) = (
            self.resumes.partition_point(|&(item, ..)| (item as usize) < range.start),
            self.resumes.partition_point(|&(item, ..)| (item as usize) < range.end),
        );
        Flows { sets: &self.sets[low..high], starts: self.starts, base: range.start as u32, resumes: &self.resumes[from..to], lift: self.lift, spans: self.spans, naturals: self.naturals, rows: self.rows, grown: self.grown }
    }
}

/// Where each item goes: `placement[i]` is the column item `i` starts in and the one it ends in (a later one for an
/// item cut at column ends). The first column starts at the content box's top (its first item's top margin in it), the
/// others at their first item's border box (the margin truncated at the break, as Blink's block fragmentation does) or
/// where the item they go on with was cut. Returns the number of columns used and the smallest amount by which a
/// taller column would have kept a whole item in its column (none when every item fits), and whether a break violates a
/// block's `orphans` or `widows` (`line_break`). `tops`, when given, receives the columns' tops (from the content
/// box's top, in the single column) as [`Tops`] segments.
fn fill(
    items: &[ColumnItem],
    height: f64,
    placement: &mut [(u32, u32)],
    tops: Option<&mut Vec<Tops>>,
) -> Result<(u32, Option<f64>, bool), FlexError> {
    fill_flows(items, Flows::default(), height, placement, tops, None)
}

/// `fill` with parallel flows among the items (`flows`): each flow broken on its own from where its set starts, in
/// columns `height` apart (a break in a flow moves the rest of it to the next column's top, as a break between blocks
/// does), what follows a set below its flows. `shifts`, when given, receives what each item's top moves by in the
/// single column (and the columns' tops with it): nothing before the first set that breaks, the room its breaks took
/// after it.
fn fill_flows(
    items: &[ColumnItem],
    flows: Flows<'_>,
    height: f64,
    placement: &mut [(u32, u32)],
    mut tops: Option<&mut Vec<Tops>>,
    shifts: Option<&mut [f64]>,
) -> Result<(u32, Option<f64>, bool), FlexError> {
    if let Some(tops) = tops.as_deref_mut() {
        tops.clear();
    }
    if let Some(grown) = flows.grown {
        let mut grown = grown.borrow_mut();
        let kept = grown.partition_point(|&(piece, _)| piece < flows.base);
        grown.truncate(kept);
    }
    // Each break starts a column further on and takes at most one line back with it (`line_break`) while `orphans` and
    // `widows` are 2, two pieces before a box's block-end border and padding: a pass is at most three steps per item.
    // Larger ones take more lines back, at most twice a block (at its first break by `orphans`, at its last by
    // `widows`: after it the rest fits the next column or no line goes back), fewer each time than the block has: at most
    // `min(orphans, lines) - 2` and `min(widows, lines) - 2` steps more a block. Test builds hold every pass to it, so
    // that no test needs a clock to see a loop that is not.
    #[cfg(test)]
    let limit = 3 * items.len()
        + 2
        + items
            .iter()
            .filter(|item| item.group != NONE && item.line == 0)
            .map(|item| {
                let lines = item.lines as usize;
                lines.min(usize::from(item.orphans)).saturating_sub(2) + lines.min(usize::from(item.widows)).saturating_sub(2)
            })
            .sum::<usize>()
        + items.len() * items.iter().filter(|item| item.flags & (multicol_flags::AVOID_BREAK_BEFORE | multicol_flags::AVOID_BREAK_AFTER) != 0).count();
    // Whatever goes wrong, no fill holds a page: one is about three steps a piece (above), a run of pieces that avoid
    // breaks between them walked again once at most when a break goes back before them.
    let budget = 8 * items.len() + 64;
    #[cfg(test)]
    let budget = FILL_BUDGET.get().unwrap_or(budget);
    let (mut moved, mut column_tops) = (Vec::new(), Vec::new());
    if !flows.sets.is_empty() || items.iter().any(|item| item.flags & OWN_HEIGHT != 0) {
        moved.try_reserve(items.len()).map_err(|_| FlexError::AllocationFailed)?;
        moved.resize(items.len(), 0.0);
        column_tops.try_reserve(items.len()).map_err(|_| FlexError::AllocationFailed)?;
        column_tops.resize(items.len(), 0.0);
    }
    let mut filling = Filling {
        items,
        flows,
        height,
        moved,
        column_tops,
        // A column shorter than 1/64 px cuts nothing: every cut moves the content on by at least that.
        cuts: height >= crate::text::unit(),
        placement,
        tops,
        shifts,
        shortage: None,
        violating: false,
        lead_avoids: false,
        taken: Vec::new(),
        in_line: false,
        own_tops: Vec::new(),
        ahead: None,
        reached: 0,
        broke: None,
        budget,
        walked: 0,
        spent: false,
        #[cfg(test)]
        limit,
        #[cfg(test)]
        steps: 0,
    };
    filling.record(Tops { column: 0, top: 0.0, step: 0.0 })?;
    let start = At { column: 0, top: 0.0, start: 0, shift: 0.0, open: 0, above: false };
    let (end, _) = filling.run(0..items.len(), start, 0..flows.sets.len(), false, false)?;
    Ok((end.column.max(filling.reached) + u32::from(!items.is_empty()), filling.shortage, filling.violating))
}

/// Where a fill is: its column, the column's top in the single column, the column's first item (after a set, its join:
/// no break goes inside it), and what the items' tops move by (`fill_flows`); `open`, the column's first item, before a
/// set filled in it too, as far back as a break to avoid may go; `above`, of a flow's, whether its first item is below the
/// top of the row it is in (its margin, its alignment): it may break there with nothing else above it.
#[derive(Clone, Copy, Debug)]
struct At {
    column: u32,
    top: f64,
    start: usize,
    shift: f64,
    open: usize,
    above: bool,
}

impl At {
    /// Whether something is in the column before item `index`, for a break there to leave it.
    fn holds_before(&self, index: usize) -> bool {
        index > self.start || index == self.start && self.above
    }
}

/// A fill in progress (`fill_flows`).
struct Filling<'a, 'b> {
    items: &'a [ColumnItem],
    flows: Flows<'a>,
    height: f64,
    cuts: bool,
    placement: &'b mut [(u32, u32)],
    tops: Option<&'b mut Vec<Tops>>,
    shifts: Option<&'b mut [f64]>,
    shortage: Option<f64>,
    violating: bool,
    /// Whether the break before the flow filled next is one to avoid: its set's, or its row's in a grid.
    lead_avoids: bool,
    /// The columns that something not to be cut overflows, in order (not in a flow): each with how much it and those before it
    /// are overflowed by, and where what overflows it ends.
    taken: Vec<(u32, f64, f64)>,
    /// The flow `run` is about to fill is a line of a column flex container: its first item's bottom margin takes the whole
    /// container to the next column when it does not fit (`row_breaks_first`), never that item alone.
    in_line: bool,
    /// What each item placed so far moved by, with parallel sets or a box's own height (for `OWN_HEIGHT`; empty
    /// without), and the top of the column it starts in.
    moved: Vec<f64>,
    column_tops: Vec<f64>,
    /// With resumes (`Flows::resumes`): the columns' tops so far, the last column an overflow reached past the one the
    /// fill went back to (whose tops are known) and whether only floats did, and the last column any piece reached.
    own_tops: Vec<Tops>,
    ahead: Option<(u32, bool)>,
    reached: u32,
    /// The last break the fill took outside a flow: the item after it and the column it starts (`resume_at` does not
    /// take that item back before that column).
    broke: Option<(usize, u32)>,
    /// The steps the fill may take (`fill_flows`), those it took, and whether it took them all: what is left then goes
    /// on in the column it is in, unbroken.
    budget: usize,
    walked: usize,
    spent: bool,
    #[cfg(test)]
    limit: usize,
    #[cfg(test)]
    steps: usize,
}

impl Filling<'_, '_> {
    fn record(&mut self, segment: Tops) -> Result<(), FlexError> {
        if let Some(tops) = self.tops.as_deref_mut() {
            tops.try_reserve(1).map_err(|_| FlexError::AllocationFailed)?;
            tops.push(segment);
        }
        if !self.flows.resumes.is_empty() || !self.moved.is_empty() {
            self.own_tops.try_reserve(1).map_err(|_| FlexError::AllocationFailed)?;
            self.own_tops.push(segment);
        }
        Ok(())
    }

    /// Back to the column a box whose content overflows it ends in, before item `index` that follows it (a resume of
    /// `Flows::resumes`): Blink goes on with what follows a box from where it ends, its overflow in the columns it
    /// reaches beside it (WPT css-break `overflowed-block-with-room-after-000`: a block 30 high after a box 70 high
    /// whose child is 200 high, in columns 100 high, is at 70 in the first, the child in both). The columns after that
    /// one keep their tops (`ahead`).
    fn resume_at(&mut self, index: usize, at: &mut At) {
        let resumes = self.flows.resumes;
        let Ok(found) = resumes.binary_search_by_key(&(index as u64 + u64::from(self.flows.base)), |&(item, ..)| u64::from(item)) else {
            return;
        };
        let (_, end, floats) = resumes[found];
        let end = end - self.flows.lift + at.shift;
        // (Not before the column the fill's last break started when that break was before this item: what follows a
        // break is after it, wherever the box before ends; else a break gone back to it for one to avoid is taken back
        // again. One inside the box does not hold it: it goes on from the box's end, before that break, as Blink does.)
        let floor = self.broke.filter(|&(item, _)| index == item).map_or(0, |(_, column)| column);
        let (mut low, mut high) = (floor, at.column);
        while low < high {
            let middle = low + (high - low).div_ceil(2);
            if top_of(&self.own_tops, middle) <= end + 1e-9 {
                low = middle;
            } else {
                high = middle - 1;
            }
        }
        if low < at.column {
            let top = top_of(&self.own_tops, low);
            self.reached = self.reached.max(at.column);
            self.ahead = Some((self.reached, self.ahead.map_or(floats, |(_, own)| own && floats)));
            (at.column, at.top) = (low, top);
            (at.start, at.open) = (index.saturating_sub(1), index.saturating_sub(1));
        }
    }

    /// The known top of `column` when an overflow reached it before the fill went back (`resume_at`), and whether only
    /// floats did.
    fn known_top(&mut self, column: u32) -> Option<(f64, bool)> {
        match self.ahead {
            Some((ahead, floats)) if column <= ahead => Some((top_of(&self.own_tops, column), floats)),
            Some(_) => {
                self.ahead = None;
                None
            }
            None => None,
        }
    }

    fn short(&mut self, short: f64) {
        self.shortage = Some(self.shortage.map_or(short, |known: f64| known.min(short)));
    }

    /// Something not to be cut goes down to `bottom` in `column`, whose top is `top`: past its end, as `took` counts it.
    fn take(&mut self, column: u32, top: f64, bottom: f64) -> Result<(), FlexError> {
        let more = bottom - top - self.height;
        if more <= 1e-9 {
            return Ok(());
        }
        let same = self.taken.last().is_some_and(|last| last.0 >= column);
        let before = self.taken.len().checked_sub(1 + usize::from(same)).and_then(|at| self.taken.get(at)).map_or(0.0, |last| last.1);
        if same {
            let last = self.taken.last_mut().expect("one");
            if last.0 == column {
                (last.1, last.2) = (last.1.max(before + more), last.2.max(bottom));
            }
        } else {
            self.taken.try_reserve(1).map_err(|_| FlexError::AllocationFailed)?;
            self.taken.push((column, before + more, bottom));
        }
        Ok(())
    }

    /// How much lower than their ends what is not to be cut went in the columns from `from` to before `to`, one after the other:
    /// a box of a height of its own that goes on after them has as much less of it left (Edge 159, probed: in columns 100 high, a
    /// box 180 high around one 150 high ends 30 down the second).
    fn took(&self, from: u32, to: u32) -> f64 {
        let until = |column: u32| self.taken[..self.taken.partition_point(|taken| taken.0 < column)].last().map_or(0.0, |taken| taken.1);
        (until(to) - until(from)).max(0.0)
    }

    /// The latest break before piece `index`, after the column's first piece (`start`) and the first of the pieces
    /// being filled (`range`, a flow's), that nothing asks to avoid: Blink 158 breaks at its most appealing breakpoint,
    /// the latest of them (`kBreakAppealPerfect` over `kBreakAppealViolatingBreakAvoid`; WPT css-break
    /// `break-between-avoid-000`: a block 50 high after which `break-before: avoid` asks for no break goes on to the next
    /// column with the one after it). Before a piece that is no box's block-end border nor own height past its
    /// content, nor in a set of `range` after its first piece, a line only where `orphans` and `widows` keep. None: the
    /// break stays where it is.
    /// `loose`: between two lines `orphans` or `widows` do not allow it between as well, better than one to avoid (Blink's
    /// `kBreakAppealViolatingOrphansAndWidows`), in a block that starts in the column, which columns are not made taller for (Edge 159, probed).
    fn earlier_break(&self, index: usize, start: usize, range: std::ops::Range<usize>, loose: bool) -> Option<usize> {
        let (items, base) = (self.items, self.flows.base as usize);
        (start.max(range.start) + 1..index).rev().find(|&at| {
            let item = &items[at];
            !avoids_break_before(items, at)
                && !item.tail
                && item.flags & OWN_HEIGHT == 0
                && (item.group == NONE || item.line == 0 || loose && item.line as usize <= at - start || {
                    let line = item.line as usize;
                    line.min(at - start) >= usize::from(item.orphans) && (item.lines as usize).saturating_sub(line) >= usize::from(item.widows)
                })
                && !self
                    .flows
                    .sets
                    .iter()
                    .take_while(|set| (set.first as usize) < at + base)
                    .any(|set| (set.join as usize) >= at + base && (set.join as usize) < range.end + base)
        })
    }

    /// The piece before a box's block-end border and padding, `index`, that goes on with them: the last of its content. None when
    /// the box's own height goes on past that (one it ends right at is not between them: Chromium 152, probed: 70 down columns
    /// 100 high, a block 20 high kept whole goes on with the 60 of padding under it in a box as high as it, one 10 high does not).
    fn last_piece(&self, index: usize) -> Option<usize> {
        let before = index.checked_sub(1)?;
        let own = &self.items[before];
        let goes_on = self.items[index].flags & EMPTY != 0 || own.flags & OWN_HEIGHT != 0 && own.sliceable;
        if goes_on || own.flags & OWN_HEIGHT == 0 {
            return (!goes_on).then_some(before);
        }
        // (`end_piece`: what ends there is before it.)
        Some(before.checked_sub(1).filter(|&content| (self.items[content].bottom() - own.top).abs() <= 1e-9).unwrap_or(before))
    }

    /// Back to piece `target` before sets already filled in `at`'s column (from the first of this run's, `filled`): they
    /// are filled again from `target`, the items' tops moved as they were there (Blink 158 breaks before a flex line or
    /// a grid row, or a table row, when a break after it is to avoid: WPT css-break `table/break-avoidance-001`).
    fn back_to(&self, target: usize, at: &mut At, sets: &mut std::ops::Range<usize>, filled: usize) {
        let base = self.flows.base as usize;
        let mut set = filled;
        while set < sets.start && (self.flows.sets[set].first as usize) < target + base {
            set += 1 + self.flows.sets[set].inner as usize;
        }
        if set < sets.start {
            sets.start = set;
            if let Some(&shift) = self.moved.get(target) {
                at.shift = shift;
            }
        }
    }

    /// The column `at` goes on to, its first item `target`: the next column at that item's border box (`parallel`
    /// false) or, in a flow, the next one `height` lower, the rest of the flow moved up to it.
    fn next_column(&mut self, at: &mut At, target: usize, parallel: bool) -> Result<(), FlexError> {
        self.next_column_from(at, target, self.items[target].top, parallel)
    }

    /// `next_column`, the column starting at `from` in the single column and not at its first item (a grid's row).
    fn next_column_from(&mut self, at: &mut At, target: usize, from: f64, parallel: bool) -> Result<(), FlexError> {
        at.column += 1;
        (at.start, at.open, at.above) = (target, target, false);
        if parallel {
            // (Below the block-start border and padding of the `clone` boxes the break is inside.)
            at.top += self.height;
            at.shift = at.top + self.items[target].clone_head - from;
        } else if let Some((known, floats)) = self.known_top(at.column) {
            // A column an overflow reached: its top kept, what follows moved up to it; below floats' pieces there when
            // the single column put it below them (its clearance, which Blink gives it in that column).
            at.top = known;
            let up = known + self.items[target].clone_head - from;
            at.shift = if floats { at.shift.max(up) } else { up };
            // (Below floats that go on in the columns after it, in the one that clearance reaches: WPT CSS2
            // `floats-clear-multicol-002`, a box that clears floats 250 high in columns 100 high is 50 down the third.)
            while floats && self.height > 0.0 && from + at.shift - at.top >= self.height - 1e-9 {
                let Some((next, _)) = self.known_top(at.column + 1) else {
                    break;
                };
                (at.column, at.top) = (at.column + 1, next);
                at.shift = at.shift.max(next + self.items[target].clone_head - from);
            }
        } else {
            // (Below the block-start border and padding of the `clone` boxes the break is inside.)
            at.top = from + at.shift - self.items[target].clone_head;
            self.record(Tops { column: at.column, top: at.top, step: 0.0 })?;
        }
        self.reached = self.reached.max(at.column);
        Ok(())
    }

    /// Fills the items `range` from `at` (the sets `sets` among them), in a flow when `parallel` (a forced break after
    /// the item before the flow's set: `after`). Returns where the fill ends and whether it broke before the range's
    /// first item.
    fn run(
        &mut self,
        range: std::ops::Range<usize>,
        mut at: At,
        mut sets: std::ops::Range<usize>,
        parallel: bool,
        after: bool,
    ) -> Result<(At, bool), FlexError> {
        let (items, height, base) = (self.items, self.height, self.flows.base as usize);
        let filled = sets.start;
        // (Of a flow: `lead_avoids`, which the sets in it change.)
        let leads = self.lead_avoids;
        let in_line = std::mem::take(&mut self.in_line);
        let mut broke_first = false;
        let mut index = range.start;
        while index < range.end {
            // Past its budget the fill breaks no more: what is left stays in the column it is in.
            self.walked += 1;
            if self.walked > self.budget && !self.spent {
                self.spent = true;
                #[cfg(test)]
                assert!(FILL_BUDGET.get().is_some(), "fill: past its budget of {} steps for {} items", self.budget, items.len());
            }
            if !parallel && !self.flows.resumes.is_empty() && !self.spent {
                self.resume_at(index, &mut at);
            }
            // A flow's first item below its set's top goes on in the columns its offset reaches (a grid item in a later
            // row than the set's first), from where it is in them; a set in it, with its first row or line.
            if parallel && index == range.start && height > 0.0 {
                let nested = self.flows.sets[sets.clone()].first().filter(|set| set.first as usize - base == index);
                let top = nested.map_or(items[index].top, |set| self.row_top(set, self.row_from(set, 0))) + at.shift;
                if top >= at.top + height {
                    let more = ((top - at.top) / height).floor().clamp(0.0, f64::from(MAX_SLICED_COLUMNS)) as u32;
                    at.column += more;
                    at.top += f64::from(more) * height;
                    if top > at.top + 1e-9 {
                        at.start = index.saturating_sub(1).min(at.start);
                    }
                    at.open = at.start;
                }
            }
            if sets.start < sets.end && self.flows.sets[sets.start].first as usize - base == index {
                let set = self.flows.sets[sets.start];
                let before = if index == range.start { after } else { items[index - 1].flags & multicol_flags::BREAK_AFTER != 0 };
                // A break before it to avoid (a flex line's or grid row's item's `break-before: avoid`, the item
                // before's `break-after: avoid`) goes before an earlier piece of the column when one may take it.
                if index > at.start
                    && !self.spent
                    && !before
                    && items[index].flags & multicol_flags::BREAK_BEFORE == 0
                    && avoids_break_before(items, index)
                    // (Not for a grid's row that starts where the column ends, which nothing breaks before: Edge 159, probed.)
                    && !(self.of_grid(&set) && items[index].top + at.shift >= at.top + height - 1e-9)
                    && self.breaks_first(sets.start, at, before)
                {
                    if let Some(earlier) = [false, true].into_iter().find_map(|loose| self.earlier_break(index, at.open, range.clone(), loose)) {
                        self.back_to(earlier, &mut at, &mut sets, filled);
                        self.next_column(&mut at, earlier, parallel)?;
                        self.broke = (!parallel).then_some((earlier, at.column)).or(self.broke);
                        index = earlier;
                        continue;
                    }
                    self.violating = true;
                }
                // (With the room above the first line of its container: `ParallelSet::kept`.)
                if set.kept > 0.0
                    && set.rows != NONE
                    && index > range.start
                    && at.holds_before(index - 1)
                    && !before
                    && !self.spent
                    && self.breaks_first(sets.start, at, before)
                {
                    self.next_column(&mut at, index - 1, parallel)?;
                    self.broke = (!parallel).then_some((index - 1, at.column)).or(self.broke);
                    broke_first |= index - 1 == range.start;
                    index -= 1;
                    continue;
                }
                // (With the edges of the container whose lines these are: `AFTER_START`.)
                if items[index].flags & AFTER_START != 0 && index > range.start && at.holds_before(index) && !before && !self.spent {
                    let flows = self.row_from(&set, 0);
                    let starts = set.flows as usize..(set.flows + set.count) as usize;
                    let short = flows.into_iter().any(|flow| {
                        let start = self.flows.starts[starts.clone()][flow] as usize - base;
                        let stop = self.flows.starts[starts.clone()].get(flow + 1).map_or(set.join as usize, |&next| next as usize) - base;
                        self.margin_after_room(start..stop, &at)
                    });
                    let target = self.container_start(index, range.start);
                    if short && target < index && at.holds_before(target) {
                        self.next_column(&mut at, target, parallel)?;
                        self.broke = (!parallel).then_some((target, at.column)).or(self.broke);
                        broke_first |= target == range.start;
                        index = target;
                        continue;
                    }
                }
                let (end, pushed) = self.parallel(sets.start, at, parallel, before)?;
                broke_first |= pushed && index == range.start;
                at = end;
                index = set.join as usize - base + 1;
                sets.start += 1 + set.inner as usize;
                continue;
            }
            #[cfg(test)]
            {
                self.steps += 1;
                assert!(self.steps <= self.limit, "fill: {} steps for {} items", self.steps, items.len());
            }
            let item = &items[index];
            let sliced = item.sliceable && self.cuts;
            let mut within = false;
            let mut began: Option<(u32, f64)> = None;
            // A box's own height ends no further below its first piece than it is high: the room its content took
            // more is taken from it (`OWN_HEIGHT`).
            // (Not a table's border spacing, right under its last row wherever that goes.)
            if item.flags & (OWN_HEIGHT | SPACING) == OWN_HEIGHT
                && let Some(first) = (item.line as usize).checked_sub(base).filter(|&first| first < index)
                && let Some(&moved) = self.moved.get(first)
            {
                let most = item.flags & OWN_HEIGHT_MOST != 0;
                // (How far its content may take it past its own height.)
                let least = if item.flags & OWN_HEIGHT_LEAST != 0 { item.height } else { f64::INFINITY };
                if parallel {
                    // (A flow's columns are `height` apart: as high below its first piece as the box is.)
                    at.shift = if most { at.shift.min(moved) } else { moved.max(at.shift - least) };
                } else {
                    // Its columns start where their first pieces do: its end is as far below its first piece, the
                    // columns it took counted whole, as it is high (Chromium 152, probed on a block with a border
                    // broken between two columns).
                    let column = f64::from(self.placement[first].0);
                    let from = items[first].top + moved - self.column_tops[first];
                    // It ended in a column before the one a forced break took its content to: what follows goes on from
                    // there, that content beside it (Chromium 152, probed: a block 50 high in columns 100 high whose child
                    // starts the second, what follows 50 below its top in the first; so does one that ends right at a
                    // column's end, its bottom margin cut there).
                    let below = from + item.top + item.height - items[first].top - (f64::from(at.column) - column) * height;
                    let past = at.column.saturating_sub(self.placement[first].0);
                    if past > 0 && !most && item.flags & OWN_HEIGHT_LEAST == 0 && !self.spent && height > 0.0 && below < 1e-9 {
                        let back = (((-below / height).floor() as u32).saturating_add(1)).min(past);
                        let floats = self.ahead.is_some_and(|(_, floats)| floats);
                        self.ahead = Some((self.reached.max(at.column), floats));
                        self.reached = self.reached.max(at.column);
                        at.column -= back;
                        at.top = top_of(&self.own_tops, at.column);
                        (at.start, at.open) = (index - 1, index - 1);
                    }
                    // (Consumed whole before this column, its height past its content ends at its top: Chromium 152,
                    // probed: a block 100 high in columns 100 high whose second child a
                    // forced break puts in the second, what follows at that one's top.)
                    // (What is not to be cut and overflowed those columns took of it as far as it goes: `took`.)
                    let took = self.took(self.placement[first].0, at.column);
                    let end = (from + item.top - items[first].top - (f64::from(at.column) - column) * height - took)
                        .max(if most { 0.0 } else { -item.height });
                    let over = item.top + at.shift - at.top - end;
                    at.shift -= if most { over.max(0.0) } else { over.min(least) };
                }
                // Consumed whole, it ends in the column its height reaches, as far into it as that height goes on
                // past the columns before, as Blink's fragments of it fill each column (Chromium 152, probed:
                // a box 180 high in columns 50 high whose second child goes on in the
                // second, the margin 30 above it truncated at the break, ends 30 into the fourth).
                // (Past what overflowed this one, its height goes on at the next one's top; from there, when it starts above.)
                if !parallel
                    && !most
                    && !self.spent
                    && self.ahead.is_none()
                    && let Some(&(column, _, bottom)) = self.taken.last()
                    && column == at.column
                    && item.top + item.height + at.shift > bottom + 1e-9
                {
                    self.record(Tops { column: at.column + 1, top: bottom, step: 0.0 })?;
                    began = (item.top + at.shift < bottom - 1e-9).then_some((at.column, at.top));
                    if began.is_none() {
                        at.shift = at.shift.max(bottom - item.top);
                    }
                    (at.column, at.top) = (at.column + 1, bottom);
                    self.reached = self.reached.max(at.column);
                    (at.start, at.open) = (index, index);
                }
                // (Ended by what overflows this column: it ends there with it, and what follows it is in the next one.)
                within = !parallel
                    && self.ahead.is_none()
                    && self.taken.last().is_some_and(|&(column, _, bottom)| column == at.column && item.top + item.height + at.shift <= bottom + 1e-9);
                let past = item.top + at.shift - at.top;
                if !within && !most && !self.spent && height > 0.0 && (parallel || self.ahead.is_none()) && past > height + 1e-9 {
                    let more = (((past - 1e-9) / height).floor() as u32).min(MAX_SLICED_COLUMNS.saturating_sub(at.column));
                    if more > 0 {
                        if !parallel {
                            self.record(Tops { column: at.column + 1, top: at.top + height, step: height })?;
                        }
                        at.top += f64::from(more) * height;
                        at.column += more;
                        self.reached = self.reached.max(at.column);
                        (at.start, at.open) = (index, index);
                    }
                }
            }
            if item.flags & SPACING != 0 && height > 0.0 {
                let under = items.get(index + 1).filter(|next| next.tail).map_or(0.0, |next| next.height);
                let over = item.top + at.shift + item.height + under + item.clone_tail - at.top - height;
                at.shift -= over.clamp(0.0, item.height);
            }
            let top = item.top + at.shift;
            // (Right at the column's top, what is above it takes nothing there: a break before it leaves it no more room, and
            // Blink makes none for it alone. Chromium 152, probed: a box 120 high under an empty one, in columns 100 high.)
            // (Under the edges each column starts with, `clone` ones or a repeated header, too.)
            let highest = top <= at.top + item.clone_head + 1e-9;
            // The block-end border and padding of the `clone` boxes it is in, which end its column too.
            let reserve = item.clone_tail;
            if !within && (index > at.start || at.above && !broke_first && index == range.start && index == at.start) && !self.spent {
                let forced = item.flags & multicol_flags::BREAK_BEFORE != 0
                    || if index == range.start { after } else { items[index - 1].flags & multicol_flags::BREAK_AFTER != 0 }
                    || item.flags & TALL_AVOID != 0 && top > at.top + 1e-9;
                let margin = if item.flags & MARGIN_FITS != 0 && !(in_line && index == range.start) { item.margin_after.max(0.0) } else { 0.0 };
                // (A lower item's edges, and what is kept whole under them does not fit there: `row_breaks_first`.)
                let under = items[index..range.end].get(1).filter(|next| at.above && index == range.start && next.flags & UNDER_EDGES != 0);
                let used = under.map_or(top + item.height + margin + reserve, |next| next.bottom() + at.shift + next.clone_tail) - at.top;
                // The first item of a column flex container, too low by its margin alone (`AFTER_START`).
                let first_kept = item.flags & AFTER_START != 0 && margin > 0.0 && !forced && used - margin <= height + 1e-9;
                let container = if first_kept { self.container_start(index, range.start) } else { index };
                // An item that may be cut goes to the next column only when it starts past this one's end.
                let breaks = if sliced {
                    forced
                        || top >= at.top + height - reserve - 1e-9
                        || top + item.head > at.top + height - reserve + 1e-9 && top > at.top + 1e-9
                } else {
                    // (Nor one beside the edges above it, a legend in its fieldset's border: nothing is above it; WPT css-break
                    // `fieldset-003`.)
                    let beside = item.flags & UNDER_EDGES != 0 && index == at.start + 1 && item.top < items[index - 1].bottom() - 1e-6;
                    forced
                        || !highest
                            && used > height + 1e-9
                            && !(item.tail && item.clone_end > 0.0)
                            && !item.stays(top, at.top + height)
                            && !beside
                            && (container == index || at.holds_before(container))
                };
                if breaks {
                    // A line of a split block may take lines before it along (`orphans`, `widows`): the column starts
                    // there, and they are placed again in it.
                    let mut target = container;
                    if !forced && sliced {
                        self.short(used - height);
                    } else if !forced {
                        self.short(used - height);
                        if item.group != NONE {
                            let violates;
                            (target, violates) = line_break(items, index, at.start);
                            self.violating |= violates;
                        } else if item.tail
                            && let Some(before) = self.last_piece(index)
                            && before > at.start
                        {
                            // A break before a box's block-end border and padding is a last resort: its last piece goes
                            // on to the next column with them when something stays in this one (Edge 158, `column-fill:
                            // auto` 60 high: two blocks 30 high in a box with a 10 px bottom border, the second and the
                            // border in the second column), `orphans` and `widows` kept when that piece is a line. Not
                            // the box's own height past its content, which ends the column (Chromium 152, probed: a box
                            // 170 high 30 down the first, its border at the third's top).
                            target = if items[before].group != NONE {
                                let violates;
                                (target, violates) = line_break(items, before, at.start);
                                self.violating |= violates;
                                target
                            } else {
                                before
                            };
                        }
                    }
                    // One to avoid goes before an earlier piece of the column when one may take it; else, when `orphans` or
                    // `widows` took it to the block's first line, back before the line that does not fit: a break they do not
                    // allow is better than one to avoid (Blink's `kBreakAppealViolatingOrphansAndWidows` over
                    // `kBreakAppealViolatingBreakAvoid`; Edge 159, WPT css-break `grid/grid-item-fragmentation-035`, `-036`).
                    // (Nor before the edges above what is kept whole at the column's top: they would be there again.)
                    let edges_first = items[target].flags & UNDER_EDGES != 0
                        && target.checked_sub(1).is_some_and(|edges| items[edges].top + at.shift <= at.top + 1e-9);
                    if !forced && target > at.start && !edges_first && if parallel && target == range.start { leads } else { avoids_break_before(items, target) } {
                        let own_line = items[index].group != NONE && items[index].line > 0 && target < index && items[target].group == items[index].group;
                        let flow_first = parallel && !leads && target > range.start && range.start > at.start;
                        let looser = |filling: &Self, at: &At| filling.earlier_break(target, at.open, range.clone(), true).filter(|_| !own_line && !flow_first);
                        if let Some(earlier) = self.earlier_break(target, at.open, range.clone(), false).or_else(|| looser(self, &at)) {
                            target = earlier;
                            self.back_to(target, &mut at, &mut sets, filled);
                        } else if flow_first {
                            // (Before the flow, and so before the whole row it is in: its caller fills that again.)
                            target = range.start;
                            self.back_to(target, &mut at, &mut sets, filled);
                        } else if own_line {
                            target = index;
                            self.violating = true;
                        } else {
                            // (None: this one is taken, which columns balanced over it are made taller to have no need of.)
                            self.violating = true;
                        }
                    }
                    self.next_column(&mut at, target, parallel)?;
                    self.broke = (!parallel).then_some((target, at.column)).or(self.broke);
                    broke_first |= target == range.start;
                    index = target;
                    // (Back before a set: it is filled again from the next column.)
                    if sets.start < sets.end && self.flows.sets[sets.start].first as usize - base == index {
                        continue;
                    }
                } else if highest {
                    // (A break to avoid after it may still go before it: Chromium 152, probed.)
                    at.start = index;
                }
            }
            // The item the column goes on with (an earlier line, when the break went back).
            let item = &items[index];
            let sliced = item.sliceable && self.cuts && !within;
            let (first, first_top) = began.unwrap_or((at.column, at.top));
            // What follows it in a flow moves by more than it does (its cuts' `clone` costs).
            let mut grown = 0.0;
            if sliced {
                // Cut at each column's end until the rest fits: counted, not walked, and one segment of tops for all
                // the columns it runs into, so that a pass costs one step per item however many columns it reaches.
                // In `clone` boxes each column holds less of it, their border and padding at both its ends (none
                // when that leaves no room: cut as without them).
                let (reserve, repeat) =
                    if height - item.clone_tail - item.clone_head < crate::text::unit() { (0.0, 0.0) } else { (item.clone_tail, item.clone_head) };
                let step = height - reserve - repeat;
                let own = item.clone_end.min(reserve);
                let over = item.bottom() + at.shift - at.top - (height - reserve + own) - 1e-9;
                if over > 0.0 {
                    let cuts = (over / step).ceil().min(f64::from(MAX_SLICED_COLUMNS.saturating_sub(at.column))) as u32;
                    if cuts > 0 {
                        // What its last column holds of it, the least any of them lacks: not what is left when the columns'
                        // height is a content's share rounded to 1/64 px, up to that much for each of them.
                        let rest = over + 1e-9 - f64::from(cuts - 1) * step;
                        if rest > f64::from(cuts) * crate::text::unit() {
                            self.short(rest);
                        }
                        if parallel {
                            // A flow's columns are `height` apart: what follows it in the flow goes down by the costs of
                            // its cuts (its own fragments: `place_pieces`, from its own height).
                            at.top += f64::from(cuts) * height;
                            grown = f64::from(cuts) * (reserve + repeat);
                        } else if let Some((ahead, _)) = self.ahead.filter(|&(ahead, _)| at.column < ahead) {
                            // Into columns an overflow reached: their tops kept, past them on from the last.
                            let known = (at.column + cuts).min(ahead);
                            let into = top_of(&self.own_tops, known);
                            let cut = at.top + f64::from(known - at.column) * step;
                            if at.column + cuts > ahead {
                                self.ahead = None;
                                self.record(Tops { column: known + 1, top: into + step, step })?;
                            }
                            grown += into - cut;
                            at.top = into + f64::from(at.column + cuts - known) * step;
                        } else {
                            self.record(Tops { column: at.column + 1, top: at.top + step, step })?;
                            at.top += f64::from(cuts) * step;
                        }
                        at.column += cuts;
                        self.reached = self.reached.max(at.column);
                        (at.start, at.open) = (index, index);
                    }
                }
            }
            self.placement[index] = (first, at.column);
            if !parallel && !item.sliceable && height > 0.0 {
                self.take(at.column, at.top, item.bottom() + at.shift)?;
            }
            if let Some(shifts) = self.shifts.as_deref_mut() {
                shifts[index] = at.shift;
            }
            if let Some(moved) = self.moved.get_mut(index) {
                *moved = at.shift;
                self.column_tops[index] = first_top;
            }
            at.shift += grown;
            index += 1;
        }
        Ok((at, broke_first))
    }

    /// The first piece of the column flex container piece `index` is the first item of, or the room above it (`AFTER_START`),
    /// no further back than `least`.
    fn container_start(&self, mut index: usize, least: usize) -> usize {
        while index > least && self.items[index].flags & AFTER_START != 0 {
            index -= 1;
        }
        index
    }

    /// Whether the first item of a column flex container's line, the pieces `line`, the room above it before it, is kept whole
    /// and fits in `at`'s column but for its bottom margin (`AFTER_START`).
    fn margin_after_room(&mut self, line: std::ops::Range<usize>, at: &At) -> bool {
        let room = self.items[line.start].flags & MARGIN_FITS == 0;
        let Some(item) = self.items[line].get(usize::from(room)).filter(|item| item.flags & MARGIN_FITS != 0 && (!room || item.flags & AFTER_START != 0)) else {
            return false;
        };
        let (used, margin) = (item.bottom() + at.shift - at.top, item.margin_after.max(0.0));
        let short = self.height > 0.0 && margin > 0.0 && used <= self.height + 1e-9 && used + margin > self.height + 1e-9;
        if short {
            self.short(used + margin - self.height);
        }
        short
    }

    /// Whether a flow of set `index` breaks before its first piece in the column `at` (a forced break after the item
    /// before the set: `after`), as the fill would break it: Blink breaks before a whole flex line or grid row when one
    /// of its items does (`FlexLayoutAlgorithm`, `GridLayoutAlgorithm`: `BreakBeforeRow`). An item of one piece breaks
    /// before when its block-end margin does not fit after it: Blink places an item with its margins, not truncated at
    /// the break as a block's (Edge 158, WPT css-break `flexbox/increase-fragmentainer-size-flex-item-trailing-margin`:
    /// a flex line with an item 50 high and 10 below it, 40 down in columns 90 high, is in the second column).
    fn breaks_first(&mut self, index: usize, at: At, after: bool) -> bool {
        let set = self.flows.sets[index];
        // (Of a grid's items, those in the highest row: `grid_rows`.)
        let flows = self.row_from(&set, 0);
        self.row_breaks_first(index, flows, index + 1, at, after)
    }

    /// `breaks_first` for the flows `flows` of set `index`, the sets nested in them from `nested` on.
    fn row_breaks_first(&mut self, index: usize, flows: std::ops::Range<usize>, mut nested: usize, at: At, after: bool) -> bool {
        let (items, height, base) = (self.items, self.height, self.flows.base as usize);
        let set = self.flows.sets[index];
        let starts = &self.flows.starts[set.flows as usize..(set.flows + set.count) as usize];
        let first = starts[flows.start] as usize - base;
        let end = index + 1 + set.inner as usize;
        let highest = !after && self.row_top(&set, flows.clone()) + at.shift <= at.top + self.repeated_above(&set) + 1e-9;
        let mut breaks = false;
        // (What a line or a row that may be cut lacks is what its highest item does: Edge 159, probed.)
        let mut lack = 0.0f64;
        for flow in flows {
            let start = starts[flow] as usize - base;
            let stop = starts.get(flow + 1).map_or(set.join as usize, |&next| next as usize) - base;
            // Whether an item of one piece does not fit with its margin, and does without.
            let short_of = |filling: &mut Self, item: &ColumnItem, forced: bool| {
                let (top, used) = (item.top + at.shift, item.bottom() + at.shift - at.top);
                let margin = if stop == start + 1 { item.margin_after.max(0.0) } else { 0.0 };
                let short = height > 0.0 && margin > 0.0 && top < at.top + height && used <= height + 1e-9 && used + margin > height + 1e-9;
                if short && !forced && !highest {
                    filling.short(used + margin - height);
                }
                short && !highest
            };
            // (A flex item below its line's top breaks there, not its line, but for its margin: Edge 159 and Chromium 152,
            // probed; WPT css-break `flexbox/multi-line-row-flex-fragmentation-016`.)
            let line = match self.flows.rows.get((set.rows as usize).saturating_add(flow)) {
                Some(row) if row.line => row.top,
                Some(_) => f64::NAN,
                None => set.line,
            };
            if items[start].top > line + 1e-6 && items[start].flags & multicol_flags::BREAK_BEFORE == 0 && !after {
                breaks |= short_of(self, &items[start], false) || !highest && self.margin_after_room(start..stop, &at);
                continue;
            }
            while nested < end && (self.flows.sets[nested].first as usize - base) < start {
                nested += 1 + self.flows.sets[nested].inner as usize;
            }
            if nested < end && self.flows.sets[nested].first as usize - base == start {
                breaks |= self.breaks_first(nested, at, after);
                continue;
            }
            let item = &items[start];
            let top = item.top + at.shift;
            let forced = after || item.flags & multicol_flags::BREAK_BEFORE != 0 || item.flags & TALL_AVOID != 0 && top > at.top + 1e-9;
            // (A flow below the set's top past the column's end goes on in the next columns: `run`. A grid's item takes its row
            // along, but one that may be cut right at the end: Chromium 152, probed.)
            if start != first && height > 0.0 && top >= at.top + height {
                let row = self.flows.rows.get((set.rows as usize).saturating_add(flow)).is_some_and(|row| !row.line);
                breaks |= forced || row && !highest && !(item.sliceable && self.cuts && top <= at.top + height + 1e-9);
                // (One beside the first, at the column's end as it is, breaks with it, and lacks its height too.)
                if item.top <= items[first].top + 1e-6 {
                    lack = lack.max(top + item.height - at.top - height);
                }
            } else if item.sliceable && self.cuts {
                // (With the block-end border and padding of the `clone` boxes it is in, as `run` breaks it.)
                let end = at.top + height - item.clone_tail;
                breaks |= forced || !highest && (top >= end - 1e-9 || top + item.head > end + 1e-9 && top > at.top + 1e-9);
                if breaks && !forced {
                    lack = lack.max(top + item.height - end);
                }
            } else {
                // (Edges, and what is kept whole under them does not fit there: `collect_pieces`.)
                let under = items[start..stop].get(1).filter(|next| next.flags & UNDER_EDGES != 0 && top > at.top + 1e-9);
                let lowest = under.unwrap_or(item);
                let used = lowest.bottom() + at.shift + lowest.clone_tail - at.top;
                if !forced && !highest && used > height + 1e-9 {
                    self.short(used - height);
                }
                breaks |= forced || !highest && used > height + 1e-9 && !item.stays(top, at.top + height);
            }
            breaks |= short_of(self, item, forced) || !forced && !highest && self.margin_after_room(start..stop, &at);
        }
        if lack > 0.0 {
            self.short(lack);
        }
        breaks
    }

    /// The edges that the boxes around `set` repeat above it in each column (`ColumnItem::clone_head`), as its join has them: a
    /// flow's first piece may have those of its own item too.
    fn repeated_above(&self, set: &ParallelSet) -> f64 {
        self.items.get((set.join - self.flows.base) as usize).map_or(0.0, |join| join.clone_head)
    }

    /// Where the row of `set` that the flows `flows` start in does in the single column: with its rows, its line or the highest
    /// of them.
    fn row_top(&self, set: &ParallelSet, flows: std::ops::Range<usize>) -> f64 {
        let starts = &self.flows.starts[set.flows as usize + flows.start..set.flows as usize + flows.end];
        let first = |start: u32| &self.items[(start - self.flows.base) as usize];
        let own = |start: u32| first(start).top;
        match self.flows.rows.get((set.rows as usize).saturating_add(flows.start)) {
            // (With the edges of the boxes that start with it, in its first item or a piece of their own: `Pass::lead_costs`,
            // `UNDER_EDGES`. Not from an item its alignment puts above it.)
            Some(row) => {
                let under = self.items.get((starts[0] - self.flows.base) as usize + 1).is_some_and(|next| next.flags & UNDER_EDGES != 0);
                if under || first(starts[0]).lead > 0.0 { row.top.min(own(starts[0])) } else { row.top }
            }
            None if !set.line.is_nan() => set.line,
            None => starts.iter().map(|&start| own(start)).fold(f64::INFINITY, f64::min),
        }
    }

    /// Whether the flows of `set` are a grid's items.
    fn of_grid(&self, set: &ParallelSet) -> bool {
        self.flows.rows.get(set.rows as usize).is_some_and(|row| !row.line)
    }

    /// The flows of `set` in the row its flow `from` starts in, all of them when its rows are not known.
    fn row_from(&self, set: &ParallelSet, from: usize) -> std::ops::Range<usize> {
        let count = set.count as usize;
        let Some(rows) = self.flows.rows.get(set.rows as usize..).and_then(|rows| rows.get(..count)) else {
            return from..count;
        };
        from..from + rows[from..].iter().take_while(|row| row.top <= rows[from].top + 1e-6).count()
    }

    /// How many columns past the one whose top is `top` a piece that ends at `end` ends in, columns `height` apart.
    fn columns_past(&self, top: f64, end: f64) -> u32 {
        if self.height <= 0.0 { 0 } else { ((end - top) / self.height - 1e-9).floor().clamp(0.0, f64::from(MAX_SLICED_COLUMNS)) as u32 }
    }

    /// Fills parallel set `index` from `at` (in a flow when `parallel`; a forced break after the item before it:
    /// `after`): broken before as a whole when a flow would break before its first piece and something is above it in
    /// the column, then each flow from there, and its join where the lowest ends. Returns where the fill ends and whether
    /// the set moved to the next column.
    fn parallel(&mut self, index: usize, mut at: At, parallel: bool, after: bool) -> Result<(At, bool), FlexError> {
        let (height, base) = (self.height, self.flows.base as usize);
        let set = self.flows.sets[index];
        if set.rows != NONE {
            return self.grid_rows(index, at, parallel, after);
        }
        let (first, join) = (set.first as usize - base, set.join as usize - base);
        let mut pushed = false;
        let spans = |flow: usize| !self.flows.spans.is_empty() && self.flows.spans.binary_search(&(set.flows + flow as u32)).is_ok();
        // (Its highest flow's first item, which its alignment may put below its first item.)
        let starts = &self.flows.starts[set.flows as usize..(set.flows + set.count) as usize];
        let highest = starts
            .iter()
            .map(|&start| start as usize - base)
            .fold(first, |high, start| if self.items[start].top < self.items[high].top { start } else { high });
        // A flex container's set past the column's end, the end in the room it keeps before it (`ParallelSet::kept`),
        // goes on in the column its offset reaches, from where it is in it: Blink's `FlexLayoutAlgorithm` places an
        // item at its offset, and pushes on only one that does not fit there (Chromium 152, probed:
        // in columns 100 high, an item 140 down a column flex container 180 high is 40 down
        // the second column; one whose top margin of 130 starts it 80 down that column goes on to the third; WPT
        // css-break `flexbox/single-line-column-flex-fragmentation-064`). A gap, a block's top margin or a grid row's
        // gap is truncated at the break instead (probed).
        let top = self.items[highest].top + at.shift;
        let kept_from = self.items[first].top + at.shift - set.kept;
        if set.kept > 0.0
            && first > at.start
            && height > 0.0
            && self.ahead.is_none()
            && kept_from < at.top + height - 1e-9
            && top >= at.top + height - 1e-9
        {
            let more = ((top - at.top) / height + 1e-9).floor().clamp(1.0, f64::from(MAX_SLICED_COLUMNS)) as u32;
            if !parallel {
                self.record(Tops { column: at.column + 1, top: at.top + height, step: height })?;
            }
            at.column += more;
            at.top += f64::from(more) * height;
            self.reached = self.reached.max(at.column);
            at.start = if top > at.top + 1e-9 { first - 1 } else { first };
            at.open = at.start;
        }
        // (The lines of a column flex container start above their items, the first one's room its first piece.)
        let highest = if set.line.is_nan() { highest } else { first };
        if first > at.start && self.breaks_first(index, at, after) {
            pushed = true;
            // The set at the next column's top from its highest flow, not from its first item, which its alignment may
            // put lower in its line (Chromium 152, WPT css-break `flexbox/multi-line-row-flex-fragmentation-030`: a line
            // pushed on whose first item is centered 20 below its top keeps it 20 below the column's top).
            self.next_column(&mut at, highest, parallel)?;
            (at.start, at.open) = (first, first);
        } else if first > at.start && self.items[highest].top + at.shift <= at.top + self.repeated_above(&set) + 1e-9 {
            at.start = first;
        }
        let mut before = first > at.start;
        let (mut column, mut end, mut content) = (at.column, f64::NEG_INFINITY, f64::NEG_INFINITY);
        let (mut nested, last) = (index + 1, index + 1 + set.inner as usize);
        let known = (self.reached, self.violating);
        // The cells that span rows: the most one took more than its height, and the last column of any.
        let mut spanned: Option<(f64, u32)> = None;
        let mut line = LineEnd::default();
        let mut flow = 0;
        while flow < set.count as usize {
            let start = self.flows.starts[(set.flows as usize) + flow] as usize - base;
            let stop = if flow + 1 < set.count as usize {
                self.flows.starts[set.flows as usize + flow + 1] as usize - base
            } else {
                join
            };
            let mut inner = nested;
            while inner < last && (self.flows.sets[inner].first as usize - base) < stop {
                inner += 1 + self.flows.sets[inner].inner as usize;
            }
            if start < stop {
                let lower = self.items[start].top > set.line + 1e-6;
                let from = At { start: if before { start - 1 } else { start }, above: lower, ..at };
                (self.lead_avoids, self.in_line) = (avoids_break_before(self.items, first), !set.line.is_nan());
                let (out, broke) = self.run(start..stop, from, nested..inner, true, after && before)?;
                // One of its flows breaks before its first piece after all: all of them do, from the next column. (Not one that
                // starts in a later column than theirs.)
                if broke && before && !lower && !self.spent && self.items[start].top + at.shift < at.top + height {
                    (self.reached, self.violating) = known;
                    self.next_column(&mut at, highest, parallel)?;
                    (at.start, at.open) = (first, first);
                    (pushed, before, flow, nested, spanned) = (true, false, 0, index + 1, None);
                    (column, end, content) = (at.column, f64::NEG_INFINITY, f64::NEG_INFINITY);
                    line = LineEnd::default();
                    continue;
                }
                if spans(flow) {
                    let (grown, reached) = spanned.unwrap_or((0.0, at.column));
                    spanned = Some((grown.max(out.shift - at.shift), reached.max(out.column)));
                    nested = inner;
                    flow += 1;
                    continue;
                }
                column = column.max(out.column);
                let piece = &self.items[stop - 1];
                end = end.max(piece.bottom() + piece.margin_after.max(0.0) + out.shift);
                content = content.max(piece.bottom() + out.shift);
                line.add(self.line_end(set.flows as usize + flow, start..stop, out, at));
            }
            nested = inner;
            flow += 1;
        }
        // (With no cell that spans rows: what is not to be cut overflows the last column of the others.)
        let over = line.over && spanned.is_none();
        if over {
            (column, end, content) = (line.column, line.end, line.end);
            for flow in 0..set.count as usize {
                self.end_stretched(set.flows as usize + flow, join, column);
            }
        }
        if spanned.is_some() && end < self.items[join].top + at.shift {
            // A row whose cells all span: as high as it is.
            (end, content) = (self.items[join].top + at.shift, self.items[join].top + at.shift);
            column = column.max(at.column + self.columns_past(at.top, end));
        }
        if let Some((grown, reached)) = spanned.filter(|&(grown, _)| grown > 1e-9)
            && reached == column
        {
            // A cell that breaks made higher makes the row it starts in as much higher, when both end in the same column.
            end = end.max(self.items[join].top + at.shift + grown);
            column = column.max(at.column + self.columns_past(at.top, end));
        }
        Ok((self.end_set(join, at, (column, end, content), parallel, over)?, pushed))
    }

    /// Piece `piece`, a stretched item's last, ends `by` lower, in `column`.
    fn grow(&mut self, piece: usize, by: f64, column: u32) -> Result<(), FlexError> {
        let Some(grown) = self.flows.grown.filter(|_| by > 1e-9) else {
            return Ok(());
        };
        let mut grown = grown.borrow_mut();
        let of = piece as u32 + self.flows.base;
        let kept = grown.partition_point(|&(piece, _)| piece < of);
        grown.truncate(kept);
        grown.try_reserve(1).map_err(|_| FlexError::AllocationFailed)?;
        grown.push((of, by));
        let last = &mut self.placement[piece].1;
        *last = (*last).max(column);
        Ok(())
    }

    /// Ends the stretched item of flow `flow` in `column` at the latest, where its line or its row does (`LineEnd::over`); the
    /// set's closing piece is `join`.
    fn end_stretched(&mut self, flow: usize, join: usize, column: u32) {
        let base = self.flows.base as usize;
        let start = self.flows.starts[flow] as usize - base;
        let stop = self.flows.starts.get(flow + 1).map_or(join, |&next| (next as usize).saturating_sub(base)).min(join);
        if start < stop && self.flows.naturals.get(flow).is_some_and(|natural| natural.is_finite()) && !self.items[stop - 1].tail {
            let (first, last) = &mut self.placement[stop - 1];
            *last = (*last).min(column.max(*first));
        }
    }

    /// Where flow `flow` of a line or a row ends, its pieces `pieces` filled from `at` to `out`: its last column, and where in
    /// it: that of its content when it is stretched (`Flows::naturals`). `over`: its last piece, not to be cut, overflows
    /// that column, and it ends there all the same.
    fn line_end(&self, flow: usize, pieces: std::ops::Range<usize>, out: At, at: At) -> LineEnd {
        let last = &self.items[pieces.end - 1];
        let natural = self.flows.naturals.get(flow).copied().unwrap_or(f64::INFINITY);
        let from = if last.tail && pieces.len() > 1 { pieces.end - 2 } else { pieces.end - 1 };
        if natural.is_finite()
            && let Some(moved) = self.moved.get(from)
        {
            let end = natural + moved;
            return LineEnd { over: false, column: at.column + self.columns_past(at.top, end), end };
        }
        let end = last.bottom() + out.shift;
        LineEnd { over: !last.sliceable && self.height > 0.0 && end > out.top + self.height + 1e-9, column: out.column, end }
    }

    /// `parallel` for a set of a grid whose rows are known (`ParallelSet::rows`), those an item spans or overflows into
    /// among them. Each row is broken before as a whole, with those after it, when an item in it does; it starts in the
    /// column its top is in, its items as far below that top as their alignment and margins put them, and moves down by
    /// what breaks made those above it higher (`RowArea::grows`), as Blink's `GridLayoutAlgorithm` places them
    /// (Chromium 152, probed; WPT css-break `grid/grid-item-fragmentation-004`, `-027`, `-028`, `-029`). What follows the
    /// set goes on from the end of its last row, whatever overflows it.
    fn grid_rows(&mut self, index: usize, mut at: At, parallel: bool, after: bool) -> Result<(At, bool), FlexError> {
        let (height, base) = (self.height, self.flows.base as usize);
        let set = self.flows.sets[index];
        let (first, join, count) = (set.first as usize - base, set.join as usize - base, set.count as usize);
        let (starts, rows) = (&self.flows.starts[set.flows as usize..][..count], &self.flows.rows[set.rows as usize..][..count]);
        let mut pushed = false;
        // (Under the room its container keeps at a column's top, each item of a first line by itself: `ParallelSet::kept`.)
        let alone = set.kept > 0.0;
        if first > at.start && !alone && self.breaks_first(index, at, after) {
            pushed = true;
            self.next_column_from(&mut at, first, self.row_top(&set, 0..1), parallel)?;
            (at.start, at.open) = (first, first);
        } else if first > at.start && self.row_top(&set, 0..1) + at.shift <= at.top + self.repeated_above(&set) + 1e-9 {
            at.start = first;
        }
        let (mut nested, last) = (index + 1, index + 1 + set.inner as usize);
        let (mut furthest, mut column, mut end, mut content) = (at.column, at.column, f64::NEG_INFINITY, f64::NEG_INFINITY);
        // The rows filled whose end is not above the row reached: that end (in 1/64 px), and what they moved it by.
        let mut open: std::collections::BinaryHeap<std::cmp::Reverse<(i64, usize)>> = std::collections::BinaryHeap::new();
        let mut moved: Vec<f64> = Vec::new();
        let mut shrunk = false;
        let more_rows = self.row_from(&set, 0).end < count;
        if more_rows {
            open.try_reserve(count).map_err(|_| FlexError::AllocationFailed)?;
            moved.try_reserve(count).map_err(|_| FlexError::AllocationFailed)?;
        }
        let units = |place: f64| (place * 64.0).round() as i64;
        let (mut row, mut flow) = (at, 0);
        while flow < count {
            let flows = self.row_from(&set, flow);
            let mut before = first > at.start;
            // What of the gap above it a break took, when an item goes on across it: the row starts as much higher but ends where it
            // did, and what is below it stays (Edge 159, probed; WPT css-gaps `grid-gap-decorations-fragmentation-028`).
            let mut kept = 0.0;
            if flow > 0 {
                // Below the rows above it, where breaks moved their ends; at the top of the next column when the end of the
                // one they end in is in the gap between them.
                let mut above = f64::NEG_INFINITY;
                while let Some(&std::cmp::Reverse((bottom, done))) = open.peek()
                    && bottom <= units(rows[flow].top)
                {
                    open.pop();
                    row.shift = row.shift.max(moved[done]);
                    above = above.max(rows[done].bottom + moved[done]);
                }
                // (Above it, items that go on beside it alone: the gap is theirs.)
                if !above.is_finite() && !open.is_empty() && rows[flow].gap > 0.0 {
                    above = rows[flow].top - rows[flow].gap + row.shift;
                }
                let mut top = rows[flow].top + row.shift;
                if height > 0.0 {
                    if above.is_finite() {
                        let ends = at.top + f64::from(self.columns_past(at.top, above) + 1) * height;
                        if top > ends {
                            if !open.is_empty() {
                                kept = top - ends;
                            }
                            row.shift -= top - ends;
                            top = ends;
                        }
                    }
                    let past = ((top - at.top) / height + 1e-9).floor().clamp(0.0, f64::from(MAX_SLICED_COLUMNS));
                    (row.column, row.top) = (at.column + past as u32, at.top + past * height);
                }
                before = top > row.top + 1e-9;
                if before && self.row_breaks_first(index, flows.clone(), nested, row, false) {
                    (row.column, row.top) = (row.column + 1, row.top + height);
                    row.shift += row.top - top;
                    before = false;
                    self.reached = self.reached.max(row.column);
                }
            }
            // (As they are before this row, should it be filled again.)
            let known = (self.reached, self.violating, nested, moved.len(), (furthest, column, end, content));
            let (mut line, mut grows) = (LineEnd::default(), true);
            let mut own = flows.clone();
            while let Some(flow) = own.next() {
                let start = starts[flow] as usize - base;
                let stop = starts.get(flow + 1).map_or(join, |&next| next as usize - base);
                let mut inner = nested;
                while inner < last && (self.flows.sets[inner].first as usize - base) < stop {
                    inner += 1 + self.flows.sets[inner].inner as usize;
                }
                // Where its rows end once it is broken: at its end when they grow with it, less what it overflows them by.
                let area = rows[flow];
                let mut needed = area.bottom + row.shift + kept;
                if start < stop {
                    let lower = alone && flows.start == 0 || area.line && self.items[start].top > area.top + 1e-6;
                    let from = At { start: if before { start - 1 } else { start }, above: lower, ..row };
                    self.lead_avoids = avoids_break_before(self.items, starts[flows.start] as usize - base);
                    let (out, broke) = self.run(start..stop, from, nested..inner, true, after && before && flows.start == 0)?;
                    // An item breaks before its first piece after all: its row does, and those after it.
                    if broke && before && !lower && !self.spent && self.items[start].top + row.shift < row.top + height {
                        let rows_before = known.3;
                        (self.reached, self.violating, nested, (furthest, column, end, content)) = (known.0, known.1, known.2, known.4);
                        moved.truncate(rows_before);
                        open.retain(|&std::cmp::Reverse((_, done))| done < rows_before);
                        if flows.start == 0 {
                            pushed = true;
                            self.next_column_from(&mut at, first, rows[0].top, parallel)?;
                            (at.start, at.open) = (first, first);
                            row = at;
                            (furthest, column) = (at.column, at.column);
                        } else {
                            row.shift += row.top + height - (rows[flows.start].top + row.shift);
                            (row.column, row.top) = (row.column + 1, row.top + height);
                            self.reached = self.reached.max(row.column);
                        }
                        before = false;
                        own = flows.clone();
                        (line, grows) = (LineEnd::default(), true);
                        continue;
                    }
                    let piece = &self.items[stop - 1];
                    let bottom = piece.bottom() + piece.margin_after.max(0.0);
                    if area.grows {
                        needed = needed.max(bottom + out.shift - (bottom - area.bottom).max(0.0));
                    }
                    grows &= area.grows;
                    line.add(self.line_end(set.flows as usize + flow, start..stop, out, row));
                    if kept > 0.0 && self.flows.naturals.get(set.flows as usize + flow).is_some_and(|natural| natural.is_finite()) && !piece.tail {
                        self.grow(stop - 1, needed - bottom - out.shift, at.column + self.columns_past(at.top, needed))?;
                    }
                    let own = (bottom + out.shift - needed).abs() < 1e-6;
                    column = column.max(if own { out.column } else { at.column + self.columns_past(at.top, needed) });
                    content = content.max(if own { piece.bottom() + out.shift } else { needed });
                    furthest = furthest.max(out.column);
                }
                end = end.max(needed);
                if more_rows {
                    open.push(std::cmp::Reverse((units(area.bottom), moved.len())));
                    moved.push(needed - area.bottom);
                }
                nested = inner;
            }
            // What is not to be cut overflows its column, and takes no room in the next one: the row ends where its items do.
            if line.over && grows {
                (furthest, column, end, content) = known.4;
                (furthest, column) = (furthest.max(line.column), column.max(line.column));
                (end, content) = (end.max(line.end), content.max(line.end));
                shrunk = true;
                for flow in flows.clone() {
                    self.end_stretched(set.flows as usize + flow, join, line.column);
                }
                let within = line.end.min(at.top + f64::from(line.column - at.column + 1) * height);
                for (own, row) in moved.iter_mut().zip(rows).skip(flows.start).take(flows.len()) {
                    *own = within - row.bottom;
                }
            }
            row.shift += kept;
            flow = flows.end;
        }
        let ended = self.end_set(join, at, (column, end, content), parallel, shrunk)?;
        if !parallel && furthest > ended.column && !self.own_tops.is_empty() {
            // What overflows its rows is in later columns: what follows goes back from there (`resume_at`).
            if ended.column == at.column {
                self.record(Tops { column: at.column + 1, top: at.top + height, step: height })?;
            }
            let more = f64::from(furthest - ended.column) * height;
            return Ok((At { column: furthest, top: ended.top + more, open: join, ..ended }, pushed));
        }
        Ok((ended, pushed))
    }

    /// Where the fill goes on after a set filled from `at`, its closing piece `join`: `column` the last its flows end in,
    /// `end` where the lowest of them does with its block-end margin, `content` without it.
    /// `over`: it may end above where the set ends in the single column, for what overflows a column takes no room in it.
    fn end_set(&mut self, join: usize, at: At, (mut column, end, content): (u32, f64, f64), parallel: bool, over: bool) -> Result<At, FlexError> {
        let height = self.height;
        // What follows goes on below the lowest flow, never above where the set ends in the single column.
        let mut shift = at.shift + (end - (self.items[join].top + at.shift)).max(if over { f64::NEG_INFINITY } else { 0.0 });
        // Its items' block-end margins past the end of the column their content ends in: the set ends with its
        // content there, overflowing it, and what follows goes on at the next column's top (Edge 158, WPT css-break
        // `flexbox/single-line-row-flex-fragmentation-040`: a flex container whose item is 50 high with 150 below it,
        // at the top of columns 100 high, is 200 high in the first column, the block after it at the second's top).
        let mut own = shift;
        if !over && height > 0.0 && content.is_finite() && end > content {
            let ends = at.top + ((content - at.top) / height - 1e-9).floor().max(0.0) * height + height;
            if end > ends + 1e-9 {
                column = at.column + ((ends - at.top) / height).round() as u32 - 1;
                own = content - self.items[join].top;
                shift = ends - self.items[join].top;
            }
        }
        if !parallel && column > at.column {
            self.record(Tops { column: at.column + 1, top: at.top + height, step: height })?;
        }
        let top = at.top + f64::from(column - at.column) * height;
        self.placement[join] = (column, column);
        if let Some(shifts) = self.shifts.as_deref_mut() {
            shifts[join] = own;
        }
        if let Some(moved) = self.moved.get_mut(join) {
            *moved = shift;
        }
        if over && !parallel && height > 0.0 {
            self.take(column, top, end)?;
        }
        // (The column it ends in, its first item before it when the set began in it.)
        let open = if column == at.column { at.open } else { join };
        Ok(At { column, top, start: join, shift, open, above: false })
    }
}

/// Where the items of a line or of a row end once broken (`Filling::line_end`): the last column any of them reaches, and how
/// far down it; whether one overflows a column.
#[derive(Clone, Copy, Debug)]
struct LineEnd {
    over: bool,
    column: u32,
    end: f64,
}

impl Default for LineEnd {
    fn default() -> Self {
        Self { over: false, column: 0, end: f64::NEG_INFINITY }
    }
}

impl LineEnd {
    fn add(&mut self, own: LineEnd) {
        self.over |= own.over;
        if (own.column, own.end) > (self.column, self.end) {
            (self.column, self.end) = (own.column, own.end);
        }
    }
}

/// Columns' tops from `column` on (from the content box's top, in the single column): `top`, then `step` lower for
/// each later column until the next segment (the columns an item cut at their ends runs into, `step` its height), or
/// `top` for the one column (`step` 0).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Tops {
    pub column: u32,
    pub top: f64,
    pub step: f64,
}

/// Column `column`'s top in `tops` (segments in column order, the first at column 0).
fn top_of(tops: &[Tops], column: u32) -> f64 {
    let at = tops.partition_point(|segment| segment.column <= column);
    tops.get(at.wrapping_sub(1))
        .map_or(0.0, |segment| segment.top + f64::from(column - segment.column) * segment.step)
}

/// The pieces of the content of a box that clips its overflow in the block direction (`overflow: clip`), its border
/// box ending `bottom` below the content box's top in the single column: what overflows its end is no part of a later
/// column (Blink 158 does not fragment clipped overflow; WPT css-break `overflow-clip-013`: a child 200 high of a box
/// 100 high that clips it, in columns 100 high, is in the first column only). A piece below its end goes there, with no
/// height and no forced breaks; one across it ends there.
fn clip_overflow(items: &mut [ColumnItem], bottom: f64) {
    for item in items {
        if item.top >= bottom {
            (item.top, item.height, item.margin_after, item.head, item.sliceable) = (bottom, 0.0, 0.0, 0.0, false);
            item.lead = 0.0;
            item.flags = item.flags & !(BEFORE | AFTER) | CLIPPED;
        } else if item.bottom() > bottom {
            (item.height, item.margin_after) = (bottom - item.top, 0.0);
            item.flags |= CLIPPED;
        }
    }
}

/// A split box's height past its content (a height or a minimum height taller than it), from the end of its pieces
/// (`items`; the last one's bottom margin after it when `margin_inside`: a child's, not the box's own) to `end` (where its
/// block-end border and padding start): a piece
/// cut as an empty block is, as Blink fragments a block's own block size (WPT css-break
/// `flexbox/single-line-column-flex-fragmentation-005`: a column flex container 400 high in columns 100 high is in four
/// of them, whatever its content). None when its content reaches `end`.
fn rest_of(items: &[ColumnItem], end: f64, margin_inside: bool) -> Option<ColumnItem> {
    rest_after(items.last(), items.iter().map(ColumnItem::bottom).fold(f64::NEG_INFINITY, f64::max), end, margin_inside)
}

/// `rest_of`, the lowest bottom of the pieces known, their last `last`.
fn rest_after(last: Option<&ColumnItem>, lowest: f64, end: f64, margin_inside: bool) -> Option<ColumnItem> {
    let last = last?;
    let margin = if margin_inside { last.margin_after.max(0.0) } else { 0.0 };
    let reached = lowest.max(last.bottom() + margin);
    (end > reached + 1e-9).then(|| ColumnItem { top: reached, height: end - reached, ..rest_piece() })
}

/// The end of a split box whose block size is its own (`Pass::holds_height`) that its content reaches (`rest_of` finds
/// no height past it): a piece of no height there, as `rest_of`'s (`OWN_HEIGHT`), never broken before, so that the box
/// ends as far below its first piece as it is high when its content moves on (WPT css-break
/// `flexbox/multi-line-row-flex-fragmentation-011`: an item 110 high whose second line goes on in the next column ends
/// 10 into it, the next row of items there).
fn end_piece(holds: Option<bool>, items: &[ColumnItem], end: f64) -> Option<ColumnItem> {
    let reaches = items.last().is_some() && items.iter().all(|item| item.bottom() <= end + 1e-9);
    let exact = holds.filter(|_| reaches)?;
    Some(ColumnItem { top: end, flags: if exact { 0 } else { OWN_HEIGHT_MOST }, sliceable: false, ..rest_piece() })
}

/// The end of a split box whose block size is its own (`Pass::holds_height`) that its content goes past, down to
/// `lowest`: a piece of no height there (`OWN_HEIGHT`), so that what follows the box goes on from as far below its first
/// piece as it is high, whatever its content took on at the breaks past that end (Chromium 152, probed: a block 120 high
/// of three blocks 60 high kept whole, in columns 100 high, ends 20 into the second, its third block in the third; one 50
/// high of seven lines ends in the first, its last two lines in the second).
fn passed_end(holds: Option<bool>, lowest: f64, end: f64) -> Option<ColumnItem> {
    holds.filter(|_| lowest > end + 1e-9).map(|_| ColumnItem { top: end, sliceable: false, ..rest_piece() })
}

/// A piece of a box's height past its content (`rest_of`), cut as an empty block is; its top and height to set.
fn rest_piece() -> ColumnItem {
    ColumnItem {
        top: 0.0,
        height: 0.0,
        margin_after: 0.0,
        flags: 0,
        sliceable: true,
        head: 0.0,
        lead: 0.0,
        group: NONE,
        line: 0,
        lines: 0,
        orphans: 2,
        widows: 2,
        tail: false,
        clone_head: 0.0,
        clone_tail: 0.0,
        clone_end: 0.0,
        trims: [0.0; 2],
        trimmed: false,
        held: 0.0,
    }
}

/// The block size `content` needs when broken into `parts` columns, rounded up to 1/64 px from a float division
/// (Blink's `ContentRun::ColumnBlockSize`, `LayoutUnit::FromFloatCeil`).
fn part_size(content: f64, parts: u32) -> f64 {
    let screen = crate::text::screen();
    let size = (content * screen) as f32 / parts as f32;
    (f64::from(size) * 64.0).ceil() / 64.0 / screen
}

/// Blink's `ContentRuns::DistributeImplicitBreaks` and `ColumnBlockSize`: the runs between forced breaks (`runs`, their
/// block sizes) with one implicit break after the other assumed in the run whose parts are tallest so far, until they
/// make `count` columns; returns the tallest part, or `floor` (the tallest item, which the columns are at least anyway)
/// when that is no taller. Giving each break to a tallest run gives the smallest tallest part any distribution of the
/// breaks can (whatever the ties), and every part size is on the 1/64 px lattice (`part_size`): so it is the smallest
/// size on the lattice for which each run's fewest parts no taller add up to `count` at most, found by halving the
/// lattice and each run's parts. That costs `runs` times about 36 times 17 steps whatever the count; walking the
/// breaks one by one cost the count (audit of 2026-11-25, A2: 1e9 comparisons for 65 535 columns of 32 768 runs by
/// scanning, and, through a heap, still 65 535 steps for every container of one run, 2.6e8 for 2 000 of them).
///
/// The search goes no higher than the core's coordinates (`MAX_COORDINATE`, 6.4e10 64ths, within `u64`): columns
/// taller are refused after the pass (`GeometryLimit`) whatever their height, and the 64ths of more no longer fit the
/// search's integers (Z0, the verifier of 2026-11-25: three blocks 3e17 px high in two columns saturated `u64`, and the
/// search went on forever; a run past `f32`'s range, 3.4e38, is infinite to `part_size`). So a whole item past them
/// ends the search at once, and content no column that high can hold gives its tallest run, finite. Content past them
/// in one column but not in the columns is searched as any (the verification of e7b8b37, R1: two blocks 6e8 px high in
/// two columns, or an empty block 1e10 high in 65 535, were refused).
fn distribute_implicit_breaks(runs: &[f64], count: u32, floor: f64) -> Result<f64, FlexError> {
    let tallest = runs.iter().map(|&content| part_size(content, 1)).fold(0.0, f64::max);
    if !(floor <= crate::layout::MAX_COORDINATE) {
        return Ok(tallest.max(floor).min(f64::MAX));
    }
    if runs.len() as u64 >= u64::from(count) || tallest <= floor {
        return Ok(tallest.min(f64::MAX));
    }
    let fits = |size: f64| {
        let mut total = 0u64;
        for &content in runs {
            total += fewest_parts(content, size, count);
            if total > u64::from(count) {
                return false;
            }
        }
        true
    };
    if fits(floor) {
        return Ok(floor);
    }
    let ceiling = tallest.min(crate::layout::MAX_COORDINATE);
    if !fits(ceiling) {
        return Ok(tallest.min(f64::MAX));
    }
    // In 64ths (at most 6.4e10, within `u64`): `low` does not fit (it is at most `floor`), `high` does.
    let (mut low, mut high) = (crate::flex::in_units(floor).floor().max(0.0) as u64, crate::flex::in_units(ceiling).ceil() as u64);
    // Test builds hold the search to its halvings (36 for 6.4e10), so that a test fails instead of running on (the
    // verification of e7b8b37, R3: the test of Z0 checked its time only once the layout returned).
    #[cfg(test)]
    let mut steps = 0u32;
    while low.saturating_add(1) < high {
        #[cfg(test)]
        {
            steps += 1;
            assert!(steps <= 64, "distribute_implicit_breaks: {steps} halvings");
        }
        let middle = low + (high - low) / 2;
        if fits(crate::flex::of_units(middle as f64)) {
            high = middle;
        } else {
            low = middle;
        }
    }
    Ok(crate::flex::of_units(high as f64))
}

/// Where a container's own lines move, each to its column (`placement`, a line's column first), from where the first
/// column has it: a shift where the column changes, `shift` giving a column's offset across and `lift` how far below
/// the first row its row is (`Placed::lift`).
fn line_shifts(
    placement: &[(u32, u32)],
    tops: &[Tops],
    (shift, lift): (&impl Fn(u32) -> f64, &impl Fn(u32) -> f64),
) -> Result<Vec<LineShift>, std::collections::TryReserveError> {
    let mut shifts: Vec<LineShift> = Vec::new();
    let mut previous = 0u32;
    for (line, &(column, _)) in placement.iter().enumerate() {
        if column != previous {
            shifts.try_reserve(1)?;
            shifts.push(LineShift {
                from: line as u32,
                dx: shift(column) - shift(0),
                dy: lift(column) - top_of(tops, column),
            });
            previous = column;
        }
    }
    Ok(shifts)
}

/// The fewest of at most `count` parts a run of `content` splits into that are no taller than `size` (part sizes
/// only shrink as the parts grow), `count + 1` for none.
fn fewest_parts(content: f64, size: f64, count: u32) -> u64 {
    if part_size(content, count) > size {
        return u64::from(count) + 1;
    }
    let (mut low, mut high) = (1u32, count);
    while low < high {
        let middle = low + (high - low) / 2;
        if part_size(content, middle) <= size {
            high = middle;
        } else {
            low = middle + 1;
        }
    }
    u64::from(low)
}

/// The content runs of column `items` between forced breaks: the first from the content box's top, the last to its
/// last item's bottom margin (a multi-column container holds its content's margins, as the root of a formatting
/// context; Edge 158: six 20 high blocks with 10 below each in three columns are 60 high, 180 / 3). `items` is not
/// empty.
fn forced_runs(items: &[ColumnItem]) -> Result<Vec<f64>, FlexError> {
    let mut runs: Vec<f64> = Vec::new();
    let mut start_top = 0.0;
    // The lowest bottom of the run so far: a child overflowing a box that ends before it (`max-height`) goes on in the
    // columns beside what follows the box, and the run is as tall as it (Edge 158, WPT css-break
    // `block-max-height-001`: 24 of text, a child 206 high in a box 160 high, 24 of text after the box, in three
    // columns 76.672 high, 230 / 3).
    let mut lowest = f64::NEG_INFINITY;
    for index in 1..=items.len() {
        let last = index == items.len();
        lowest = lowest.max(items[index - 1].bottom());
        let forced = last
            || items[index].flags & multicol_flags::BREAK_BEFORE != 0
            || items[index - 1].flags & multicol_flags::BREAK_AFTER != 0;
        if forced {
            let end = items[index - 1].bottom() + if last { items[index - 1].margin_after.max(0.0) } else { 0.0 };
            runs.try_reserve(1).map_err(|_| FlexError::AllocationFailed)?;
            runs.push(end.max(lowest) - start_top);
            lowest = f64::NEG_INFINITY;
            if !last {
                start_top = items[index].top + items[index].trimmed_already();
            }
        }
    }
    Ok(runs)
}

/// The balanced column height for `items` in `count` columns, within `limit` (a definite or maximum height of the
/// container's content box): Blink's initial estimate (`ResolveColumnAutoBlockSizeInternal`: the content between
/// forced breaks split by implicit breaks assumed in the tallest run, never below the tallest item), then stretched
/// by the smallest shortage until every item fits in `count` columns and no break violates a block's `orphans` or
/// `widows` (the balancing passes of `LayoutLine`, `has_violating_break`: Edge 158 puts seven lines with
/// `orphans: 1000` in three columns in one column 140 high, not 3 + 3 + 1).
pub(crate) fn balanced_height(
    items: &[ColumnItem],
    count: u32,
    limit: Option<f64>,
    placement: &mut [(u32, u32)],
    tops: &mut Vec<Tops>,
) -> Result<f64, FlexError> {
    balanced_height_flows(items, Flows::default(), count, limit, placement, tops, None, &mut [])
}

/// `balanced_height` with parallel flows among the items (`fill_flows`), what the last fill moves them by in `shifts`,
/// and the absolute boxes broken on their own in the same columns (`AbsoluteFlow`), whose pieces count as the content's:
/// Blink 158 balances the columns over the absolute boxes of their fragmentation context too (WPT css-break
/// `out-of-flow-in-multicolumn-069`: an absolute box 400 high in four balanced columns, 100 high).
#[allow(clippy::too_many_arguments)]
fn balanced_height_flows(
    items: &[ColumnItem],
    flows: Flows<'_>,
    count: u32,
    limit: Option<f64>,
    placement: &mut [(u32, u32)],
    tops: &mut Vec<Tops>,
    shifts: Option<&mut [f64]>,
    absolutes: &mut [AbsoluteFlow],
) -> Result<f64, FlexError> {
    if items.is_empty() {
        return Ok(0.0);
    }
    let mut runs = forced_runs(items)?;
    let forced_breaks = runs.len() as u32 - 1;
    // What cannot be cut: the columns are at least as tall as the tallest whole item, or as their limit with a box that
    // avoids breaks taller than it (`TALL_AVOID`).
    let tallest_item = items
        .iter()
        .chain(absolutes.iter().flat_map(|flow| flow.items.iter()))
        .map(|item| match (item.flags & TALL_AVOID != 0, item.sliceable) {
            (true, _) => limit.map_or(item.height, |limit| limit.max(item.height)),
            (false, true) => 0.0,
            (false, false) => item.height - item.trimmed_already(),
        })
        .fold(0.0, f64::max)
        // A first piece kept whole below the first column's top (a top margin the container's start does not truncate,
        // a block-start border and padding, or a top margin kept below a spanner: `Pass::row_after_spanner`) takes that
        // room of the column too, as Blink's balancing counts it (Chromium 152, probed: a
        // block 20 high below a top margin of 20, in two balanced columns, makes them 40 high; WPT css-multicol
        // `multicol-fill-balance-009`, `-012`).
        .max(items.first().filter(|first| !first.sliceable && first.flags & TALL_AVOID == 0).map_or(0.0, ColumnItem::bottom));
    // An absolute box's pieces end the run its top is in no higher than their lowest bottom.
    if !absolutes.is_empty() {
        extend_runs(items, &mut runs, absolutes);
    }
    let tallest_run = runs.iter().copied().fold(0.0, f64::max);
    let constrain = |size: f64| {
        let size = size.max(tallest_item);
        limit.map_or(size, |limit| size.min(limit.max(0.0)))
    };
    let mut height = if tallest_item >= tallest_run {
        constrain(tallest_item)
    } else {
        constrain(distribute_implicit_breaks(&runs, count, tallest_item)?)
    };
    // Each pass either fits or makes the columns taller by at least the smallest item that did not fit, as Blink's;
    // past `STRETCH_PASSES`, the least height that fits is searched for on the 1/64 px lattice (a pass is a fill of
    // every piece, and stretching may take one for every two of them: audit of step 2c, C1). The columns fit when no
    // break violates a block's `orphans` or `widows` either (Blink's `has_violating_break`; document ABI 45).
    let mut scratch: Vec<Tops> = Vec::new();
    for pass in 0..=items.len() {
        let (used, shortage, violating) = fill_with_absolutes((items, flows), height, placement, &mut scratch, absolutes)?;
        if (used <= count && !violating) || count <= forced_breaks + 1 {
            break;
        }
        let Some(shortage) = shortage else {
            // What may be cut anywhere is never short of room, but the borders and padding `clone` boxes repeat around
            // each break were not in the height shared out: the least one that holds them (Chromium 152: 120 px of
            // blocks in a box padded by 10 at both ends, in two columns of 80).
            if items.iter().any(|item| item.clone_head + item.clone_tail > 0.0) {
                let whole = items.iter().map(|item| item.bottom() + item.margin_after.max(0.0) + item.clone_tail).fold(height, f64::max);
                height = least_fitting((items, flows), count, height, constrain(whole), placement, absolutes)?;
            }
            break;
        };
        let taller = constrain(height + shortage);
        if taller <= height {
            break;
        }
        if pass + 1 >= STRETCH_PASSES {
            // Up to where every run fits in a column of its own: its lowest piece's bottom, which may not be its last
            // one's (a negative margin; counter-check of the audit, C1-ter: 116 px in three columns, not 200 in two).
            let lowest = items.iter().map(|item| item.bottom() + item.margin_after.max(0.0)).fold(0.0, f64::max);
            height = least_fitting((items, flows), count, taller, constrain(tallest_run.max(lowest).max(taller)), placement, absolutes)?;
            break;
        }
        height = taller;
    }
    fill_flows(items, flows, height, placement, Some(tops), shifts)?;
    Ok(height)
}

/// The balancing passes that stretch the columns by the smallest shortage (Blink's) before `balanced_height` searches
/// for the height: each is a fill of every piece, and a row may need one for every two pieces (audit of step 2c, C1: in
/// two columns, m whole blocks 1 high, one m high and m more 1 high stretch the columns by 1 px a pass, m / 2 passes;
/// 20 000 children took 1.4 s a layout in release).
const STRETCH_PASSES: usize = 16;

/// The least height from `low` to `high` (on the 1/64 px lattice, or `high` itself) in which `items` fill at most
/// `count` columns, `high` when none does; nothing below `low` does. As many fills as halvings of the range: 36 for a
/// column 1e9 high, at most 53. The lattice is counted in integers, as Blink's layout unit: a float stops counting
/// 64ths one by one past 2^47 px, and the search went on forever (counter-check of the audit, C1-bis: columns 1e15 px
/// high).
fn least_fitting(
    (items, flows): (&[ColumnItem], Flows<'_>),
    count: u32,
    low: f64,
    high: f64,
    placement: &mut [(u32, u32)],
    absolutes: &mut [AbsoluteFlow],
) -> Result<f64, FlexError> {
    // At most `count` columns, and no break that violates a block's `orphans` or `widows` (`balanced_height`).
    let mut scratch: Vec<Tops> = Vec::new();
    let mut fits = |height: f64| -> Result<bool, FlexError> {
        let (used, _, violating) = fill_with_absolutes((items, flows), height, placement, &mut scratch, absolutes)?;
        Ok(used <= count && !violating)
    };
    if !fits(high)? {
        return Ok(high);
    }
    // The lattice points from `low` to `high`, `low` itself the first when it is one; past 2^53 of them, `high`.
    let (first, last) = (crate::flex::in_units(low.max(0.0)).ceil(), crate::flex::in_units(high).floor());
    if !(first <= last && last < 9_007_199_254_740_992.0) {
        return Ok(high);
    }
    let (mut lower, mut upper) = (first as u64, last as u64);
    let mut best = high;
    while lower <= upper {
        let middle = lower + (upper - lower) / 2;
        if fits(crate::flex::of_units(middle as f64))? {
            best = crate::flex::of_units(middle as f64);
            if middle == 0 {
                break;
            }
            upper = middle - 1;
        } else {
            lower = middle + 1;
        }
    }
    Ok(best)
}

/// An absolute box broken on its own in the columns (`Pass::share_absolute`), as balancing reads it: its pieces in the
/// single column, from the row's top, and where it starts; with room for its fills.
struct AbsoluteFlow {
    top: f64,
    items: Vec<ColumnItem>,
    filled: Vec<ColumnItem>,
    placement: Vec<(u32, u32)>,
}

/// Where an absolute box broken on its own starts (`Pass::share_absolute`, `top` in the single column, in columns
/// `height` high whose tops `tops` gives up to the content's `last`): the column its top is in, the last that starts
/// above it (a top on a column's start is at the end of the one before: a box with no height stays there, as Blink's,
/// WPT css-break `block-end-aligned-abspos-nested`), as many columns on past the last as it needs (a top on the start
/// of one of those is at its start, as Blink's `ComputeStartFragmentIndexAndRelativeOffset` counts them past the last:
/// `out-of-flow-in-multicolumn-025`, a box with no height 200 down columns 100 high whose content has none is at the
/// third's top); that column's top in the single column; and whether its first piece goes on to the next column, at
/// that column's end only (`-094`: a box whose static position is at the end of the first column is at the second's
/// top). Elsewhere its first piece stays where it starts, cut there or overflowing the column when whole, as Blink lays
/// an absolute box out from its static position and pushes it on to no later fragmentainer (`-099`: a child that avoids
/// breaks, first in an absolute box 100 down columns 200 high, is broken there).
fn absolute_start(tops: &[Tops], last: u32, top: f64, height: f64) -> (u32, f64, bool) {
    let (mut low, mut high) = (0u32, last);
    while low < high {
        let middle = low + (high - low).div_ceil(2);
        if top_of(tops, middle) < top {
            low = middle;
        } else {
            high = middle - 1;
        }
    }
    let (mut column, mut column_top) = (low, top_of(tops, low));
    if column == last && top - column_top > height {
        let more = ((top - column_top - height) / height + 1e-9).floor() + 1.0;
        let more = more.clamp(0.0, f64::from(MAX_SLICED_COLUMNS)) as u32;
        column += more;
        column_top += f64::from(more) * height;
    }
    (column, column_top, top > column_top && top - column_top >= height - 1e-9)
}

/// Fills `items` in columns `height` high (`fill_flows`), then each absolute box broken on its own from where it starts
/// in them (`absolute_start`): how many columns hold either, the smallest shortage, and whether a break violates
/// `orphans` or `widows`. An absolute box's whole first piece that overflows its column is short of what it overflows
/// (WPT css-break `out-of-flow-in-multicolumn-095`: an absolute box 100 high, 100 down the first of two balanced
/// columns, stretches them to 200).
fn fill_with_absolutes(
    (items, flows): (&[ColumnItem], Flows<'_>),
    height: f64,
    placement: &mut [(u32, u32)],
    scratch: &mut Vec<Tops>,
    absolutes: &mut [AbsoluteFlow],
) -> Result<(u32, Option<f64>, bool), FlexError> {
    if absolutes.is_empty() {
        return fill_flows(items, flows, height, placement, None, None);
    }
    let (mut used, mut shortage, mut violating) = fill_flows(items, flows, height, placement, Some(&mut *scratch), None)?;
    // (Not always the last piece's column after an overflow: `Filling::resume_at`.)
    let last = used.saturating_sub(1);
    for flow in absolutes.iter_mut() {
        let (column, column_top, taken) = absolute_start(scratch, last, flow.top, height);
        flow.filled.clear();
        if taken {
            flow.filled.push(ColumnItem { tail: false, ..ColumnItem::tail(0.0, 0.0, 0.0, 0) });
        }
        flow.filled.extend(flow.items.iter().map(|item| ColumnItem { top: item.top - column_top, ..*item }));
        flow.placement.resize(flow.filled.len(), (0, 0));
        let (own, short, broken) = fill(&flow.filled, height, &mut flow.placement, None)?;
        used = used.max(column.saturating_add(own));
        violating |= broken;
        let first = flow.items.first().filter(|first| !taken && !first.sliceable);
        let over = first.map_or(0.0, |first| first.bottom() - column_top - height);
        for short in short.into_iter().chain((over > 1e-9).then_some(over)) {
            shortage = Some(shortage.map_or(short, |known: f64| known.min(short)));
        }
        if over > 1e-9 {
            // (Counted as not fitting: a column past any.)
            used = u32::MAX;
        }
    }
    Ok((used, shortage, violating))
}

/// The forced runs (`forced_runs`) the absolute boxes' tops are in, each as high as their pieces' lowest bottom.
fn extend_runs(items: &[ColumnItem], runs: &mut [f64], absolutes: &[AbsoluteFlow]) {
    let starts = [0.0].into_iter().chain((1..items.len()).filter_map(|index| {
        let forced = items[index].flags & multicol_flags::BREAK_BEFORE != 0 || items[index - 1].flags & multicol_flags::BREAK_AFTER != 0;
        forced.then_some(items[index].top)
    }));
    let mut bounds: Vec<f64> = Vec::new();
    if bounds.try_reserve(runs.len()).is_err() {
        return;
    }
    bounds.extend(starts.take(runs.len()));
    for flow in absolutes {
        let lowest = flow.items.iter().map(|item| item.bottom() + item.margin_after.max(0.0)).fold(f64::NEG_INFINITY, f64::max);
        let run = bounds.partition_point(|&start| start <= flow.top).saturating_sub(1);
        if let (Some(run), Some(&start)) = (runs.get_mut(run), bounds.get(run)) {
            *run = run.max(lowest - start);
        }
    }
}

/// A multi-column container's min-content or max-content width from its content's as one column (Blink's
/// `ColumnLayoutAlgorithm::ComputeMinMaxSizes`, after the old CSS Sizing 3 draft): times the column count (`auto` is
/// 1), with the gaps between them (a percentage of nothing); a `column-width` caps the min-content width and, with an
/// automatic count, is the max-content width (`MulticolColumnWidthMaxContentClamp`).
pub(crate) fn intrinsic_width(multicol: &Multicol, style: &Style, content: f64, minimum: bool) -> f64 {
    // Within Chromium's layout unit, which saturates there (`LAYOUT_UNIT_MAX`): 65 535 columns 65 536 px apart are
    // 4.3e9 px of gaps alone.
    intrinsic_width_unclamped(multicol, style, content, minimum).min(crate::flex::style::LAYOUT_UNIT_MAX)
}

fn intrinsic_width_unclamped(multicol: &Multicol, style: &Style, content: f64, minimum: bool) -> f64 {
    let count = f64::from(multicol.count.max(1));
    let gap = layout_unit(style.column_gap.resolve(Some(0.0)).unwrap_or(0.0).max(0.0));
    let gaps = gap * (count - 1.0);
    if multicol.width > 0.0 {
        let width = layout_unit(multicol.width);
        if minimum {
            return content.min(width);
        }
        if multicol.count == 0 {
            return width;
        }
        return content.max(width) * count + gaps;
    }
    content * count + gaps
}

impl<S: LayoutSource> Pass<'_, '_, '_, S> {
    /// A box's multi-column container record: a block container whose `column-count`, `column-width` or `column-height`
    /// is set.
    pub(super) fn multicol_of(&self, node: u32) -> Option<Multicol> {
        let style = self.own_style(node);
        let block_container = style.display.is_block() && !(style.inline && style.display == Display::Block);
        let multicol = *self.source.multicol(self.source_of(node))?;
        (block_container && multicol.is_container()).then_some(multicol)
    }

    /// A multi-column container's used columns in its content width `available`, when its children can be shared
    /// out: none of its in-flow children is inline-level, or all of them are and none floats (its content is then one
    /// run of lines, Blink's anonymous block in the columns, shared out line by line: `share_own_lines`; the second of
    /// the pair). Block-level and inline-level children together stay one column for now.
    pub(super) fn columns_of(
        &self,
        node: u32,
        style: &Style,
        available: f64,
        (child_base, child_count): (usize, usize),
    ) -> Option<(Columns, bool)> {
        let multicol = self.multicol_of(node)?;
        let (mut blocks, mut inlines, mut floats) = (false, false, false);
        for index in child_base..child_base + child_count {
            let child = self.ws.children[index];
            if !self.in_flow(child) {
                continue;
            }
            if self.floating(child) {
                floats = true;
            } else if self.inline_level(child) {
                inlines = true;
            } else {
                blocks = true;
            }
        }
        if inlines && floats && !blocks {
            return None;
        }
        Some((columns_for(&multicol, style, available), inlines && !blocks))
    }

    /// Whether the columns may break a run between its lines: every box of it (`placed`, the records of the run's
    /// children, and the boxes below them) is a text run or an inline box, or among the run's children an atomic inline,
    /// which moves with its line (`move_run_boxes`), as `lines_of` asks of a block's run (an atomic inline in an inline
    /// box is painted from its own box, which would have to move with its line; an absolute box would stay where the
    /// single column put it). A container of images: WPT css-viewport `zoom/iframe-zoom-nested`, four images in two
    /// columns were all in the first.
    pub(super) fn run_breaks_between_lines(&self, placed: &[u32]) -> bool {
        let mut stack: Vec<u32> = Vec::new();
        if stack.try_reserve(placed.len()).is_err() {
            return false;
        }
        let atomic = |record: u32| {
            let laid = &self.ws.records[record as usize];
            laid.flags & PENDING == 0
                && laid.node & VARIANT == 0
                && matches!(self.inline_kind(laid.node), super::inline_run::InlineKind::Atomic)
        };
        stack.extend(placed.iter().copied().filter(|&record| record != NONE && !atomic(record)));
        let mut seen = 0usize;
        while let Some(child) = stack.pop() {
            seen += 1;
            if seen > self.ws.records.len() {
                return false;
            }
            let child = &self.ws.records[child as usize];
            if child.flags & PENDING != 0
                || child.node & VARIANT != 0
                || !matches!(
                    self.inline_kind(child.node),
                    super::inline_run::InlineKind::Text | super::inline_run::InlineKind::Box | super::inline_run::InlineKind::First
                )
            {
                return false;
            }
            let range = child.children as usize..child.children as usize + child.child_count as usize;
            if stack.try_reserve(range.len()).is_err() {
                return false;
            }
            stack.extend_from_slice(&self.ws.record_children[range]);
        }
        true
    }

    /// Shares a multi-column container's own lines out between its columns: its content is one run of inline-level
    /// boxes, laid out in a column's width (`lines`: each line's top from the content box's top, and its height), which
    /// Blink holds in an anonymous block and breaks between its lines as any block's (`column_layout_algorithm.cc`,
    /// `block_layout_algorithm.cc` @158.0.8127.100). A piece a line when `breaks` (`run_breaks_between_lines`), else
    /// the run whole; filled and balanced as blocks' pieces are (`share_row`: the same passes and bounds), `orphans`
    /// and `widows` kept. `trims`: what `text-box-trim` takes over and under each line, none on a container that has none; `own`
    /// its own (`trim_costs`), `ends` what its first and last lines have; `head` its block-start border and padding.
    /// Nested in columns that its end cut, in rows that go on in them (`Band`), as its blocks would be. Returns the
    /// columns' height (its rows' extent), how many hold content, and what the painter breaks and moves the lines with
    /// (`OwnLines`).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn share_own_lines(
        &mut self,
        node: u32,
        style: &Style,
        multicol: Multicol,
        columns: Columns,
        (lines, trims, [own, ends]): (&[[f64; 2]], &[[f64; 2]], [u8; 2]),
        breaks: bool,
        (definite, head): (Option<f64>, f64),
        maximum: Option<f64>,
    ) -> Result<(f64, u16, OwnLines), PassError> {
        let failed = |pass: &Self| pass.fail(node, FlexError::AllocationFailed);
        let count = u32::try_from(lines.len()).map_err(|_| failed(self))?;
        let mut items: Vec<ColumnItem> = Vec::new();
        let piece = |top: f64, height: f64, line: u32, lines: u32| ColumnItem {
            top,
            height,
            margin_after: 0.0,
            flags: 0,
            sliceable: false,
            head: 0.0,
            lead: 0.0,
            group: if lines > 0 { 0 } else { NONE },
            line,
            lines,
            // A container's own lines keep its `orphans` and `widows` (Blink's anonymous block of them inherits
            // them).
            orphans: style.orphans,
            widows: style.widows,
            tail: false,
            clone_head: 0.0,
            clone_tail: 0.0,
            clone_end: 0.0,
            trims: [0.0; 2],
            trimmed: false,
            held: 0.0,
        };
        if breaks && count >= 2 {
            items.try_reserve(lines.len()).map_err(|_| failed(self))?;
            for (line, &[top, height]) in lines.iter().enumerate() {
                items.push(piece(top, height, line as u32, count));
            }
        } else if let (Some(first), Some(last)) = (lines.first(), lines.last()) {
            items.try_reserve(1).map_err(|_| failed(self))?;
            items.push(piece(first[0], (last[0] + last[1] - first[0]).max(0.0), 0, 0));
        }
        let mut under = 0.0;
        if let (Some(&[over, _]), Some(&[_, last])) = (trims.first(), trims.last()) {
            let end = items.len() - 1;
            for (index, item) in items.iter_mut().enumerate() {
                let bits = [if index == 0 { ends } else { own }, if index == end { 0 } else { own }];
                let own = if index == 0 { [over, trims[0][1]] } else { trims[index] };
                item.trim(if bits[0] & text_box::START != 0 { own[0] } else { 0.0 }, if bits[1] & text_box::END != 0 { own[1] } else { 0.0 });
                item.trimmed = index == 0;
            }
            if ends & text_box::END != 0 {
                under = last;
                items[end].height -= under;
            }
        }
        let mut placement = Vec::new();
        placement.try_reserve(items.len()).map_err(|_| failed(self))?;
        placement.resize(items.len(), (0u32, 0u32));
        let mut tops: Vec<Tops> = Vec::new();
        let pitch = columns.width + columns.gap;
        let bottom = lines.last().map_or(0.0, |last| last[0] + last[1]);
        // In rows that go on in the columns around (`share_banded`, as `share_columns` shares its blocks there; Chromium
        // 152, WPT css-multicol `multicol-breaking-000`: its lines balanced in its first row, its height 300 in three
        // outer columns 100 high, the second and third empty), each row's columns to the right of the one before.
        if let Some(at) = self.own_band(node).filter(|_| self.bands_in_columns(node)) {
            let band = self.ws.bands[at];
            let count = columns.count.max(1);
            let lists = (&mut items[..], &mut placement[..], &mut tops, &mut [][..]);
            let (rows, last, filled, room, _) =
                self.share_banded(node, lists, count, band, head, definite, (!multicol.fills_sequentially(), &mut []))?;
            let band = Band { rows, last, room, pushed: band.pushed || room > band.room + 1e-9, ..band };
            self.ws.bands[at] = band;
            let shift = |column: u32| f64::from(column % count) * pitch + f64::from(column / count) * band.pitch;
            let lift = |column: u32| if column >= count { band.room - band.height } else { 0.0 };
            let shifts =
                if items.len() == lines.len() { line_shifts(&placement, &tops, (&shift, &lift)).map_err(|_| failed(self))? } else { Vec::new() };
            let extent = if rows == 1 { last } else { band.room + f64::from(rows - 2) * band.height + last };
            let filled = u16::try_from(filled).unwrap_or(u16::MAX);
            return Ok((extent, filled, OwnLines { frame: [shift(0), 0.0, columns.width, bottom.max(0.0)], shifts }));
        }
        let limit = definite.or(maximum).map(|limit| limit.max(0.0));
        // `column-fill: auto` fills the columns one after the other: in a definite height, that high; in an automatic
        // one, as high as the lines (within the maximum), all of them in the first column, as Blink's `LayoutLine`
        // gives without `balance_columns` (column_layout_algorithm.cc @158.0.8127.100). Before 4aab748 such a
        // container was one column, so this is what it gave (WPT css-break `widows-orphans-017`, lost while its lines
        // were balanced). So are a container's blocks (`share_row`; `column-height` has its own path, `share_wrapped`).
        let content = lines.last().map_or(0.0, |last| (last[0] + last[1] - under).max(0.0));
        let sequential = multicol.fills_sequentially().then(|| match definite {
            Some(definite) => definite.max(0.0),
            None => maximum.map_or(content, |maximum| content.min(maximum.max(0.0))),
        });
        let end = items.len();
        let lists = (&mut items[..], &mut placement[..], &mut tops);
        let (plan, filled) = self.share_row(node, lists, 0..end, columns.count, (0.0, 0.0, limit), sequential, (Flows::default(), None, &mut []))?;
        let height = sequential.unwrap_or(plan.height);
        // In the container's frame, from its inline start (a right-to-left or vertical frame's turned onto the page
        // as every record is, and for the painter where made: `painted`).
        let shift = |column: u32| f64::from(column) * pitch;
        let shifts = if items.len() == lines.len() {
            line_shifts(&placement, &tops, (&shift, &|_| 0.0)).map_err(|_| failed(self))?
        } else {
            Vec::new()
        };
        Ok((height, filled, OwnLines { frame: [shift(0), 0.0, columns.width, bottom.max(0.0)], shifts }))
    }

    /// Moves the boxes of a container's own run (`placed`, its children's records, where the single column put them)
    /// to the columns their lines went to (`own.shifts`; `lines` as given to `share_own_lines`, `content_top` the
    /// content box's top): a box on one line moves with it; a box on several is the union of what each column holds of
    /// it, as Edge's `getBoundingClientRect` (its width on every line taken as its whole width). The boxes inside a box
    /// on several lines stay where that box's origin puts them (not yet: each on its own line).
    ///
    /// Cost: the lines of a box are those of its content area (its border box less its block-start and block-end
    /// borders and padding, which do not make its lines taller); the run's children follow each other on them, so the
    /// columns walked add up to the columns and the children. Past that budget a box's union is computed from its
    /// first and last columns and the tallest column, without walking (audit of 9c75922, W1: spans with `padding:
    /// 1e6px 0` covered every line, every column, 32 000 of them in 5.9 s, and their boxes were all the columns).
    pub(super) fn move_run_boxes(&mut self, placed: std::ops::Range<usize>, lines: &[[f64; 2]], own: &OwnLines, content_top: f64) {
        // The first column is `base` from the content box's left (a right-to-left container's is its last on the left).
        let base = own.frame[0];
        if (own.shifts.is_empty() && base == 0.0) || lines.is_empty() {
            return;
        }
        let line_at = |y: f64| lines.partition_point(|line| line[0] <= y).saturating_sub(1);
        let shift_at = |line: usize| own.shifts.partition_point(|shift| shift.from as usize <= line);
        let moved =
            |at: usize| at.checked_sub(1).map_or((base, 0.0), |at| (base + own.shifts[at].dx, own.shifts[at].dy));
        // The tallest column's lines, from its top: what a column between a box's first and last holds of it at most.
        let mut tallest = 0.0f64;
        let mut start = 0usize;
        for at in 0..=own.shifts.len() {
            let end = own.shifts.get(at).map_or(lines.len(), |shift| (shift.from as usize).min(lines.len()));
            if end > start {
                tallest = tallest.max(lines[end - 1][0] + lines[end - 1][1] - lines[start][0]);
            }
            start = end.max(start);
        }
        let mut walk_left = 2 * (own.shifts.len() + placed.len()) + 2;
        #[cfg(test)]
        if let Some(budget) = RUN_BOX_WALK_BUDGET.get() {
            walk_left = budget;
        }
        for index in placed {
            let record = self.ws.results[index];
            if record == NONE {
                continue;
            }
            let laid = self.ws.records[record as usize];
            if laid.flags & PENDING != 0 {
                continue;
            }
            let (top, bottom) = (laid.y - content_top, laid.y - content_top + laid.height.max(0.0));
            // Its content area: an inline box's block-start and block-end borders and padding are around it on every
            // line, outside the lines' heights.
            let (inner_top, inner_bottom) = {
                let style = self.own_style(laid.node);
                let padding = style.padding.resolve(Some(own.frame[2]));
                let above = (style.border.top + padding.top).max(0.0);
                let below = (style.border.bottom + padding.bottom).max(0.0);
                if top + above <= bottom - below {
                    (top + above, bottom - below)
                } else {
                    let middle = (top + bottom) / 2.0;
                    (middle, middle)
                }
            };
            // The lines it is on: the one its middle is on when its content area is no taller than a line and a half,
            // else from a quarter of a line inside its top to a quarter of a line inside its bottom (its content area
            // may pass its line's edges). An atomic inline is on one line, whatever its margins make it pass.
            let middle = line_at((inner_top + inner_bottom) / 2.0);
            let atomic = matches!(self.inline_kind(laid.node), super::inline_run::InlineKind::Atomic);
            let (first, last) = if atomic || inner_bottom - inner_top <= lines[middle][1] * 1.5 {
                (middle, middle)
            } else {
                let first = line_at(inner_top + lines[line_at(inner_top)][1] / 4.0);
                let last = line_at(inner_bottom - lines[line_at(inner_bottom)][1] / 4.0);
                (first, last.max(first))
            };
            let (from, to) = (shift_at(first), shift_at(last));
            // A `<br>` stays at its first column's left, its top in its own column: Chromium places a text's box in
            // the fragment of its block it is in (the column) and maps it through the block's first fragment (Edge 158,
            // WPT css-break `widows-001`: the breaks of the second and third columns' lines at the first's x).
            let forced_break = from == to && self.is_forced_break(laid.node);
            let target = &mut self.ws.records[record as usize];
            if from == to {
                let (dx, dy) = moved(from);
                let dx = if forced_break { base } else { dx };
                target.x = layout_unit(target.x + dx);
                target.y = layout_unit(target.y + dy);
                continue;
            }
            // Over several columns: each column's lines of it, from where its part starts to where it ends, as far
            // inside its lines there as it is inside its first and its last (its content area in the line box; the
            // painter sets the run from its first text's box, which stays where its first line is).
            let (inset_top, inset_bottom) = (top - lines[first][0], lines[last][0] + lines[last][1] - bottom);
            // What column `at` holds of it: its left and top, its right and bottom (from the content box).
            let part = |at: usize| -> Option<[f64; 4]> {
                let (dx, dy) = moved(at);
                let start = at.checked_sub(1).map_or(0, |at| own.shifts[at].from as usize).max(first);
                let end = own.shifts.get(at).map_or(lines.len(), |next| next.from as usize).min(last + 1);
                (start < end).then(|| {
                    [
                        laid.x + dx,
                        lines[start][0] + inset_top + dy,
                        laid.x + laid.width + dx,
                        lines[end - 1][0] + lines[end - 1][1] - inset_bottom + dy,
                    ]
                })
            };
            let (mut left, mut right, mut high, mut low) = (INFINITY, -INFINITY, INFINITY, -INFINITY);
            let mut unite = |[x0, y0, x1, y1]: [f64; 4]| {
                (left, high, right, low) = (left.min(x0), high.min(y0), right.max(x1), low.max(y1));
            };
            if to - from < walk_left {
                walk_left -= to - from + 1;
                for at in from..=to {
                    if let Some(rect) = part(at) {
                        unite(rect);
                    }
                }
            } else {
                // Past the budget: its first and last columns as they are, and the ones between whole, each from its
                // top (where its first line is, `inset_top` above or below it) to the tallest column's end at most. The
                // columns move one way, so the first and last are the extreme ones.
                for rect in [part(from), part(to)].into_iter().flatten() {
                    unite(rect);
                }
                if to > from + 1 {
                    let (dx, _) = moved(from + 1);
                    let (far, _) = moved(to - 1);
                    unite([laid.x + dx.min(far), inset_top, laid.x + laid.width + dx.max(far), tallest - inset_bottom]);
                }
            }
            if left <= right && high <= low {
                target.x = layout_unit(left);
                target.y = layout_unit(content_top + high);
                target.width = right - left;
                target.height = low - high;
            }
        }
    }

    /// Share a multi-column container's in-flow children out between its columns, from where the single column put
    /// them (`content_top` and `content_left` its content box's top and left, `available` its width): splits those the
    /// columns may split ([`Self::fragmentation`]), moves the records to their columns and returns the columns' height
    /// and how many columns hold content (at most `u16::MAX`, which the display list's rules use: audit of 2026-11-25,
    /// A1), and with spanners, its entry of rows (`Workspace::column_rows`), which its record completes. `definite` is
    /// the content box's definite height (then the columns are that tall when `column-fill: auto`, at most that tall
    /// when balanced), `given` whether that height is one its parent gave it (flexed, stretched: `Sizing::given_height`),
    /// `maximum` its maximum. Its own runs between blocks broken between their lines come back with the
    /// frame the painter breaks them again in ([`OwnRuns`]). Its own absolute children's static positions (theirs in
    /// `Workspace::statics` from `statics`) go to their columns ([`OwnStatic`]). `ends`: what `text-box-trim` its first and
    /// last lines have.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn share_columns(
        &mut self,
        node: u32,
        style: &Style,
        multicol: Multicol,
        columns: Columns,
        (child_base, child_count, result_base, runs_at, statics): (usize, usize, usize, usize, usize),
        (content_top, content_left, available): (f64, f64, f64),
        (definite, given): (Option<f64>, bool),
        maximum: Option<f64>,
        ends: u8,
    ) -> Result<(f64, u16, Option<usize>, Option<OwnRuns>, [Option<f64>; 2]), PassError> {
        #[cfg(test)]
        COLUMN_LAYOUTS.with(|layouts| layouts.set(layouts.get() + 1));
        let mut boxes: Vec<ColumnBox> = Vec::new();
        let mut items: Vec<ColumnItem> = Vec::new();
        // The runs between blocks broken a piece a line (`Pass::push_run`), for the painter.
        let mut runs: Vec<RunPiece> = Vec::new();
        // The spanners (`column-span: all`, CSS Multi-column 1 §6), children of the container or deeper in the blocks
        // the columns split: each cuts the pieces into rows of columns (`(item, box)`: the first piece after it).
        let mut breaks: Vec<(u32, u32)> = Vec::new();
        // The children the columns move: placed, in flow, not floating.
        let moved = |pass: &Self, index: usize| {
            let placed = pass.ws.results[result_base + index];
            let child = pass.ws.children[child_base + index];
            (placed != NONE && pass.in_flow(child) && !pass.floating(child)).then_some(placed)
        };
        // The absolute boxes in the content whose containing block the columns split (`Pass::share_absolutes`): in
        // the row of columns they are in (not with `column-height`, where they move with the box that laid them out,
        // as before).
        let column_height = (multicol.height > 0.0).then_some(multicol.height);
        let wraps = match multicol.wrap() {
            ColumnWrap::Wrap => true,
            ColumnWrap::NoWrap => false,
            ColumnWrap::Auto => column_height.is_some(),
        };
        let mut absolutes: Vec<(u32, u32)> = Vec::new();
        let broken = column_height.or(definite.filter(|_| wraps)).is_none();
        // The most the columns may be high, known before they are shared out (`Pass::fragmentation`).
        let bound = column_height.or(definite).or(maximum);
        // Flex lines and grid rows broken in parallel (`ParallelSet`): not with `column-height` (kept whole there).
        let mut parallels = Parallels::default();
        let parallel = broken;
        // Its own absolute boxes, whose static positions go to the columns (`OwnStatic`).
        let mut own_statics: Vec<OwnStatic> = Vec::new();
        // Boxes of no height split around the content that overflows them (`Pass::fragmentation`).
        let mut split_empty = true;
        // Columns of a known height filled one after the other, left to right, that cut a multi-column container
        // nested in them lay it out again in rows that go on in them (`Band`): the first time, it is cut where it
        // reaches a column's end.
        // (Not one laid out in such rows itself.)
        let banded = self.own_band(node);
        // (Not one under `MAX_BAND_LEVELS` others: it is laid out once.)
        let band_height = definite.filter(|_| {
            banded.is_none()
                && self.columns_depth <= MAX_BAND_LEVELS
                && multicol.fills_sequentially()
                && column_height.is_none()
                && !wraps
                && self.columns_mode == WritingMode::HorizontalTb
                && style.text_direction == crate::flex::Direction::Ltr
        });
        let probe = band_height.is_some() && !self.ws.holds_bands(node);
        let banding = band_height.map(|_| (node, probe));
        self.trims_columns = style.text_box & text_box::BOTH != 0;
        // In such rows with spanners, in an automatic height, its spanners' pieces too (`Pass::share_banded_spans`),
        // when what they hold lets them. (A height its parent gave it is one these rows gave it first: an item of a
        // single-line column flex container, flexed to its content's height, `stacks_blocks`.)
        let mut span_pieces = banded.is_some() && (definite.is_none() || given) && column_height.is_some() == wraps;
        // (In rows that go on in outer columns, its columns are no higher than those: a box taller that avoids breaks
        // inside it is broken there as in them, Chromium 152, probed: a spanner 130 high.)
        let pieces_bound = bound.or(banded.map(|at| self.ws.bands[at].height));
        loop {
            let mut budget = FLOAT_BAND_BUDGET.saturating_add(child_count.saturating_mul(4));
            // Its own runs between its blocks, still pending (`Pass::keep_run`), in the order of their children.
            let mut run = runs_at.min(self.ws.pending_runs.len());
            let mut index = 0usize;
            // The box of the last child collected, when no run came after it (`OwnStatic::before`).
            let mut last_top = NONE;
            while index < child_count {
                while self.ws.pending_runs.get(run).is_some_and(|own| own.children != node || (own.first as usize) < index) {
                    run += 1;
                }
                if let Some(own) = self.ws.pending_runs.get(run).copied()
                    && own.first as usize == index
                    && (index + 1..=child_count).contains(&(own.end as usize))
                    && self.plain_run((index..own.end as usize).filter_map(|at| moved(self, at)))
                {
                    let records = (index..own.end as usize).filter_map(|at| moved(self, at));
                    let lists = (&mut boxes, &mut items, &mut runs);
                    self.push_run(records, (NONE, (0.0, 0.0)), own, content_top, 0, (style.orphans, style.widows), lists, broken.then_some(&mut absolutes))
                        .map_err(|error| self.fail(node, error))?;
                    last_top = NONE;
                    index = own.end as usize;
                    continue;
                }
                // A float alone in its band moves as a block does (`float_stands_alone`).
                let float = || {
                    let placed = self.ws.results[result_base + index];
                    let siblings = (0..child_count).map(|at| self.ws.results[result_base + at]);
                    (placed != NONE
                        && self.floating(self.ws.children[child_base + index])
                        && self.float_stands_alone(placed, siblings, &mut budget))
                    .then_some(placed)
                };
                let child = self.ws.children[child_base + index];
                if self.own_style(child).position.out_of_flow() && self.own_style(child).display != Display::None {
                    own_statics.try_reserve(1).map_err(|_| self.fail(node, FlexError::AllocationFailed))?;
                    own_statics.push(OwnStatic {
                        index: statics + index,
                        first: items.len() as u32,
                        row: breaks.len() as u32,
                        before: last_top,
                        moved: None,
                    });
                }
                if let Some(placed) = moved(self, index).or_else(float) {
                    last_top = boxes.len() as u32;
                    let lists = (&mut boxes, &mut items, &mut breaks, &mut runs);
                    let found = (broken.then_some(&mut absolutes), parallel.then_some(&mut parallels));
                    (self.banding, self.span_pieces) = (banding, span_pieces);
                    let collected = self.collect_pieces(placed, (content_top, (0.0, 0.0), true, (pieces_bound, split_empty)), lists.0, lists.1, lists.2, lists.3, found);
                    (self.banding, self.span_pieces) = (None, false);
                    collected.map_err(|error| self.fail(node, error))?;
                }
                index += 1;
            }
            // A box of no height split around content that overflows it, when what follows it starts above that
            // content's end and the fill does not go on from the box's end (`Filling::resume_at`: not in a container
            // broken in parallel): kept whole again, as the fill would put what follows in the column that content
            // took it to.
            let overlapped = split_empty
                && boxes.iter().any(|laid_box| {
                    let (first, last) = (laid_box.first as usize, laid_box.last as usize);
                    laid_box.split
                        && laid_box.height <= 0.0
                        && last > first
                        && parallels.resumes.binary_search_by_key(&laid_box.last, |&(item, ..)| item).is_err()
                        && items.get(last).is_some_and(|next| {
                            next.top < items[first..last].iter().map(ColumnItem::bottom).fold(f64::NEG_INFINITY, f64::max) - 1e-9
                        })
                });
            let unspanned = span_pieces && !breaks.is_empty() && !self.spans_band(&boxes, &items, &breaks, (&absolutes, &parallels));
            if !overlapped && !unspanned {
                break;
            }
            if unspanned {
                span_pieces = false;
            } else {
                split_empty = false;
            }
            (boxes.clear(), items.clear(), breaks.clear(), runs.clear(), absolutes.clear(), own_statics.clear());
            parallels = Parallels::default();
        }
        self.trims_columns = false;
        self.clone_costs(&boxes, &mut items);
        self.trim_costs((node, [style.text_box & text_box::BOTH, ends]), content_top, &boxes, &runs, &breaks, &mut items);
        self.repeat_costs(&mut boxes, &mut items, bound);
        self.lead_costs(content_top, &boxes, &breaks, &mut items, bound);
        self.columns_along(&mut boxes);
        let mut placement = Vec::new();
        placement
            .try_reserve(items.len())
            .map_err(|_| self.fail(node, FlexError::AllocationFailed))?;
        placement.resize(items.len(), (0u32, 0u32));
        // Nested in columns that its end cut, its rows `column-height` high go on in them, with its spanners or without.
        if let Some(at) = banded
            && let Some(high) = column_height
            && wraps
            && absolutes.is_empty()
            && (span_pieces || breaks.is_empty() && parallels.resumes.is_empty() && !items.iter().any(|item| item.flags & OWN_HEIGHT != 0))
            && self.bands_in_columns(node)
        {
            let band = self.ws.bands[at];
            let count = columns.count.max(1);
            let high = column_room(high).1;
            let gap = style.row_gap.resolve_gap(definite).max(0.0);
            let mut tops: Vec<Tops> = Vec::new();
            let mut shifts: Vec<f64> = Vec::new();
            if items.iter().any(|item| item.flags & OWN_HEIGHT != 0) {
                shifts.try_reserve(items.len()).map_err(|_| self.fail(node, FlexError::AllocationFailed))?;
                shifts.resize(items.len(), 0.0);
            }
            let flows = Flows { sets: &[], starts: &parallels.starts, base: 0, resumes: &parallels.resumes, lift: 0.0, rows: &parallels.rows, spans: &parallels.spans, naturals: &parallels.naturals, grown: None };
            let lists = (&boxes[..], &mut items[..], &mut placement[..], &mut tops, &mut shifts[..]);
            let balance = !multicol.fills_sequentially();
            let closed = style.border.bottom > 0.0 || style.padding.resolve(Some(available)).bottom > 0.0;
            let shared = self.share_banded_rows(node, lists, (&breaks, flows), count, band, (high, gap), (content_top, closed, definite), balance)?;
            if !shifts.is_empty() {
                shift_pieces(&mut items, &mut boxes, &shifts);
            }
            let pushed = band.pushed || shared.room > band.room + 1e-9;
            let band = Band { rows: shared.outers, last: shared.last, room: shared.room, pushed, ..band };
            self.ws.bands[at] = band;
            for own in &mut own_statics {
                own.row = own.row.saturating_mul(2).min(shared.rows.len().saturating_sub(1) as u32);
            }
            let band_rows = BandRows { lift: band.room - band.height, pitch: band.pitch, first: band.room, down: 0.0 };
            let placed = Placed { columns, content_top, content_left, per_row: count, row_pitch: 0.0, last_row: (u32::MAX, 0.0), band: Some(band_rows), parts: &shared.parts };
            let own = self.place_pieces(&mut boxes, (&items, &mut runs), &placement, &tops, &shared.rows, &placed, (&parallels.orders, &mut own_statics))?;
            self.note_own_statics(node, &own_statics)?;
            let baselines = self
                .column_baselines(&boxes, (&items, &runs), (&placement, &tops), &shared.rows, &placed)
                .map_err(|error| self.fail(node, error))?;
            let own = (!own.is_empty()).then(|| OwnRuns { frame: [0.0, 0.0, columns.width, high], runs: own });
            let extent = if shared.outers == 1 { shared.last } else { band.room + f64::from(shared.outers - 2) * band.height + shared.last };
            return Ok((extent, u16::try_from(shared.filled).unwrap_or(u16::MAX), None, own, baselines));
        }
        // Nested in columns that its end cut, in rows that go on in them with its spanners (`Band`, `SegmentBand`).
        if let Some(at) = banded
            && span_pieces
            && column_height.is_none()
            && !breaks.is_empty()
        {
            let band = self.ws.bands[at];
            let mut tops: Vec<Tops> = Vec::new();
            let mut shifts: Vec<f64> = Vec::new();
            if items.iter().any(|item| item.flags & OWN_HEIGHT != 0) {
                shifts.try_reserve(items.len()).map_err(|_| self.fail(node, FlexError::AllocationFailed))?;
                shifts.resize(items.len(), 0.0);
            }
            let flows = Flows { sets: &[], starts: &parallels.starts, base: 0, resumes: &parallels.resumes, lift: 0.0, spans: &[], naturals: &[], rows: &[], grown: None };
            let lists = (&boxes[..], &mut items[..], &mut placement[..], &mut tops, &mut shifts[..]);
            let balance = !multicol.fills_sequentially();
            let (rows, outer, last, filled, room) = self.share_banded_spans(node, lists, &breaks, flows, columns.count.max(1), band, content_top, balance)?;
            if !shifts.is_empty() {
                shift_pieces(&mut items, &mut boxes, &shifts);
            }
            let pushed = band.pushed || room > band.room + 1e-9;
            let band = Band { rows: outer, last, room, pushed, ..band };
            self.ws.bands[at] = band;
            // (Its own absolute boxes' rows of columns, a spanner after each: `OwnStatic::row`.)
            for own in &mut own_statics {
                own.row = own.row.saturating_mul(2).min(rows.len().saturating_sub(1) as u32);
            }
            let band_rows = BandRows { lift: band.room - band.height, pitch: band.pitch, first: band.room, down: 0.0 };
            let placed = Placed { columns, content_top, content_left, per_row: columns.count.max(1), row_pitch: 0.0, last_row: (outer - 1, last), band: Some(band_rows), parts: &[] };
            let own = self.place_pieces(&mut boxes, (&items, &mut runs), &placement, &tops, &rows, &placed, (&parallels.orders, &mut own_statics))?;
            self.note_own_statics(node, &own_statics)?;
            let baselines = self
                .column_baselines(&boxes, (&items, &runs), (&placement, &tops), &rows, &placed)
                .map_err(|error| self.fail(node, error))?;
            let own = (!own.is_empty()).then(|| OwnRuns { frame: [0.0, 0.0, columns.width, band.room], runs: own });
            let extent = if outer == 1 { last } else { band.room + f64::from(outer - 2) * band.height + last };
            return Ok((extent, u16::try_from(filled).unwrap_or(u16::MAX), None, own, baselines));
        }
        // Nested in columns that its end cut, in rows that go on in them (`Band`): without spanners or pieces broken in
        // parallel.
        if let Some(at) = banded
            && breaks.is_empty()
            && parallels.sets.is_empty()
            && parallels.resumes.is_empty()
            && self.bands_in_columns(node)
        {
            let band = self.ws.bands[at];
            let count = columns.count.max(1);
            let mut tops: Vec<Tops> = Vec::new();
            let mut shifts: Vec<f64> = Vec::new();
            if items.iter().any(|item| item.flags & OWN_HEIGHT != 0) {
                shifts.try_reserve(items.len()).map_err(|_| self.fail(node, FlexError::AllocationFailed))?;
                shifts.resize(items.len(), 0.0);
            }
            let balance = !multicol.fills_sequentially();
            // (A balanced row over its absolute boxes too, as `share_row`'s: in its first row only, for now.)
            let mut flows_of_absolutes = if balance && !absolutes.is_empty() {
                self.absolute_flows(&boxes, &absolutes, content_top, bound).map_err(|error| self.fail(node, error))?
            } else {
                Vec::new()
            };
            let lists = (&mut items[..], &mut placement[..], &mut tops, &mut shifts[..]);
            let (rows, last, filled, room, content_row) =
                self.share_banded(node, lists, count, band, content_top, definite, (balance, &mut flows_of_absolutes))?;
            if !shifts.is_empty() {
                shift_pieces(&mut items, &mut boxes, &shifts);
            }
            let pushed = band.pushed || room > band.room + 1e-9;
            let band = Band { rows, last, room, pushed, ..band };
            self.ws.bands[at] = band;
            let tops_end = u32::try_from(tops.len()).map_err(|_| self.fail(node, FlexError::AllocationFailed))?;
            let plan = RowPlan { first: 0, end: items.len() as u32, tops_start: 0, tops_end, row_top: 0.0, height: band.height, delta: 0.0, band: None, parts: 0 };
            let band_rows = BandRows { lift: band.room - band.height, pitch: band.pitch, first: band.room, down: 0.0 };
            let last_row = content_row;
            let placed = Placed { columns, content_top, content_left, per_row: count, row_pitch: 0.0, last_row, band: Some(band_rows), parts: &[] };
            let origins = self.ws.run_absolute_origins.len();
            let holders = self.absolute_holders(&boxes, &absolutes).map_err(|error| self.fail(node, error))?;
            let own = self.place_pieces(&mut boxes, (&items, &mut runs), &placement, &tops, &[plan], &placed, (&parallels.orders, &mut own_statics))?;
            self.note_own_statics(node, &own_statics)?;
            let baselines = self
                .column_baselines(&boxes, (&items, &runs), (&placement, &tops), &[plan], &placed)
                .map_err(|error| self.fail(node, error))?;
            // Its absolute boxes broken on their own in those rows' columns (`Pass::share_absolute`), as high as their row,
            // the last's as the outer columns when filled in turn in an automatic height: they make it no higher
            // (Chromium 152, probed; WPT css-multicol `getclientrects-003`: an absolute box 170
            // high 160 down a relative block 350 high, in nested columns 50 down outer ones 100 high, is in three, 40,
            // 100 and 30 high; balanced, its pieces in the last row as high as it, probed too).
            if !absolutes.is_empty() {
                let last_row = if definite.is_none() && !balance { (u32::MAX, 0.0) } else { last_row };
                let placed = Placed { last_row, ..placed };
                self.share_absolutes(node, &boxes, &items, (&absolutes, &holders), (&placement, &tops), plan, &placed)?;
            }
            self.ws.run_absolute_origins.truncate(origins);
            let own = (!own.is_empty()).then(|| OwnRuns { frame: [0.0, 0.0, columns.width, band.room], runs: own });
            let extent = if rows == 1 { last } else { band.room + f64::from(rows - 2) * band.height + last };
            return Ok((extent, u16::try_from(filled).unwrap_or(u16::MAX), None, own, baselines));
        }
        // (Balanced columns hold no more than the content box is high, or may be, their rows as far apart: Edge 159, probed on 320
        // cases, and on 100 with spanners.)
        let most = definite.or(maximum).filter(|&most| most >= crate::text::unit());
        let balanced_most = most.map_or(f64::INFINITY, |most| column_room(most).1);
        // `column-height` and `column-wrap` (CSS Multi-column 2, Chromium 152), without spanners: columns that high (or
        // as high as the content box's definite height, for `column-wrap: wrap` without one), in rows of `count`
        // columns `row-gap` apart, one under the other, when they wrap (`auto` wraps with a column height; WPT
        // css-multicol `column-height-002`, `-003`, `-010`); else in one row, the content overflowing in columns beside
        // it (`column-height-005`, `-030`). Every row is that high, the last one too, its content balanced or not
        // (`column-height-014`: the container 4 rows of 25 high for 160 px of content in two columns).
        if breaks.is_empty()
            && let Some(height) = column_height.or(definite.filter(|&height| wraps && height >= crate::text::unit()))
        {
            let (height, room) = column_room(height);
            let per_row = if wraps { columns.count.max(1) } else { u32::MAX };
            let mut tops: Vec<Tops> = Vec::new();
            let lists = (&mut items[..], &mut placement[..], &mut tops);
            let balance = !multicol.fills_sequentially();
            let room = if balance { room.min(balanced_most) } else { room };
            let (plan, rows, last, last_height) = self.share_wrapped(node, lists, (columns.count.max(1), per_row, room), balance)?;
            let gap = style.row_gap.resolve_gap(definite).max(0.0);
            let row_pitch = height + gap;
            let mut entry: Option<usize> = None;
            for row in 0..rows {
                let filled = if row + 1 == rows { last } else { per_row };
                self.note_row(&mut entry, f64::from(row) * row_pitch, height, u16::try_from(filled).unwrap_or(u16::MAX))?;
            }
            let filled = if rows > 1 { per_row } else { last };
            let last_row = (rows - 1, last_height);
            let placed = Placed { columns, content_top, content_left, per_row, row_pitch, last_row, band: None, parts: &[] };
            let own = self.place_pieces(&mut boxes, (&items, &mut runs), &placement, &tops, &[plan], &placed, (&parallels.orders, &mut own_statics))?;
            self.note_own_statics(node, &own_statics)?;
            let baselines = self
                .column_baselines(&boxes, (&items, &runs), (&placement, &tops), &[plan], &placed)
                .map_err(|error| self.fail(node, error))?;
            let own = (!own.is_empty())
                .then(|| OwnRuns { frame: [0.0, 0.0, columns.width, height], runs: own });
            let extent = f64::from(rows) * row_pitch - gap;
            return Ok((extent, u16::try_from(filled).unwrap_or(u16::MAX), entry, own, baselines));
        }
        // The same with spanners, when they wrap (`Pass::share_wrapped_spans`).
        if !breaks.is_empty()
            && wraps
            && absolutes.is_empty()
            && !items.iter().any(|item| item.flags & OWN_HEIGHT != 0)
            && let Some(height) = column_height.or(definite.filter(|&height| height >= crate::text::unit()))
        {
            let (height, room) = column_room(height);
            let mut tops: Vec<Tops> = Vec::new();
            let pitch = height + style.row_gap.resolve_gap(definite).max(0.0);
            let count = columns.count.max(1);
            let lists = (&mut boxes[..], &mut items[..], &mut placement[..], &mut tops);
            let balance = !multicol.fills_sequentially();
            let (rows, tracks, filled, used) = self.share_wrapped_spans(node, lists, &breaks, count, (room, pitch), (content_top, available, definite), (balance, balanced_most))?;
            let mut entry: Option<usize> = None;
            for (row, used) in &rows {
                let Some(own) = row.band.filter(|_| row.first < row.end) else { continue };
                for at in 0..=own.last.0 {
                    let top = f64::from(own.outer + at) * pitch + if at == 0 { row.row_top } else { 0.0 };
                    let high = if at == own.last.0 { own.last.1 } else if at == 0 { own.first } else { height };
                    let held = if at == own.last.0 { used.saturating_sub(at * count) } else { count };
                    self.note_row(&mut entry, top, high, u16::try_from(held).unwrap_or(u16::MAX))?;
                }
            }
            let rows: Vec<RowPlan> = rows.into_iter().map(|(row, _)| row).collect();
            let band = BandRows { lift: 0.0, pitch: 0.0, first: height, down: pitch };
            let placed = Placed { columns, content_top, content_left, per_row: count, row_pitch: 0.0, last_row: (u32::MAX, 0.0), band: Some(band), parts: &[] };
            let own = self.place_pieces(&mut boxes, (&items, &mut runs), &placement, &tops, &rows, &placed, (&parallels.orders, &mut own_statics))?;
            self.note_own_statics(node, &own_statics)?;
            let baselines = self
                .column_baselines(&boxes, (&items, &runs), (&placement, &tops), &rows, &placed)
                .map_err(|error| self.fail(node, error))?;
            let own = (!own.is_empty()).then(|| OwnRuns { frame: [0.0, 0.0, columns.width, height], runs: own });
            // (A spanner taller than its row may end in the gap under it: the row's end, but at the next one's start.)
            let extent = f64::from(tracks - 1) * pitch + if used > pitch - 1e-9 { pitch } else { height };
            return Ok((extent, u16::try_from(filled).unwrap_or(u16::MAX), entry, own, baselines));
        }
        // Rows of columns between spanners, as Blink's column rows: each balanced on its own, a spanner below the row
        // before it across the content box, its margins its own (Edge 158: six blocks 20 high in three columns, a
        // spanner 30 high with margins of 10, three blocks: rows 40 and 20 high, the spanner at 50, the container 110
        // high). `row_top` is where the next row starts, from the content box's top; `flow_top` where its content
        // starts in the single column.
        let mut rows: Vec<RowPlan> = Vec::new();
        let mut tops: Vec<Tops> = Vec::new();
        let (mut row_top, mut flow_top, mut filled) = (0.0, 0.0, 0u16);
        // This container's own entry of rows, opened at its first row (verification of 939d3e4, C2: an absolute box
        // with spanners laid out after its container's rows went into the container's entry, still open).
        let mut entry: Option<usize> = None;
        let limit = definite.or(maximum);
        let remaining = |limit: Option<f64>, row_top: f64| limit.map(|limit| (limit - row_top).max(0.0));
        // Balanced over absolute boxes, columns nested in another container's are no higher than the room of its
        // columns (`outer_column_room`): Blink bounds them by the room left in the outer column, the absolute boxes'
        // overflow going on in further columns (WPT css-break `out-of-flow-in-multicolumn-020`: in columns 100 high,
        // nested ones holding 200 of content and absolute boxes 350 high are 100 high); once the outer columns' first
        // layout gave it (`Band`), by the room left below what is before it there (probed:
        // after a block 10 high, columns 90 high).
        // Laid out in such rows (`Band`) but here (`share_banded` takes no piece broken in parallel, nor spanners
        // `share_banded_spans` does not take), in its first row's room all the same, its content past it in columns
        // beside it, where those rows go when it starts at an outer column's top (Chromium 152 goes on in rows,
        // probed: a flex row of items 400 high in nested columns of outer ones 100 high;
        // WPT css-break `flexbox/multi-line-column-flex-fragmentation-035`).
        let unbanded = banded.filter(|_| self.columns_depth > 1).map(|at| self.ws.bands[at].room);
        let nested_room = if self.columns_depth > 1 && !absolutes.is_empty() {
            unbanded.or_else(|| self.outer_column_room(node))
        } else {
            unbanded
        };
        let bounded = |limit: Option<f64>, flows: &[AbsoluteFlow]| match (limit, nested_room) {
            (Some(limit), Some(room)) if unbanded.is_some() || !flows.is_empty() => Some(limit.min(room)),
            (None, room) if unbanded.is_some() || !flows.is_empty() => room,
            (limit, _) => limit,
        };
        let mut start = 0usize;
        // What the fills move each piece by in the single column, with parallel flows or a box's own height
        // (`fill_flows`, `OWN_HEIGHT`).
        let mut shifts: Vec<f64> = Vec::new();
        if !parallels.sets.is_empty() || !parallels.resumes.is_empty() || items.iter().any(|item| item.flags & OWN_HEIGHT != 0) {
            shifts.try_reserve(items.len()).map_err(|_| self.fail(node, FlexError::AllocationFailed))?;
            shifts.resize(items.len(), 0.0);
        }
        let grown = std::cell::RefCell::new(Vec::new());
        let flows = Flows { sets: &parallels.sets, starts: &parallels.starts, base: 0, resumes: &parallels.resumes, lift: 0.0, spans: &parallels.spans, naturals: &parallels.naturals, rows: &parallels.rows, grown: Some(&grown) };
        // The absolute boxes broken on their own go to the row of columns they are in, before the spanner after them
        // in the tree (Blink lays one out in the columns of the row its start is in, as many more as it needs beside
        // them: WPT css-break `out-of-flow-in-multicolumn-015`), and take part in balancing it (`AbsoluteFlow`). The
        // first of each row's, from the first row's.
        let mut row_absolutes: Vec<usize> = Vec::new();
        let mut absolute = 0usize;
        // The spanner before the row (its box, its bottom in the single column and its bottom margin), and the last
        // one's box and bottom margin when it is a child of the container.
        let (mut after, mut previous): (Option<(usize, f64, f64)>, Option<(usize, f64)>) = (None, None);
        for &(at, spanner) in &breaks {
            let at = at as usize;
            if let Some(after) = after.take()
                && start < at
                && let Some(top) = self.row_after_spanner(&boxes, &items, after, start)
            {
                flow_top = top;
            }
            // The row before it, balanced however its container fills (only the last row is filled in turn).
            let own = absolute..absolute + absolutes[absolute..].partition_point(|&(index, _)| index < spanner);
            let mut flows_of_absolutes = if own.is_empty() {
                Vec::new()
            } else {
                self.absolute_flows(&boxes, &absolutes[own.clone()], content_top + flow_top, bound).map_err(|error| self.fail(node, error))?
            };
            let row = (row_top, flow_top, bounded(remaining(limit, row_top), &flows_of_absolutes));
            if !absolutes.is_empty() {
                row_absolutes.try_reserve(1).map_err(|_| self.fail(node, FlexError::AllocationFailed))?;
                row_absolutes.push(own.start);
            }
            absolute = own.end;
            let lists = (&mut items[..], &mut placement[..], &mut tops);
            let flowing = (flows, (!shifts.is_empty()).then_some(&mut shifts[..]), &mut flows_of_absolutes[..]);
            let (plan, used) = self.share_row(node, lists, start..at, columns.count, row, None, flowing)?;
            self.note_row(&mut entry, row_top, plan.height, used)?;
            filled = filled.max(used);
            rows.try_reserve(1).map_err(|_| self.fail(node, FlexError::AllocationFailed))?;
            rows.push(plan);
            // Below the row: a child of the container its top margin below it (Edge 158); one deeper as far below the
            // row's content as the single column put it, the margins and the block-start borders and padding of the
            // blocks it is in included (Edge 158: a spanner 4 below the top of a block 5 below the container's, first
            // in it, is 9 below the row before).
            // A relative spanner moves alone, as Edge's: its offset is no part of the rows (verification of 939d3e4,
            // C3: `top: 1000px` moved the next row 1 000 px up).
            let laid = self.ws.records[boxes[spanner as usize].record as usize];
            let shift = self.style(laid.node).relative_offset(Some(available), definite);
            let index = spanner as usize;
            // (The spanner before it, its bottom margin, when nothing is between them.)
            let met = previous.filter(|&(before, _)| boxes[before].end as usize == index && at == start).map(|(_, margin)| margin);
            let spanner = &mut boxes[index];
            spanner.span_shift = shift;
            let single = spanner.y - shift.1 - content_top;
            // Children of the container in turn with nothing between them: their margins meet, as siblings' do
            // (Chromium 152, probed: bottom and top margins of 20 and 20 are 20 apart, of 10
            // and 30 are 30; WPT css-multicol `multicol-span-all-margin-001`).
            let gap = if spanner.parent == NONE {
                match met {
                    Some(margin) => {
                        let top = laid.margins.top;
                        margin.max(top).max(0.0) + margin.min(top).min(0.0) - margin
                    }
                    None => laid.margins.top,
                }
            } else {
                let end = if at > start { items[at - 1].bottom() + flow_top } else { flow_top };
                (single - end).max(0.0)
            };
            spanner.span_top = row_top + plan.height + gap;
            previous = (spanner.parent == NONE).then_some((index, laid.margins.bottom));
            after = Some((index, single + laid.height, laid.margins.bottom));
            row_top = spanner.span_top + laid.height + laid.margins.bottom;
            flow_top = single + laid.height + laid.margins.bottom;
            start = at;
        }
        // The last row: `column-fill: auto` fills it one column after the other, in a definite height in the height
        // the rows and spanners above leave (Edge 158), in an automatic one as high as its content (`share_row`).
        let spanned = !breaks.is_empty();
        let sequential =
            multicol.fills_sequentially().then(|| definite.map_or(f64::INFINITY, |definite| (definite - row_top).max(0.0)));
        let end = items.len();
        if let Some(after) = after
            && start < end
            && let Some(top) = self.row_after_spanner(&boxes, &items, after, start)
        {
            flow_top = top;
        }
        // The absolute boxes broken on their own take part in balancing the row they are in (`AbsoluteFlow`).
        if !absolutes.is_empty() {
            row_absolutes.try_reserve(1).map_err(|_| self.fail(node, FlexError::AllocationFailed))?;
            row_absolutes.push(absolute);
        }
        let mut flows_of_absolutes = if absolute < absolutes.len() && sequential.is_none_or(f64::is_infinite) {
            self.absolute_flows(&boxes, &absolutes[absolute..], content_top + flow_top, bound).map_err(|error| self.fail(node, error))?
        } else {
            Vec::new()
        };
        let row = (row_top, flow_top, bounded(remaining(limit, row_top), &flows_of_absolutes));
        let lists = (&mut items[..], &mut placement[..], &mut tops);
        let flowing = (flows, (!shifts.is_empty()).then_some(&mut shifts[..]), &mut flows_of_absolutes[..]);
        let (plan, used) = self.share_row(node, lists, start..end, columns.count, row, sequential, flowing)?;
        filled = filled.max(used);
        rows.try_reserve(1).map_err(|_| self.fail(node, FlexError::AllocationFailed))?;
        rows.push(plan);
        if spanned {
            self.note_row(&mut entry, row_top, plan.height, used)?;
        }
        // The multi-column containers nested in these columns that a column's end cut: laid out again in rows that go
        // on in them, these columns with them (`Band`, `Pass::compute_core`).
        if probe
            && !spanned
            && let Some(height) = band_height
        {
            self.request_bands(node, &boxes, &items, (&placement, &tops), height, columns)?;
        }
        if !shifts.is_empty() {
            grow_pieces(&mut items, &mut boxes, &grown.borrow(), &shifts);
            self.stretch_in_rows(&mut boxes, &mut items, &mut placement, &shifts);
            shift_pieces(&mut items, &mut boxes, &shifts);
        }
        let (per_row, row_pitch, last_row) = (u32::MAX, 0.0, (u32::MAX, 0.0));
        let placed = Placed { columns, content_top, content_left, per_row, row_pitch, last_row, band: None, parts: &[] };
        let origins = self.ws.run_absolute_origins.len();
        let holders = self.absolute_holders(&boxes, &absolutes).map_err(|error| self.fail(node, error))?;
        let own = self.place_pieces(&mut boxes, (&items, &mut runs), &placement, &tops, &rows, &placed, (&parallels.orders, &mut own_statics))?;
        self.note_own_statics(node, &own_statics)?;
        let baselines = self
            .column_baselines(&boxes, (&items, &runs), (&placement, &tops), &rows, &placed)
            .map_err(|error| self.fail(node, error))?;
        for (row, &from) in row_absolutes.iter().enumerate() {
            let to = row_absolutes.get(row + 1).copied().unwrap_or(absolutes.len());
            if from < to {
                self.share_absolutes(node, &boxes, &items, (&absolutes[from..to], &holders[from..to]), (&placement, &tops), rows[row], &placed)?;
            }
        }
        self.ws.run_absolute_origins.truncate(origins);
        // (In an automatic height, as high as its row: `share_row`.) Filled in turn in another container's columns, as
        // high as its own content in them: its absolute boxes are broken in columns as high as the room there, but
        // make it no higher (Chromium 152, probed; WPT css-break
        // `out-of-flow-in-multicolumn-021`: in columns 100 high, nested ones of no content around an absolute box 400
        // high are 0 high), as they do when not nested.
        let height = match (sequential, definite) {
            (Some(_), Some(definite)) if !spanned => definite.max(0.0),
            (Some(turn), None) if turn.is_infinite() && nested_room.is_some() && !flows_of_absolutes.is_empty() => {
                let content = items[start..end].iter().map(ColumnItem::bottom).fold(0.0, f64::max);
                row_top + content.min(plan.height)
            }
            _ => row_top + plan.height,
        };
        // Its own runs' lines are broken again in its first column (`ColumnLines`, which its record completes).
        let own = (!own.is_empty()).then(|| OwnRuns { frame: [0.0, 0.0, columns.width, height], runs: own });
        Ok((height, filled, entry, own, baselines))
    }

    /// Keeps where the columns moved a container's own absolute boxes' static positions (`OwnStatic`) for its
    /// `position_absolute`, which lays them out next (`Workspace::static_columns`).
    fn note_own_statics(&mut self, node: u32, own_statics: &[OwnStatic]) -> Result<(), PassError> {
        for own in own_statics {
            if let Some(moved) = own.moved {
                self.ws.static_columns.try_reserve(1).map_err(|_| self.fail(node, FlexError::AllocationFailed))?;
                self.ws.static_columns.push((own.index, moved));
            }
        }
        Ok(())
    }

    /// Breaks the absolute boxes in the columns' content between the columns (`absolutes`: their index among the
    /// `boxes`, already placed, and their record as laid out), as Blink lays out the absolute boxes of a fragmentation
    /// context in its fragmentainers once their containing blocks are (`OutOfFlowLayoutPart`, CSS Fragmentation 3 §2):
    /// each on its own, from where the single column put it, in columns as high as the `row`'s, as many more past the
    /// last as it needs, its pieces as the content's are (WPT css-break `out-of-flow-in-multicolumn-002`: an absolute
    /// box's child 400 high in columns 100 high, four fragments). Its box is the union of its fragments, as any's. The
    /// absolute boxes it lays out go after it, in its own columns (`-022`); a spanner in it spans nothing (`-008`).
    /// One whose containing block the columns broke is laid out again in that block as high as it is now, and starts as far
    /// down it (`Pass::absolute_in_broken`).
    #[allow(clippy::too_many_arguments)]
    fn share_absolutes(
        &mut self,
        node: u32,
        boxes: &[ColumnBox],
        items: &[ColumnItem],
        (absolutes, holders): (&[(u32, u32)], &[[BoxRecord; 2]]),
        (placement, tops): (&[(u32, u32)], &[Tops]),
        row: RowPlan,
        placed: &Placed,
    ) -> Result<(), PassError> {
        if row.height < crate::text::unit() {
            return Ok(());
        }
        let in_row = &tops[row.tops_start as usize..row.tops_end as usize];
        // The last column the row's content reaches (not always the last piece's: `Filling::resume_at`); the ones past
        // it go on from its top, `height` apart.
        let last = placement[row.first as usize..row.end as usize].iter().map(|&(_, last)| last).max().unwrap_or(0);
        // The absolute boxes of the ones broken: walked, not nested, however deep.
        let mut nested: Vec<NestedAbsolutes> = Vec::new();
        // What the columns made the rows of the last grid looked at higher by (`Pass::rows_growth`), and which that is.
        let mut grown: (u32, Vec<(f64, f64)>) = (NONE, Vec::new());
        for (&(index, record), [holder, parent]) in absolutes.iter().zip(holders) {
            let again = if placed.band.is_some() {
                None
            } else if let Some(start) = self.static_in_flex((boxes, items), (index, record, parent), (placement, in_row), row, placed)? {
                Some(start)
            } else {
                self.absolute_in_broken(node, (boxes, items), (index, record, holder), (placement, in_row), &mut grown, row, placed)?
            };
            let (record, start) = again.map_or((record, None), |(record, start)| (record, Some(start)));
            if let Some(inner) = self.share_absolute(node, boxes, (index, record), start, ((0.0, 0.0), in_row, last), row, placed)? {
                nested.try_reserve(1).map_err(|_| self.fail(node, FlexError::AllocationFailed))?;
                nested.push(inner);
            }
        }
        while let Some(outer) = nested.pop() {
            for &absolute in &outer.absolutes {
                let columns = (outer.origin, &outer.tops[..], outer.last);
                if let Some(inner) = self.share_absolute(node, &outer.boxes, absolute, None, columns, row, placed)? {
                    nested.try_reserve(1).map_err(|_| self.fail(node, FlexError::AllocationFailed))?;
                    nested.push(inner);
                }
            }
        }
        Ok(())
    }

    /// An absolute box whose containing block the columns broke, with an inset in the block direction: laid out again in that
    /// block as high as its fragments are, what breaks took counted (Edge 159, probed: in columns 100 high, a block of two
    /// boxes 40 and 70 high is 170 high for it, and `top: 50%` is 85 down). Its record, and where it starts: the column, its top
    /// in the single column and whether its first piece goes on to the next (`absolute_start`), counted down the block's
    /// fragments. Once a box and a fill; none when it stays as it was laid out.
    /// `holder`: its containing block's record as laid out. One a grid contains is laid out in the area its lines name, from where its first
    /// row starts to where its last one ends in the grid's fragments: a row that goes on in the next column starts where it
    /// did, and ends there (WPT css-break `grid/grid-item-oof-004`, `-005`, `-007`).
    #[allow(clippy::type_complexity, clippy::too_many_arguments)]
    fn absolute_in_broken(
        &mut self,
        node: u32,
        (boxes, items): (&[ColumnBox], &[ColumnItem]),
        (index, record, holder): (u32, u32, &BoxRecord),
        (placement, tops): (&[(u32, u32)], &[Tops]),
        grown: &mut (u32, Vec<(f64, f64)>),
        row: RowPlan,
        placed: &Placed,
    ) -> Result<Option<(u32, (u32, f64, bool))>, PassError> {
        let laid = self.ws.records[record as usize];
        let laid_box = boxes[index as usize];
        let (inset, lines) = {
            let style = self.own_style(laid.node);
            (style.inset, style.grid)
        };
        // (The area its lines name in the grid that contains it.)
        let known = &self.ws.contained_areas;
        let of = (holder.children, laid.node);
        let area = self.rows_of(holder).filter(|_| self.own_style(holder.node).display == Display::Grid).and_then(|_| known.get(known.partition_point(|area| (area.children, area.node) < of)));
        let area = area.filter(|area| (area.children, area.node) == of).map(|area| area.area);
        let clips = |pass: &Self, at: u32| pass.own_style(pass.ws.records[boxes[at as usize].record as usize].node).overflow_y() == Overflow::Clip;
        // (One whose containing block is an inline box, not among the columns' boxes: `run_absolutes`.)
        if self.holds_run_absolutes(&boxes[laid_box.parent as usize]) {
            return Ok(None);
        }
        // (With neither inset it is where its parent has it: in its area, when the grid is its parent.)
        let child = self.ws.records[boxes[laid_box.parent as usize].record as usize].node == holder.node;
        if !(area.is_some() && child) && inset.top.is_auto() && inset.bottom.is_auto() || laid.flags & ESCAPING != 0 || self.placing_anchoring(laid.node).is_some() {
            return Ok(None);
        }
        // (One whose containing block is an inline box, not a box among the columns': `run_absolutes`.)
        if self.run_absolute_in_inline(record) {
            return Ok(None);
        }
        // Its containing block.
        let (mut at, mut deep) = (laid_box.parent, 1usize);
        while at != NONE {
            let within = self.ws.records[boxes[at as usize].record as usize].node;
            if clips(self, at) {
                return Ok(None);
            }
            if self.contains_absolutes(within, &self.style(within)) {
                break;
            }
            (at, deep) = (boxes[at as usize].parent, deep + 1);
        }
        let Some(&around) = boxes.get(at as usize) else {
            return Ok(None);
        };
        let block = self.ws.records[around.record as usize];
        let (first, end) = (around.first, around.last);
        if around.spanner || around.inline || end <= first || first < row.first || end > row.end || self.is_table_part(&block) {
            return Ok(None);
        }
        let parent = self.ws.records[boxes[laid_box.parent as usize].record as usize].node;
        if [block.node, parent, laid.node].iter().any(|&own| self.frame_of(own) != self.frame) {
            return Ok(None);
        }
        if area.is_none() && self.own_style(block.node).display == Display::Grid && lines != Default::default() {
            return Ok(None);
        }
        let (start, last) = (placement[first as usize].0, placement[end as usize - 1].1);
        if last <= start {
            return Ok(None);
        }
        let height = row.height;
        let content_top = placed.content_top + (row.row_top - row.delta);
        let from = (around.y - content_top - top_of(tops, start)).max(0.0);
        let cut = f64::from(last - start) * height - from + items[end as usize - 1].bottom() - top_of(tops, last);
        let border = self.style(block.node).border;
        let bars = |flag: u8| if block.flags & flag != 0 { self.style(block.node).scrollbar_width } else { 0.0 };
        let size = [around.width - border.horizontal() - bars(VERTICAL_BAR), cut - border.vertical() - bars(HORIZONTAL_BAR)].map(|size| size.max(0.0));
        // Where its containing block starts from the border box's top and left, and its size.
        let (origin, size) = match area {
            None => ([border.left, border.top], size),
            Some(area) => {
                if grown.0 != at {
                    *grown = (at, self.rows_growth((boxes, items), at, holder, (placement, tops), (start, from, height), content_top)?);
                }
                let moved = |line: f64| grown.1[..grown.1.partition_point(|&(end, _)| end <= line + 1e-6)].last().map_or(0.0, |&(_, by)| by);
                let [[left, width], [first_line, last_line]] = area;
                let top = first_line + moved(first_line);
                let ends = holder.height - border.bottom - bars(HORIZONTAL_BAR);
                let bottom = if last_line >= ends - 1e-6 { cut - border.bottom - bars(HORIZONTAL_BAR) } else { last_line + moved(last_line) };
                ([left, top], [width, (bottom - top).max(0.0)])
            }
        };
        let mut depth = deep + 1;
        let mut up = self.source_of(node);
        while let Some(parent) = self.source.parent(up) {
            (up, depth) = (parent, depth + 1);
        }
        let frame = StaticFrame { x: 0.0, y: 0.0, width: size[0], height: size[1], block_y: None, inline_x: None, rooms: None };
        let style = self.style(parent);
        let (again, x, y, margins) = self.absolute_box(laid.node, depth, size[0], size[1], &style, frame)?;
        let new = self.ws.records[again as usize];
        if new.flags & ESCAPING != 0 {
            return Ok(None);
        }
        let down = from + origin[1] + y;
        // (Above its block's top, in the columns before; WPT css-break `flexbox/multi-line-column-flex-fragmentation-037`.)
        let first_column = placement[row.first as usize].0;
        let past = ((down - 1e-9) / height).floor().clamp(-f64::from(start - first_column.min(start)), f64::from(MAX_SLICED_COLUMNS));
        let column = (i64::from(start) + past as i64) as u32;
        let column_top = if column <= last { top_of(tops, column) } else { top_of(tops, last) + f64::from(column - last) * height };
        let own = down - past * height;
        let parent_box = boxes[laid_box.parent as usize];
        let x = if inset.left.is_auto() && inset.right.is_auto() { laid.x } else { around.x + origin[0] + x - parent_box.x };
        let moved = BoxRecord { x, y: column_top + own + content_top - parent_box.y, margins, ..new };
        let moved = self.push_record(moved)?;
        // (Its parent's copy of it, which the pieces are placed in: `share_absolute`.)
        self.ws.records[laid_box.record as usize] = self.ws.records[moved as usize];
        Ok(Some((moved, (column, column_top, own > 0.0 && own >= height - 1e-9))))
    }

    /// The record of the box among `boxes` that contains the absolute one at `index`, its parent's when none does.
    fn containing_record(&self, boxes: &[ColumnBox], index: u32) -> BoxRecord {
        let parent = boxes[index as usize].parent;
        let mut at = parent;
        while let Some(own) = boxes.get(at as usize) {
            let record = self.ws.records[own.record as usize];
            if self.contains_absolutes(record.node, &self.style(record.node)) {
                return record;
            }
            at = own.parent;
        }
        self.ws.records[boxes[parent as usize].record as usize]
    }

    /// The containing blocks of the `absolutes` as laid out, and their parents, before their copies take their places
    /// (`Pass::share_absolutes`).
    fn absolute_holders(&self, boxes: &[ColumnBox], absolutes: &[(u32, u32)]) -> Result<Vec<[BoxRecord; 2]>, FlexError> {
        let mut holders: Vec<[BoxRecord; 2]> = Vec::new();
        holders.try_reserve(absolutes.len()).map_err(|_| FlexError::AllocationFailed)?;
        holders.extend(absolutes.iter().map(|&(index, _)| [self.containing_record(boxes, index), self.ws.records[boxes[boxes[index as usize].parent as usize].record as usize]]));
        Ok(holders)
    }

    /// An absolute box with neither `top` nor `bottom` whose parent, laid out as `parent`, is a flex container in the columns: as
    /// far down the container's fragments as it was down it, whatever moves with the breaks beside it, but from their end when it
    /// is aligned to it, as much further as the breaks made them higher (Edge 159, probed: a centered one is not moved by that).
    /// None for any other.
    fn static_in_flex(
        &mut self,
        (boxes, items): (&[ColumnBox], &[ColumnItem]),
        (index, record, parent): (u32, u32, &BoxRecord),
        (placement, tops): (&[(u32, u32)], &[Tops]),
        row: RowPlan,
        placed: &Placed,
    ) -> Result<Option<(u32, (u32, f64, bool))>, PassError> {
        let laid = self.ws.records[record as usize];
        let laid_box = boxes[index as usize];
        let inset = self.own_style(laid.node).inset;
        let around = boxes[laid_box.parent as usize];
        let (first, end) = (around.first, around.last);
        if self.own_style(parent.node).display != Display::Flex
            || !(inset.top.is_auto() && inset.bottom.is_auto())
            || laid.flags & ESCAPING != 0
            || self.placing_anchoring(laid.node).is_some()
            || around.spanner
            || around.inline
            || end <= first
            || first < row.first
            || end > row.end
            || [parent.node, laid.node].iter().any(|&own| self.frame_of(own) != self.frame)
        {
            return Ok(None);
        }
        let height = row.height;
        let content_top = placed.content_top + (row.row_top - row.delta);
        let (start, last) = (placement[first as usize].0, placement[end as usize - 1].1.max(placement[first as usize].0));
        let from = (around.y - content_top - top_of(tops, start)).max(0.0);
        let cut = f64::from(last - start) * height - from + items[end as usize - 1].bottom() - top_of(tops, last);
        let down = from + laid.y + if self.static_at_end(parent.node, laid.node, parent.height) { (cut - parent.height).max(0.0) } else { 0.0 };
        let past = ((down + 1e-9) / height).floor().clamp(0.0, f64::from(MAX_SLICED_COLUMNS));
        let column = start + past as u32;
        let column_top = if column <= last { top_of(tops, column) } else { top_of(tops, last) + f64::from(column - last) * height };
        let moved = self.push_record(BoxRecord { y: column_top + down - past * height + content_top - around.y, ..laid })?;
        // (Its parent's copy of it, which the pieces are placed in: `share_absolute`.)
        self.ws.records[laid_box.record as usize] = self.ws.records[moved as usize];
        Ok(Some((moved, (column, column_top, false))))
    }

    /// What the columns made the rows of the grid at `at` among the `boxes` higher by, laid out as `holder`: where each row
    /// with an item ends as laid out, from the grid's top, and how much lower it ends in the grid's fragments, counted down them
    /// from its first column `start`, in which it is `from` down; the rows that end higher first, none less than one above.
    #[allow(clippy::type_complexity)]
    fn rows_growth(
        &self,
        (boxes, items): (&[ColumnBox], &[ColumnItem]),
        at: u32,
        holder: &BoxRecord,
        (placement, tops): (&[(u32, u32)], &[Tops]),
        (start, from, height): (u32, f64, f64),
        content_top: f64,
    ) -> Result<Vec<(f64, f64)>, PassError> {
        let full = || allocation_failed();
        let Some(rows) = self.rows_of(holder) else {
            return Ok(Vec::new());
        };
        let children = &self.ws.record_children[holder.children as usize..][..holder.child_count as usize];
        // Its children by their nodes: the columns may have visited them in another order.
        let mut laid: Vec<(u32, u32)> = Vec::new();
        laid.try_reserve(children.len()).map_err(|_| full())?;
        laid.extend(children.iter().enumerate().map(|(index, &child)| (self.ws.records[child as usize].node, index as u32)));
        laid.sort_unstable();
        let mut growth: Vec<(f64, f64)> = Vec::new();
        growth.try_reserve(children.len()).map_err(|_| full())?;
        let down = |column: u32, y: f64| f64::from(column.saturating_sub(start)) * height - from + y - top_of(tops, column);
        let mut next = at + 1;
        while next < boxes[at as usize].end {
            let own = boxes[next as usize];
            next = own.end;
            let node = self.ws.records[own.record as usize].node;
            let Ok(found) = laid.binary_search_by_key(&node, |&(node, _)| node) else {
                continue;
            };
            let index = laid[found].1 as usize;
            let (area, record) = (rows[index], &self.ws.records[children[index] as usize]);
            if own.last <= own.first || area.top.is_nan() || self.laid_absolute(record) {
                continue;
            }
            let pushed = down(placement[own.first as usize].0, own.y - content_top) - (record.y - self.relative_shift(record.node).1);
            let ends = down(placement[own.last as usize - 1].1, items[own.last as usize - 1].bottom());
            growth.push((area.bottom, if area.grows { pushed.max(ends - area.bottom) } else { pushed }.max(0.0)));
        }
        growth.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
        let mut most = 0.0f64;
        for (_, by) in &mut growth {
            most = most.max(*by);
            *by = most;
        }
        Ok(growth)
    }

    /// Breaks one absolute box between the columns (`Pass::share_absolutes`): the one at `index` among `boxes` (whose
    /// top box's parent's border box is at `origin` from the container's, once placed), laid out as `record`, in the
    /// columns whose tops in the single column `tops` gives up to `last` (on past it, as high as the `row`'s). Returns
    /// its own absolute boxes, to break in turn.
    #[allow(clippy::too_many_arguments)]
    fn share_absolute(
        &mut self,
        node: u32,
        boxes: &[ColumnBox],
        (index, record): (u32, u32),
        start: Option<(u32, f64, bool)>,
        (origin, tops, last): ((f64, f64), &[Tops], u32),
        row: RowPlan,
        placed: &Placed,
    ) -> Result<Option<NestedAbsolutes>, PassError> {
        let height = row.height;
        // (From where the row's content starts in the single column, as its pieces and tops are: `share_row`.)
        let content_top = placed.content_top + (row.row_top - row.delta);
        let mut laid_box = boxes[index as usize];
        let origin_y = self.absolute_origin(boxes, (index, record)).1;
        if start.is_some() {
            laid_box.y = origin_y + self.ws.records[record as usize].y;
        }
        let mut inner: Vec<(u32, u32)> = Vec::new();
        let Some((mut own_boxes, mut own_items, mut own_runs)) =
            self.absolute_pieces(boxes, (index, record), content_top, Some(height), &mut inner).map_err(|error| self.fail(node, error))?
        else {
            return Ok(None);
        };
        // (Where the fills moved it with the content before it: `shift_pieces`.)
        let moved = laid_box.y - (origin_y + self.ws.records[record as usize].y);
        if moved.abs() > 1e-9 {
            own_items.iter_mut().for_each(|item| item.top += moved);
            own_boxes.iter_mut().for_each(|own| own.y += moved);
        }
        // Filled in turn from the column it starts in, the part of it above its top taken: after an empty piece at the
        // column's top when its first piece goes on to the next column (`absolute_start`).
        let top = laid_box.y - content_top;
        let (column, column_top, taken) = start.unwrap_or_else(|| absolute_start(tops, last, top, height));
        if taken {
            own_items.try_reserve(1).map_err(|_| self.fail(node, FlexError::AllocationFailed))?;
            own_items.insert(0, ColumnItem { tail: false, ..ColumnItem::tail(column_top, 0.0, 0.0, 0) });
        }
        for item in &mut own_items {
            item.top -= column_top;
        }
        let mut own_placement: Vec<(u32, u32)> = Vec::new();
        own_placement.try_reserve(own_items.len()).map_err(|_| self.fail(node, FlexError::AllocationFailed))?;
        own_placement.resize(own_items.len(), (0, 0));
        let mut own_tops: Vec<Tops> = Vec::new();
        // In rows that go on in the columns around (`Band`), each row's columns as high as it (`Placed::row_height`: the
        // first's room, the last's height when given, the outer columns' else): filled again from where that changes,
        // past the first row, at the last's start and past it.
        let height_at = |own: u32| placed.row_height(&row, column.saturating_add(own), height).max(crate::text::unit());
        fill(&own_items, height_at(0), &mut own_placement, Some(&mut own_tops)).map_err(|error| self.fail(node, error))?;
        if placed.band.is_some() {
            let per_row = placed.per_row.max(1);
            let last_start = placed.last_row.0.saturating_mul(per_row);
            let changes = [per_row, last_start, last_start.saturating_add(per_row)];
            let mut previous = 0;
            for change in changes.into_iter().filter(|&change| change > column).map(|change| change - column) {
                let reached = own_placement.iter().map(|&(_, last)| last).max().unwrap_or(0);
                if change == previous || reached < change || (height_at(change) - height_at(change - 1)).abs() < 1e-9 {
                    continue;
                }
                previous = change;
                let lists = (&mut own_items[..], &mut own_placement[..], &mut own_tops);
                self.refill(node, lists, (change, None), &mut [], |(tail, own, own_tops), _| fill(tail, height_at(change), own, Some(own_tops)))?;
            }
        }
        if taken {
            own_items.remove(0);
            own_placement.remove(0);
        }
        for item in &mut own_items {
            item.top += column_top;
        }
        for (first, last) in &mut own_placement {
            (*first, *last) = (first.saturating_add(column), last.saturating_add(column));
        }
        for segment in &mut own_tops {
            segment.column = segment.column.saturating_add(column);
            segment.top += column_top;
        }
        let plan = RowPlan { first: 0, end: own_items.len() as u32, tops_start: 0, tops_end: own_tops.len() as u32, ..row };
        // Its parent placed it again (its copy, which nothing else refers to yet): placed from there.
        own_boxes[0].record = laid_box.record;
        self.place_pieces(&mut own_boxes, (&own_items, &mut own_runs), &own_placement, &own_tops, &[plan], placed, (&[], &mut []))?;
        // From its parent's border box, where the boxes it is in were placed, less their relative offsets (it was
        // broken where it would be without them, and moves with them: `relative_shift`).
        let (dx, dy) = self.run_absolute_origin(laid_box.record);
        let (mut x, mut y, mut at) = (origin.0 + dx, origin.1 + dy, laid_box.parent);
        while at != NONE {
            let within = &self.ws.records[boxes[at as usize].record as usize];
            let (dx, dy) = if boxes[at as usize].spanner { (0.0, 0.0) } else { boxes[at as usize].span_shift };
            (x, y, at) = (x + within.x - dx, y + within.y - dy, boxes[at as usize].parent);
        }
        let own = &mut self.ws.records[laid_box.record as usize];
        (own.x, own.y) = (own.x - x, own.y - y);
        let last = own_placement.last().map_or(column, |&(_, last)| last);
        Ok((!inner.is_empty()).then_some(NestedAbsolutes { boxes: own_boxes, absolutes: inner, origin: (x, y), tops: own_tops, last }))
    }

    /// Where the absolute box at `index` among `boxes`, laid out as `record`, is broken from in the single column: its
    /// parent's border box; for one of a run, that of the inline box it is in (`run_absolutes`), where that box would be
    /// without the relative offsets of the inline boxes around it, as the box was pushed.
    fn absolute_origin(&self, boxes: &[ColumnBox], (index, record): (u32, u32)) -> (f64, f64) {
        let (laid_box, own) = (&boxes[index as usize], &self.ws.records[record as usize]);
        let parent = &boxes[laid_box.parent as usize];
        if self.holds_run_absolutes(parent) { (laid_box.x - own.x, laid_box.y - own.y) } else { (parent.x, parent.y) }
    }

    /// The pieces of an absolute box broken on its own (`Pass::share_absolute`): the one at `index` among `boxes`, laid
    /// out as `record`, with its boxes and runs, its own absolute boxes in `inner`; none when it has none or holds a
    /// spanner. In a box that clips its overflow in the block direction, no further than its end.
    #[allow(clippy::type_complexity)]
    fn absolute_pieces(
        &self,
        boxes: &[ColumnBox],
        (index, record): (u32, u32),
        content_top: f64,
        bound: Option<f64>,
        inner: &mut Vec<(u32, u32)>,
    ) -> Result<Option<(Vec<ColumnBox>, Vec<ColumnItem>, Vec<RunPiece>)>, FlexError> {
        let laid_box = boxes[index as usize];
        let mut own_boxes: Vec<ColumnBox> = Vec::new();
        let mut own_items: Vec<ColumnItem> = Vec::new();
        let mut own_breaks: Vec<(u32, u32)> = Vec::new();
        let mut own_runs: Vec<RunPiece> = Vec::new();
        let lists = (&mut own_boxes, &mut own_items, &mut own_breaks, &mut own_runs);
        let origin = self.absolute_origin(boxes, (index, record));
        self.collect_pieces(record, (content_top, origin, false, (bound, false)), lists.0, lists.1, lists.2, lists.3, (Some(inner), None))?;
        if own_items.is_empty() || !own_breaks.is_empty() {
            return Ok(None);
        }
        self.clone_costs(&own_boxes, &mut own_items);
        self.trim_costs((NONE, [0; 2]), content_top, &own_boxes, &own_runs, &[], &mut own_items);
        self.lead_costs(content_top, &own_boxes, &[], &mut own_items, bound);
        let mut at = laid_box.parent;
        while at != NONE {
            let within = boxes[at as usize];
            if self.own_style(self.ws.records[within.record as usize].node).overflow_y() == Overflow::Clip {
                clip_overflow(&mut own_items, within.y + within.height - content_top);
                break;
            }
            at = within.parent;
        }
        Ok(Some((own_boxes, own_items, own_runs)))
    }

    /// The room of the columns around a multi-column container nested in another one's: the nearest multi-column
    /// ancestor's column height, or its definite height in points (its content box's); through ancestors of an
    /// automatic height filled in turn, whose columns are as high as the room around them, the nearest one's above
    /// them (Chromium 152, probed: an absolute box 150 high two and three containers
    /// down columns 100 high is 100 and 50 high in their columns); none when it is not known before its columns are (a
    /// balanced ancestor of an automatic height balances them with its own content, probed). The room left there
    /// below the nested container's start is not counted.
    fn outer_column_room(&self, node: u32) -> Option<f64> {
        let mut at = self.source.parent(self.source_of(node));
        for _ in 0..MAX_FLEX_DEPTH {
            let parent = at?;
            if let Some(multicol) = self.source.multicol(parent).filter(|multicol| multicol.is_container()) {
                if multicol.height > 0.0 {
                    return Some(multicol.height);
                }
                let style = self.source.style(parent);
                let Length::Points(height) = style.height else {
                    if !multicol.fills_sequentially() || !matches!(style.max_height, Length::Auto) {
                        return None;
                    }
                    at = self.source.parent(parent);
                    continue;
                };
                return Some(match style.box_sizing {
                    BoxSizing::ContentBox => height,
                    BoxSizing::BorderBox => (height - style.border.vertical() - style.padding.resolve(None).vertical()).max(0.0),
                });
            }
            at = self.source.parent(parent);
        }
        None
    }

    /// The absolute boxes broken on their own in a row of balanced columns (`Pass::share_absolutes`), as its balancing
    /// reads them (`AbsoluteFlow`); not the ones they lay out (placed once they are).
    fn absolute_flows(&self, boxes: &[ColumnBox], absolutes: &[(u32, u32)], content_top: f64, bound: Option<f64>) -> Result<Vec<AbsoluteFlow>, FlexError> {
        let mut flows: Vec<AbsoluteFlow> = Vec::new();
        flows.try_reserve(absolutes.len()).map_err(|_| FlexError::AllocationFailed)?;
        let mut inner: Vec<(u32, u32)> = Vec::new();
        for &absolute in absolutes {
            inner.clear();
            if let Some((_, items, _)) = self.absolute_pieces(boxes, absolute, content_top, bound, &mut inner)? {
                let top = boxes[absolute.0 as usize].y - content_top;
                flows.push(AbsoluteFlow { top, items, filled: Vec::new(), placement: Vec::new() });
            }
        }
        Ok(flows)
    }

    /// Shares the pieces out between columns `height` high (`Pass::share_columns` with a column height): filled one
    /// after the other, `per_row` columns to a row ([`u32::MAX`]: one row), the pieces of the last row balanced between
    /// its `count` columns within that height when `balance` (Chromium 152: every row but the last is full). Its columns
    /// are numbered on from row to row, its tops written into `tops`. Returns the plan, how many rows (one at least),
    /// how many columns the last row holds and how high its content goes in them (its balanced height; `height` when
    /// filled in turn).
    fn share_wrapped(
        &mut self,
        node: u32,
        (items, placement, tops): (&mut [ColumnItem], &mut [(u32, u32)], &mut Vec<Tops>),
        (count, per_row, height): (u32, u32, f64),
        balance: bool,
    ) -> Result<(RowPlan, u32, u32, f64), PassError> {
        let mut plan = RowPlan { first: 0, end: items.len() as u32, tops_start: 0, tops_end: 0, row_top: 0.0, height, delta: 0.0, band: None, parts: 0 };
        if items.is_empty() {
            return Ok((plan, 1, 0, height));
        }
        let (used, _, _) = fill(items, height, placement, Some(&mut *tops)).map_err(|error| self.fail(node, error))?;
        let rows = if per_row == u32::MAX { 1 } else { used.div_ceil(per_row).max(1) };
        let base = (rows - 1).saturating_mul(per_row);
        let mut last_height = height;
        if balance {
            // The last row's pieces, from where its first column starts: a piece cut there goes on from that point.
            let balanced = self.refill(node, (&mut *items, &mut *placement, &mut *tops), (base, None), &mut [], |(tail, own, own_tops), _| {
                balanced_height(tail, count, Some(height), own, own_tops)
            })?;
            last_height = balanced.unwrap_or(last_height);
        }
        plan.tops_end = u32::try_from(tops.len()).map_err(|_| self.fail(node, FlexError::AllocationFailed))?;
        let filled = placement.last().map_or(0, |&(_, last)| last.saturating_add(1).saturating_sub(base));
        Ok((plan, rows, filled, last_height))
    }

    /// Shares the pieces from column `base` on out again with `share` (given them from where that column starts in the
    /// single column, a piece cut there going on from that point, and their own placement and tops, numbered from 0),
    /// numbering their columns on from `base`; from piece `pushed` on, from its top, when given. `None` when no piece
    /// reaches that column. With `shifts` (what the fill moved each piece by, `fill_flows`; empty without), `share` is
    /// given the flows its pieces are counted in (a box's own height whose first piece is before them: at its place) and
    /// their own shifts, from where the fill had moved the first, written back on top of that.
    fn refill<T>(
        &mut self,
        node: u32,
        (items, placement, tops): (&mut [ColumnItem], &mut [(u32, u32)], &mut Vec<Tops>),
        (base, pushed): (u32, Option<usize>),
        shifts: &mut [f64],
        share: impl FnOnce((&mut [ColumnItem], &mut [(u32, u32)], &mut Vec<Tops>), (Flows<'static>, Option<&mut [f64]>)) -> Result<T, FlexError>,
    ) -> Result<Option<T>, PassError> {
        let at = pushed.unwrap_or_else(|| placement.partition_point(|&(_, last)| last < base));
        if at >= items.len() {
            return Ok(None);
        }
        // (The columns' tops are where the fill moved the pieces to.)
        let lift = shifts.get(at).copied().unwrap_or(0.0);
        let from = if pushed.is_some() { items[at].top + lift } else { top_of(tops, base) };
        let cut = items[at].top + lift < from - 1e-9;
        let mut tail: Vec<ColumnItem> = Vec::new();
        tail.try_reserve(items.len() - at).map_err(|_| self.fail(node, FlexError::AllocationFailed))?;
        for (index, &item) in items[at..].iter().enumerate() {
            let mut item = item;
            item.top += lift;
            if index == 0 && cut {
                item.height = (item.bottom() - from).max(0.0);
                item.top = from;
                item.head = 0.0;
                item.flags &= !BEFORE;
            }
            item.top -= from;
            tail.push(item);
        }
        let mut own: Vec<(u32, u32)> = Vec::new();
        own.try_reserve(tail.len()).map_err(|_| self.fail(node, FlexError::AllocationFailed))?;
        own.resize(tail.len(), (0, 0));
        let mut own_tops = Vec::new();
        let mut own_shifts: Vec<f64> = Vec::new();
        if !shifts.is_empty() {
            own_shifts.try_reserve(tail.len()).map_err(|_| self.fail(node, FlexError::AllocationFailed))?;
            own_shifts.resize(tail.len(), 0.0);
        }
        let flows = Flows { base: at as u32, ..Flows::default() };
        let own_moves = (!own_shifts.is_empty()).then_some(&mut own_shifts[..]);
        let shared = share((&mut tail[..], &mut own[..], &mut own_tops), (flows, own_moves)).map_err(|error| self.fail(node, error))?;
        let start = at.min(shifts.len());
        for (shift, own) in shifts[start..].iter_mut().zip(&own_shifts) {
            *shift = lift + own;
        }
        for (index, &(first, last)) in own.iter().enumerate() {
            let start = if index == 0 && cut { placement[at].0 } else { base.saturating_add(first) };
            placement[at + index] = (start, base.saturating_add(last));
        }
        tops.truncate(tops.partition_point(|segment| segment.column < base));
        tops.try_reserve(own_tops.len() + 1).map_err(|_| self.fail(node, FlexError::AllocationFailed))?;
        // (Its first column's top, which its own tops leave at their origin.)
        tops.push(Tops { column: base, top: from, step: 0.0 });
        tops.extend(own_tops.iter().map(|segment| Tops {
            column: base.saturating_add(segment.column),
            top: from + segment.top,
            step: segment.step,
        }));
        Ok(Some(shared))
    }

    /// Shares the pieces of a multi-column container nested in another's columns out in rows that go on in those
    /// (`Band`), `count` columns to a row, as Chromium 152 lays it out (probed: WPT css-multicol `multicol-nested-*`): its
    /// first row as high as the room the outer column has left below its content box's top, the next ones as high as
    /// the outer columns, every row but the last full. In an automatic height the last is balanced when `balance`, else
    /// filled in turn and as high as its content when that takes one column; in a definite one, its rows take that
    /// height, the last what the others leave. Its columns are numbered on from row to row, their tops written into
    /// `tops`, and what the fills move each piece by in `shifts` (empty without: a box's own height, `OWN_HEIGHT`; one
    /// whose first piece is in a row before its last ends at its place). Balanced in its first row over `absolutes` too
    /// (not yet in a last row after it). `head`: its block-start border and padding.
    /// Returns how many rows (one at least), the last's height, how many columns hold content, how high its first
    /// row is, and the row its content ends in with how high its columns are (the last, but for a row balanced before it
    /// in a definite height: `Placed::last_row`).
    #[allow(clippy::too_many_arguments, clippy::type_complexity)]
    fn share_banded(
        &mut self,
        node: u32,
        (items, placement, tops, shifts): (&mut [ColumnItem], &mut [(u32, u32)], &mut Vec<Tops>, &mut [f64]),
        count: u32,
        band: Band,
        head: f64,
        definite: Option<f64>,
        (balance, absolutes): (bool, &mut [AbsoluteFlow]),
    ) -> Result<(u32, f64, u32, f64, (u32, f64)), PassError> {
        let count = count.max(1);
        let (room, height) = (band.room.max(0.0), band.height.max(crate::text::unit()));
        // In a definite height, its rows by that height.
        let rows_of = |definite: f64| if definite <= room + 1e-9 { 1 } else { 1 + ((definite - room) / height - 1e-9).ceil().min(f64::from(MAX_SLICED_COLUMNS)) as u32 };
        let last_of = |definite: f64, rows: u32| if rows == 1 { definite } else { definite - room - f64::from(rows - 2) * height };
        // How high the content goes in the last column it reaches, from that column's top (where the fills moved it).
        let content_end = |items: &[ColumnItem], placement: &[(u32, u32)], tops: &[Tops], shifts: &[f64]| {
            let column = placement.last().map_or(0, |&(_, last)| last);
            let moved = |index: usize| shifts.get(index).copied().unwrap_or(0.0);
            let end = (0..items.len()).filter(|&index| placement[index].1 == column).map(|index| items[index].bottom() + moved(index)).fold(0.0, f64::max);
            (end - top_of(tops, column)).max(0.0)
        };
        if items.is_empty() {
            let rows = definite.map_or(1, rows_of);
            let last = definite.map_or(0.0, |definite| last_of(definite, rows));
            return Ok((rows, last, 0, room, (rows - 1, last)));
        }
        // A definite height within the room: one row that high (WPT css-multicol `multicol-nested-008`: 100 high, in
        // outer columns 160 high, its line after a block 100 high in its second column).
        let breaks = definite.is_none_or(|definite| definite > room + 1e-9);
        let first = if breaks { room } else { definite.unwrap_or(room).max(crate::text::unit()) };
        let moves = (!shifts.is_empty()).then_some(&mut *shifts);
        let (used, _, _) = fill_flows(items, Flows::default(), first, placement, Some(&mut *tops), moves).map_err(|error| self.fail(node, error))?;
        let filled = |placement: &[(u32, u32)]| placement.iter().map(|&(_, last)| last).max().map_or(0, |last| last + 1);
        // A piece kept whole that overflows a column of its first row starts the next one, as high as the outer
        // columns, when that first row is not at their top: Blink 158 breaks before monolithic content that does not
        // fit a nested fragmentainer away from the outer one's start (WPT css-multicol `multicol-nested-013`: a block
        // 100 high with `break-inside: avoid` after one 50 high, 50 down outer columns 100 high, is in the second).
        let pushed = (breaks && room < height - 1e-9)
            .then(|| {
                (0..items.len()).find(|&index| {
                    let (first, _) = placement[index];
                    let item = &items[index];
                    let bottom = item.bottom() + shifts.get(index).copied().unwrap_or(0.0);
                    first < count && !item.sliceable && bottom - top_of(&tops[..], first) > room + 1e-9
                })
            })
            .flatten();
        // Its first piece among them: the break goes before the container, which starts at the next outer column's top
        // (Chromium 152, probed: with a block-start border or padding too; WPT css-multicol
        // `multicol-nested-008`: a block 100 high with `break-inside: avoid` 60 down outer columns 160 high is in the
        // second, `-012`: a line 32 high, 8 down). Once: the room is then the whole column's.
        // Lines that are its first content, broken in its first row only where their `orphans` or `widows` are not kept
        // (`fill`'s verdict on the pieces of that row and the next one's first): the break goes before it, a better one,
        // as Blink 158 breaks them (WPT css-multicol `multicol-nested-007`: two lines 50 high, `orphans` and `widows`
        // 2, in nested columns 60 above an outer column's end, both in the next outer column); not when a break before it
        // is avoided, a worse one (`-019`: they stay where they are).
        let violated = pushed.is_none()
            && breaks
            && room < height - head.max(0.0) - 1e-9
            && self.break_flags(node) & multicol_flags::AVOID_BREAK_BEFORE == 0
            && {
                let start = items.iter().position(|item| item.height > 1e-9);
                if start.is_some_and(|start| items[start].group != NONE) {
                    let end = placement.iter().position(|&(first, _)| first >= count).map_or(items.len(), |end| (end + 1).min(items.len()));
                    let mut own: Vec<(u32, u32)> = Vec::new();
                    own.try_reserve(end).map_err(|_| self.fail(node, FlexError::AllocationFailed))?;
                    own.resize(end, (0, 0));
                    fill(&items[..end], first, &mut own, None).map_err(|error| self.fail(node, error))?.2
                } else {
                    false
                }
            };
        if (violated || pushed.is_some_and(|index| items[..index].iter().all(|item| item.height <= 1e-9)))
            && room < height - head.max(0.0) - 1e-9
        {
            tops.clear();
            let band = Band { room: height - head.max(0.0), ..band };
            return self.share_banded(node, (items, placement, tops, shifts), count, band, head, definite, (balance, absolutes));
        }
        if let Some(definite) = definite {
            // Its rows in its height: the first `room` high, the next ones as high as the outer columns, the last what
            // they leave, filled in turn, the content past it in columns beside it.
            let rows = rows_of(definite);
            let last = last_of(definite, rows);
            if rows > 1 {
                let middle = rows - 2;
                self.refill(node, (&mut *items, &mut *placement, &mut *tops), (count, pushed), shifts, |(tail, own, own_tops), (flows, moves)| {
                    fill_flows(tail, flows, if middle == 0 { last } else { height }, own, Some(own_tops), moves)
                })?;
                if middle > 0 {
                    let base = count.saturating_mul(rows - 1);
                    let lists = (&mut *items, &mut *placement, &mut *tops);
                    self.refill(node, lists, (base, None), shifts, |(tail, own, own_tops), (flows, moves)| {
                        fill_flows(tail, flows, last.max(crate::text::unit()), own, Some(own_tops), moves)
                    })?;
                }
            }
            // Balanced, the row its content ends in is, within that row's height (Chromium 152, WPT css-multicol
            // `multicol-breaking-000`: 100 of content balanced in its first row, its height 300; `-001`: in its second,
            // the first full).
            let reached = placement.iter().map(|&(_, last)| last).max().unwrap_or(0) / count;
            let mut content_row = (rows - 1, last);
            if balance && reached < rows {
                let within = if reached == 0 { first } else if reached + 1 == rows { last } else { height }.max(crate::text::unit());
                let balanced = if reached == 0 {
                    let moves = (!shifts.is_empty()).then_some(&mut *shifts);
                    balanced_height_flows(&items[..], Flows::default(), count, Some(within), &mut placement[..], &mut *tops, moves, absolutes)
                        .map_err(|error| self.fail(node, error))?
                } else {
                    let lists = (&mut *items, &mut *placement, &mut *tops);
                    self.refill(node, lists, (count.saturating_mul(reached), None), shifts, |(tail, own, own_tops), (flows, moves)| {
                        balanced_height_flows(tail, flows, count, Some(within), own, own_tops, moves, &mut [])
                    })?
                    .unwrap_or(within)
                };
                content_row = (reached, balanced);
            }
            return Ok((rows, last, filled(&placement[..]), room, content_row));
        }
        if used <= count && pushed.is_none() {
            // In its first row: balanced, or as high as its content in one column, the room in more.
            let last = if balance {
                let moves = (!shifts.is_empty()).then_some(&mut *shifts);
                balanced_height_flows(&items[..], Flows::default(), count, Some(room), &mut placement[..], &mut *tops, moves, absolutes)
                    .map_err(|error| self.fail(node, error))?
            } else if used <= 1 {
                content_end(&items[..], &placement[..], &tops[..], shifts).min(room)
            } else {
                room
            };
            return Ok((1, last, filled(&placement[..]), room, (0, last)));
        }
        // The rows after its first, every one full but the last.
        let shared = self.refill(node, (&mut *items, &mut *placement, &mut *tops), (count, pushed), shifts, |(tail, own, own_tops), (flows, moves)| {
            let (used, _, _) = fill_flows(tail, flows, height, own, Some(&mut *own_tops), moves)?;
            Ok(used.div_ceil(count).max(1))
        })?;
        let rows = 1 + shared.unwrap_or(1);
        let base = count.saturating_mul(rows - 1);
        let last = if balance {
            let balanced = self.refill(node, (&mut *items, &mut *placement, &mut *tops), (base, None), shifts, |(tail, own, own_tops), (flows, moves)| {
                balanced_height_flows(tail, flows, count, Some(height), own, own_tops, moves, &mut [])
            })?;
            balanced.unwrap_or(height)
        } else if filled(&placement[..]) <= base + 1 {
            content_end(&items[..], &placement[..], &tops[..], shifts).min(height)
        } else {
            height
        };
        Ok((rows, last, filled(&placement[..]), room, (rows - 1, last)))
    }

    /// Shares the pieces of a container whose rows of columns wrap (`column-height`, `column-wrap: wrap`) out around its
    /// spanners (Edge 159, probed on 688 cases; WPT css-gaps `multicol-gap-decorations-002`): the rows are tracks `height`
    /// high, `pitch` apart. A row before a spanner is balanced; the spanner is below it when it fits what its track has
    /// left, else at the start of the next one, whole; the columns after it go on in what its track then has left, and in
    /// the tracks after. Returns a row for the pieces before each spanner and after the last, with how many columns hold
    /// content in it, how many tracks there are, the most columns that hold content and how far down the last track it ends.
    #[allow(clippy::too_many_arguments, clippy::type_complexity)]
    fn share_wrapped_spans(
        &mut self,
        node: u32,
        (boxes, items, placement, tops): (&mut [ColumnBox], &mut [ColumnItem], &mut [(u32, u32)], &mut Vec<Tops>),
        breaks: &[(u32, u32)],
        count: u32,
        (height, pitch): (f64, f64),
        (content_top, available, definite): (f64, f64, Option<f64>),
        // Whether its last columns are balanced, as those before a spanner are, and the most each of such columns holds.
        (balance, most): (bool, f64),
    ) -> Result<(Vec<(RowPlan, u32)>, u32, u32, f64), PassError> {
        let mut rows: Vec<(RowPlan, u32)> = Vec::new();
        rows.try_reserve(breaks.len() + 1).map_err(|_| self.fail(node, FlexError::AllocationFailed))?;
        // The track the next row or spanner starts in, how far down it, and where its content starts in the single column.
        let (mut track, mut used, mut flow_top) = (0u32, 0.0f64, 0.0);
        let (mut start, mut filled) = (0usize, 0u32);
        // The spanner before, as `share_columns`'s.
        let (mut after, mut previous): (Option<(usize, f64, f64)>, Option<(usize, f64)>) = (None, None);
        for segment in 0..=breaks.len() {
            let end = breaks.get(segment).map_or(items.len(), |&(at, _)| at as usize);
            // (Filled in turn, those before a spanner that nothing follows are balanced, but hold as much as any.)
            let most = if balance || end < items.len() || segment + 1 < breaks.len() { most } else { f64::INFINITY };
            let balance = balance || segment < breaks.len();
            if let Some(own) = after.take()
                && start < end
                && let Some(top) = self.row_after_spanner(boxes, items, own, start)
            {
                flow_top = top;
            }
            if start < end && height - used < crate::text::unit() {
                (track, used) = (track + 1, 0.0);
            }
            let room = (height - used).max(0.0).min(most);
            for item in &mut items[start..end] {
                item.top -= flow_top;
            }
            let content = items[start..end].iter().map(ColumnItem::bottom).fold(0.0, f64::max);
            let mut own_tops: Vec<Tops> = Vec::new();
            let (own_rows, last, own_filled, own_room, _) = if start < end {
                let band = Band { outer: NONE, node, room, height: height.min(most), pitch: 0.0, rows: 0, last: 0.0, pushed: false };
                let lists = (&mut items[start..end], &mut placement[start..end], &mut own_tops, &mut [][..]);
                self.share_banded(node, lists, count, band, 0.0, None, (balance, &mut []))?
            } else {
                (1, 0.0, 0, room, (0, 0.0))
            };
            // (Its first piece did not fit that room.)
            if own_room > room + 1e-9 {
                (track, used) = (track + 1, 0.0);
            }
            let tops_start = u32::try_from(tops.len()).map_err(|_| self.fail(node, FlexError::AllocationFailed))?;
            tops.try_reserve(own_tops.len()).map_err(|_| self.fail(node, FlexError::AllocationFailed))?;
            tops.extend_from_slice(&own_tops);
            let tops_end = u32::try_from(tops.len()).map_err(|_| self.fail(node, FlexError::AllocationFailed))?;
            let own = SegmentBand { outer: track, per_row: count, first: own_room, last: (own_rows - 1, last) };
            let plan = RowPlan { first: start as u32, end: end as u32, tops_start, tops_end, row_top: used, height, delta: used - flow_top, band: Some(own), parts: 0 };
            rows.push((plan, own_filled));
            filled = filled.max(own_filled.min(count));
            (track, used) = if own_rows == 1 { (track, used + last) } else { (track + own_rows - 1, last) };
            let Some(&(_, spanner)) = breaks.get(segment) else {
                break;
            };
            let index = spanner as usize;
            let laid = self.ws.records[boxes[index].record as usize];
            let shift = self.style(laid.node).relative_offset(Some(available), definite);
            let met = previous.filter(|&(before, _)| boxes[before].end as usize == index && start == end).map(|(_, margin)| margin);
            let spanner = &mut boxes[index];
            spanner.span_shift = shift;
            let single = spanner.y - shift.1 - content_top;
            let top = laid.margins.top;
            let gap = match met {
                _ if spanner.parent != NONE => (single - flow_top - content).max(0.0),
                Some(margin) => margin.max(top).max(0.0) + margin.min(top).min(0.0) - margin,
                None => top,
            };
            if used > 0.0 && used + gap + laid.height > height + 1e-9 {
                (track, used) = (track + 1, 0.0);
            } else {
                used += gap;
            }
            spanner.span_top = f64::from(track) * pitch + used;
            previous = (spanner.parent == NONE).then_some((index, laid.margins.bottom));
            after = Some((index, single + laid.height, laid.margins.bottom));
            used += laid.height + laid.margins.bottom;
            // (Taller than its track: the next row goes on in the one it ends in.)
            if used > height + 1e-9 && pitch > 0.0 {
                let over = ((used - 1e-9) / pitch).floor().min(f64::from(u32::MAX - track - 1));
                (track, used) = (track + over as u32, used - over * pitch);
            }
            flow_top = single + laid.height + laid.margins.bottom;
            start = end;
        }
        Ok((rows, track + 1, filled, used))
    }

    /// Shares the pieces of a container nested in another's columns out in rows `high` high, `gap` apart (`column-height`),
    /// which go on in those columns (`Band`; Edge 159, probed on 540 cases; WPT css-gaps
    /// `multicol-gap-decorations-fragmentation-004`): a row the outer column's end cuts goes on in the next one with what is
    /// left of its height, its columns filled part by part; a later row that does not fit under the one before starts there whole. The part its content
    /// ends in is balanced when `balance`; its row takes the rest of its height there all the same, and in the outer columns after when
    /// the container is `closed` by a border or padding. `head`: its block-start border and padding.
    fn share_banded_rows(
        &mut self,
        node: u32,
        (boxes, items, placement, tops, shifts): (&[ColumnBox], &mut [ColumnItem], &mut [(u32, u32)], &mut Vec<Tops>, &mut [f64]),
        (breaks, flows): (&[(u32, u32)], Flows<'_>),
        count: u32,
        band: Band,
        (high, gap): (f64, f64),
        (head, closed, definite): (f64, bool, Option<f64>),
        balance: bool,
    ) -> Result<BandedRows, PassError> {
        let unit = crate::text::unit();
        let height = band.height.max(unit);
        let mut room = band.room.max(0.0);
        // (Its first piece does not fit its first part: it starts in the next outer column, as in `share_banded`.)
        if let Some(first) = items[..breaks.first().map_or(items.len(), |&(at, _)| at as usize)].iter().find(|item| item.height > 1e-9)
            && !first.sliceable
            && first.height > room.min(high) + 1e-9
            && room < high.min(height - head) - 1e-9
        {
            room = height - head.max(0.0);
        }
        let room_of = |outer: u32| if outer == 0 { room } else { height };
        let mut parts: Vec<RowPart> = Vec::new();
        let (mut outer, mut used, mut left) = (0u32, 0.0f64, high);
        // The next row, below its gap; whole in the next outer column when it does not fit under this one.
        let next_row = |outer: u32, used: f64| if used + gap + high > room_of(outer) + 1e-9 { (outer + 1, 0.0) } else { (outer, used + gap) };
        let mut rows: Vec<RowPlan> = Vec::new();
        rows.try_reserve(2 * breaks.len() + 1).map_err(|_| self.fail(node, FlexError::AllocationFailed))?;
        let (mut start, mut flow_top, mut filled) = (0usize, 0.0f64, 0u32);
        // The spanner before, as `share_columns`'s.
        let (mut after, mut previous): (Option<(usize, f64, f64)>, Option<(usize, f64)>) = (None, None);
        let mut own: Vec<ColumnItem> = Vec::new();
        let mut own_placement: Vec<(u32, u32)> = Vec::new();
        let mut own_tops: Vec<Tops> = Vec::new();
        for segment in 0..=breaks.len() {
        let stop = breaks.get(segment).map_or(items.len(), |&(at, _)| at as usize);
        if let Some(own) = after.take()
            && start < stop
            && let Some(top) = self.row_after_spanner(boxes, items, own, start)
        {
            flow_top = top;
        }
        for item in &mut items[start..stop] {
            item.top -= flow_top;
        }
        // The next piece, where its part starts in the single column, and whether it goes on from the part before.
        let (mut at, mut from, mut cut) = (start, 0.0f64, false);
        let own_parts = parts.len();
        let tops_start = u32::try_from(tops.len()).map_err(|_| self.fail(node, FlexError::AllocationFailed))?;
        // (A row the spanner before it ended: the next, cut where the outer column ends when it does not fit there.)
        if start < stop && left < unit {
            left = high;
            (outer, used) = if used + gap > room_of(outer) - unit { (outer + 1, 0.0) } else { (outer, used + gap) };
        }
        while at < stop {
            if room_of(outer) - used < unit {
                (outer, used) = (outer + 1, 0.0);
            }
            let part = left.min(room_of(outer) - used);
            let base = ((parts.len() - own_parts) as u32).saturating_mul(count);
            // (Past the most parts: the rest in columns beside the last.)
            let ends = parts.len() as u32 + 1 >= MAX_SLICED_COLUMNS / count.max(1);
            // The pieces that may be in it: those above where its columns end when full, more when some overflow.
            let mut window = 8usize;
            let end = from + f64::from(count) * part;
            loop {
                let last = at.saturating_add(window).min(stop);
                own.clear();
                own.try_reserve(last - at).map_err(|_| self.fail(node, FlexError::AllocationFailed))?;
                for (index, &item) in items[at..last].iter().enumerate() {
                    let mut item = item;
                    if index == 0 && cut {
                        (item.height, item.top, item.head) = ((item.bottom() - from).max(0.0), from, 0.0);
                        item.flags &= !BEFORE;
                    }
                    item.top -= from;
                    own.push(item);
                }
                own_placement.clear();
                own_placement.try_reserve(own.len()).map_err(|_| self.fail(node, FlexError::AllocationFailed))?;
                own_placement.resize(own.len(), (0, 0));
                if last == stop || items[last - 1].top >= end {
                    fill(&own, part, &mut own_placement, Some(&mut own_tops)).map_err(|error| self.fail(node, error))?;
                    if last == stop || own_placement.last().is_some_and(|&(first, _)| first >= count) {
                        break;
                    }
                }
                window = window.saturating_mul(2);
            }
            // A piece kept whole that does not fit what an outer column's end leaves of a row goes on after it.
            let pushed = (part < high - 1e-9 && !(used <= 0.0 && outer > 0))
                .then(|| {
                    (0..own.len()).find(|&index| {
                        let (first, _) = own_placement[index];
                        first < count && !own[index].sliceable && own[index].bottom() - top_of(&own_tops, first) > part + 1e-9
                    })
                })
                .flatten();
            let next = pushed.or_else(|| own_placement.iter().position(|&(_, last)| last >= count)).filter(|_| !ends);
            let mut reached = part;
            if next.is_none() && (balance || segment < breaks.len()) && !ends {
                reached = balanced_height(&mut own[..], count, Some(part), &mut own_placement[..], &mut own_tops).map_err(|error| self.fail(node, error))?;
            }
            // Its pieces' columns and those columns' tops, numbered on from the parts before.
            let held = next.map_or(own.len(), |next| if pushed.is_none() && own_placement[next].0 < count { next + 1 } else { next });
            let most = if ends { u32::MAX } else { count - 1 };
            for (index, &(first, last)) in own_placement[..held].iter().enumerate() {
                let start = if index == 0 && cut { placement[at].0 } else { base.saturating_add(first) };
                placement[at + index] = (start, base.saturating_add(last.min(most)));
                filled = filled.max(last.min(most).saturating_add(1));
            }
            tops.try_reserve(own_tops.len() + 1).map_err(|_| self.fail(node, FlexError::AllocationFailed))?;
            tops.push(Tops { column: base, top: from, step: 0.0 });
            tops.extend(own_tops.iter().filter(|segment| segment.column <= most).map(|segment| Tops {
                column: base.saturating_add(segment.column),
                top: from + segment.top,
                step: segment.step,
            }));
            parts.try_reserve(1).map_err(|_| self.fail(node, FlexError::AllocationFailed))?;
            parts.push(RowPart { outer, top: used, height: part });
            let Some(next) = next else {
                // Its content's end: a spanner goes on from there, what is left of the row is taken after the last.
                if let Some(last) = parts.last_mut() {
                    last.height = reached;
                }
                if segment < breaks.len() {
                    (used, left) = (used + reached, left - reached);
                }
                break;
            };
            (used, left) = (used + part, left - part);
            if pushed.is_some() {
                (from, cut) = (from + own[next].top, next == 0 && cut);
            } else {
                (from, cut) = (from + top_of(&own_tops, count), own_placement[next].0 < count || next == 0 && cut);
            }
            at += next;
            if left < unit {
                left = high;
                (outer, used) = next_row(outer, used);
            }
        }
        if start < stop {
            let tops_end = u32::try_from(tops.len()).map_err(|_| self.fail(node, FlexError::AllocationFailed))?;
            rows.push(RowPlan { first: start as u32, end: stop as u32, tops_start, tops_end, row_top: 0.0, height: high, delta: -flow_top, band: None, parts: own_parts as u32 });
        } else {
            // (No column of its own: its rows are where the spanners put them.)
            let own = SegmentBand { outer, per_row: count, first: 0.0, last: (0, 0.0) };
            rows.push(RowPlan { first: start as u32, end: stop as u32, tops_start, tops_end: tops_start, row_top: used, height: high, delta: used - flow_top, band: Some(own), parts: 0 });
        }
        let Some(&(_, spanner)) = breaks.get(segment) else {
            break;
        };
        // The spanner: in what its row has left when it fits there, else in the next row; cut where an outer column ends.
        let index = spanner as usize;
        let laid_box = boxes[index];
        let laid = self.ws.records[laid_box.record as usize];
        let range = stop..(laid_box.last as usize).clamp(stop, items.len());
        let single = laid_box.y - head;
        let gap_above = match previous.filter(|&(before, _)| boxes[before].end as usize == index && start == stop) {
            Some((_, margin)) => margin.max(laid.margins.top).max(0.0) + margin.min(laid.margins.top).min(0.0) - margin,
            None => laid.margins.top,
        };
        // (One whose row ends with the outer column is cut there instead, and what goes on starts a row at the next's top.)
        let mut starts_row = None;
        if left < high && gap_above + laid.height > left + 1e-9 {
            if used + left < room_of(outer) - 1e-9 {
                (outer, used) = next_row(outer, used + left);
                left = high;
            } else {
                starts_row = Some(outer);
                (used, left) = (used + gap_above, left - gap_above);
            }
        } else {
            (used, left) = ((used + gap_above).max(0.0), left - gap_above);
        }
        if room_of(outer) - used < unit {
            (outer, used) = (outer + 1, 0.0);
        }
        for item in &mut items[range.clone()] {
            item.flags &= !(multicol_flags::BREAK_BEFORE | multicol_flags::BREAK_AFTER);
        }
        let lists = (&mut *items, &mut *placement, &mut *tops, &mut *shifts);
        let plan;
        (plan, outer, used) = self.share_band_spanner(node, lists, (laid.height, single, range.clone()), flows, height, (outer, used, room_of(outer) - used))?;
        rows.push(plan);
        left = match starts_row {
            Some(before) if outer > before => high - used - laid.margins.bottom,
            _ => left - laid.height - laid.margins.bottom,
        }
        .max(0.0);
        used += laid.margins.bottom;
        previous = Some((index, laid.margins.bottom));
        after = Some((index, single + laid.height, laid.margins.bottom));
        flow_top = single + laid.height + laid.margins.bottom;
        start = range.end;
        }
        // Closed after that height, its content all in its first part: nothing breaks in it, so it starts in the next outer
        // column.
        if closed && breaks.is_empty() && parts.len() == 1 && outer == 0 && left > room - used + unit && room < height - head.max(0.0) - 1e-9 {
            tops.clear();
            let band = Band { room: height - head.max(0.0), ..band };
            return self.share_banded_rows(node, (boxes, items, placement, tops, shifts), (breaks, flows), count, band, (high, gap), (head, closed, definite), balance);
        }
        // What is left of its last row's height: up to the outer column's end, past it when a block-end border or padding
        // comes after it.
        let part = left.min((room_of(outer) - used).max(0.0));
        (used, left) = (used + part, left - part);
        if closed && left >= unit {
            // (The outer columns after are each `height` high: counted, for a page may ask for a row of millions of them.)
            let whole = (left / height).floor();
            let rest = left - whole * height;
            let (more, last) = if rest >= unit { (whole + 1.0, rest) } else { (whole, height) };
            (outer, used) = (outer.saturating_add(more.min(f64::from(MAX_SLICED_COLUMNS)) as u32), last);
        }
        let (outers, last) = match definite {
            Some(definite) if definite <= room + 1e-9 => (1, definite),
            Some(definite) => {
                let rows = 1 + ((definite - room) / height - 1e-9).ceil().clamp(1.0, f64::from(MAX_SLICED_COLUMNS)) as u32;
                (rows, definite - room - f64::from(rows - 2) * height)
            }
            None => (outer + 1, used),
        };
        Ok(BandedRows { rows, parts, outers, last, room, filled })
    }

    /// Whether a multi-column container's pieces with its spanners' (`Pass::span_pieces`) may go on in rows in the
    /// columns around it (`Pass::share_banded_spans`): its spanners its own children, no absolute box broken on its
    /// own, no pieces broken in parallel, and no box of its own block size but in a spanner, where what overflows a
    /// box goes on from its end.
    fn spans_band(&self, boxes: &[ColumnBox], items: &[ColumnItem], breaks: &[(u32, u32)], (absolutes, parallels): (&[(u32, u32)], &Parallels)) -> bool {
        // (A piece's spanner, as the pieces after the one before it and up to its own last, by the breaks.)
        let spanned = |item: usize| {
            let at = breaks.partition_point(|&(first, _)| first as usize <= item);
            at > 0 && boxes.get(breaks[at - 1].1 as usize).is_some_and(|own| item <= own.last as usize)
        };
        absolutes.is_empty()
            && parallels.sets.is_empty()
            && breaks.iter().all(|&(_, spanner)| boxes.get(spanner as usize).is_some_and(|own| own.parent == NONE))
            && parallels.resumes.iter().all(|&(item, ..)| spanned(item as usize))
            && items.iter().enumerate().all(|(index, item)| item.flags & OWN_HEIGHT == 0 || spanned(index))
    }

    /// Shares the pieces of a multi-column container with spanners nested in another's columns out in rows that go on
    /// in those (`Band`), as Chromium 152 fragments it (WPT css-multicol `spanner-fragmentation-000`: three spanners 60
    /// high after a block 40 high, in outer columns 100 high, the second broken between the first two): its rows of
    /// columns and its spanners in turn, each from where the one before ends in the outer columns. A row is shared out
    /// as `share_banded` shares a container's, its first row in the room left; a spanner's pieces go in one column of
    /// the content box's width in each outer column, the first that room high, its block size consumed there: what
    /// follows goes on from its end, what overflows it in the outer columns after (`-005`). Its margins are as the rows
    /// with spanners give them (`share_columns`), truncated where an outer column ends; a forced break before or after
    /// a spanner goes on in the next outer column (`-010`). Returns its rows, a row of columns or a spanner each
    /// (`SegmentBand`, after the pieces' tops are moved to theirs), how many outer columns it takes, how high it is in
    /// the last, how many columns hold content and its first's room.
    #[allow(clippy::too_many_arguments, clippy::type_complexity)]
    fn share_banded_spans(
        &mut self,
        node: u32,
        (boxes, items, placement, tops, shifts): (&[ColumnBox], &mut [ColumnItem], &mut [(u32, u32)], &mut Vec<Tops>, &mut [f64]),
        breaks: &[(u32, u32)],
        flows: Flows<'_>,
        count: u32,
        band: Band,
        content_top: f64,
        balance: bool,
    ) -> Result<(Vec<RowPlan>, u32, f64, u32, f64), PassError> {
        let height = band.height.max(crate::text::unit());
        let mut rows: Vec<RowPlan> = Vec::new();
        rows.try_reserve(2 * breaks.len() + 1).map_err(|_| self.fail(node, FlexError::AllocationFailed))?;
        // Where the next segment starts: its outer column and how far down it (from the content box's top in the first,
        // whose room is `first`), and where its content starts in the single column.
        let (mut outer, mut used, mut first, mut flow_top) = (0u32, 0.0f64, band.room, 0.0);
        let room_of = |outer: u32, first: f64| if outer == 0 { first } else { height };
        let (mut start, mut filled) = (0usize, 0u32);
        // The spanner before (its box, its bottom in the single column and its bottom margin), as `share_columns`'s.
        let (mut after, mut previous): (Option<(usize, f64, f64)>, Option<(usize, f64)>) = (None, None);
        for segment in 0..=breaks.len() {
            let end = breaks.get(segment).map_or(items.len(), |&(at, _)| at as usize);
            if let Some(own) = after.take()
                && start < end
                && let Some(top) = self.row_after_spanner(boxes, items, own, start)
            {
                flow_top = top;
            }
            // Its row of columns, in the room left (none: in the next outer column).
            if start < end && room_of(outer, first) - used < crate::text::unit() {
                (outer, used) = (outer + 1, 0.0);
            }
            let room = room_of(outer, first) - used;
            for item in &mut items[start..end] {
                item.top -= flow_top;
            }
            let mut own_tops: Vec<Tops> = Vec::new();
            let at_start = outer == 0 && used <= 0.0;
            let (own_rows, last, own_filled, own_room, _) = if start < end {
                let own = Band { room, ..band };
                let lists = (&mut items[start..end], &mut placement[start..end], &mut own_tops, &mut [][..]);
                // (Only the last row is filled in turn: `share_columns`.)
                let balance = balance || segment < breaks.len();
                self.share_banded(node, lists, count, own, if at_start { content_top } else { 0.0 }, None, (balance, &mut []))?
            } else {
                (1, 0.0, 0, room, (0, 0.0))
            };
            // (Its first piece did not fit that room: it starts in the next outer column; the container, its first.)
            if own_room > room + 1e-9 {
                if at_start {
                    first = own_room;
                } else {
                    (outer, used) = (outer + 1, 0.0);
                }
            }
            let tops_start = u32::try_from(tops.len()).map_err(|_| self.fail(node, FlexError::AllocationFailed))?;
            tops.try_reserve(own_tops.len()).map_err(|_| self.fail(node, FlexError::AllocationFailed))?;
            tops.extend_from_slice(&own_tops);
            let tops_end = u32::try_from(tops.len()).map_err(|_| self.fail(node, FlexError::AllocationFailed))?;
            let own = SegmentBand { outer, per_row: count, first: own_room, last: (own_rows - 1, last) };
            let delta = used - flow_top;
            rows.push(RowPlan { first: start as u32, end: end as u32, tops_start, tops_end, row_top: used, height, delta, band: Some(own), parts: 0 });
            filled = filled.max(own_filled);
            (outer, used) = if own_rows == 1 { (outer, used + last) } else { (outer + own_rows - 1, last) };
            let Some(&(_, spanner)) = breaks.get(segment) else {
                break;
            };
            // The spanner: below the row, its top margin its own, or met with the one before's (`share_columns`).
            let index = spanner as usize;
            let laid_box = boxes[index];
            let laid = self.ws.records[laid_box.record as usize];
            let range = end..(laid_box.last as usize).clamp(end, items.len());
            let single = laid_box.y - content_top;
            let gap = match previous.filter(|&(before, _)| boxes[before].end as usize == index && start == end) {
                Some((_, margin)) => margin.max(laid.margins.top).max(0.0) + margin.min(laid.margins.top).min(0.0) - margin,
                None => laid.margins.top,
            };
            // A forced break before it: in the next outer column (its margin kept); after it, as after its end.
            let forced = |item: Option<&ColumnItem>, flag: u32| item.is_some_and(|item| item.flags & flag != 0);
            let (before, after_it) =
                (forced(items.get(range.start).filter(|_| !range.is_empty()), multicol_flags::BREAK_BEFORE), forced(range.end.checked_sub(1).filter(|&last| last >= range.start).and_then(|last| items.get(last)), multicol_flags::BREAK_AFTER));
            if before && !(outer == 0 && used <= 0.0) {
                (outer, used) = (outer + 1, gap.max(0.0));
            } else if used + gap >= room_of(outer, first) - 1e-9 && used > 0.0 {
                // (A margin past an outer column's end is truncated there.)
                (outer, used) = (outer + 1, 0.0);
            } else {
                used = (used + gap).max(0.0);
            }
            if !range.is_empty() {
                items[range.start].flags &= !multicol_flags::BREAK_BEFORE;
                items[range.end - 1].flags &= !multicol_flags::BREAK_AFTER;
            }
            // One that avoids breaks inside it, or whose first piece is kept whole, and does not fit the room left below
            // what is before it: in the next outer column, as a block in columns would be (Chromium 152, probed:
            // one 30 high, one 130 high and one around a block 30 high that avoids breaks,
            // each 20 above an outer column's end; one 20 high stays, and one whose first line fits there).
            let room_left = room_of(outer, first) - used;
            let avoids = self.break_flags(laid.node) & multicol_flags::AVOID_BREAK_INSIDE != 0;
            if used > 0.0
                && let Some(piece) = items.get(range.start).filter(|_| !range.is_empty())
                && (avoids && laid.height > room_left + 1e-9 || !piece.sliceable && piece.bottom() - single > room_left + 1e-9)
            {
                (outer, used) = (outer + 1, 0.0);
            }
            let left = (room_of(outer, first) - used).max(0.0);
            let lists = (&mut *items, &mut *placement, &mut *tops, &mut *shifts);
            let plan;
            (plan, outer, used) = self.share_band_spanner(node, lists, (laid.height, single, range.clone()), flows, height, (outer, used, left))?;
            rows.push(plan);
            used += laid.margins.bottom;
            // (Not before a row of the container's columns, which starts its columns anyway: probe span/s8.html J.)
            let next = breaks.get(segment + 1).map_or(items.len(), |&(at, _)| at as usize);
            if after_it && next <= range.end {
                (outer, used) = (outer + 1, 0.0);
            }
            previous = Some((index, laid.margins.bottom));
            after = Some((index, single + laid.height, laid.margins.bottom));
            flow_top = single + laid.height + laid.margins.bottom;
            start = range.end;
        }
        // (Where it ends: at most the end of its last outer column.)
        let last = used.clamp(0.0, room_of(outer, first));
        Ok((rows, outer + 1, last, filled, first))
    }

    /// Shares the pieces `range` of a spanner `laid_height` high, its top at `single` in the single column, out in one column of
    /// the content box's width in each outer column, `height` high, from `used` down the outer column `outer`, which has `left`
    /// there: its row, and the outer column it ends in and how far down (`Pass::share_banded_spans`).
    #[allow(clippy::type_complexity)]
    fn share_band_spanner(
        &mut self,
        node: u32,
        (items, placement, tops, shifts): (&mut [ColumnItem], &mut [(u32, u32)], &mut Vec<Tops>, &mut [f64]),
        (laid_height, single, range): (f64, f64, std::ops::Range<usize>),
        flows: Flows<'_>,
        height: f64,
        (outer, used, left): (u32, f64, f64),
    ) -> Result<(RowPlan, u32, f64), PassError> {
        // Its pieces in columns as high as the outer columns, from as far above its top as leaves the room there in
        // the first.
        let lead = height - left;
        let own_flow = single - lead;
        for item in &mut items[range.clone()] {
            item.top -= own_flow;
        }
        let mut own_tops: Vec<Tops> = Vec::new();
        if !range.is_empty() {
            let own_flows = Flows { lift: own_flow, ..flows.within(range.clone()) };
            let own_shifts = (!shifts.is_empty()).then(|| &mut shifts[range.clone()]);
            fill_flows(&items[range.clone()], own_flows, height, &mut placement[range.clone()], Some(&mut own_tops), own_shifts)
                .map_err(|error| self.fail(node, error))?;
        }
        // Its end: its block size from its top, moved on with its last piece when that ends it (its own block size
        // consumed past breaks: `OWN_HEIGHT`); then the column it is in and how far down.
        let mut own_end = lead + laid_height;
        if let Some(last) = range.end.checked_sub(1).filter(|&last| last >= range.start)
            && (items[last].bottom() - own_end).abs() < 1e-6
        {
            own_end += shifts.get(last).copied().unwrap_or(0.0);
        }
        let columns = placement[range.clone()].iter().map(|&(_, last)| last).max().unwrap_or(0);
        let (mut low, mut high) = (0u32, columns);
        while low < high {
            let middle = low + (high - low).div_ceil(2);
            if top_of(&own_tops, middle) < own_end - 1e-9 {
                low = middle;
            } else {
                high = middle - 1;
            }
        }
        // How high its content is in its last column, from that column's top (its first's: `lead` above its room).
        let shift_of = |index: usize| shifts.get(index).copied().unwrap_or(0.0);
        let bottom = range
            .clone()
            .filter(|&index| placement[index].1 == columns)
            .map(|index| items[index].bottom() + shift_of(index))
            .fold(own_end.min(top_of(&own_tops, columns) + height), f64::max);
        let last = (bottom - top_of(&own_tops, columns)).max(0.0);
        let tops_start = u32::try_from(tops.len()).map_err(|_| self.fail(node, FlexError::AllocationFailed))?;
        tops.try_reserve(own_tops.len()).map_err(|_| self.fail(node, FlexError::AllocationFailed))?;
        tops.extend_from_slice(&own_tops);
        let tops_end = u32::try_from(tops.len()).map_err(|_| self.fail(node, FlexError::AllocationFailed))?;
        let row_top = used - lead;
        let own = SegmentBand { outer, per_row: 1, first: height, last: (columns, last) };
        let (first_row, end_row) = (range.start as u32, range.end as u32);
        let plan = RowPlan { first: first_row, end: end_row, tops_start, tops_end, row_top, height, delta: row_top - own_flow, band: Some(own), parts: 0 };
        Ok(if low == 0 { (plan, outer, used + own_end - lead) } else { (plan, outer + low, own_end - top_of(&own_tops, low)) })
    }

    /// Shares the pieces `range` of a row out between its columns (`row`: its top from the content box's top, where
    /// its content starts in the single column, and the height left to it): balanced within that height, or filled in
    /// turn `sequential` high (infinite: as high as its content, within that height). Writes their columns into the placement and the row's columns' tops after the others.
    /// Returns the row and how many columns hold content (at most `u16::MAX`).
    fn share_row(
        &mut self,
        node: u32,
        (items, placement, tops): (&mut [ColumnItem], &mut [(u32, u32)], &mut Vec<Tops>),
        range: std::ops::Range<usize>,
        count: u32,
        (row_top, flow_top, limit): (f64, f64, Option<f64>),
        sequential: Option<f64>,
        (flows, shifts, absolutes): (Flows<'_>, Option<&mut [f64]>, &mut [AbsoluteFlow]),
    ) -> Result<(RowPlan, u16), PassError> {
        let at = u32::try_from(tops.len()).map_err(|_| self.fail(node, FlexError::AllocationFailed))?;
        let mut plan = RowPlan {
            first: range.start as u32,
            end: range.end as u32,
            tops_start: at,
            tops_end: at,
            row_top,
            height: 0.0,
            delta: row_top - flow_top,
            band: None,
            parts: 0,
        };
        if range.is_empty() {
            return Ok((plan, 0));
        }
        let flows = Flows { lift: flow_top, ..flows.within(range.clone()) };
        let shifts = shifts.map(|shifts| &mut shifts[range.clone()]);
        let items = &mut items[range.clone()];
        let placement = &mut placement[range];
        for item in items.iter_mut() {
            item.top -= flow_top;
        }
        let mut row_tops = Vec::new();
        plan.height = match sequential {
            // `column-fill: auto` in an automatic height: in turn, as Blink lays a row out without `balance_columns`
            // (column_layout_algorithm.cc @158.0.8127.100; Chromium 152, probed: a block of three lines in three columns
            // is one column): its content in the first column, the rest after each forced break in the next, the row as
            // high as the tallest; which balancing in as many columns gives, none left to cut a column with. Within the
            // height left (`limit`, a maximum height), filled in turn that high.
            Some(turn) if turn.is_infinite() => {
                let content = items.iter().map(|item| item.bottom()).fold(0.0, f64::max);
                match limit.filter(|&limit| content > limit) {
                    Some(limit) => {
                        fill_flows(items, flows, limit, placement, Some(&mut row_tops), shifts).map_err(|error| self.fail(node, error))?;
                        limit
                    }
                    None => {
                        let used = if content > 0.0 {
                            fill_flows(items, flows, content, placement, None, None).map_err(|error| self.fail(node, error))?.0
                        } else {
                            1
                        };
                        balanced_height_flows(items, flows, used.clamp(1, count.max(1)), limit, placement, &mut row_tops, shifts, absolutes)
                            .map_err(|error| self.fail(node, error))?
                    }
                }
            }
            // `column-fill: auto` in a definite height: one column after the other, as many as the content needs. What is not
            // to be cut overflows its column, which is no higher for it (Edge 159, probed; WPT css-break
            // `grid/monolithic-overflow-005`, `-006`).
            Some(definite) => {
                fill_flows(items, flows, definite, placement, Some(&mut row_tops), shifts).map_err(|error| self.fail(node, error))?;
                definite
            }
            None => balanced_height_flows(items, flows, count, limit, placement, &mut row_tops, shifts, absolutes)
                .map_err(|error| self.fail(node, error))?,
        };
        tops.try_reserve(row_tops.len())
            .map_err(|_| self.fail(node, FlexError::AllocationFailed))?;
        tops.extend_from_slice(&row_tops);
        plan.tops_end = u32::try_from(tops.len()).map_err(|_| self.fail(node, FlexError::AllocationFailed))?;
        // Placement only grows, but back after an overflow (`Filling::resume_at`): the last item's last column is the
        // last column.
        let last = placement.iter().map(|&(_, last)| last).max();
        let filled = last.map_or(0, |last| last.saturating_add(1));
        Ok((plan, u16::try_from(filled).unwrap_or(u16::MAX)))
    }

    /// A box the columns span (`column-span: all`): in flow, block-level, not a float; a child of the container, or
    /// deeper in the blocks it lets spanners through (`carries_spanners`: Edge 158 splits them around it).
    pub(super) fn spanner(&self, child: u32) -> bool {
        self.in_flow(child)
            && !self.floating(child)
            && !self.inline_level(child)
            && self
                .source
                .multicol(self.source_of(child))
                .is_some_and(|own| own.flags & multicol_flags::SPAN_ALL != 0)
    }

    /// Keeps a row of a container with spanners (`top` from its content box's top, `height` high, `filled`
    /// columns) in its own `entry` of rows, opened at its first (`Workspace::column_rows`, completed with the
    /// container's record): its rules go in its own gaps only. Its rows are contiguous: nothing else is laid out while
    /// a container shares its columns out.
    fn note_row(&mut self, entry: &mut Option<usize>, top: f64, height: f64, filled: u16) -> Result<(), PassError> {
        let ws = &mut *self.ws;
        let index = match *entry {
            Some(index) => index,
            None => {
                ws.column_rows.try_reserve(1).map_err(|_| allocation_failed())?;
                let start = ws.row_boxes.len() as u32;
                ws.column_rows.push(ColumnRows { children: NONE, child_count: 0, start, count: 0 });
                *entry = Some(ws.column_rows.len() - 1);
                ws.column_rows.len() - 1
            }
        };
        ws.row_boxes.try_reserve(1).map_err(|_| allocation_failed())?;
        ws.row_boxes.push([top, height, f64::from(filled)]);
        ws.column_rows[index].count += 1;
        Ok(())
    }

    /// Whether a box inside columns lets its children span them (`column-span: all`, `Pass::span_width`): a block in
    /// its parent's flow that the columns may split, as `fragmentation` reads its style (Edge 158 lets no spanner out
    /// of a box with `overflow: hidden` or of a `flow-root`).
    /// Not a spanner itself (the short check of the nested spanners, R3: a spanner in one was laid out 300 wide in a
    /// content box 290 wide); what is on a line carries none either (`inline_run` lays it out with no width for
    /// spanners: one in a block in an inline box was 300 wide in a box 92 wide). None is let out of the containing block of the
    /// fixed boxes in it (Chromium 152, probed: a transformation, a translation too, `will-change: transform`, `perspective`,
    /// `filter` and `contain: paint` hold it, `opacity` and `overflow: clip` do not; WPT css-multicol
    /// `remove-transform-descendant-becomes-spanner`).
    pub(super) fn carries_spanners(&self, node: u32, style: &Style) -> bool {
        style.float == Float::None
            && !style.position.out_of_flow()
            && !self.contains_fixed(node)
            && !self.spanner(node)
            && self.splits_by_style(node, style, false, false)
    }

    /// A box's multi-column flags as its breaks read them: an absolute (or fixed) box has none of `break-before`,
    /// `break-after` and `break-inside` (CSS Fragmentation 3 §3: they apply to boxes in flow, `break-inside` to all but
    /// absolutely positioned ones; Blink 158 breaks such a box wherever its fragmentainer ends: WPT css-break
    /// `out-of-flow-in-multicolumn-004`).
    fn break_flags(&self, node: u32) -> u32 {
        // (An anonymous cell has none: its source is the table or row that holds it.)
        if node & VARIANT != 0 && self.variant_cell(node) && self.source.style(self.source_of(node)).display != Display::TableCell {
            return 0;
        }
        let flags = self.source.multicol(self.source_of(node)).map_or(0, |own| own.flags);
        if self.own_style(node).position.out_of_flow() {
            flags & !(BEFORE | AFTER | multicol_flags::AVOID_BREAK_INSIDE)
        } else {
            flags
        }
    }

    /// The forced breaks before a multi-column container's first in-flow child and after its last that are spanners:
    /// its own, as Chromium 152 breaks the columns around it before and after them (WPT css-multicol
    /// `spanner-fragmentation-009`: a spanner with `break-before: column` first in nested columns puts them in the next
    /// outer column; `-011`, `break-after` on the last, what follows them).
    fn spanner_edges(&self, laid: &BoxRecord) -> u32 {
        if laid.child_count == 0 || self.multicol_of(laid.node).is_none() {
            return 0;
        }
        let children = &self.ws.record_children[laid.children as usize..][..laid.child_count as usize];
        let flow = |child: &&u32| {
            let child = &self.ws.records[**child as usize];
            self.in_flow(child.node) && !self.placeholder(child) && !self.not_rendered(child)
        };
        let edge = |child: Option<&u32>, flags: u32| {
            child.map(|&child| self.ws.records[child as usize].node).filter(|&node| self.spanner(node)).map_or(0, |node| self.break_flags(node) & flags)
        };
        let before = edge(children.iter().find(flow), multicol_flags::BREAK_BEFORE);
        before | edge(children.iter().rev().find(flow), multicol_flags::BREAK_AFTER)
    }

    /// How far below a multi-column container's border-box top its spanners' in-flow content reaches, past their own
    /// end when it overflows them (Chromium 152 breaks that overflow in the columns around: WPT css-multicol
    /// `spanner-fragmentation-004`, a child 100 high below 100 of others in a spanner 50 high, in the next outer column).
    /// Walked down to `SPANNER_OVERFLOW_WALK` boxes, past which what is below them is not looked at.
    fn spanner_overflow(&self, laid: &BoxRecord) -> f64 {
        if laid.child_count == 0 || self.multicol_of(laid.node).is_none() {
            return 0.0;
        }
        let in_flow = |child: &BoxRecord| self.in_flow(child.node) && !self.placeholder(child) && !self.not_rendered(child);
        let children = |own: &BoxRecord| &self.ws.record_children[own.children as usize..][..own.child_count as usize];
        let mut stack: Vec<(u32, f64)> = Vec::new();
        let mut lowest = 0.0f64;
        let mut walk = SPANNER_OVERFLOW_WALK;
        for &child in children(laid) {
            let own = &self.ws.records[child as usize];
            if in_flow(own) && self.spanner(own.node) && stack.try_reserve(1).is_ok() {
                stack.push((child, 0.0));
            }
        }
        while let Some((record, top)) = stack.pop() {
            let own = &self.ws.records[record as usize];
            let y = top + own.y;
            lowest = lowest.max(y + own.height);
            for &child in children(own) {
                if walk == 0 {
                    return lowest;
                }
                walk -= 1;
                if in_flow(&self.ws.records[child as usize]) && stack.try_reserve(1).is_ok() {
                    stack.push((child, y));
                }
            }
        }
        lowest
    }

    /// Whether a multi-column container's content took more columns than it has (overflow columns: its columns as
    /// high as the room left in the ones around it, for the absolute boxes they break, `nested_room`, or forced
    /// breaks): nested in columns, that content goes on in rows in them (`Band`), as Chromium 152 lays it out (probed;
    /// WPT css-break `out-of-flow-in-multicolumn-037`: nested columns around blocks 400
    /// high, a fixed box in a translated one among them, are in four outer columns).
    fn overflows_columns(&self, laid: &BoxRecord) -> bool {
        let Some(multicol) = self.multicol_of(laid.node) else {
            return false;
        };
        let style = self.own_style(laid.node);
        let available = laid.width - style.border.horizontal() - laid.padding.left - laid.padding.right;
        u32::from(laid.columns) > columns_for(&multicol, style, available).count
    }

    /// How far below a multi-column container's border-box top the absolute boxes broken in its columns reach, as they
    /// were (`Pass::share_absolutes`: each the union of its fragments): those its content lays out, not its own (which
    /// the columns around break: `collect_pieces`). Walked down to
    /// `SPANNER_OVERFLOW_WALK` boxes, past which what is below them is not looked at.
    fn absolute_overflow(&self, laid: &BoxRecord) -> f64 {
        if laid.child_count == 0 || self.multicol_of(laid.node).is_none() {
            return 0.0;
        }
        let children = |own: &BoxRecord| &self.ws.record_children[own.children as usize..][..own.child_count as usize];
        let mut stack: Vec<(u32, f64)> = Vec::new();
        let mut lowest = 0.0f64;
        let mut walk = SPANNER_OVERFLOW_WALK;
        for &child in children(laid) {
            let own = &self.ws.records[child as usize];
            if !self.laid_absolute(own) && !self.placeholder(own) && !self.not_rendered(own) && stack.try_reserve(1).is_ok() {
                stack.push((child, 0.0));
            }
        }
        while let Some((record, top)) = stack.pop() {
            let own = &self.ws.records[record as usize];
            let y = top + own.y;
            if self.laid_absolute(own) {
                lowest = lowest.max(y + own.height);
            }
            for &child in children(own) {
                if walk == 0 {
                    return lowest;
                }
                walk -= 1;
                let inner = &self.ws.records[child as usize];
                if !self.placeholder(inner) && !self.not_rendered(inner) && stack.try_reserve(1).is_ok() {
                    stack.push((child, y));
                }
            }
        }
        lowest
    }

    /// Where the forced breaks before the spanners of a multi-column container break the columns around it, from its
    /// border box's top, in order: before a spanner but its first in-flow child (its own: `spanner_edges`), with
    /// `break-before: column`, or after a spanner with `break-after: column`. Chromium 152 goes on in the next outer
    /// column there (WPT css-multicol `spanner-fragmentation-010`: a spanner with `break-before: column` after a block,
    /// in nested columns that fit the outer one), but not for a `break-after` before the container's own columns, whose
    /// row starts its columns anyway (probed 2026-12-23 with forced breaks around the
    /// spanners of nested columns; WPT `spanner-fragmentation-012`).
    fn spanner_breaks(&self, laid: &BoxRecord) -> impl Iterator<Item = f64> + '_ {
        let multicol = laid.child_count > 0 && self.multicol_of(laid.node).is_some();
        let children = if multicol { &self.ws.record_children[laid.children as usize..][..laid.child_count as usize] } else { &[][..] };
        let in_flow = |child: &&u32| {
            let child = &self.ws.records[**child as usize];
            self.in_flow(child.node) && !self.placeholder(child) && !self.not_rendered(child)
        };
        let height = laid.height;
        // (Whether the in-flow child before is a spanner with a forced break after it.)
        children.iter().filter(in_flow).enumerate().scan(false, move |after, (index, &child)| {
            let own = &self.ws.records[child as usize];
            let (spanner, flags) = (self.spanner(own.node), self.break_flags(own.node));
            let forced = spanner && index > 0 && (flags & multicol_flags::BREAK_BEFORE != 0 || *after);
            *after = spanner && flags & multicol_flags::BREAK_AFTER != 0;
            let cut = own.y - own.margins.top.max(0.0);
            Some((forced && cut > 0.0 && cut < height).then_some(cut))
        }).flatten()
    }

    /// Whether the columns may split a box, by its style: a block in the block direction of the columns (their
    /// container's writing mode, `Pass::columns_mode`: a vertical one's in its frame as a horizontal one's), with no
    /// formatting context of its own (`overflow: clip` makes none and is split: Blink 158's `LayoutBox::IsMonolithic`,
    /// core/layout/layout_box.cc, keeps whole only `HasUnsplittableScrollingOverflow`, a scroll container), not to be
    /// kept whole (`break-inside: avoid`, a transformation other than a translation),
    /// not measured, replaced, size-contained or a multi-column container.
    /// `flow_root`: a `flow-root` too (a fieldset), which the columns split as a block (Blink 158 fragments any block
    /// flow that is not monolithic), and a single-line column flex container, whose items stack as blocks do (Blink
    /// 158's `FlexLayoutAlgorithm` breaks between and inside them; WPT css-break `flexbox/single-line-column-flex-*`),
    /// though no spanner leaves either; so are a table's parts (`Pass::fragmentation`). `tall`: a box taller than its
    /// columns may be, split whatever its `break-inside: avoid` (`TALL_AVOID`).
    fn splits_by_style(&self, node: u32, style: &Style, flow_root: bool, tall: bool) -> bool {
        let source = self.source_of(node);
        let flags = self.break_flags(node);
        let own_context = if flow_root && style.display == Display::FlowRoot {
            style.align_content != AlignContent::Stretch
        } else if flow_root && style.display == Display::Flex {
            // (Its items in reverse too, visited in the order they stack in: `Pass::visual_order`.)
            false
        } else if flow_root && style.display == Display::Grid {
            false
        } else if flow_root
            && matches!(
                style.display,
                Display::Table
                    | Display::TableRowGroup
                    | Display::TableHeaderGroup
                    | Display::TableFooterGroup
                    | Display::TableRow
                    | Display::TableCell
                    | Display::TableCaption
            )
        {
            // A table's parts: its rows broken side by side (`fragmentation`), its cells and captions as blocks
            // (Blink 158's `TableLayoutAlgorithm` fragments them; WPT css-break `table/break-avoidance-001`).
            false
        } else {
            style.display != Display::Block || independent_context(style)
        };
        !own_context
            // (An absolute box is a block, whatever its `display` was: CSS Display 3 §2.7.)
            && (!style.inline || style.position.out_of_flow())
            && matches!(style.overflow, Overflow::Visible | Overflow::Clip)
            && matches!(style.overflow_y(), Overflow::Visible | Overflow::Clip)
            && style.writing_mode == self.columns_mode
            && (tall || flags & multicol_flags::AVOID_BREAK_INSIDE == 0)
            // (Size containment makes it monolithic: Blink 158's `LayoutBox::IsMonolithic`; WPT css-break
            // `flexbox/monolithic-overflow-001`.)
            && style.contain & crate::flex::contain::BLOCK_SIZE == 0
            // (A fieldset's legend, its anonymous box without a baseline: monolithic, WPT css-break `fieldset-004`.)
            && !(style.anonymous && style.contain & crate::flex::contain::NO_BASELINE != 0)
            && !self.is_measured(node)
            && !self.source.is_replaced(source)
            && !self.source.unbreakable(source)
            && self.multicol_of(node).is_none()
    }

    /// Where the row of columns after a spanner starts in the single column (`flow_top`) for its first content to keep
    /// its top margin, which the single column made meet the spanner's bottom margin and Blink's rows do not (Chromium
    /// 152, probed: a block with a top margin of 20 after a spanner with a bottom margin of
    /// 20 is 40 below it, in a block too; WPT css-multicol `multicol-span-all-margin-bottom-001`). `after`: the
    /// spanner's box, its bottom in the single column and its bottom margin; `first`: the row's first piece. None
    /// where the single column did not put that piece where those margins meet.
    fn row_after_spanner(&self, boxes: &[ColumnBox], items: &[ColumnItem], (after, bottom, margin): (usize, f64, f64), first: usize) -> Option<f64> {
        let item = items.get(first)?;
        // The top margins that meet there, of the boxes that start with that piece, outermost first, down to one with
        // a block-start border or padding (its own head below them).
        let (mut most, mut least, mut head) = (0.0f64, 0.0f64, 0.0);
        let mut index = boxes.get(after)?.end as usize;
        for _ in 0..MAX_FLEX_DEPTH {
            let laid_box = boxes.get(index).filter(|laid_box| laid_box.first as usize == first && laid_box.last > laid_box.first && !laid_box.spanner)?;
            let laid = self.ws.records[laid_box.record as usize];
            (most, least) = (most.max(laid.margins.top), least.min(laid.margins.top));
            head = self.head_of(&laid);
            if head > 0.0 || boxes.get(index + 1).is_none_or(|child| child.parent as usize != index || child.first as usize != first) {
                break;
            }
            index += 1;
        }
        let met = margin.max(most).max(0.0) + margin.min(least).min(0.0);
        let own = most + least;
        ((item.top - (bottom + met + head)).abs() < 1e-6 && (met - own - margin).abs() > 1e-9).then_some(bottom + met - own)
    }

    /// Asks for the rows of the multi-column containers nested in these columns (`node`'s, `height` high) that one's
    /// end cut (`BAND_PROBE`): the room the column it starts in has below its content box's top (`Band`).
    fn request_bands(
        &mut self,
        node: u32,
        boxes: &[ColumnBox],
        items: &[ColumnItem],
        (placement, tops): (&[(u32, u32)], &[Tops]),
        height: f64,
        columns: Columns,
    ) -> Result<(), PassError> {
        for laid_box in boxes.iter().filter(|laid_box| laid_box.band == BAND_PROBE && laid_box.last > laid_box.first) {
            let item = laid_box.first as usize;
            // (Its last piece's end: one cut at a forced break before a spanner in it, `Pass::spanner_breaks`.)
            let (Some(&(start, _)), Some(&(_, end))) = (placement.get(item), placement.get(laid_box.last as usize - 1)) else {
                continue;
            };
            let laid = self.ws.records[laid_box.record as usize];
            let down = items[item].top + items[item].lead - top_of(tops, start);
            let room = height - down - self.head_of(&laid);
            // (Not cut, but what overflows a spanner in it past the column's end goes on in the next ones: WPT
            // css-multicol `spanner-fragmentation-004`; or, below what is before it there, its absolute boxes broken in
            // its columns reach past it, which the room left breaks: `nested_room`. At the column's top, that room is
            // the column's, which it has without one.)
            let past = |overflow: f64| down + overflow > height + 1e-9;
            let below = room < height - 1e-9;
            // (Nor one stretched in a line whose end is the column's, which something not to be cut overflows.)
            if (end <= start && !past(laid.height) && !past(self.spanner_overflow(&laid)) && !(below && past(self.absolute_overflow(&laid))) && !self.overflows_columns(&laid))
                || room < crate::text::unit()
            {
                continue;
            }
            self.ws.bands.try_reserve(1).map_err(|_| self.fail(node, FlexError::AllocationFailed))?;
            self.ws.bands.push(Band { outer: node, node: laid.node, room, height, pitch: columns.width + columns.gap, rows: 0, last: 0.0, pushed: false });
        }
        self.ws.index_bands().map_err(|error| self.fail(node, error))
    }

    /// The band of the multi-column container `node` in the layout under way: none while an item that holds it is measured
    /// unbroken (`Pass::compute_core`).
    fn own_band(&self, node: u32) -> Option<usize> {
        self.ws.band_of_node(node, None).filter(|_| self.band_stamp != 0)
    }

    /// What a box of the columns collecting their pieces (`Pass::banding`) is to them as a multi-column container
    /// nested in them (`Band`): the index of its band once its rows are known, `BAND_PROBE` while they are yet to be
    /// (the first of two layouts), else `NONE`.
    fn band_of(&self, laid: &BoxRecord) -> u32 {
        let Some((outer, probe)) = self.banding else {
            return NONE;
        };
        if laid.node & VARIANT != 0 || !self.bands_in_columns(laid.node) || !self.flows_from(outer, laid.node) {
            return NONE;
        }
        match self.ws.band_of_node(laid.node, Some(outer)) {
            Some(at) if self.ws.bands[at].rows > 0 => at as u32,
            Some(_) => NONE,
            None if probe => BAND_PROBE,
            None => NONE,
        }
    }

    /// Whether a box is a flex container whose items are one under another.
    fn stacks(&self, record: &BoxRecord) -> bool {
        let style = self.own_style(record.node);
        style.display == Display::Flex && matches!(style.direction, FlexDirection::Column | FlexDirection::ColumnReverse)
    }

    /// The room a flex container's child, visited `at`-th (in `order`, theirs when none; the lines of a column one start at
    /// those `marks` gives `FLOW_STARTS`), keeps before it past a break (`ParallelSet::kept`), as Chromium 152 breaks it
    /// (probed): in a column one its top margin, `auto` or not, and what
    /// `justify-content: space-between` leaves between the only two items of a line, but no other free room nor a gap: 40 down
    /// columns 100 high, the second of two items 40 high in 120 is 20 down the second with `space-between`, at its top with
    /// `space-around`. In rows, the top margin of a line's first item. None in other writing modes.
    fn kept_before(&self, container: &BoxRecord, at: usize, order: Option<&[u32]>, marks: &[u8]) -> f64 {
        let style = self.own_style(container.node);
        if style.display != Display::Flex || style.writing_mode != WritingMode::HorizontalTb || self.columns_mode != WritingMode::HorizontalTb {
            return 0.0;
        }
        let children = &self.ws.record_children[container.children as usize..][..container.child_count as usize];
        let laid = |at: usize| &self.ws.records[children[order.map_or(at, |order| order[at] as usize)] as usize];
        // (None before a child out of the flow; and each of many of them would look for the item before them all.)
        let is_item = |at: usize| self.in_flow(laid(at).node) && !self.placeholder(laid(at)) && !self.not_rendered(laid(at));
        let item = |at: &usize| {
            #[cfg(test)]
            KEPT_LOOKS.with(|looks| looks.set(looks.get() + 1));
            is_item(*at)
        };
        if at >= children.len() || !is_item(at) {
            return 0.0;
        }
        let child = laid(at);
        let margin = child.margins.top.max(0.0);
        if !matches!(style.direction, FlexDirection::Column | FlexDirection::ColumnReverse) {
            return if style.direction == FlexDirection::Row && style.wrap != FlexWrap::WrapReverse { margin } else { 0.0 };
        }
        let starts = |at: usize| marks.get(at).is_some_and(|mark| mark & FLOW_STARTS != 0);
        let before = if starts(at) { None } else { (0..at).rev().find(item) };
        let end = match before.map(laid) {
            Some(laid) => {
                let content = matches!(style.height, Length::Points(_)).then(|| container.height - self.head_of(container) - self.tail_of(container));
                laid.y + laid.height + laid.margins.bottom + style.row_gap.resolve_gap(content).max(0.0)
            }
            None => self.head_of(container),
        };
        let free = (child.y - end).max(0.0);
        let two = || {
            before.is_some_and(|before| starts(before) || (0..before).rev().find(item).is_none())
                && (at + 1..children.len()).find(item).is_none_or(starts)
        };
        let whole = before.is_none()
            || self.own_style(child.node).margin.top == Length::Auto
            || style.justify_content == JustifyContent::SpaceBetween && two();
        if whole { free } else { margin.min(free) }
    }

    /// Whether `node` is in `outer`'s flow through in-flow blocks alone, or items of single-line column flex containers,
    /// which stack as blocks do (`stacks_blocks`), or of other flex containers and grids (`passes_columns`). Not yet in a float
    /// or an inline block, kept whole.
    fn flows_from(&self, outer: u32, node: u32) -> bool {
        let outer = self.source_of(outer);
        let mut at = self.source.parent(self.source_of(node));
        for _ in 0..MAX_FLEX_DEPTH {
            match at {
                Some(parent) if parent == outer => return true,
                Some(parent)
                    if self.in_flow(parent)
                        && !self.floating(parent)
                        && !self.inline_level(parent)
                        && (stacks_blocks(self.own_style(parent)) || self.columns_depth <= MAX_ITEM_BAND_LEVELS && passes_columns(self.own_style(parent))) =>
                {
                    at = self.source.parent(parent);
                }
                _ => return false,
            }
        }
        false
    }

    /// Whether a multi-column container in columns may go on in them in rows (`Band`): a block in their block direction
    /// (horizontal, left to right, as theirs must be), in their flow, without `column-height` or `column-wrap`, and not
    /// to be kept whole otherwise (`break-inside: avoid`, size containment, a scroll container, a
    /// transformation: `splits_by_style`).
    fn bands_in_columns(&self, node: u32) -> bool {
        let Some(multicol) = self.multicol_of(node) else {
            return false;
        };
        let style = self.own_style(node);
        style.display == Display::Block
            && !style.inline
            && style.float == Float::None
            && !style.position.out_of_flow()
            && matches!(style.overflow, Overflow::Visible | Overflow::Clip)
            && matches!(style.overflow_y(), Overflow::Visible | Overflow::Clip)
            && style.writing_mode == WritingMode::HorizontalTb
            && style.text_direction == crate::flex::Direction::Ltr
            && self.columns_mode == WritingMode::HorizontalTb
            && self.break_flags(node) & multicol_flags::AVOID_BREAK_INSIDE == 0
            && style.contain & crate::flex::contain::BLOCK_SIZE == 0
            && !self.source.unbreakable(self.source_of(node))
            && if multicol.height > 0.0 { multicol.wrap() != ColumnWrap::NoWrap } else { multicol.wrap() != ColumnWrap::Wrap }
    }

    /// How the columns may break a box laid out in the single column (CSS Fragmentation 3 §4, as Edge 158 breaks
    /// them): between its children when they are all in-flow block-level boxes, between its lines when its content is
    /// one run of text and inline boxes, anywhere when it is an empty block, not at all otherwise; its border and padding
    /// are sliced at the breaks (step 2c). Not split for now (Blink splits them): a box drawn on a plane seen in depth
    /// ([`LayoutSource::unbreakable`]), `break-inside: avoid` (Blink breaks inside when nothing better fits),
    /// a scroll container, a flex or grid box (broken in parallel: `Fragmentation::Parallel`), a table (its rows broken
    /// as a grid's, its cells as blocks) or a MathML box, a multi-column container, replaced or measured content,
    /// a box in another writing mode, an anonymous box. With `absolutes`, the absolute boxes it laid out (its
    /// absolute children, whose containing block it is) do not keep it whole: they are broken between the columns on
    /// their own (`Pass::share_absolutes`), and a box of no other children is cut as an empty block, however high.
    /// `bound`: the most its columns may be high, when known before they are shared out; a box with `break-inside:
    /// avoid` taller than it is split as any (`TALL_AVOID`). A box of no height is kept whole but when blocks of its
    /// overflow its end (`content_overflows`) and `split_empty`: split between them, as Blink breaks a box's
    /// overflowing in-flow content (`Pass::share_columns` keeps it whole when what follows it starts above their end).
    fn fragmentation(&self, record: &BoxRecord, absolutes: bool, (bound, split_empty): (Option<f64>, bool)) -> Fragmentation {
        let node = record.node;
        let children = record.children as usize..record.children as usize + record.child_count as usize;
        let holds_absolutes = absolutes
            && self.ws.record_children[children.clone()].iter().any(|&child| self.laid_absolute(&self.ws.records[child as usize]));
        let empty = record.height <= 0.0 && !holds_absolutes;
        if node & VARIANT != 0 && !self.variant_cell(node) || empty && !(split_empty && self.content_overflows(record)) {
            return Fragmentation::Whole;
        }
        let tall = bound.is_some_and(|bound| record.height > bound + 1e-9);
        if !self.splits_by_style(node, self.own_style(node), true, tall) {
            return Fragmentation::Whole;
        }
        if record.child_count == 0 {
            return Fragmentation::Slice;
        }
        let mut inline = 0usize;
        let style = self.own_style(node);
        // Rows of items or multi-line column flex lines, broken side by side (`ParallelSet`); a single-line column
        // flex container's items stack as blocks do.
        let parallel = match style.display {
            Display::Flex if style.direction == FlexDirection::Column && style.wrap == FlexWrap::NoWrap => None,
            Display::Flex => Some(column_lines(style)),
            Display::Grid
            | Display::Table
            | Display::TableRowGroup
            | Display::TableHeaderGroup
            | Display::TableFooterGroup
            | Display::TableRow => Some(false),
            _ => None,
        };
        // (A flex or grid container's items are visited in the order they stack in: `visual_order`.)
        let mut budget = FLOAT_BAND_BUDGET.saturating_add(children.len().saturating_mul(4));
        // (Absolute boxes an ancestor lays out: none of its content, `placeholder`.)
        let mut placeholders = 0usize;
        // (Children not rendered, `display: none`: nothing to break, among blocks; WPT css-align `blocks/align-content-block-002`:
        // a `script` after the blocks of a body in columns kept it whole.)
        let mut hidden = 0usize;
        // A row or a table that holds no part of a table.
        let mut loose = matches!(style.display, Display::Table | Display::TableRow);
        // (Inline absolute boxes an ancestor lays out, `inline_placeholder`: on the lines, which they move with.)
        let mut on_lines = 0usize;
        // (The absolute boxes it lays out, broken on their own: `holds_absolutes`.)
        let mut own_absolutes = 0usize;
        // Floats beside another box in their band (`float_stands_alone`), and its children that are no floats.
        let (mut beside, mut others) = (0usize, 0usize);
        for &index in &self.ws.record_children[children.clone()] {
            let child = &self.ws.records[index as usize];
            if self.placeholder(child) {
                placeholders += 1;
                continue;
            }
            if self.inline_placeholder(child) && parallel.is_none() {
                on_lines += 1;
                continue;
            }
            if self.not_rendered(child) {
                hidden += 1;
                continue;
            }
            if holds_absolutes && self.laid_absolute(child) {
                own_absolutes += 1;
                continue;
            }
            // A float in a block, alone in its band: a piece as a block child (`float_stands_alone`).
            let float = self.floating(child.node);
            if child.flags & PENDING != 0 || !self.in_flow(child.node) || float && parallel.is_some() {
                return Fragmentation::Whole;
            }
            if float && !self.float_stands_alone(index, self.ws.record_children[children.clone()].iter().copied(), &mut budget) {
                beside += 1;
                continue;
            }
            others += usize::from(!float);
            // A table's columns run along all its rows (`Pass::columns_along`). (Its header and footer groups are repeated
            // in each of its fragments when they avoid breaks: `repeat_costs`.)
            if matches!(self.own_style(child.node).display, Display::TableColumn | Display::TableColumnGroup) {
                if style.display != Display::Table || !self.plain_columns(child) {
                    return Fragmentation::Whole;
                }
                continue;
            }
            loose &= !self.is_table_part(child) && self.own_style(child.node).display != Display::TableCaption;
            inline += usize::from(self.inline_level(child.node));
        }
        // Floats beside one another, all a block holds: broken side by side, each from where its band starts, as a
        // row's items are (`ParallelSet`; Chromium 152: two floats 250 high, left and right, in a box of no height,
        // each in three columns 100 high; WPT CSS2 `floats-clear-multicol-000`). Beside anything else, kept whole.
        if beside > 0 {
            return if others == 0 && inline == 0 && hidden == 0 && on_lines == 0 { Fragmentation::Parallel(false) } else { Fragmentation::Whole };
        }
        // (What an anonymous cell alone in its row or its table holds, whose children are that box's: as a block's.)
        if let Some(lines) = parallel
            && !(loose && inline > 0)
        {
            return if inline == 0 && hidden == 0 && !empty { Fragmentation::Parallel(lines) } else { Fragmentation::Whole };
        }
        match inline {
            0 if on_lines > 0 => Fragmentation::Whole,
            0 => Fragmentation::Split,
            // (Lines with a hidden child among them: kept whole, as before.)
            _ if hidden > 0 => Fragmentation::Whole,
            _ if empty => Fragmentation::Whole,
            // (Its absolute boxes among its lines too, broken on their own from where they put them: `run_absolutes`.)
            // Its run of no line (white space, empty inline boxes, absolute boxes: no set kept, `Pass::keep_lines`):
            // split, its height past them cut as an empty block's (WPT css-break `out-of-flow-in-multicolumn-051`: a
            // block 200 high of a relative span of only an absolute box, in two columns 100 high).
            all if all + placeholders + on_lines + own_absolutes == children.len() => self.lines_of(record).map_or_else(
                || if self.line_set_of(record).is_none() { Fragmentation::Split } else { Fragmentation::Whole },
                Fragmentation::Lines,
            ),
            _ if on_lines > 0 => Fragmentation::Whole,
            _ => Fragmentation::Split,
        }
    }

    /// Whether a flex container's children stack in another order than theirs: `order` on one of them, or
    /// `column-reverse` (`visual_order`).
    fn visual_order_needed(&self, record: &BoxRecord) -> bool {
        let style = self.own_style(record.node);
        style.display == Display::Flex
            && (style.direction == FlexDirection::ColumnReverse || {
                let children = &self.ws.record_children[record.children as usize..(record.children + record.child_count) as usize];
                children.iter().any(|&child| self.own_style(self.ws.records[child as usize].node).order != 0)
            })
    }

    /// The order the columns visit a flex or grid container's children in when they are laid out in another
    /// (`visual_order_needed`; with `force`, a container broken in rows whose records are not in their order: a grid
    /// item placed in an earlier row, a `wrap-reverse` line): pushed on `orders`, where it starts given back, none when
    /// theirs. As Blink fragments them, in the order their layout put them in (Chromium 152, probed: the second of
    /// three items 60 high of a `column-reverse` container in columns 100 high is cut, the first in the second column;
    /// so is the first item of a `wrap-reverse` row, on the lower line, and a grid's in its second row): their
    /// order-modified order (`order`), then for a box of rows or a column of items (`lines`: `Some(false)`, `None`) from
    /// the highest to the lowest, for the lines of a multi-line column one (`Some(true)`) each line from its top. The
    /// boxes out of flow come first, in their order, as they have no piece. At most two sorts of the children.
    fn visual_order(&self, record: &BoxRecord, lines: Option<bool>, force: bool, orders: &mut Vec<u32>) -> Result<Option<u32>, FlexError> {
        if !force && !self.visual_order_needed(record) {
            return Ok(None);
        }
        let (start, count) = (record.children as usize, record.child_count as usize);
        let Ok(at) = u32::try_from(orders.len()) else {
            return Err(FlexError::AllocationFailed);
        };
        if count == 0 || u32::try_from(orders.len() + count).is_err() {
            return Ok(None);
        }
        orders.try_reserve(count).map_err(|_| FlexError::AllocationFailed)?;
        let laid = |index: u32| &self.ws.records[self.ws.record_children[start + index as usize] as usize];
        let in_flow = |index: u32| {
            let child = laid(index);
            child.flags & PENDING == 0 && (child.node & VARIANT == 0 || self.variant_cell(child.node)) && self.in_flow(child.node)
        };
        orders.extend((0..count as u32).filter(|&index| !in_flow(index)));
        let first = orders.len();
        orders.extend((0..count as u32).filter(|&index| in_flow(index)));
        let own = &mut orders[first..];
        own.sort_by_key(|&index| self.own_style(laid(index).node).order);
        if lines == Some(true) {
            // A `column-reverse` line's items go up, the next line starts below the last one's top.
            if self.own_style(record.node).direction == FlexDirection::ColumnReverse {
                let mut from = 0usize;
                for end in 1..=own.len() {
                    if end == own.len() || laid(own[end]).y + laid(own[end]).height.max(0.0) > laid(own[end - 1]).y + 1e-6 {
                        own[from..end].reverse();
                        from = end;
                    }
                }
            }
        } else {
            own.sort_by(|&a, &b| laid(a).y.total_cmp(&laid(b).y));
        }
        Ok(Some(at))
    }

    /// How the columns break a container's items side by side (`Fragmentation::Parallel`): a mark per child in `marks`
    /// (`SET_STARTS`, `FLOW_STARTS`; none for an absolute box it laid out, with `absolutes`). In rows (`lines` false)
    /// each item is a flow and a set the items whose border boxes overlap in the block direction, a flex line or a
    /// grid row (or rows an item spans); in a multi-line column flex container one set, each line a flow (an item above
    /// the end of the one before starts one). False, and no marks, when its records are not in that order (an item
    /// above a set before it or above the first item: `order`, a grid item placed in an earlier row; WPT css-break
    /// `grid/grid-item-fragmentation-002`): kept whole then. `order`: the order its children are visited in
    /// (`visual_order`), theirs when none. A table part's child alone in its set is marked `ALONE`.
    fn plan_parallel(&self, record: &BoxRecord, lines: bool, absolutes: bool, marks: &mut Vec<u8>, order: Option<&[u32]>) -> Result<bool, FlexError> {
        let (start, count) = (record.children as usize, record.child_count as usize);
        marks.try_reserve(count).map_err(|_| FlexError::AllocationFailed)?;
        let mark = marks.len();
        let (mut started, mut before, mut lowest, mut last) = (false, f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
        let table = !lines
            && matches!(
                self.own_style(record.node).display,
                Display::Table | Display::TableRowGroup | Display::TableHeaderGroup | Display::TableFooterGroup | Display::TableRow
            );
        // A single-line row flex container is one line: one set, whatever its items' alignment leaves between them
        // (Chromium 152, probed: in columns 100 high, an item `align-self: end` 140 down a
        // flex row 180 high is 40 down the second column; WPT css-break `flexbox/single-line-row-flex-fragmentation-043`).
        let single = {
            let style = self.own_style(record.node);
            !lines
                && style.display == Display::Flex
                && matches!(style.direction, FlexDirection::Row | FlexDirection::RowReverse)
                && style.wrap == FlexWrap::NoWrap
        };
        // The mark of the set being planned, and how many flows it has.
        let (mut set, mut flows) = (usize::MAX, 0u32);
        // Whether it is of a table's rows, and whether several children are in it, or a cell that goes past its `row`'s end.
        let (mut rows, mut together) = (false, false);
        let row = (self.own_style(record.node).display == Display::TableRow).then_some(record.height);
        let alone = |marks: &mut Vec<u8>, set: usize, flows: u32| {
            if table && flows == 1 && let Some(own) = marks.get_mut(set) {
                *own = ALONE;
            }
        };
        for at in 0..count {
            let child = self.ws.record_children[start + order.map_or(at, |order| order[at] as usize)];
            let laid = &self.ws.records[child as usize];
            if absolutes && self.laid_absolute(laid) || self.placeholder(laid) || table && self.is_column(laid) {
                marks.push(0);
                continue;
            }
            // (Where it is in the flow: `position: relative` moves it over the others.)
            let top = laid.y - self.relative_shift(laid.node).1;
            let bottom = top + laid.height.max(0.0);
            let is_row = table && self.own_style(laid.node).display == Display::TableRow;
            // The rows the cells of one before span into go on after it in its flow, those cells beside them all
            // (`Flows::spans`); among the cells of anonymous rows, not yet.
            let joined = started && table && top < lowest - 1e-6 && (is_row || rows);
            if joined && !(is_row && rows && top >= last - 1e-6) {
                marks.truncate(mark);
                return Ok(false);
            }
            let own = if joined {
                together = true;
                0
            } else if !started {
                // (No item above the first: it would be above the column the fill puts the set in.)
                before = top;
                SET_STARTS | FLOW_STARTS | if lines && (top - self.head_of(record)).abs() > 1e-6 { ROOM_ABOVE } else { 0 }
            } else if lines {
                if top >= last - 1e-6 { 0 } else { FLOW_STARTS }
            } else if single {
                FLOW_STARTS
            } else if top >= lowest - 1e-6 {
                before = lowest;
                SET_STARTS | FLOW_STARTS
            } else if top >= before - 1e-6 {
                FLOW_STARTS
            } else {
                marks.truncate(mark);
                return Ok(false);
            };
            started = true;
            lowest = lowest.max(if is_row { bottom.max(top + self.cells_end(laid)) } else { bottom });
            last = bottom;
            if own & SET_STARTS != 0 {
                alone(marks, set, if together { 0 } else { flows });
                (set, flows, together, rows) = (marks.len(), 0, false, is_row);
            }
            // (A cell that spans rows, alone in its row, is not the row's: a flow of its own.)
            together |= row.is_some_and(|height| bottom > height + 1e-6);
            flows += u32::from(own & FLOW_STARTS != 0);
            marks.push(own);
        }
        alone(marks, set, if together { 0 } else { flows });
        Ok(true)
    }

    /// The rows of a grid laid out inside columns: where those of each of its children start and end, from its border box's
    /// top (`Pass::keep_grid_rows`).
    fn rows_of(&self, record: &BoxRecord) -> Option<&[RowArea]> {
        if !matches!(self.own_style(record.node).display, Display::Grid | Display::Flex) || record.child_count == 0 {
            return None;
        }
        let known = &self.ws.grid_rows;
        let own = known.get(known.partition_point(|rows| rows.children < record.children))?;
        (own.children == record.children && own.count == record.child_count).then(|| &self.ws.row_areas[own.start as usize..][..own.count as usize])
    }

    /// The rows of a grid laid out inside columns that no item is in, from the top, as `rows_of`.
    fn empty_rows_of(&self, record: &BoxRecord) -> &[RowArea] {
        if self.own_style(record.node).display != Display::Grid || record.child_count == 0 {
            return &[];
        }
        let known = &self.ws.grid_rows;
        match known.get(known.partition_point(|rows| rows.children < record.children)) {
            Some(own) if own.children == record.children && own.count == record.child_count => {
                &self.ws.row_areas[(own.start + own.count) as usize..][..own.empty as usize]
            }
            _ => &[],
        }
    }

    /// The rows of a grid that no item is in after its last piece so far and above `until`, a piece each, cut as an empty
    /// block, so that what a break moved moves them with it, and with them the rows below and the grid's end (Edge 159 and
    /// Chromium 152, probed: a grid of four rows 40 high in columns 100 high, its second item 70 high, ends 20 into the
    /// third). `origin`: its border box's top in the single column. Whether there are any.
    fn push_empty_rows(&self, record: &BoxRecord, origin: f64, until: f64, items: &mut Vec<ColumnItem>) -> Result<bool, FlexError> {
        let Some(from) = items.last().map(|item| item.bottom() - origin) else {
            return Ok(false);
        };
        let rows = self.empty_rows_of(record);
        let rows = &rows[rows.partition_point(|row| row.top < from - 1e-6)..];
        let rows = &rows[..rows.partition_point(|row| row.top < until - 1e-6)];
        items.try_reserve(rows.len()).map_err(|_| FlexError::AllocationFailed)?;
        items.extend(rows.iter().map(|row| ColumnItem { top: origin + row.top, height: row.bottom - row.top, ..rest_piece() }));
        Ok(!rows.is_empty())
    }

    /// `plan_parallel` for a grid whose rows are known: its items by the rows they start in, a set of those whose rows, or
    /// what overflows them, overlap. Its marks are in `found`; where the order they are visited in starts there, when it
    /// is not theirs (an item in an earlier row than one before it: the boxes out of flow first). None when it has no known
    /// rows.
    fn plan_grid(&self, record: &BoxRecord, absolutes: bool, found: &mut Parallels) -> Result<Option<Option<u32>>, FlexError> {
        let Some(rows) = self.rows_of(record) else {
            return Ok(None);
        };
        let children = &self.ws.record_children[record.children as usize..][..record.child_count as usize];
        let laid = |index: usize| &self.ws.records[children[index] as usize];
        let item = |index: usize| !(absolutes && self.laid_absolute(laid(index)) || self.placeholder(laid(index)));
        if (0..rows.len()).any(|index| item(index) && rows[index].top.is_nan()) {
            return Ok(None);
        }
        let mut last = f64::NEG_INFINITY;
        let ordered = (0..rows.len()).filter(|&index| item(index)).all(|index| std::mem::replace(&mut last, rows[index].top) <= rows[index].top + 1e-6);
        let from = found.orders.len();
        if !ordered {
            found.orders.try_reserve(rows.len()).map_err(|_| FlexError::AllocationFailed)?;
            found.orders.extend((0..rows.len()).filter(|&index| !item(index)).map(|index| index as u32));
            let own = found.orders.len();
            found.orders.extend((0..rows.len()).filter(|&index| item(index)).map(|index| index as u32));
            found.orders[own..].sort_by(|&a, &b| rows[a as usize].top.total_cmp(&rows[b as usize].top));
        }
        found.marks.try_reserve(rows.len()).map_err(|_| FlexError::AllocationFailed)?;
        // The end of the lowest row so far, or of what overflows it; and the set being planned: its first item's mark, and
        // whether that item starts at its row's top.
        let mut lowest = f64::NEG_INFINITY;
        let mut set: Option<(usize, bool)> = None;
        let room = |marks: &mut Vec<u8>, set: Option<(usize, bool)>| {
            if let Some((mark, false)) = set {
                marks[mark] |= ROOM_ABOVE;
            }
        };
        for at in 0..rows.len() {
            let index = if ordered { at } else { found.orders[from + at] as usize };
            if !item(index) {
                found.marks.push(0);
                continue;
            }
            let (own, row) = (laid(index), rows[index]);
            let top = own.y - self.relative_shift(own.node).1;
            let mut mark = FLOW_STARTS;
            if set.is_none() || row.top >= lowest - 1e-6 {
                room(&mut found.marks, set);
                set = Some((found.marks.len(), top <= row.top + 1e-6));
                mark |= SET_STARTS;
            }
            lowest = lowest.max(row.bottom).max(top + own.height);
            found.marks.push(mark);
        }
        room(&mut found.marks, set);
        Ok(Some((!ordered).then_some(from as u32)))
    }

    /// The pieces of an empty box the columns break, its top at `top`, with `flags` on the first and `after` on the last: its
    /// block-end border and padding are never cut, nor are those at its start; with no height between them the two go on
    /// together, but when they are higher than a column (`bound`), which they start all the same (Chromium 152, probed: 70 down
    /// columns 100 high, 30 and 30 are at the second's top, 20 and 90 at the second's and the third's). A table cell's come
    /// before what its row makes it higher by. Ones that no column holds are cut, and a `clone` box repeats its own: one piece.
    fn empty_pieces(&self, laid: &BoxRecord, top: f64, (flags, after): (u32, u32), bound: Option<f64>, items: &mut Vec<ColumnItem>) -> Result<(), FlexError> {
        let (head, tail) = (self.head_of(laid), self.tail_of(laid));
        let content = (laid.height - head - tail).max(0.0);
        let fits = |height: f64| bound.is_none_or(|bound| height <= bound + 1e-9);
        let cell = content > 1e-6 && tail > 0.0 && self.own_style(laid.node).display == Display::TableCell;
        let float = flags & IN_FLOAT;
        // (One of no height stays where the column ends.)
        let piece = ColumnItem { top, height: laid.height, margin_after: laid.margins.bottom, flags: flags | after, sliceable: laid.height > 0.0, head, ..rest_piece() };
        items.try_reserve(2).map_err(|_| FlexError::AllocationFailed)?;
        if head + tail <= 0.0 || self.clones_edges(laid.node) && (content > 1e-6 || !fits(laid.height)) {
            items.push(piece);
            return Ok(());
        }
        // Both edges in one piece, or the block-start ones with what is between them: the first piece's height, and the flags
        // of the one after it.
        let together = (content <= 1e-6 || cell) && (fits(head + tail) || head <= 0.0 || tail <= 0.0);
        let (first, second) = if together {
            (head + tail, 0)
        } else if content <= 1e-6 {
            (head, multicol_flags::AVOID_BREAK_BEFORE | UNDER_EDGES)
        } else {
            (head + content, 0)
        };
        let sliceable = !((together || content <= 1e-6) && fits(first));
        let rest = laid.height - first;
        if rest <= 1e-6 {
            items.push(ColumnItem { flags: piece.flags | EMPTY, sliceable, ..piece });
            return Ok(());
        }
        items.push(ColumnItem { height: first, margin_after: 0.0, flags: flags | EMPTY, sliceable, ..piece });
        let last = ColumnItem { top: top + first, height: rest, flags: after | second | float | EMPTY, head: 0.0, ..piece };
        items.push(ColumnItem { sliceable: together || !fits(rest), tail: !together, ..last });
        Ok(())
    }

    /// How far down a table row its cells go, those that span rows past its end.
    fn cells_end(&self, row: &BoxRecord) -> f64 {
        let cells = &self.ws.record_children[row.children as usize..(row.children + row.child_count) as usize];
        let ends = cells.iter().filter(|&&cell| cell != NONE).map(|&cell| &self.ws.records[cell as usize]);
        ends.filter(|cell| self.own_style(cell.node).display == Display::TableCell).map(|cell| cell.y + cell.height).fold(0.0, f64::max)
    }

    /// Whether a box is a block of no height that its margins may go through, so are those in it.
    fn is_hollow(&self, record: &BoxRecord) -> bool {
        let style = self.own_style(record.node);
        record.height <= 0.0
            && style.display == Display::Block
            && !style.inline
            && !independent_context(style)
            && !self.source.is_replaced(self.source_of(record.node))
            && record.child_count == 0
    }

    /// Whether a box is a table's column or column group.
    fn is_column(&self, record: &BoxRecord) -> bool {
        matches!(self.own_style(record.node).display, Display::TableColumn | Display::TableColumnGroup)
    }

    /// Whether a box is a table, a row group, a row or a cell.
    fn is_table_part(&self, record: &BoxRecord) -> bool {
        matches!(
            self.own_style(record.node).display,
            Display::Table | Display::TableRowGroup | Display::TableHeaderGroup | Display::TableFooterGroup | Display::TableRow | Display::TableCell
        )
    }

    /// Whether a box is a cell that spans rows, laid out past the end of the one it is in.
    fn is_spanning(&self, boxes: &[ColumnBox], cell: &ColumnBox) -> bool {
        boxes.get(cell.parent as usize).is_some_and(|row| {
            let (own, row) = (&self.ws.records[cell.record as usize], &self.ws.records[row.record as usize]);
            own.y + own.height > row.height + 1e-6
                && self.own_style(own.node).display == Display::TableCell
                && self.own_style(row.node).display == Display::TableRow
        })
    }

    /// Makes the boxes stretched over a row of cells or of grid items that breaks made higher as high as the row: they end
    /// with it, in its last column (Chromium 152, probed; WPT css-break `table/table-cell-expansion-004`,
    /// `grid/grid-item-fragmentation-022`). `shifts`: what the pieces are about to be moved by (`shift_pieces`).
    fn stretch_in_rows(&self, boxes: &mut [ColumnBox], items: &mut [ColumnItem], placement: &mut [(u32, u32)], shifts: &[f64]) {
        for laid_box in boxes.iter_mut().filter(|laid_box| laid_box.row != NONE && laid_box.last > laid_box.first) {
            let (first, last, row) = (laid_box.first as usize, laid_box.last as usize - 1, laid_box.row as usize);
            if shifts[row] <= shifts[last] + 1e-6 {
                continue;
            }
            if laid_box.split || laid_box.lines != NONE || items[first].flags & EMPTY != 0 {
                laid_box.last = laid_box.row + 1;
            } else if first == last && items[first].sliceable {
                let grown = shifts[row] - shifts[first];
                items[first].height += grown;
                laid_box.height += grown;
                placement[first].1 = placement[row].1;
            }
        }
    }

    /// Whether an item of a row flex container is stretched to its line's height.
    fn stretched_in_line(&self, parent: &BoxRecord, laid: &BoxRecord) -> bool {
        let (holder, style) = (self.own_style(parent.node), self.own_style(laid.node));
        holder.display == Display::Flex
            && holder.direction != FlexDirection::Column
            && holder.direction != FlexDirection::ColumnReverse
            && style.height == Length::Auto
            && alignment(holder, style).stretches()
            && !matches!(style.margin.top, Length::Auto)
            && !matches!(style.margin.bottom, Length::Auto)
    }

    /// Whether a box ends with the row of cells or of grid items it is in, whatever is in the row: a cell that spans no row
    /// after it, a grid item stretched over its area.
    fn ends_with_row(&self, parent: &BoxRecord, laid: &BoxRecord) -> bool {
        let (holder, style) = (self.own_style(parent.node), self.own_style(laid.node));
        match holder.display {
            Display::TableRow => style.display == Display::TableCell,
            Display::Grid => {
                style.height == Length::Auto
                    && alignment(holder, style).stretches()
                    && !style.position.out_of_flow()
                    && !matches!(style.margin.top, Length::Auto)
                    && !matches!(style.margin.bottom, Length::Auto)
                    // (A subgrid in the rows ends with the last of them, which the breaks moved as the grid's: Edge 159, probed;
                    // WPT css-gaps `subgrid-gap-decorations-fragmentation-005`.)
                    && self.subgrid_axes(laid.node) & 2 == 0
            }
            Display::Flex => self.stretched_in_line(parent, laid),
            _ => false,
        }
    }

    /// The parts of `span` (as `spans` of `place_pieces`: a row of columns, its first and last column, its last piece) between
    /// which a break is between two rows of a row group, or of the table a column is of: each ends with its last row, not with
    /// its column. A cell that spans rows goes on past it alone (Chromium 152, probed).
    fn between_rows(&self, boxes: &[ColumnBox], index: usize, span: (u32, u32, u32, u32), placement: &[(u32, u32)], parts: &mut Vec<(u32, u32, u32, u32)>) {
        let (row, start, end, piece) = span;
        let display = |part: &ColumnBox| self.own_style(self.ws.records[part.record as usize].node).display;
        let group = |part: &ColumnBox| matches!(display(part), Display::TableRowGroup | Display::TableHeaderGroup | Display::TableFooterGroup);
        // The rows' box: the group, or the column's table.
        let mut own = index;
        while matches!(display(&boxes[own]), Display::TableColumn | Display::TableColumnGroup) && boxes[own].parent != NONE {
            own = boxes[own].parent as usize;
        }
        if end > start && piece != NONE && (own != index || group(&boxes[own])) {
            let mut from = start;
            // The last row before: the last column it is in, and its last piece.
            let mut before: Option<(u32, u32)> = None;
            let mut child = own + 1;
            while child < (boxes[own].end as usize).min(boxes.len()) {
                let part = &boxes[child];
                // (A table's groups are gone into; a row group alone has none.)
                if own != index && part.split && group(part) {
                    child += 1;
                    continue;
                }
                let next = (part.end as usize).max(child + 1);
                if part.last > part.first && matches!(display(part), Display::TableRow) {
                    let (first, last) = (placement[part.first as usize].0, placement[part.last as usize - 1].1);
                    if let Some((column, item)) = before
                        && first > column
                        && (from..end).contains(&column)
                    {
                        parts.push((row, from, column, item));
                        from = first;
                    }
                    before = Some((last, part.last - 1));
                }
                child = next;
            }
            parts.push((row, from, end, piece));
        } else {
            parts.push(span);
        }
    }

    /// Whether a table's column holds nothing, a column group nothing but such columns.
    fn plain_columns(&self, record: &BoxRecord) -> bool {
        let held = &self.ws.record_children[record.children as usize..(record.children + record.child_count) as usize];
        held.is_empty()
            || self.own_style(record.node).display == Display::TableColumnGroup
                && held.iter().all(|&column| {
                    column != NONE && {
                        let column = &self.ws.records[column as usize];
                        column.child_count == 0 && self.own_style(column.node).display == Display::TableColumn
                    }
                })
    }

    /// Gives each table's columns the pieces of its rows, along which they are: a fragment in each of the columns the rows
    /// are in, from the first row's top to the last one's end.
    fn columns_along(&self, boxes: &mut [ColumnBox]) {
        let mut at = 0;
        while at < boxes.len() {
            let own = boxes[at];
            let next = (own.end as usize).max(at + 1).min(boxes.len());
            if own.last > own.first || own.parent == NONE || own.spanner || !self.is_column(&self.ws.records[own.record as usize]) {
                at += 1;
                continue;
            }
            // The rows of its table: its parts but its captions, all together.
            let table = own.parent as usize;
            let (mut first, mut last, mut part) = (NONE, 0, table + 1);
            while part < (boxes[table].end as usize).min(boxes.len()) {
                let laid = &boxes[part];
                let display = self.own_style(self.ws.records[laid.record as usize].node).display;
                if laid.last > laid.first && !matches!(display, Display::TableCaption | Display::TableColumn | Display::TableColumnGroup) {
                    (first, last) = (first.min(laid.first), last.max(laid.last));
                }
                part = (laid.end as usize).max(part + 1);
            }
            // (Its columns come before its rows or among them: the others are met here once.)
            let mut part = at;
            while part < (boxes[table].end as usize).min(boxes.len()) {
                let end = (boxes[part].end as usize).max(part + 1).min(boxes.len());
                if self.is_column(&self.ws.records[boxes[part].record as usize]) && last > first {
                    boxes[part..end].iter_mut().for_each(|column| (column.first, column.last) = (first, last));
                }
                part = end;
            }
            at = if last > first { at + 1 } else { next };
        }
    }

    /// Whether a float's margin box is alone in its band of the block direction among `siblings` (records of its
    /// parent; itself, `NONE` and absolute boxes skipped): no line box and no block beside it was laid out against it,
    /// so the columns may move it as they move a block (CSS Fragmentation 3 §2: a float is broken and pushed as any
    /// box; Blink's `BlockLayoutAlgorithm::HandleFloat` lays it out in the fragmentainer it starts in). One with content
    /// beside it stays where the single column put it, as before. `budget` bounds the siblings read, over all the
    /// floats of one parent: past it, floats stay put.
    fn float_stands_alone(&self, float: u32, siblings: impl Iterator<Item = u32>, budget: &mut usize) -> bool {
        let own = &self.ws.records[float as usize];
        let (top, bottom) = (own.y - own.margins.top, own.y + own.height + own.margins.bottom);
        for sibling in siblings {
            if sibling == float || sibling == NONE {
                continue;
            }
            let Some(left) = budget.checked_sub(1) else {
                return false;
            };
            *budget = left;
            let other = &self.ws.records[sibling as usize];
            if other.flags & PENDING != 0 {
                return false;
            }
            if self.laid_absolute(other) {
                continue;
            }
            let (start, end) = (other.y, other.y + other.height);
            // (An empty box inside the band is beside it too: its piece would come before the float's end.)
            if start < bottom && end > top || start == end && start > top && start < bottom {
                return false;
            }
        }
        true
    }

    /// How far a relatively positioned box was moved in the single column (`Pass::place`, CSS 2 §9.4.3), when no
    /// percentage is in its offset: the columns break it where it would be without it and move its fragments by it
    /// (`span_shift`, `place_pieces`), as Blink applies relative offsets after fragmentation (WPT css-break
    /// `out-of-flow-in-multicolumn-042`: a relative box 200 high moved 50 down is in two columns 100 high, not three).
    /// Nothing for any other box or an offset with a percentage (moved with the single column, as before).
    fn relative_shift(&self, node: u32) -> (f64, f64) {
        if node & VARIANT != 0 {
            return (0.0, 0.0);
        }
        let style = self.own_style(node);
        if style.position != Position::Relative {
            return (0.0, 0.0);
        }
        // The one `Pass::place` uses: the start's, else the end's.
        let used = |start: Length, end: Length| match (start, end) {
            (Length::Points(start), _) => Some(start),
            (Length::Auto, Length::Points(end)) => Some(-end),
            (Length::Auto, Length::Auto) => Some(0.0),
            _ => None,
        };
        // (In the frame's terms, as the records are: across the page in vertical columns.)
        let inset = self.style(node).inset;
        match (used(inset.left, inset.right), used(inset.top, inset.bottom)) {
            (Some(x), Some(y)) => (x, y),
            _ => (0.0, 0.0),
        }
    }

    /// Whether the pass node `node`, a variant, is a table cell: an anonymous one (CSS 2.1 §17.2.1) or one laid out with
    /// its collapsed border (`table::cell_variant`), broken between the columns as a cell is; any other variant (a flex
    /// item's base size) stays whole.
    fn variant_cell(&self, node: u32) -> bool {
        self.own_style(node).display == Display::TableCell
    }

    /// Whether an in-flow child of a box (a float among them) goes on below the box's end: a box of no height around a
    /// float (WPT css-break `float-in-self-collapsing-block-000`) is broken with it (`fragmentation`).
    fn content_overflows(&self, record: &BoxRecord) -> bool {
        let children = record.children as usize..record.children as usize + record.child_count as usize;
        self.ws.record_children[children].iter().any(|&child| {
            child != NONE && {
                let child = &self.ws.records[child as usize];
                child.y + child.height > record.height + 1e-6 && self.in_flow(child.node) && !self.placeholder(child)
            }
        })
    }

    /// Whether a box below a box the columns split is an absolute (or fixed) box that box laid out, its containing
    /// block (not one an ancestor lays out, [`PENDING`]).
    fn laid_absolute(&self, record: &BoxRecord) -> bool {
        record.flags & PENDING == 0 && record.node & VARIANT == 0 && {
            let style = self.own_style(record.node);
            style.position.out_of_flow() && style.display != Display::None
        }
    }

    /// Whether a box below a box the columns split stands for a block-level absolute box an ancestor lays out
    /// ([`PENDING`], not on a line: [`STATIC_X`]): no piece of the content, it goes with the column its static position
    /// is in (`Pass::place_pieces`), where its containing block lays it out once the columns are shared out
    /// (`resolve_escaping`; WPT css-break `flexbox/flex-container-fragmentation-008`: a flex container 200 high whose
    /// absolute child's containing block is the root is broken in two columns, not kept whole).
    fn placeholder(&self, record: &BoxRecord) -> bool {
        record.flags & (PENDING | STATIC_X) == PENDING
    }

    /// Whether a box stands for an absolute child (`placeholder`) of the grid `parent` that an ancestor lays out.
    fn grid_placeholder(&self, record: &BoxRecord, parent: u32) -> bool {
        self.placeholder(record) && self.own_style(self.ws.records[parent as usize].node).display == Display::Grid
    }

    /// Whether a box stands for an absolute child (`placeholder`) of the flex container `parent` that an ancestor lays out.
    fn flex_placeholder(&self, record: &BoxRecord, parent: u32) -> bool {
        self.placeholder(record) && self.own_style(self.ws.records[parent as usize].node).display == Display::Flex
    }

    /// Whether the static position of the absolute box `child` in the flex container `parent`, `height` high, is at its end.
    fn static_at_end(&self, parent: u32, child: u32, height: f64) -> bool {
        let (parent, child) = (self.style(parent), self.style(child));
        let place = |size: f64| super::static_position(&parent, &child, false, height, size, Edges::default());
        place(0.0) - place(1.0) > 0.75
    }

    /// Whether a box on a block's lines stands for an inline absolute box an ancestor lays out ([`PENDING`] on a line:
    /// [`STATIC_X`]): no piece of the content, it moves with the line its static position is on (`Pass::place_lines`).
    fn inline_placeholder(&self, record: &BoxRecord) -> bool {
        record.flags & (PENDING | STATIC_X) == PENDING | STATIC_X && record.node & VARIANT == 0
    }

    /// Whether a box in a block's run moves with the line its top is on when the columns break the block between its
    /// lines (`Pass::place_lines`), not looked into: an atomic inline, an absolute box laid out in the run (its
    /// containing block an inline box of it), an inline absolute box an ancestor lays out (`inline_placeholder`).
    /// Chromium 152 breaks the lines around them (WPT css-anchor-position `anchor-position-inline-004`: a block of two
    /// lines in an inline box, with absolute boxes, its first line left at the end of a column).
    fn moves_with_line(&self, record: &BoxRecord) -> bool {
        self.inline_placeholder(record)
            || record.flags & PENDING == 0
                && record.node & VARIANT == 0
                && (self.laid_absolute(record) || matches!(self.inline_kind(record.node), super::inline_run::InlineKind::Atomic))
    }

    /// Whether an inline box in a block's run holds boxes that move with their lines (`moves_with_line`), or inline
    /// boxes that may: `Pass::place_lines` places its children again.
    fn holds_line_movers(&self, record: &BoxRecord) -> bool {
        record.child_count > 0
            && record.node & VARIANT == 0
            && matches!(self.inline_kind(record.node), super::inline_run::InlineKind::Box)
            && self.ws.record_children[record.children as usize..][..record.child_count as usize].iter().any(|&child| {
                let child = &self.ws.records[child as usize];
                child.child_count > 0 || self.moves_with_line(child)
            })
    }

    /// A box not rendered (`display: none`): no piece, nothing drawn.
    fn not_rendered(&self, record: &BoxRecord) -> bool {
        self.own_style(record.node).display == Display::None
    }

    /// The line boxes kept of a block's run that is all it holds (`Pass::keep_lines`), by its record: their set's
    /// index, none when its run took no line.
    fn line_set_of(&self, record: &BoxRecord) -> Option<u32> {
        let at = self.ws.line_sets.partition_point(|set| set.children < record.children);
        self.ws.line_sets.get(at).filter(|set| set.children == record.children && set.count >= 1).map(|_| at as u32)
    }

    /// The line boxes a block whose content is one run kept inside columns (`keep_lines`; at least two, or one in a
    /// block taller than it, whose own height Blink breaks: WPT css-multicol `multicol-span-all-children-height-001`; or one
    /// that the columns trim),
    /// when its run holds only text, inline boxes and boxes that move with their lines (`moves_with_line`: atomic
    /// inlines, absolute boxes; a float would stay where the single column put it).
    fn lines_of(&self, record: &BoxRecord) -> Option<u32> {
        let at = self.line_set_of(record)?;
        let set = self.ws.line_sets[at as usize];
        if set.count == 1
            && (!self.trims_columns || self.floating(record.node))
            && let Some(&[top, height, _]) = self.ws.line_boxes.get(set.start as usize)
            && record.height - self.tail_of(record) <= top + height + 1e-9
        {
            return None;
        }
        // Every box below: a text run or an inline box (`InlineKind::Text`, `InlineKind::Box`), or a box that moves with
        // its line (`place_lines`; not looked into).
        let mut stack: Vec<u32> = Vec::new();
        stack.try_reserve(record.child_count as usize).ok()?;
        let range = record.children as usize..record.children as usize + record.child_count as usize;
        stack.extend_from_slice(&self.ws.record_children[range]);
        let mut seen = 0usize;
        while let Some(child) = stack.pop() {
            seen += 1;
            if seen > self.ws.records.len() {
                return None;
            }
            let child = &self.ws.records[child as usize];
            if self.moves_with_line(child) {
                continue;
            }
            if child.flags & PENDING != 0
                || child.node & VARIANT != 0
                || !matches!(
                    self.inline_kind(child.node),
                    super::inline_run::InlineKind::Text | super::inline_run::InlineKind::Box | super::inline_run::InlineKind::First
                )
            {
                return None;
            }
            let range = child.children as usize..child.children as usize + child.child_count as usize;
            stack.try_reserve(range.len()).ok()?;
            stack.extend_from_slice(&self.ws.record_children[range]);
        }
        Some(at)
    }

    /// The breaks to avoid a box kept whole carries from its first and last in-flow descendants, as their container
    /// carries them (CSS Fragmentation 3 §3.1; WPT css-break `break-between-avoid-009`: a block with `break-before:
    /// avoid` first in a box with `break-inside: avoid`): none from inside a scroll container. With `forced`, their forced
    /// breaks too, whatever its overflow, but not from columns of its own: those of a box with no height, which has no break
    /// inside it, and of a grid's or a flex line's item (Edge 159, probed; WPT css-break
    /// `grid/grid-item-fragmentation-045`: `break-after: column` on the empty child of an empty block; not a block's child
    /// kept whole, `monolithic-content-with-forced-break-001`).
    fn carried_breaks(&self, record: &BoxRecord, forced: bool) -> u32 {
        use multicol_flags::{AVOID_BREAK_AFTER, AVOID_BREAK_BEFORE, BREAK_AFTER, BREAK_BEFORE};
        let mut carried = 0;
        for (bit, last) in [(AVOID_BREAK_BEFORE, false), (AVOID_BREAK_AFTER, true), (BREAK_BEFORE, false), (BREAK_AFTER, true)] {
            let force = matches!(bit, BREAK_BEFORE | BREAK_AFTER);
            if force && !forced {
                continue;
            }
            let mut at = *record;
            for _ in 0..MAX_CARRIED_DEPTH {
                let within = if force { self.multicol_of(at.node).is_some() } else { !matches!(self.style(at.node).overflow_y(), Overflow::Visible | Overflow::Clip) };
                if at.node & VARIANT != 0 || within {
                    break;
                }
                let children = &self.ws.record_children[at.children as usize..(at.children + at.child_count) as usize];
                let in_flow = |&&child: &&u32| {
                    let laid = &self.ws.records[child as usize];
                    laid.flags & PENDING == 0 && laid.node & VARIANT == 0 && self.in_flow(laid.node) && !self.floating(laid.node)
                };
                let child = if last { children.iter().rev().find(in_flow) } else { children.iter().find(in_flow) };
                let Some(&child) = child else {
                    break;
                };
                at = self.ws.records[child as usize];
                carried |= self.break_flags(at.node) & bit;
            }
        }
        carried
    }

    /// A box's block-start border and padding: what its first fragment starts with.
    fn head_of(&self, record: &BoxRecord) -> f64 {
        (self.style(record.node).border.top + record.padding.top).max(0.0)
    }

    /// Whether each fragment of a box repeats its border and padding (`box-decoration-break: clone`).
    fn clones_edges(&self, node: u32) -> bool {
        self.source.multicol(self.source_of(node)).map_or(0, |own| own.flags) & multicol_flags::DECORATION_CLONE != 0
    }

    /// Whether a column may end between a box's block-start edges and what it starts with: a grid container's first row, a
    /// column flex container's first item.
    fn parts_edges(&self, node: u32) -> bool {
        let style = self.own_style(node);
        style.display == Display::Grid || style.display == Display::Flex && matches!(style.direction, FlexDirection::Column | FlexDirection::ColumnReverse)
    }

    /// The block-start border and padding of a box when they are a piece of their own, its first row or item broken before
    /// like the others: a grid container's, a column may end in them too, and those of a column flex container, kept whole
    /// (Chromium 152, probed: 20 of padding 85 down a column 100 high end 5 into the next for a grid, which starts there for
    /// a flex container; 70 down, both start in the first column and have an item 50 high in the second). Not those that
    /// each fragment repeats.
    fn head_apart(&self, record: &BoxRecord) -> Option<ColumnItem> {
        let height = self.head_of(record);
        let sliceable = self.own_style(record.node).display == Display::Grid;
        (height > 0.0 && self.parts_edges(record.node) && !self.clones_edges(record.node)).then(|| ColumnItem { height, sliceable, head: if sliceable { 0.0 } else { height }, ..rest_piece() })
    }

    /// Whether a box's block size is its own and not its content's, so that it does not grow when its content moves on
    /// in the columns (`end_piece`): a definite height, or a maximum height it reaches, as Blink clamps the block size
    /// its fragments consume (Chromium 152, probed: a block `max-height: 200px` whose
    /// children are 50 and 150 high, in columns 100 high, the second pushed to the next column, ends 100 into it; WPT
    /// css-break `flexbox/single-line-column-flex-fragmentation-026`). Not yet a maximum it does not reach, which its
    /// growth reaches all the same (one 220 high there ends 120 into it).
    /// `Some(true)` for a definite height (consumed whole), `Some(false)` for a maximum (`OWN_HEIGHT_MOST`).
    /// None for a table and its parts: their heights are least ones, which their content grows past, whatever their maximum
    /// (Chromium 152, probed: a cell `height: 180px` whose second child of 80 a break takes to the next column ends 80 into
    /// it, one of 240 px 40 into the third; a row of 90 with 150 in it ends where that ends).
    fn holds_height(&self, record: &BoxRecord) -> Option<bool> {
        let style = &*self.style(record.node);
        match style.max_height {
            _ if self.is_table_part(record) => None,
            _ if matches!(style.height, Length::Points(_)) => Some(true),
            Length::Points(most) => {
                let edges = match style.box_sizing {
                    BoxSizing::ContentBox => style.border.vertical() + record.padding.vertical(),
                    BoxSizing::BorderBox => 0.0,
                };
                (record.height >= most + edges - 1e-6).then_some(false)
            }
            _ => None,
        }
    }

    /// A box's block-end border and padding (step 2c): what its last fragment ends with.
    fn tail_of(&self, record: &BoxRecord) -> f64 {
        (self.style(record.node).border.bottom + record.padding.bottom).max(0.0)
    }

    /// What breaks inside `box-decoration-break: clone` boxes cost (CSS Fragmentation 3 §5.4, as Blink 158 lays out
    /// a fragment of one): every fragment of such a box starts with its block-start border and padding and ends with
    /// its block-end ones, so a break before a piece inside it moves the next column's content down by the first
    /// (`ColumnItem::clone_head`) and ends the piece's column the second earlier (`ColumnItem::clone_tail`; not its
    /// own last piece, its real block-end border and padding). A box cut anywhere (an empty block with a height) has
    /// them around each cut. Slice boxes, the initial value, cost nothing: their pieces keep zeros.
    fn clone_costs(&self, boxes: &[ColumnBox], items: &mut [ColumnItem]) {
        for laid_box in boxes {
            if !self.clone_breaks(laid_box, items) {
                continue;
            }
            let record = &self.ws.records[laid_box.record as usize];
            let pieces = laid_box.first as usize..(laid_box.last as usize).min(items.len());
            let broken = laid_box.split || laid_box.lines != NONE;
            let (head, tail) = (self.head_of(record), self.tail_of(record));
            let last = pieces.end - 1;
            // What of a border box's height is past its content counts them in every fragment (Chromium 152, probed: one 130
            // high in columns 100 high goes 30 into the second, its content box as high, 100, goes 60 into it).
            let border_box = self.own_style(record.node).box_sizing == BoxSizing::BorderBox;
            for (index, item) in items[pieces.clone()].iter_mut().enumerate() {
                if border_box && (!broken || item.flags & OWN_HEIGHT != 0 && item.line == laid_box.first) {
                    continue;
                }
                item.clone_head += head;
                // (Its own block-end border and padding, a piece of their own after its content, end it once.)
                if broken && tail > 0.0 && pieces.start + index == last {
                    item.clone_end = tail;
                } else {
                    item.clone_tail += tail;
                    if !broken {
                        item.clone_end = tail;
                    }
                }
            }
        }
    }

    /// Whether `laid_box` is a `box-decoration-break: clone` box that breaks costs (`Pass::clone_costs`): one split
    /// between its pieces, or cut anywhere.
    fn clone_breaks(&self, laid_box: &ColumnBox, items: &[ColumnItem]) -> bool {
        let record = &self.ws.records[laid_box.record as usize];
        if laid_box.spanner
            || record.node & VARIANT != 0
            || self.source.multicol(self.source_of(record.node)).map_or(0, |own| own.flags) & multicol_flags::DECORATION_CLONE == 0
        {
            return false;
        }
        let pieces = laid_box.first as usize..(laid_box.last as usize).min(items.len());
        let broken = laid_box.split || laid_box.lines != NONE;
        pieces.len() >= usize::from(broken) + 1 && (broken || items[pieces.start].sliceable)
    }

    /// What `text-box-trim` takes at the columns' ends (CSS Inline 3 §5.1, CSS Fragmentation 3 §5.4), less than nothing among
    /// the costs of a break (`clone_costs`): in a multi-column container that trims (`node`, its own trims, and those its first
    /// and last lines have) and in a `clone` box that does, over the first line of each column, and under the last line of one
    /// when it does not fit there whole (Chromium 152, probed; WPT css-inline `text-box-trim-multicol-001` to `-014`: the
    /// second of two lines 60 high ends a column 130 high as it is, the third is trimmed in one 150 high). The trim a slice
    /// box says is at its own ends only, whatever the box around it says of that side. A line that its block trims, its
    /// first or its last one, is as high as what is left of it. A line right after one of the `spanners` is whole at its start,
    /// and the last one of all at its end when a spanner comes after it (Chromium 152, probed; `-013`). Nothing on a page where
    /// no box in columns trims.
    #[allow(clippy::too_many_arguments)]
    fn trim_costs(
        &self,
        (node, [own, ends]): (u32, [u8; 2]),
        content_top: f64,
        boxes: &[ColumnBox],
        runs: &[RunPiece],
        spanners: &[(u32, u32)],
        items: &mut [ColumnItem],
    ) {
        let record = |laid_box: &ColumnBox| &self.ws.records[laid_box.record as usize];
        let says = |laid_box: &ColumnBox| if laid_box.inline || laid_box.spanner { 0 } else { self.style(record(laid_box).node).text_box & text_box::BOTH };
        if own | ends == 0 && !boxes.iter().any(|laid_box| says(laid_box) != 0) {
            return;
        }
        // Whose trims the lines of each box have at the columns' ends, over and under them: a box's, or the container's.
        const HOLDER: u32 = NONE - 1;
        const SIDES: [u8; 2] = [text_box::START, text_box::END];
        let holder = SIDES.map(|side| if own & side != 0 { HOLDER } else { NONE });
        let mut whose: Vec<[u32; 2]> = Vec::new();
        if whose.try_reserve_exact(boxes.len()).is_err() {
            return;
        }
        for (index, laid_box) in boxes.iter().enumerate() {
            let laid = record(laid_box);
            let mut given = match boxes.get(laid_box.parent as usize) {
                _ if laid_box.inline || laid_box.spanner || self.floating(laid.node) => [NONE; 2],
                None => holder,
                Some(parent) if matches!(self.own_style(record(parent).node).display, Display::Block | Display::FlowRoot) => whose[laid_box.parent as usize],
                Some(_) => [NONE; 2],
            };
            let (said, cloned) = (says(laid_box), self.clone_breaks(laid_box, items));
            for (side, room) in [self.head_of(laid), self.tail_of(laid)].into_iter().enumerate() {
                if said & SIDES[side] != 0 {
                    given[side] = if cloned { index as u32 } else { NONE };
                } else if cloned && room > 0.0 {
                    given[side] = NONE;
                }
            }
            whose.push(given);
        }
        let last_item = items.len();
        let after_spanner = |index: usize| spanners.binary_search_by_key(&(index as u32), |&(at, _)| at).is_ok();
        let mut trim = |parent: u32, node: u32, (base, count): (u32, u32), start: u32| {
            let lines = self.ws.line_boxes.get(start as usize..start as usize + count as usize).unwrap_or(&[]);
            let within = boxes.get(parent as usize);
            let ([over_of, under_of], pieces, top, end) = match within {
                Some(within) => {
                    let laid = record(within);
                    let end = within.y + within.height - self.tail_of(laid) - content_top;
                    (whose[parent as usize], within.first as usize..within.last as usize, within.y + self.head_of(laid) - content_top, Some(end))
                }
                None => (holder, 0..last_item, 0.0, None),
            };
            let origin = |whose: u32| match whose {
                NONE => None,
                HOLDER => Some(0..last_item),
                at => Some(boxes[at as usize].first as usize..boxes[at as usize].last as usize),
            };
            let (over_of, under_of) = (origin(over_of), origin(under_of));
            let mut strut = self.line_strut(node, base as usize == pieces.start, 1.0);
            for (line, &[line_top, height, baseline]) in lines.iter().enumerate() {
                if line == 1 && base as usize == pieces.start {
                    strut = self.line_strut(node, false, 1.0);
                }
                let index = base as usize + line;
                let (Some(strut), Some(item)) = (&strut, items.get_mut(index)) else {
                    return;
                };
                if baseline.is_nan() {
                    continue;
                }
                let [over, under] = self.line_trims(node, strut, [line_top, height, baseline]);
                let near = |a: f64, b: f64| (a - b).abs() < 1.0 / 32.0;
                // Its block's first line, trimmed already; else the first of a column in what trims there, when nothing of
                // the boxes that start with it is over it.
                let trimmed = index == pieces.start && over != 0.0 && near(top - item.top, over);
                let mut starts = trimmed || over_of.as_ref().is_some_and(|of| index > of.start && !after_spanner(index));
                let mut at = parent;
                while starts && !trimmed && let Some(around) = boxes.get(at as usize).filter(|around| around.first as usize == index) {
                    starts = self.head_of(record(around)) == 0.0;
                    at = around.parent;
                }
                let last = match end {
                    Some(end) => line + 1 == lines.len() && under != 0.0 && near(item.bottom() - under, end),
                    None => index + 1 == last_item && ends & text_box::END != 0 && !after_spanner(last_item),
                };
                let ends = !last && under_of.as_ref().is_some_and(|of| index + 1 < of.end);
                item.trim(if starts { over } else { 0.0 }, if ends { under } else { 0.0 });
                item.trimmed = trimmed;
                if last {
                    item.height -= under;
                }
            }
        };
        for (index, laid_box) in boxes.iter().enumerate().filter(|(_, laid_box)| laid_box.lines != NONE) {
            if let Some(set) = self.ws.line_sets.get(laid_box.lines as usize) {
                trim(index as u32, record(laid_box).node, (laid_box.first, set.count), set.start);
            }
        }
        for run in runs {
            let holds = boxes.get(run.parent as usize).map_or(node, |parent| record(parent).node);
            trim(run.parent, holds, (run.first, run.count), run.lines);
        }
    }

    /// What `text-box-trim` takes over and under a line of `node` (its top, height and baseline), whose font is `strut`.
    fn line_trims(&self, node: u32, strut: &crate::flex::Strut, [top, height, baseline]: [f64; 3]) -> [f64; 2] {
        let (over, under) = self.text_edges(node, strut);
        [baseline - over - top, top + height - baseline - under]
    }

    /// The same of each line of the run `node` just laid out, all it holds (`share_own_lines`).
    pub(super) fn run_trims(&self, node: u32) -> Vec<[f64; 2]> {
        let (Some(first), Some(others)) = (self.line_strut(node, true, 1.0), self.line_strut(node, false, 1.0)) else {
            return Vec::new();
        };
        let trims = |(line, &[top, height, _]): (usize, &[f64; 3])| match self.ws.run_baselines.get(line) {
            Some(&baseline) if !baseline.is_nan() => self.line_trims(node, if line == 0 { &first } else { &others }, [top, height, baseline]),
            _ => [0.0; 2],
        };
        self.ws.run_lines.iter().enumerate().map(trims).collect()
    }

    /// The block-start and block-end border and padding of the `clone` boxes around `laid_box`: where its fragments
    /// after its first start, below their row's top, and where those before its last end, above their row's bottom.
    /// Its first piece's costs less its own (none at all on a page without `clone`).
    fn clone_around(&self, boxes: &[ColumnBox], laid_box: &ColumnBox, items: &[ColumnItem]) -> (f64, f64) {
        let Some(item) = items.get(laid_box.first as usize).filter(|_| laid_box.last > laid_box.first) else {
            return (0.0, 0.0);
        };
        if item.clone_head == 0.0 && item.clone_tail == 0.0 && item.trims == [0.0; 2] {
            return (0.0, 0.0);
        }
        let (head, mut tail) = self.own_clone(laid_box, items);
        // (A table's repeated footer is in it: its first piece may be of the rows, which keep the room for that. Its header,
        // before them, keeps none.)
        if laid_box.repeated[0] == NONE && let Some(footer) = boxes.get(laid_box.repeated[1] as usize) && item.clone_tail > 0.0 {
            let style = self.own_style(self.ws.records[laid_box.record as usize].node);
            tail += footer.height + if style.table.collapse { 0.0 } else { style.table.spacing_y.max(0.0) };
        }
        ((item.clone_head + item.trims[0] - head).max(0.0), (item.clone_tail + item.trims[1] - tail).max(0.0))
    }

    /// What the repeated header and footer of a table cost (CSS Tables 3 §5.5, as Blink 158's `TableLayoutAlgorithm`
    /// repeats its first header group and its first footer group in each of its fragments when they avoid breaks
    /// inside them and are no higher than a quarter of the columns; WPT css-break `table/repeated-section/header`,
    /// `-footer`; Chromium 152, probed: one 26 high in columns 100 high is not repeated): each fragment of its grid
    /// after its first starts with its header and the row spacing below it, and each before its last ends with the
    /// spacing above its footer and the footer, which its grid's pieces between them keep as the borders of a `clone`
    /// box (`ColumnItem::clone_head`, `clone_tail`); its captions are around them. `bound`: the columns' height, known
    /// before they are shared out (none repeated without it). The footer's box is its first fragment's
    /// (`ColumnBox::repeated`).
    fn repeat_costs(&self, boxes: &mut [ColumnBox], items: &mut [ColumnItem], bound: Option<f64>) {
        let Some(quarter) = bound.map(|bound| bound / 4.0 + 1e-9) else {
            return;
        };
        for table in 0..boxes.len() {
            let laid_box = boxes[table];
            let style = self.own_style(self.ws.records[laid_box.record as usize].node);
            if laid_box.spanner || !laid_box.split || style.display != Display::Table {
                continue;
            }
            let spacing = if style.table.collapse { 0.0 } else { style.table.spacing_y.max(0.0) };
            // Its parts in the order the columns visit them (`visual_order`): its header and its footer, the pieces of
            // its grid between them (`start..end`).
            let (mut header, mut footer, mut start, mut end) = (None, None, NONE, NONE);
            let mut child = table + 1;
            while child < (laid_box.end as usize).min(boxes.len()) {
                let part = boxes[child];
                let display = self.own_style(self.ws.records[part.record as usize].node).display;
                let repeats = self.repeats(&part) && part.height <= quarter;
                if display == Display::TableCaption || part.last <= part.first || footer.is_some() {
                    // (A caption, a box of no piece, what follows the footer: no part of the grid between.)
                } else if display == Display::TableHeaderGroup && repeats && header.is_none() && start == NONE {
                    header = Some(child);
                } else if display == Display::TableFooterGroup && repeats {
                    footer = Some(child);
                } else {
                    start = start.min(part.first);
                    end = part.last;
                }
                child = (part.end as usize).max(child + 1);
            }
            let head = header.map_or(0.0, |header| boxes[header].height + spacing);
            let tail = footer.map_or(0.0, |footer| boxes[footer].height + spacing);
            if start == NONE || head <= 0.0 && tail <= 0.0 {
                continue;
            }
            // (Up to its footer: the joins of the sets of rows before it too.)
            let stop = (footer.map_or(end, |footer| boxes[footer].first) as usize).min(items.len());
            for item in &mut items[(start as usize).min(stop)..stop] {
                item.clone_head += head;
                item.clone_tail += tail;
            }
            if let Some(footer) = footer {
                boxes[footer].repeated = [header.map_or(start, |header| boxes[header].first), start];
                boxes[table].repeated[1] = footer as u32;
            }
            // Its header goes on with its first row, never alone at a column's end (Chromium 152, probed: a header 20
            // high 70 down columns 100 high, before a row 30 high, goes to the next column with it), and the grid's
            // block-start border, padding and spacing with it (WPT css-break `table/repeated-section/
            // header-after-break`: a header that does not fit below them takes them to the next column).
            if let Some(header) = header {
                if let Some(first) = items.get_mut(start as usize) {
                    first.flags |= multicol_flags::AVOID_BREAK_BEFORE;
                }
                let at = boxes[header].first as usize;
                let record = &self.ws.records[laid_box.record as usize];
                let floor = if at > laid_box.first as usize { items[at - 1].bottom() } else { f64::NEG_INFINITY };
                if let Some(piece) = items.get_mut(at) {
                    let above = (self.head_of(record) + spacing).min(piece.top - floor).max(0.0);
                    (piece.top, piece.height) = (piece.top - above, piece.height + above);
                }
            }
        }
    }

    /// A break is no nearer to a box's first content than the box's top: no column ends between the block-start border and
    /// padding of a split box, or its first child's top margin, and that child (Blink breaks before a first child as a last
    /// resort; Chromium 152, probed: in columns 100 high, 70 down the first, a box of 20 of padding around lines 20 high, or
    /// around a block 50 high kept whole, is in the second with them). Its first piece starts at its top and has them as its
    /// `head`. Not what a `clone` box's `clone_head` counts already, nor above a float, which leaves its box behind, nor
    /// across one of the `spanners`, nor above a piece kept whole that would then be higher than the columns (`bound`), which
    /// goes to the next one without them. (Not those of `head_apart`.)
    fn lead_costs(&self, content_top: f64, boxes: &[ColumnBox], spanners: &[(u32, u32)], items: &mut [ColumnItem], bound: Option<f64>) {
        let mut index = 0;
        while index < boxes.len() {
            let outer = &boxes[index];
            index += 1;
            let first = outer.first as usize;
            let node = |own: &ColumnBox| self.ws.records[own.record as usize].node;
            let leads = |own: &ColumnBox| (own.split || own.lines != NONE) && !own.inline && !own.spanner && own.last > own.first;
            if !leads(outer) || items.get(first).is_none_or(|item| item.flags & IN_FLOAT != 0 && !self.floating(node(outer))) {
                continue;
            }
            // (Nor above an item of a flex line that is below the line's top, which breaks there alone: `RowArea::line`.)
            let below = |own: &ColumnBox| {
                let record = &self.ws.records[own.record as usize];
                self.own_style(record.node).display == Display::Flex
                    && items[first].top > own.y - content_top + self.head_of(record) + 1e-6
                    && self.rows_of(record).is_some()
            };
            let starts = boxes[index - 1..outer.end as usize].iter().take_while(|own| own.first as usize == first);
            if starts.into_iter().any(|own| leads(own) && below(own)) {
                continue;
            }
            // (The boxes that start with it: right after it.)
            let mut cloned = if self.clone_breaks(outer, items) { self.head_of(&self.ws.records[outer.record as usize]) } else { 0.0 };
            while let Some(own) = boxes.get(index).filter(|own| own.first as usize == first && index < outer.end as usize) {
                if leads(own) && self.clone_breaks(own, items) {
                    cloned += self.head_of(&self.ws.records[own.record as usize]);
                }
                index += 1;
            }
            let item = &mut items[first];
            let lead = item.top - (outer.y - content_top + cloned);
            let whole = !item.sliceable && bound.is_some_and(|bound| item.height <= bound + 1e-9 && item.height + lead > bound + 1e-9);
            if lead > 1e-9 && !whole && spanners.binary_search_by_key(&outer.first, |&(at, _)| at).is_err() {
                // (A hair more than nothing: at the very end of a column too they go on with what they start.)
                (item.top, item.height, item.head, item.lead) = (item.top - lead, item.height + lead, item.head.max(1e-6) + lead, lead);
            }
        }
    }

    /// A table's grid box between its captions when no row is in it, before its bottom caption `child` (its record;
    /// the table `laid`, at `index` among the boxes): a piece cut anywhere, as an empty block's, as high as the table's
    /// height makes it (Blink 158 fragments the grid box; WPT css-break `table/specified-block-size-005`: a table 200
    /// high between captions 100 high, in columns 100 high, takes the second and the third). What it has looked at of
    /// the table's boxes and pieces is kept in `scan`, each looked at once (its parts' are final when its next child
    /// is visited; `repeat_costs` moves pieces only after).
    #[allow(clippy::too_many_arguments)]
    fn empty_grid(
        &self,
        laid: &BoxRecord,
        (index, child): (usize, u32),
        content_top: f64,
        boxes: &[ColumnBox],
        items: &mut Vec<ColumnItem>,
        scan: &mut GridScan,
    ) -> Result<(), FlexError> {
        let caption = &self.ws.records[child as usize];
        let style = self.own_style(caption.node);
        if style.display != Display::TableCaption || !style.table.caption_bottom || laid.child_count == 0 || scan.parts {
            return Ok(());
        }
        // (Its parts so far: captions only.)
        let caption_of = |part: &ColumnBox| self.own_style(self.ws.records[part.record as usize].node).display == Display::TableCaption;
        let from = (scan.boxes as usize).max(index + 1).min(boxes.len());
        #[cfg(test)]
        GRID_LOOKS.with(|looks| looks.set(looks.get() + boxes.len() - from));
        scan.parts = boxes[from..].iter().any(|part| part.last > part.first && !caption_of(part));
        scan.boxes = boxes.len() as u32;
        if scan.parts {
            return Ok(());
        }
        let top = boxes[index].y - content_top;
        let end = top + caption.y - caption.margins.top;
        let from = (scan.items as usize).max(boxes[index].first as usize).min(items.len());
        #[cfg(test)]
        GRID_LOOKS.with(|looks| looks.set(looks.get() + items.len() - from));
        let reached = items[from..].iter().map(ColumnItem::bottom).fold(scan.reached.max(top), f64::max);
        (scan.items, scan.reached) = (items.len() as u32, reached);
        if end > reached + 1e-9 {
            items.try_reserve(1).map_err(|_| FlexError::AllocationFailed)?;
            items.push(ColumnItem { sliceable: true, tail: false, ..ColumnItem::tail(reached, end - reached, 0.0, 0) });
        }
        Ok(())
    }

    /// Whether a table's header or footer group may be repeated in each of its fragments (`Pass::repeat_costs`): one
    /// piece, kept whole because it avoids breaks inside it.
    fn repeats(&self, part: &ColumnBox) -> bool {
        part.last == part.first + 1
            && self.break_flags(self.ws.records[part.record as usize].node) & multicol_flags::AVOID_BREAK_INSIDE != 0
    }

    /// The piece after which the first fragment of a table's grid ends in `column`, the column it starts in, where its
    /// repeated footer (`footer`, a part of the table at `table` among the boxes) follows with the row spacing above it:
    /// the last piece of its last row there when the break after it is between its rows (Chromium 152, probed: rows 30
    /// high in columns 100 high, the second pushed on, the footer 5 below the first). None, at the column's end, when the
    /// break is inside a row, which then goes on to the column's end (WPT css-break `table/repeated-section/
    /// forced-break-before-repeated-footer-001`). A run of blocks and cells directly in the table or a group is a row
    /// of its own, anonymous (CSS 2.1 §17.2.1).
    fn table_grid_end(&self, boxes: &[ColumnBox], (table, footer): (usize, usize), column: u32, placement: &[(u32, u32)]) -> Option<u32> {
        let grid = boxes[footer].repeated[1];
        let display = |part: &ColumnBox| self.own_style(self.ws.records[part.record as usize].node).display;
        let group = |part: &ColumnBox| {
            matches!(display(part), Display::TableRowGroup | Display::TableHeaderGroup | Display::TableFooterGroup) && part.end > part.first
        };
        // The last row with a piece in the column: its last piece, and whether it is a run of blocks or cells and in
        // which part.
        let mut last: Option<(u32, bool, usize)> = None;
        let mut child = table + 1;
        let mut within = NONE as usize;
        let ends = boxes[table].end as usize;
        while child < ends.min(boxes.len()) && child != footer {
            let part = &boxes[child];
            let next = (part.end as usize).max(child + 1);
            // (A group's rows, one level down: `within` is the group.)
            if within == NONE as usize && group(part) && next > child + 1 {
                within = child;
                child += 1;
                continue;
            }
            if within != NONE as usize && child >= boxes[within].end as usize {
                within = NONE as usize;
                continue;
            }
            if part.last > part.first
                && part.first >= grid
                && !matches!(display(part), Display::TableCaption | Display::TableColumn | Display::TableColumnGroup)
            {
                let anonymous = !matches!(display(part), Display::TableRow) && !group(part);
                let (first, last_piece) = (placement[part.first as usize].0, placement[part.last as usize - 1].1);
                if first > column {
                    // The first row after the column: the break is inside a run it goes on with.
                    return match last {
                        Some((_, true, owner)) if anonymous && owner == within => None,
                        found => found.map(|(piece, _, _)| piece),
                    };
                }
                if last_piece > column {
                    return None;
                }
                last = Some((part.last - 1, anonymous, within));
            }
            child = next;
        }
        last.map(|(piece, _, _)| piece)
    }

    /// `laid_box`'s own block-start and block-end border and padding when it is a `clone` box that breaks: what each
    /// of its fragments repeats.
    fn own_clone(&self, laid_box: &ColumnBox, items: &[ColumnItem]) -> (f64, f64) {
        if !self.clone_breaks(laid_box, items) {
            return (0.0, 0.0);
        }
        let record = &self.ws.records[laid_box.record as usize];
        (self.head_of(record), self.tail_of(record))
    }

    /// Keeps the line boxes the run just laid out (`Workspace::run_lines`, from `run_top` in the box being laid out)
    /// as a pending [`LineSet`], which the box's record completes: nothing when there is no room for them (the box
    /// then stays whole in columns).
    pub(super) fn keep_lines(&mut self, run_top: f64) {
        let ws = &mut *self.ws;
        let count = ws.run_lines.len();
        let start = ws.line_boxes.len();
        if start + count >= NONE as usize
            || ws.line_boxes.try_reserve(count).is_err()
            || ws.line_sets.try_reserve(1).is_err()
        {
            return;
        }
        for (line, &[top, height, _]) in ws.run_lines.iter().enumerate() {
            let baseline = ws.run_baselines.get(line).map_or(f64::NAN, |&baseline| run_top + baseline);
            ws.line_boxes.push([run_top + top, height, baseline]);
        }
        ws.line_sets.push(LineSet { children: NONE, start: start as u32, count: count as u32 });
    }

    /// Keeps the line boxes the run `first..end` of block `node` just laid out (its first inline-level child `lead`;
    /// `Workspace::run_lines`, from `run_top` in its border box; the block laid out from the pending runs. length `mark`)
    /// as a pending [`RunExtent`]: one laid out again replaces it. Nothing when there is no room (its children are then
    /// pieces of their own, as tall as their text).
    pub(super) fn keep_run(&mut self, (mark, node): (usize, u32), (first, end, lead): (usize, usize, u32), run_top: f64) {
        let ws = &mut *self.ws;
        while ws.pending_runs.len() > mark
            && ws.pending_runs.last().is_some_and(|run| run.children == node && run.first as usize >= first)
        {
            ws.pending_runs.pop();
        }
        let (count, start) = (ws.run_lines.len(), ws.line_boxes.len());
        let (Ok(first), Ok(end)) = (u32::try_from(first), u32::try_from(end)) else {
            return;
        };
        if count == 0
            || start + count >= NONE as usize
            || ws.line_boxes.try_reserve(count).is_err()
            || ws.pending_runs.try_reserve(1).is_err()
        {
            return;
        }
        for (line, &[top, height, _]) in ws.run_lines.iter().enumerate() {
            let baseline = ws.run_baselines.get(line).map_or(f64::NAN, |&baseline| run_top + baseline);
            ws.line_boxes.push([run_top + top, height.max(0.0), baseline]);
        }
        ws.pending_runs.push(RunExtent {
            children: node,
            first,
            end,
            start: start as u32,
            count: count as u32,
            lead,
            origin: run_top,
        });
    }

    /// Completes block `node`'s pending runs (from `mark`) with its record's `children`, and drops them from the
    /// pending ones with whatever a box that never completed its own left there. The completed list stays in the order
    /// of the records' children, which [`Self::run_at`] searches: a run that would break it is not kept.
    pub(super) fn complete_runs(&mut self, (mark, node): (usize, u32), children: u32) {
        let ws = &mut *self.ws;
        if mark >= ws.pending_runs.len() {
            return;
        }
        let ordered = ws.run_extents.last().is_none_or(|last| last.children < children);
        if ordered && children != NONE && ws.run_extents.try_reserve(ws.pending_runs.len() - mark).is_ok() {
            for run in &ws.pending_runs[mark..] {
                if run.children == node {
                    ws.run_extents.push(RunExtent { children, ..*run });
                }
            }
        }
        ws.pending_runs.truncate(mark);
    }

    /// Keeps the lines of the box whose record's children are `from` for its copy, whose are `to` (the last made), `dy`
    /// lower: a cell's content aligned in its row, an anonymous cell's in its row's own box.
    pub(super) fn copy_lines(&mut self, from: u32, to: u32, dy: f64) {
        let ws = &mut *self.ws;
        let lower = |lines: &mut Vec<[f64; 3]>, (start, count): (u32, u32)| {
            let at = lines.len();
            if at + count as usize >= NONE as usize || lines.try_reserve(count as usize).is_err() {
                return None;
            }
            for line in start as usize..start as usize + count as usize {
                let [top, height, baseline] = lines[line];
                lines.push([top + dy, height, baseline + dy]);
            }
            Some(at as u32)
        };
        let at = ws.line_sets.partition_point(|set| set.children < from);
        if let Some(&set) = ws.line_sets.get(at).filter(|set| set.children == from)
            && ws.line_sets.last().is_none_or(|last| last.children < to)
            && ws.line_sets.try_reserve(1).is_ok()
            && let Some(start) = lower(&mut ws.line_boxes, (set.start, set.count))
        {
            ws.line_sets.push(LineSet { children: to, start, ..set });
        }
        let first = ws.run_extents.partition_point(|run| run.children < from);
        let count = ws.run_extents[first..].iter().take_while(|run| run.children == from).count();
        if ws.run_extents.last().is_none_or(|last| last.children < to) && ws.run_extents.try_reserve(count).is_ok() {
            for index in first..first + count {
                let run = ws.run_extents[index];
                if let Some(start) = lower(&mut ws.line_boxes, (run.start, run.count)) {
                    ws.run_extents.push(RunExtent { children: to, start, origin: run.origin + dy, ..run });
                }
            }
        }
    }

    /// A table cell the columns cut whatever they do, higher than they are (`bound`), with its content at its top and not
    /// where its `vertical-align` puts it in its row (Chromium 152, probed; WPT css-break `table/table-cell-expansion-004`):
    /// the record made for it (`Workspace::top_cells`), else `child`.
    fn at_top(&self, child: u32, bound: Option<f64>) -> u32 {
        let cells = &self.ws.top_cells;
        match bound {
            Some(bound) if !cells.is_empty() && self.ws.records[child as usize].height > bound + 1e-9 => {
                let at = cells.partition_point(|&(cell, _)| cell < child);
                cells.get(at).filter(|&&(cell, _)| cell == child).map_or(child, |&(_, top)| top)
            }
            _ => child,
        }
    }

    /// The run of the block whose record's children are `children` that starts at its child `first`.
    fn run_at(&self, children: u32, first: u32) -> Option<RunExtent> {
        let runs = &self.ws.run_extents;
        let at = runs.partition_point(|run| (run.children, run.first) < (children, first));
        runs.get(at).copied().filter(|run| run.children == children && run.first == first)
    }

    /// Whether the records below `records` are all on the run's lines: no block in an inline box (a line of its own,
    /// which the columns may split or a spanner may be in), nothing still pending. An atomic inline's own content is
    /// not looked into. At most every record once.
    fn plain_run(&self, records: impl Iterator<Item = u32>) -> bool {
        let mut stack: Vec<u32> = Vec::new();
        for record in records {
            if stack.try_reserve(1).is_err() {
                return false;
            }
            stack.push(record);
        }
        let mut seen = 0usize;
        while let Some(record) = stack.pop() {
            seen += 1;
            if seen > self.ws.records.len() {
                return false;
            }
            let laid = &self.ws.records[record as usize];
            if laid.flags & PENDING != 0 || self.spanner(laid.node) {
                return false;
            }
            match self.inline_kind(laid.node) {
                super::inline_run::InlineKind::Block => return false,
                super::inline_run::InlineKind::Atomic => continue,
                _ => {}
            }
            let range = laid.children as usize..laid.children as usize + laid.child_count as usize;
            if stack.try_reserve(range.len()).is_err() {
                return false;
            }
            stack.extend_from_slice(&self.ws.record_children[range]);
        }
        true
    }

    /// The pieces of `run`, a run of the box `parent` whose border box is at `origin`, and a box for each of its
    /// children's `records` (in document order): a piece per line, from the content box's top (`content_top`), as
    /// Blink's anonymous block breaks between its lines (`orphans` and `widows` count them as one block's: their
    /// `group` is the run's first box's index, which no other piece has), each child on the lines it covers, from its
    /// top's to its bottom's (one without height, a text between the run's inline boxes laid at the run's top, on the
    /// line the child before ended on: its offset says nothing of its line). The first line takes `flags` (a forced
    /// break before). `orphans` and `widows` are the box's that holds the run, which its anonymous block inherits (CSS
    /// Fragmentation 3 §3.3; Blink's anonymous block wrapper takes its parent's). The run goes in `runs`, for the painter. Each record and each line once: the lines are searched,
    /// halved.
    #[allow(clippy::too_many_arguments)]
    fn push_run(
        &self,
        records: impl Iterator<Item = u32>,
        (parent, origin): (u32, (f64, f64)),
        run: RunExtent,
        content_top: f64,
        flags: u32,
        (orphans, widows): (u16, u16),
        (boxes, items, runs): (&mut Vec<ColumnBox>, &mut Vec<ColumnItem>, &mut Vec<RunPiece>),
        mut absolutes: Option<&mut Vec<(u32, u32)>>,
    ) -> Result<(), FlexError> {
        let lines = &self.ws.line_boxes[run.start as usize..run.start as usize + run.count as usize];
        let mut records = records.peekable();
        let Some(last_line) = lines.len().checked_sub(1) else {
            return Ok(());
        };
        if records.peek().is_none() {
            return Ok(());
        }
        let (Ok(base), Ok(group)) = (u32::try_from(items.len()), u32::try_from(boxes.len())) else {
            return Err(FlexError::AllocationFailed);
        };
        items.try_reserve(lines.len()).map_err(|_| FlexError::AllocationFailed)?;
        runs.try_reserve(1).map_err(|_| FlexError::AllocationFailed)?;
        for (line, &[top, height, _]) in lines.iter().enumerate() {
            items.push(ColumnItem {
                top: origin.1 + top - content_top,
                height,
                margin_after: 0.0,
                flags: if line == 0 { flags } else { 0 },
                sliceable: false,
                head: 0.0,
                lead: 0.0,
                group,
                line: line as u32,
                lines: run.count,
                orphans,
                widows,
                tail: false,
                clone_head: 0.0,
                clone_tail: 0.0,
                clone_end: 0.0,
                trims: [0.0; 2],
                trimmed: false,
                held: 0.0,
            });
        }
        // The line a block offset is on: the first that ends below it.
        let line_of = |y: f64| lines.partition_point(|&[top, height, _]| top + height <= y + 1e-9).min(last_line);
        let mut previous = 0usize;
        for record in records {
            boxes.try_reserve(1).map_err(|_| FlexError::AllocationFailed)?;
            let laid = self.ws.records[record as usize];
            // An absolute box the run's block lays out: no piece, broken on its own, as its others (`collect_pieces`).
            if parent != NONE
                && self.laid_absolute(&laid)
                && let Some(list) = absolutes.as_deref_mut()
            {
                list.try_reserve(1).map_err(|_| FlexError::AllocationFailed)?;
                list.push((boxes.len() as u32, record));
                boxes.push(ColumnBox {
                    record,
                    parent,
                    x: origin.0 + laid.x,
                    y: origin.1 + laid.y,
                    first: items.len() as u32,
                    last: items.len() as u32,
                    end: boxes.len() as u32 + 1,
                    split: false,
                    after: 0,
                    lines: NONE,
                    width: laid.width,
                    height: laid.height,
                    spanner: false,
                    span_top: 0.0,
                    span_shift: (0.0, 0.0),
                    inline: false,
                    holds_runs: false,
                    order: NONE,
                    repeated: [NONE; 2],
                    band: NONE,
                    row: NONE,
                });
                continue;
            }
            let (from, to) = if laid.height <= 0.0 {
                (previous, previous)
            } else {
                let from = line_of(laid.y);
                (from, line_of(laid.y + laid.height - 1e-6).max(from))
            };
            previous = to;
            boxes.push(ColumnBox {
                record,
                parent,
                x: origin.0 + laid.x,
                y: origin.1 + laid.y,
                first: base + from as u32,
                last: base + to as u32 + 1,
                end: boxes.len() as u32 + 1,
                split: false,
                after: 0,
                lines: NONE,
                width: laid.width,
                height: laid.height,
                spanner: false,
                span_top: 0.0,
                span_shift: (0.0, 0.0),
                inline: true,
                holds_runs: false,
                order: NONE,
                repeated: [NONE; 2],
                band: NONE,
                row: NONE,
            });
            if let Some(list) = absolutes.as_deref_mut()
                && laid.child_count > 0
                && matches!(self.inline_kind(laid.node), super::inline_run::InlineKind::Box)
            {
                self.run_absolutes(boxes.len() - 1, boxes, items.len(), list)?;
            }
        }
        if let Some(holder) = boxes.get_mut(parent as usize) {
            holder.holds_runs = true;
        }
        runs.push(RunPiece { parent, first: base, count: run.count, lead: run.lead, origin: origin.1 + run.origin, lines: run.start });
        Ok(())
    }

    /// Pushes the absolute boxes that the inline boxes of a run laid out, their containing block (no [`PENDING`] box),
    /// and those of the box `at` that holds them (`holds_run_absolutes`: an inline box of the run, a block of its lines,
    /// a block kept whole), as boxes without pieces below it, from where the single column put them, for
    /// `Pass::share_absolutes` to break on their own: Blink lays out the absolute boxes of a fragmentation context in
    /// its fragmentainers whatever their containing block, an inline box as a block (CSS Fragmentation 3 §2; WPT css-break `out-of-flow-in-multicolumn-056`: one 200 high, 200 above a
    /// relative span after a block 200 high, in columns 100 high, is in the first two, not after the span). By inline
    /// box from the outermost, in their order, as `detach_run_absolutes` finds them again; each record once. `first`:
    /// where the pieces after them start.
    fn run_absolutes(&self, at: usize, boxes: &mut Vec<ColumnBox>, first: usize, list: &mut Vec<(u32, u32)>) -> Result<(), FlexError> {
        let holder = boxes[at];
        let inline = |record: &BoxRecord| matches!(self.inline_kind(record.node), super::inline_run::InlineKind::Box);
        // The records to look into, with where their border boxes are from the holder's; the holder's first.
        let mut queue: Vec<(u32, f64, f64)> = Vec::new();
        queue.try_reserve(1).map_err(|_| FlexError::AllocationFailed)?;
        let (dx, dy) = self.run_start(&holder);
        queue.push((holder.record, dx, dy));
        let mut next = 0;
        while let Some(&(record, dx, dy)) = queue.get(next) {
            next += 1;
            if next > self.ws.records.len() {
                break;
            }
            let laid = self.ws.records[record as usize];
            // (The holder's own too, a block's: a block of lines lays out absolute boxes among them.)
            let holds = next == 1 || inline(&laid);
            for &child in &self.ws.record_children[laid.children as usize..(laid.children + laid.child_count) as usize] {
                let own = self.ws.records[child as usize];
                if holds && self.laid_absolute(&own) {
                    boxes.try_reserve(1).map_err(|_| FlexError::AllocationFailed)?;
                    list.try_reserve(1).map_err(|_| FlexError::AllocationFailed)?;
                    list.push((boxes.len() as u32, child));
                    boxes.push(ColumnBox {
                        record: child,
                        parent: at as u32,
                        x: holder.x + dx + own.x,
                        y: holder.y + dy + own.y,
                        first: first as u32,
                        last: first as u32,
                        end: boxes.len() as u32 + 1,
                        split: false,
                        after: 0,
                        lines: NONE,
                        width: own.width,
                        height: own.height,
                        spanner: false,
                        span_top: 0.0,
                        span_shift: (0.0, 0.0),
                        inline: false,
                        holds_runs: false,
                        order: NONE,
                        repeated: [NONE; 2],
                        band: NONE,
                        row: NONE,
                    });
                } else if own.child_count > 0 && inline(&own) {
                    queue.try_reserve(1).map_err(|_| FlexError::AllocationFailed)?;
                    let (x, y) = self.unshifted(&own);
                    queue.push((child, dx + x, dy + y));
                }
            }
        }
        boxes[at].end = boxes.len() as u32;
        Ok(())
    }

    /// The placed records of the absolute boxes `run_absolutes` gave below the box `at`, once it is placed: found again
    /// in its records, in that order, and copied with the inline boxes around them (a list of children of their own,
    /// whose painter tables they share), unless `at` is a block (the copies `place_lines` made are there, or it is kept
    /// whole); and where each one's parent's border box is from `at`'s, less the relative offsets of the inline boxes on
    /// the way (`run_start`, `Workspace::run_absolute_origins`), for `share_absolute`.
    fn detach_run_absolutes(&mut self, boxes: &mut [ColumnBox], at: usize) -> Result<(), PassError> {
        let end = (boxes[at].end as usize).min(boxes.len());
        let inline = |pass: &Self, record: &BoxRecord| matches!(pass.inline_kind(record.node), super::inline_run::InlineKind::Box);
        // (Below a block of lines `place_lines` placed again, every list on the way is a copy's; below a block kept
        // whole, the single column's, found in place as below a multi-column container kept whole: `collect_pieces`.)
        let in_place = !inline(self, &self.ws.records[boxes[at].record as usize]);
        let mut queue: Vec<(u32, f64, f64)> = Vec::new();
        queue.try_reserve(1).map_err(|_| allocation_failed())?;
        let (dx, dy) = self.run_start(&boxes[at]);
        queue.push((boxes[at].record, dx, dy));
        let (mut next, mut found) = (0, at + 1);
        while let Some(&(record, dx, dy)) = queue.get(next) {
            next += 1;
            if found >= end || next > self.ws.records.len() {
                break;
            }
            let laid = self.ws.records[record as usize];
            let in_inline = inline(self, &laid);
            let holds = in_inline || next == 1;
            let (from, count) = (laid.children as usize, laid.child_count as usize);
            let start = self.ws.record_children.len();
            if start + count >= NONE as usize {
                return Err(allocation_failed());
            }
            for index in 0..count {
                let child = self.ws.record_children[from + index];
                let own = self.ws.records[child as usize];
                let target = holds && self.laid_absolute(&own) && found < end;
                let nested = !target && own.child_count > 0 && inline(self, &own);
                let placed = if (target || nested) && !in_place { self.push_record(own)? } else { child };
                if target {
                    boxes[found].record = placed;
                    found += 1;
                    push(&mut self.ws.run_absolute_origins, (placed, (dx, dy), in_inline))?;
                } else if nested {
                    let (x, y) = self.unshifted(&own);
                    push(&mut queue, (placed, dx + x, dy + y))?;
                }
                if !in_place {
                    push(&mut self.ws.record_children, placed)?;
                }
            }
            if !in_place {
                self.ws.records[record as usize].children = start as u32;
                if in_inline {
                    self.ws.share_inline_block(from as u32, start as u32)?;
                }
            }
        }
        Ok(())
    }

    /// Where the walk of the inline boxes around the absolute boxes of a run starts (`run_absolutes`), from the border box
    /// of `laid_box`, the box among the columns' that holds them: less the relative offset its place there keeps (an
    /// inline box of `push_run`'s, placed as its record). Those absolute boxes are broken where they would be without the
    /// relative offsets of the inline boxes around them, and move with them, as a block's do (`relative_shift`; Chromium
    /// 152, probed: in columns 100 high, a relative span 15 down on a block's second line, 20 high, its absolute box 150
    /// high at its static position is in two columns from 40 down, both pieces 15 lower).
    fn run_start(&self, laid_box: &ColumnBox) -> (f64, f64) {
        let shift = self.relative_shift(self.ws.records[laid_box.record as usize].node);
        (laid_box.span_shift.0 - shift.0, laid_box.span_shift.1 - shift.1)
    }

    /// Where an inline box on that walk is from its parent's border box, less its relative offset (`run_start`).
    fn unshifted(&self, record: &BoxRecord) -> (f64, f64) {
        let shift = self.relative_shift(record.node);
        (record.x - shift.0, record.y - shift.1)
    }

    /// Whether the absolute boxes below a box among the columns' are those of its run (`run_absolutes`): a block of lines',
    /// an inline box's, a block's kept whole that the columns could split (not a multi-column container's: its own).
    fn holds_run_absolutes(&self, laid_box: &ColumnBox) -> bool {
        let node = self.ws.records[laid_box.record as usize].node;
        laid_box.lines != NONE
            || !laid_box.split
                && (matches!(self.inline_kind(node), super::inline_run::InlineKind::Box)
                    || self.multicol_of(node).is_none() && self.splits_by_style(node, self.own_style(node), false, false))
    }

    /// Where the parent of an absolute box of a run (its placed record `record`) has its border box from the box among
    /// the columns' that holds it (`detach_run_absolutes`); nothing for any other.
    fn run_absolute_origin(&self, record: u32) -> (f64, f64) {
        let origins = &self.ws.run_absolute_origins;
        origins.binary_search_by_key(&record, |&(own, _, _)| own).map_or((0.0, 0.0), |found| origins[found].1)
    }

    /// Whether an absolute box of a run (its placed record `record`) has an inline box for its containing block
    /// (`detach_run_absolutes`).
    fn run_absolute_in_inline(&self, record: u32) -> bool {
        let origins = &self.ws.run_absolute_origins;
        origins.binary_search_by_key(&record, |&(own, _, _)| own).is_ok_and(|found| origins[found].2)
    }

    /// The boxes below a container's in-flow child `top` (a placed record) that the columns place, in document order
    /// (`boxes`: the child, and below each box they split its children), and the pieces among them they do not split
    /// further (`items`). A forced break before or after a box goes before its first piece or after its last. `origin`
    /// is where `top`'s parent's border box is in the single column (the container's: 0, 0); `spanners`, whether
    /// spanners in it span the columns (not in an absolute box broken on its own). With `absolutes`, an
    /// absolute box a box they split laid out is a box without pieces, given there (its index among the boxes and its
    /// record) for `Pass::share_absolutes`. With `parallels`, a flex or grid container's items are broken side by side
    /// (`ParallelSet`, found there); else it is kept whole. `bound`: the most the columns may be high, when known
    /// (`Pass::fragmentation`).
    #[allow(clippy::too_many_arguments)]
    fn collect_pieces(
        &self,
        top: u32,
        (content_top, origin, spanners, (bound, empty)): (f64, (f64, f64), bool, (Option<f64>, bool)),
        boxes: &mut Vec<ColumnBox>,
        items: &mut Vec<ColumnItem>,
        breaks: &mut Vec<(u32, u32)>,
        runs: &mut Vec<RunPiece>,
        (mut absolutes, mut parallels): (Option<&mut Vec<(u32, u32)>>, Option<&mut Parallels>),
    ) -> Result<(), FlexError> {
        let reserve = |boxes: &mut Vec<ColumnBox>, items: &mut Vec<ColumnItem>| {
            boxes.try_reserve(1).and_then(|()| items.try_reserve(1)).map_err(|_| FlexError::AllocationFailed)
        };
        // The open boxes being split, the next child of each to visit, and whether spanners may be among its children
        // (it and the boxes around it carry them: a spanner in a `flow-root` the columns split spans nothing); for a
        // container broken in parallel, its children's marks (`plan_parallel`, in `Parallels::marks`) and its set
        // still open (`NONE` otherwise); how many such containers it is in, itself included.
        let mut open: Vec<Open> = Vec::new();
        let before = std::cell::Cell::new(0u32);
        let mut visit = |pass: &Self,
                         record: u32,
                         parent: u32,
                         (x, y): (f64, f64),
                         boxes: &mut Vec<ColumnBox>,
                         items: &mut Vec<ColumnItem>,
                         open: &mut Vec<Open>,
                         spanners: bool,
                         (absolutes, found): (&mut Option<&mut Vec<(u32, u32)>>, Option<&mut Parallels>)|
         -> Result<(), FlexError> {
            reserve(boxes, items)?;
            let laid = pass.ws.records[record as usize];
            // An absolute box its parent laid out: no piece of the content (its forced breaks are its own), broken
            // between the columns on its own once the content is.
            if parent != NONE
                && let Some(list) = absolutes.as_deref_mut()
                && pass.laid_absolute(&laid)
            {
                list.try_reserve(1).map_err(|_| FlexError::AllocationFailed)?;
                list.push((boxes.len() as u32, record));
                boxes.push(ColumnBox {
                    record,
                    parent,
                    x: x + laid.x,
                    y: y + laid.y,
                    first: items.len() as u32,
                    last: items.len() as u32,
                    end: boxes.len() as u32 + 1,
                    split: false,
                    after: 0,
                    lines: NONE,
                    width: laid.width,
                    height: laid.height,
                    spanner: false,
                    span_top: 0.0,
                    span_shift: (0.0, 0.0),
                    inline: false,
                    holds_runs: false,
                    order: NONE,
                    repeated: [NONE; 2],
                    band: NONE,
                    row: NONE,
                });
                return Ok(());
            }
            // An absolute box an ancestor lays out: no piece either, placed with the column its static position is in;
            // nor a box not rendered.
            if parent != NONE && (pass.placeholder(&laid) || pass.not_rendered(&laid)) {
                boxes.push(ColumnBox {
                    record,
                    parent,
                    x: x + laid.x,
                    y: y + laid.y,
                    first: items.len() as u32,
                    last: items.len() as u32,
                    end: boxes.len() as u32 + 1,
                    split: false,
                    after: 0,
                    lines: NONE,
                    width: laid.width,
                    height: laid.height,
                    spanner: false,
                    span_top: 0.0,
                    span_shift: (0.0, 0.0),
                    inline: false,
                    holds_runs: false,
                    order: NONE,
                    repeated: [NONE; 2],
                    band: NONE,
                    row: NONE,
                });
                return Ok(());
            }
            // A table's column, or a group of them: no piece of its own, it is along the table's rows (`columns_along`).
            if parent != NONE && pass.is_column(&laid) {
                let columns = laid.children as usize..(laid.children + laid.child_count) as usize;
                boxes.try_reserve(columns.len() + 1).map_err(|_| FlexError::AllocationFailed)?;
                let group = boxes.len() as u32;
                let end = group + 1 + laid.child_count;
                boxes.push(ColumnBox { split: laid.child_count > 0, end, ..ColumnBox::without_pieces(record, parent, (x, y), &laid, items.len() as u32) });
                for (at, &column) in pass.ws.record_children[columns].iter().enumerate() {
                    let own = pass.ws.records[column as usize];
                    let end = group + 2 + at as u32;
                    boxes.push(ColumnBox { end, ..ColumnBox::without_pieces(column, group, (x + laid.x, y + laid.y), &own, items.len() as u32) });
                }
                return Ok(());
            }
            // A spanner: the row of columns before it ends there (`share_columns`), and it goes across the content
            // box, laid out as wide (`Pass::span_width`).
            let spanner = spanners && pass.spanner(laid.node);
            if spanner {
                breaks.try_reserve(1).map_err(|_| FlexError::AllocationFailed)?;
                breaks.push((items.len() as u32, boxes.len() as u32));
            }
            // (In rows that go on in the columns around, its pieces too, as a block's: `Pass::share_banded_spans`.)
            if spanner && !pass.span_pieces {
                boxes.push(ColumnBox {
                    record,
                    parent,
                    x: x + laid.x,
                    y: y + laid.y,
                    first: items.len() as u32,
                    last: items.len() as u32,
                    end: boxes.len() as u32 + 1,
                    split: false,
                    after: 0,
                    lines: NONE,
                    width: laid.width,
                    height: laid.height,
                    spanner: true,
                    span_top: 0.0,
                    span_shift: (0.0, 0.0),
                    inline: false,
                    holds_runs: false,
                    order: NONE,
                    repeated: [NONE; 2],
                    band: NONE,
                    row: NONE,
                });
                before.set(0);
                return Ok(());
            }
            let mut flags = pass.break_flags(laid.node) | pass.spanner_edges(&laid);
            // A forced break before an empty box that only empty ones precede in its parent: none, as they are at no place
            // to break at yet (Chromium 152, probed; WPT css-break `grid/grid-lanes/overflow-clip-003`).
            let mut leads = false;
            if let Some(around) = open.last_mut() {
                let hollow = pass.is_hollow(&laid);
                leads = around.led == Some(true) && laid.height <= 0.0;
                if hollow && around.led == Some(true) {
                    flags &= !multicol_flags::BREAK_BEFORE;
                }
                if pass.in_flow(laid.node) && !pass.floating(laid.node) {
                    around.led = Some(hollow && around.led != Some(false));
                }
            }
            before.set(before.get() | (flags & BEFORE));
            let index = boxes.len();
            let shift = pass.relative_shift(laid.node);
            let (x, y) = (x + laid.x - shift.0, y + laid.y - shift.1);
            // The top of the outermost of the boxes around it that it starts, alone or beside others (a flex line's item, a
            // row's cell): with it, no nearer place to break before it (`lead_costs`), which leaves it less than a column to
            // be whole in.
            let starts = |own: &Open| {
                let first = boxes[own.index].first;
                first as usize == items.len()
                    || own.set != NONE
                        && found.as_deref().is_some_and(|found| {
                            let set = &found.sets[own.set as usize];
                            let flow = found.open.last().is_some_and(|flow| flow.set == own.set && flow.start as usize == items.len());
                            set.first == first && flow && pass.own_style(pass.ws.records[boxes[own.index].record as usize].node).display != Display::Grid
                        })
            };
            // (What an alignment puts lower in its flex or grid container is not under its edges alone; nor is an item of a
            // column one below its margin, room to cut: `Pass::kept_before`.)
            let aligned = |own: &Open| {
                let around = &pass.ws.records[boxes[own.index].record as usize];
                let margin = if pass.stacks(around) { 0.0 } else { laid.margins.top.max(0.0) };
                matches!(pass.own_style(around.node).display, Display::Flex | Display::Grid) && y > boxes[own.index].y + pass.head_of(around) + margin + 1e-6
            };
            let from = open.last().filter(|own| starts(own) && !aligned(own)).map_or(y, |own| own.from.min(y));
            let room = bound.map(|bound| bound - (y - from));
            // (None left: the column after is its own.)
            let mut fragmentation = pass.fragmentation(&laid, absolutes.is_some(), (room.map_or(bound, |room| if room > 1e-9 { Some(room) } else { bound }), empty));
            let in_set = found.as_deref().is_some_and(|found| !found.open.is_empty());
            let depth = open.last().map_or(0, |own| own.depth);
            let (mut plan, mut order) = (NONE, NONE);
            if let Fragmentation::Parallel(lines) = fragmentation {
                fragmentation = Fragmentation::Whole;
                if let Some(found) = found
                    && depth < MAX_PARALLEL_DEPTH
                {
                    let at = found.marks.len() as u32;
                    let by_rows = pass.plan_grid(&laid, absolutes.is_some(), found)?;
                    // In their order, else in the order they are laid out in (`visual_order`).
                    let mut own = match by_rows {
                        Some(own) => own,
                        None => pass.visual_order(&laid, Some(lines), false, &mut found.orders)?,
                    };
                    let mut planned = by_rows.is_some()
                        || pass.plan_parallel(&laid, lines, absolutes.is_some(), &mut found.marks, own.map(|own| &found.orders[own as usize..]))?;
                    if !planned && own.is_none() && !lines {
                        own = pass.visual_order(&laid, Some(lines), true, &mut found.orders)?;
                        if let Some(own) = own {
                            planned = pass.plan_parallel(&laid, lines, absolutes.is_some(), &mut found.marks, Some(&found.orders[own as usize..]))?;
                        }
                    }
                    if planned {
                        (fragmentation, plan, order) = (Fragmentation::Parallel(lines), at, own.unwrap_or(NONE));
                    } else if let Some(own) = own {
                        found.orders.truncate(own as usize);
                    }
                }
            } else if fragmentation == Fragmentation::Split && pass.own_style(laid.node).display == Display::Flex {
                // A column flex container's items in the order they stack in (`order`, `column-reverse`): kept whole
                // without a list to keep it in.
                match found {
                    Some(found) => order = pass.visual_order(&laid, None, false, &mut found.orders)?.unwrap_or(NONE),
                    None if pass.visual_order_needed(&laid) => fragmentation = Fragmentation::Whole,
                    None => {}
                }
            }
            // Whether it carries its content's forced breaks when it is kept whole.
            let carries = laid.height <= 0.0
                || open.last().is_some_and(|own| {
                    own.plan != NONE
                        && matches!(pass.own_style(pass.ws.records[boxes[own.index].record as usize].node).display, Display::Grid | Display::Flex)
                });
            // (Split with `break-inside: avoid`: taller than the columns, its first piece pushed on: `TALL_AVOID`.)
            let tall_avoid = if fragmentation != Fragmentation::Whole && flags & multicol_flags::AVOID_BREAK_INSIDE != 0 { TALL_AVOID } else { 0 };
            // A multi-column container nested in these columns (`Band`): in rows that go on in them, once they are known.
            let band = if fragmentation == Fragmentation::Whole { pass.band_of(&laid) } else { NONE };
            // Whole and too high for a column that starts with what is above it in those boxes: that is a piece of its own,
            // the last resort of a place to break after it (Chromium 152, probed). Not when a fragment repeats it: it would be
            // above it in the next column too (WPT css-break `box-decoration-break-clone-011`).
            // Not when they are a piece of their own already (`head_apart`), nor above an item below the top of its flex line,
            // which breaks there alone (`RowArea::line`).
            let record_of = |own: &Open| pass.ws.records[boxes[own.index].record as usize];
            let apart = open.last().and_then(|own| Some((boxes[own.index].y, pass.head_apart(&record_of(own))?.height)));
            let mut inner = y;
            let mut lower = |own: &Open| {
                let (around, top) = (record_of(own), std::mem::replace(&mut inner, boxes[own.index].y));
                own.plan != NONE
                    && pass.own_style(around.node).display == Display::Flex
                    && top > boxes[own.index].y + pass.head_of(&around) + 1e-6
                    && pass.rows_of(&around).is_some()
            };
            let lower = open.iter().rev().take_while(|own| own.from >= from - 1e-9).any(|own| lower(own));
            if fragmentation == Fragmentation::Whole && apart.is_some_and(|(top, edges)| y < top + edges - 1e-6) {
                // (A legend in its fieldset's border: beside it, not below it.)
                before.set(before.get() | UNDER_EDGES);
            }
            if fragmentation == Fragmentation::Whole
                && band == NONE
                && apart.is_none()
                && !lower
                && y > from + 1e-9
                && room.is_some_and(|room| laid.height > room + 1e-9)
                && !pass.floating(laid.node)
                && !open.iter().rev().take_while(|own| own.from <= from).any(|own| pass.clones_edges(pass.ws.records[boxes[own.index].record as usize].node))
            {
                items.try_reserve(2).map_err(|_| FlexError::AllocationFailed)?;
                let flags = before.replace(multicol_flags::AVOID_BREAK_BEFORE | UNDER_EDGES);
                items.push(ColumnItem { top: from - content_top, height: y - from, flags, head: y - from, sliceable: false, ..rest_piece() });
            }
            boxes.push(ColumnBox {
                record,
                parent,
                x,
                y,
                first: items.len() as u32,
                last: items.len() as u32,
                end: index as u32 + 1,
                split: matches!(fragmentation, Fragmentation::Split | Fragmentation::Parallel(_)),
                after: flags & AFTER,
                lines: match fragmentation {
                    Fragmentation::Lines(set) => set,
                    _ => NONE,
                },
                width: laid.width,
                height: laid.height,
                spanner: false,
                span_top: 0.0,
                span_shift: shift,
                inline: false,
                holds_runs: false,
                order,
                repeated: [NONE; 2],
                band,
                row: NONE,
            });
            if let Fragmentation::Lines(set) = fragmentation {
                let set = pass.ws.line_sets[set as usize];
                let lines = &pass.ws.line_boxes[set.start as usize..(set.start + set.count) as usize];
                // Its block-end border and padding: a piece of their own after its last line (step 2c).
                let tail = pass.tail_of(&laid);
                items.try_reserve(lines.len() + 1).map_err(|_| FlexError::AllocationFailed)?;
                let style = pass.style(laid.node);
                let (orphans, widows) = (style.orphans, style.widows);
                for (line, &[top, height, _]) in lines.iter().enumerate() {
                    let last = line + 1 == lines.len() && tail <= 0.0;
                    items.push(ColumnItem {
                        top: y - content_top + top,
                        height,
                        margin_after: if last { laid.margins.bottom } else { 0.0 },
                        flags: if line == 0 { before.get() | tall_avoid } else { 0 }
                            | if last { flags & AFTER } else { 0 },
                        sliceable: false,
                        head: 0.0,
                        lead: 0.0,
                        group: index as u32,
                        line: line as u32,
                        lines: set.count,
                        orphans,
                        widows,
                        tail: false,
                        clone_head: 0.0,
                        clone_tail: 0.0,
                        clone_end: 0.0,
                        trims: [0.0; 2],
                        trimmed: false,
                        held: 0.0,
                    });
                }
                if pass.style(laid.node).overflow_y() == Overflow::Clip {
                    let first = boxes[index].first as usize;
                    clip_overflow(&mut items[first..], y - content_top + laid.height);
                }
                let (own, end) = (&items[boxes[index].first as usize..], y - content_top + laid.height - tail);
                let holds = pass.holds_height(&laid);
                let rest = rest_of(own, end, false).or_else(|| end_piece(holds, own, end));
                // (In a set what follows it goes on below its lowest flow.)
                let past = || passed_end(holds.filter(|_| !in_set), own.iter().map(ColumnItem::bottom).fold(end, f64::max), end);
                if let Some(mut rest) = rest.or_else(past) {
                    let least = if holds.is_none() { OWN_HEIGHT_LEAST } else { 0 };
                    (rest.flags, rest.line) = (OWN_HEIGHT | least | rest.flags & OWN_HEIGHT_MOST, boxes[index].first);
                    if tail <= 0.0 {
                        // (The bottom margin after its last piece, which is now this one.)
                        let last = items.len() - 1;
                        (rest.margin_after, items[last].margin_after) = (items[last].margin_after, 0.0);
                        // (Only its forced break after: a block of one line keeps its break before on it.)
                        rest.flags |= items[last].flags & AFTER;
                        items[last].flags &= !AFTER;
                    }
                    items.try_reserve(1).map_err(|_| FlexError::AllocationFailed)?;
                    items.push(rest);
                }
                if tail > 0.0 {
                    items.push(ColumnItem::tail(y - content_top + laid.height - tail, tail, laid.margins.bottom, flags));
                }
                before.set(0);
                boxes[index].last = items.len() as u32;
                if let Some(list) = absolutes.as_deref_mut() {
                    pass.run_absolutes(index, boxes, items.len(), list)?;
                }
            } else if fragmentation == Fragmentation::Split {
                if let Some(head) = pass.head_apart(&laid) {
                    items.try_reserve(1).map_err(|_| FlexError::AllocationFailed)?;
                    items.push(ColumnItem { top: y - content_top, flags: before.replace(0), ..head });
                }
                open.try_reserve(1).map_err(|_| FlexError::AllocationFailed)?;
                let spanners = spanners && pass.carries_spanners(laid.node, &pass.style(laid.node));
                // (Below its own border and padding an empty box is at a place of its own.)
                let led = (pass.head_of(&laid) > 0.0).then_some(false);
                open.push(Open { index, next: 0, spanners, plan: NONE, set: NONE, depth, order, led, from, grid: GridScan::default() });
            } else if plan != NONE {
                if let Some(head) = pass.head_apart(&laid) {
                    items.try_reserve(1).map_err(|_| FlexError::AllocationFailed)?;
                    items.push(ColumnItem { top: y - content_top, flags: before.replace(0), ..head });
                }
                open.try_reserve(1).map_err(|_| FlexError::AllocationFailed)?;
                open.push(Open { index, next: 0, spanners: false, plan, set: NONE, depth: depth + 1, order, led: Some(false), from, grid: GridScan::default() });
            } else if band < BAND_PROBE {
                // Its rows, a piece each (`Band`): the first with its block-start border and padding, to the end of the
                // column it starts in; the next ones as high as the columns, the last as its own; then its block-end
                // border and padding.
                let own = pass.ws.bands[band as usize];
                let (head, tail) = (pass.head_of(&laid), pass.tail_of(&laid));
                items.try_reserve(own.rows as usize + 1).map_err(|_| FlexError::AllocationFailed)?;
                let mut top = y - content_top;
                for row in 0..own.rows {
                    let last = row + 1 == own.rows;
                    let height = if last { own.last } else if row == 0 { own.room } else { own.height };
                    let height = if row == 0 { height + head } else { height };
                    let end = last && tail <= 0.0;
                    items.push(ColumnItem {
                        top,
                        height,
                        margin_after: if end { laid.margins.bottom } else { 0.0 },
                        // (Its first piece did not fit the room: the columns break before it, `Band::pushed`.)
                        flags: if row == 0 { before.get() | if own.pushed { multicol_flags::BREAK_BEFORE } else { 0 } } else { 0 }
                            | if end { flags & AFTER } else { 0 },
                        sliceable: false,
                        head: if row == 0 { head } else { 0.0 },
                        lead: 0.0,
                        group: NONE,
                        line: 0,
                        lines: 0,
                        orphans: 2,
                        widows: 2,
                        tail: false,
                        clone_head: 0.0,
                        clone_tail: 0.0,
                        clone_end: 0.0,
                        trims: [0.0; 2],
                        trimmed: false,
                        held: 0.0,
                    });
                    top += height;
                }
                if tail > 0.0 {
                    items.push(ColumnItem::tail(top, tail, laid.margins.bottom, flags));
                }
                before.set(0);
                boxes[index].last = items.len() as u32;
            } else if fragmentation == Fragmentation::Slice {
                let own = before.replace(0) | tall_avoid | if pass.floating(laid.node) { IN_FLOAT } else { 0 };
                pass.empty_pieces(&laid, y - content_top, (own, flags & AFTER), bound, items)?;
                boxes[index].last = items.len() as u32;
            } else {
                // A nested multi-column container whose rows are not known yet, cut where a forced break before or
                // after a spanner in it goes on in the next of these columns (`Pass::spanner_breaks`), a piece each.
                let mut from = 0.0;
                if band == BAND_PROBE {
                    for cut in pass.spanner_breaks(&laid) {
                        items.try_reserve(1).map_err(|_| FlexError::AllocationFailed)?;
                        let (top, height) = (y - content_top + from, (cut - from).max(0.0));
                        items.push(ColumnItem { top, height, flags: before.get(), head: if from > 0.0 { 0.0 } else { pass.head_of(&laid) }, ..rest_piece() });
                        before.set(multicol_flags::BREAK_BEFORE);
                        from = cut;
                    }
                }
                items.push(ColumnItem {
                    top: y - content_top + from,
                    height: laid.height - from,
                    margin_after: laid.margins.bottom,
                    flags: before.get()
                        | (flags & AFTER)
                        | if fragmentation == Fragmentation::Whole { pass.carried_breaks(&laid, carries) & if leads { !multicol_flags::BREAK_BEFORE } else { !0 } } else { tall_avoid }
                        // (A float of no children is one piece, its own: `IN_FLOAT` here, not when it closes.)
                        | match (fragmentation, pass.floating(laid.node)) {
                            (Fragmentation::Whole, true) => MARGIN_FITS | IN_FLOAT,
                            (_, true) => IN_FLOAT,
                            // (Chromium 152, probed: 70 down columns 100 high, a column flex container whose first item, 20
                            // high, has 20 of margin under it is whole in the second.)
                            (Fragmentation::Whole, false) if open.last().is_some_and(|own| pass.stacks(&pass.ws.records[boxes[own.index].record as usize])) => {
                                MARGIN_FITS
                            }
                            (_, false) => 0,
                        },
                    // (A nested multi-column container whose rows are not known yet, `BAND_PROBE`: cut where a column
                    // ends, which gives its first row's room.)
                    sliceable: fragmentation == Fragmentation::Slice || band == BAND_PROBE,
                    head: if from > 0.0 { 0.0 } else { pass.head_of(&laid) },
                    lead: 0.0,
                    group: NONE,
                    line: 0,
                    lines: 0,
                    orphans: 2,
                    widows: 2,
                    tail: false,
                    clone_head: 0.0,
                    clone_tail: 0.0,
                    clone_end: 0.0,
                    trims: [0.0; 2],
                    trimmed: false,
                    held: 0.0,
                });
                before.set(0);
                boxes[index].last = items.len() as u32;
            }
            // A multi-column container's own absolute boxes (it laid them out, their containing block): broken in these
            // columns on their own, from where its pieces are, not in its columns (Chromium 152, probed;
            // WPT css-break `out-of-flow-in-multicolumn-046`: one 200 high in nested columns
            // of no content is in two outer columns, 100 high each).
            if fragmentation == Fragmentation::Whole
                && pass.multicol_of(laid.node).is_some()
                && let Some(list) = absolutes.as_deref_mut()
            {
                let children = laid.children as usize..(laid.children + laid.child_count) as usize;
                for &child in &pass.ws.record_children[children] {
                    let own = pass.ws.records[child as usize];
                    if !pass.laid_absolute(&own) {
                        continue;
                    }
                    reserve(boxes, items)?;
                    list.try_reserve(1).map_err(|_| FlexError::AllocationFailed)?;
                    list.push((boxes.len() as u32, child));
                    boxes.push(ColumnBox {
                        record: child,
                        parent: index as u32,
                        x: boxes[index].x + own.x,
                        y: boxes[index].y + own.y,
                        first: items.len() as u32,
                        last: items.len() as u32,
                        end: boxes.len() as u32 + 1,
                        split: false,
                        after: 0,
                        lines: NONE,
                        width: own.width,
                        height: own.height,
                        spanner: false,
                        span_top: 0.0,
                        span_shift: (0.0, 0.0),
                        inline: false,
                        holds_runs: false,
                        order: NONE,
                        repeated: [NONE; 2],
                        band: NONE,
                        row: NONE,
                    });
                }
                boxes[index].end = boxes.len() as u32;
            }
            // A box kept whole that the columns could split (an inline box of no line, a block of one line or none): the
            // absolute boxes it and the inline boxes in it laid out (WPT css-break `out-of-flow-in-multicolumn-060`: a
            // relative block of only an absolute box among white space).
            if fragmentation == Fragmentation::Whole
                && laid.child_count > 0
                && pass.holds_run_absolutes(&boxes[index])
                && let Some(list) = absolutes.as_deref_mut()
            {
                pass.run_absolutes(index, boxes, items.len(), list)?;
            }
            Ok(())
        };
        visit(self, top, NONE, origin, boxes, items, &mut open, spanners, (&mut absolutes, parallels.as_deref_mut()))?;
        while let Some(&Open { index, next, spanners, plan, set, order, .. }) = open.last() {
            let laid = self.ws.records[boxes[index].record as usize];
            if next < laid.child_count {
                let origin = (boxes[index].x, boxes[index].y);
                // A run between its blocks: one piece, its anonymous block (`RunExtent`).
                let children = laid.children as usize;
                if plan == NONE
                    && order == NONE
                    && let Some(run) = self.run_at(laid.children, next).filter(|run| run.end > next && run.end <= laid.child_count)
                    && self.plain_run(self.ws.record_children[children + next as usize..children + run.end as usize].iter().copied())
                {
                    let own = open.last_mut().expect("an open box");
                    (own.next, own.led) = (run.end, Some(false));
                    let holder = self.style(laid.node);
                    // (Its absolute boxes, before its first inline one and after its last: broken on their own, as others.)
                    let out = |at: usize| self.laid_absolute(&self.ws.records[self.ws.record_children[at] as usize]);
                    let (mut from, mut to) = (children + next as usize, children + run.end as usize);
                    while from < to && out(from) {
                        visit(self, self.ws.record_children[from], index as u32, origin, boxes, items, &mut open, spanners, (&mut absolutes, None))?;
                        from += 1;
                    }
                    while from < to && out(to - 1) {
                        to -= 1;
                    }
                    let records = self.ws.record_children[from..to].iter().copied();
                    let lists = (&mut *boxes, &mut *items, &mut *runs);
                    self.push_run(records, (index as u32, origin), run, content_top, before.replace(0), (holder.orphans, holder.widows), lists, absolutes.as_deref_mut())?;
                    for at in to..children + run.end as usize {
                        visit(self, self.ws.record_children[at], index as u32, origin, boxes, items, &mut open, spanners, (&mut absolutes, None))?;
                    }
                    continue;
                }
                open.last_mut().expect("an open box").next += 1;
                // In a container broken in parallel: a set or a flow starts with its child.
                if plan != NONE
                    && let Some(found) = parallels.as_deref_mut()
                {
                    let mark = found.marks[(plan + next) as usize];
                    let bottom = boxes[index].y - content_top + laid.height;
                    if mark & ALONE != 0 && set != NONE {
                        found.close(items, boxes, set as usize, bottom)?;
                        open.last_mut().expect("an open box").set = NONE;
                    }
                    if mark & SET_STARTS != 0 {
                        if set != NONE {
                            found.close(items, boxes, set as usize, bottom)?;
                            // (No break after a grid's first rows when the next one is at its top all the same: nothing is above it.)
                            let at = if order == NONE { next } else { found.orders[(order + next) as usize] };
                            if self.rows_of(&laid).is_some_and(|rows| rows[at as usize].top <= self.head_of(&laid) + 1e-6)
                                && let Some(join) = items.last_mut()
                            {
                                join.flags &= !multicol_flags::BREAK_AFTER;
                            }
                        }
                        // The room above a grid's first row with an item, as above.
                        let at = if order == NONE { next } else { found.orders[(order + next) as usize] };
                        // (After its edges, when they are a piece of their own.)
                        let starts = boxes[index].first as usize + usize::from(self.head_apart(&laid).is_some()) == items.len();
                        if !starts
                            && let Some(row) = self.rows_of(&laid).map(|rows| rows[at as usize])
                        {
                            self.push_empty_rows(&laid, boxes[index].y - content_top, row.top, items)?;
                        }
                        let mut kept = if order == NONE && mark & ROOM_ABOVE == 0 { self.kept_before(&laid, next as usize, None, &[]) } else { 0.0 };
                        if starts
                            && let Some(row) = self.rows_of(&laid).map(|rows| rows[at as usize])
                            && let head = self.head_of(&laid)
                            && row.top > head + 1e-6
                        {
                            let origin = boxes[index].y - content_top;
                            let rows = self.empty_rows_of(&laid);
                            let rows = &rows[..rows.partition_point(|own| own.top < row.top - 1e-6)];
                            items.try_reserve(rows.len() + 1).map_err(|_| FlexError::AllocationFailed)?;
                            // (What `align-content` leaves above a flex container's first line goes on with it: `ParallelSet::kept`.)
                            kept = if row.line { row.top - head } else { 0.0 };
                            if rows.first().is_some_and(|own| own.top <= head + 1e-6) {
                                // (Its empty rows, a piece each, with the gaps that a break takes between them: Edge 159, probed.)
                                items.extend(rows.iter().map(|own| ColumnItem { top: origin + own.top, height: own.bottom - own.top, flags: before.replace(0), ..rest_piece() }));
                            } else {
                                items.push(ColumnItem { top: origin + head, height: row.top - head, head: kept, flags: before.replace(0), ..rest_piece() });
                            }
                        }
                        found.sets.try_reserve(1).map_err(|_| FlexError::AllocationFailed)?;
                        let line = if column_lines(self.own_style(laid.node)) { boxes[index].y - content_top + self.head_of(&laid) } else { f64::NAN };
                        found.sets.push(ParallelSet { first: items.len() as u32, join: NONE, flows: NONE, count: 0, inner: 0, kept, rows: NONE, line });
                        open.last_mut().expect("an open box").set = found.sets.len() as u32 - 1;
                    }
                    if mark & ROOM_ABOVE != 0 {
                        // The room above the first item of a grid's row that is below its top, where its alignment or its
                        // margins put it: the grid's own, cut as an empty block, so that the row starts where its top is
                        // (Chromium 152, WPT css-break `grid/grid-item-fragmentation-004`: a row 200 high in columns 100
                        // high, its item at its end; `-026`: an item 100 below its row's top beside one there). So is that
                        // of a flex line, and of a column one, its first item's (`ParallelSet::line`).
                        let at = if order == NONE { next } else { found.orders[(order + next) as usize] };
                        let child = &self.ws.records[self.ws.record_children[children + at as usize] as usize];
                        let set = found.sets.len() as u32 - 1;
                        let (own, line) = (child.y - self.relative_shift(child.node).1, found.sets[set as usize].line);
                        let row = match self.rows_of(&laid).map(|rows| rows[at as usize]) {
                            Some(row) => {
                                let row = RowArea { bottom: own.min(row.bottom), grows: false, ..row }.from(boxes[index].y - content_top);
                                Some((row, row.top, row.bottom))
                            }
                            None => (!line.is_nan()).then(|| (RowArea::NONE, line, line.max(boxes[index].y - content_top + own))),
                        };
                        if let Some((row, top, bottom)) = row {
                            found.open.try_reserve(1).map_err(|_| FlexError::AllocationFailed)?;
                            found.open.push(OpenFlow { set, start: items.len() as u32, laid_box: NONE, spans: false, end: f64::NAN, row, stretched: false, held: f64::INFINITY });
                            items.try_reserve(1).map_err(|_| FlexError::AllocationFailed)?;
                            // (Of a column one, right under its container's edges: `AFTER_START`.)
                            let led = !line.is_nan() && boxes[index].first as usize + 1 == items.len() && self.head_apart(&laid).is_some();
                            items.push(ColumnItem { top, height: bottom - top, flags: if led { AFTER_START } else { 0 }, ..rest_piece() });
                        }
                    }
                    if mark & FLOW_STARTS != 0 {
                        let set = open.last().expect("an open box").set as usize;
                        let at = if order == NONE { next } else { found.orders[(order + next) as usize] };
                        let child = &self.ws.records[self.ws.record_children[children + at as usize] as usize];
                        // A cell that spans rows, past its row's end.
                        let spans = child.y + child.height > laid.height + 1e-6 && self.own_style(laid.node).display == Display::TableRow;
                        found.open.try_reserve(1).map_err(|_| FlexError::AllocationFailed)?;
                        let end = if !spans && self.ends_with_row(&laid, child) {
                            boxes[index].y - content_top + child.y - self.relative_shift(child.node).1 + child.height + child.margins.bottom
                        } else {
                            f64::NAN
                        };
                        // (All of a grid's: `plan_grid`.)
                        let row = self.rows_of(&laid).map_or(RowArea::NONE, |rows| rows[at as usize].from(boxes[index].y - content_top));
                        let held = match self.holds_height(child) {
                            Some(_) => boxes[index].y - content_top + child.y - self.relative_shift(child.node).1 + child.height,
                            None => f64::INFINITY,
                        };
                        let stretched = !end.is_nan() || self.stretched_in_line(&laid, child);
                        found.open.push(OpenFlow { set: set as u32, start: items.len() as u32, laid_box: boxes.len() as u32, spans, end, row, stretched, held });
                    }
                }
                let at = match parallels.as_deref() {
                    Some(found) if order != NONE => found.orders[(order + next) as usize],
                    _ => next,
                };
                let child = self.at_top(self.ws.record_children[children + at as usize], bound);
                // The room an item of a column flex container's line keeps before it (`Pass::kept_before`): a
                // piece of its own, cut as an empty block, so that the item is where its offset puts it in the columns
                // that room reaches (Chromium 152, probed; WPT css-break
                // `flexbox/single-line-column-flex-fragmentation-064`). Not before a forced break or one to avoid.
                let marks = parallels.as_deref().filter(|_| plan != NONE).map_or(&[][..], |found| &found.marks[plan as usize..][..laid.child_count as usize]);
                let own_order = parallels.as_deref().filter(|_| order != NONE).map(|found| &found.orders[order as usize..][..laid.child_count as usize]);
                // (Whether nothing but its container's edges is before it, in its line: `AFTER_START`.)
                let leads = if self.stacks(&laid) {
                    let line = parallels.as_deref().filter(|_| plan != NONE).and_then(|found| found.open.last()).map_or(NONE, |flow| flow.start);
                    let start = boxes[index].first as usize + usize::from(self.head_apart(&laid).is_some());
                    (if plan == NONE { start } else { line as usize } == items.len()).then_some(start == items.len() && start > boxes[index].first as usize)
                } else {
                    None
                };
                let led = |edges: bool| if edges { AFTER_START } else { 0 };
                let mut above = leads.map_or(0, led);
                if (plan == NONE || marks[next as usize] == 0 && column_lines(self.own_style(laid.node)))
                    && before.get() == 0
                    && matches!(self.own_style(laid.node).direction, FlexDirection::Column | FlexDirection::ColumnReverse)
                    && let kept = self.kept_before(&laid, next as usize, own_order, marks)
                    && kept > 0.0
                {
                    let top = boxes[index].y + self.ws.records[child as usize].y - content_top - kept;
                    items.try_reserve(1).map_err(|_| FlexError::AllocationFailed)?;
                    items.push(ColumnItem { top, height: kept, flags: above, ..rest_piece() });
                    above = if leads.is_some() { AFTER_START } else { 0 };
                }
                let item = items.len();
                if plan != NONE && self.own_style(laid.node).display == Display::Table {
                    let scan = &mut open.last_mut().expect("an open box").grid;
                    self.empty_grid(&laid, (index, child), content_top, boxes, items, scan)?;
                }
                visit(self, child, index as u32, origin, boxes, items, &mut open, spanners, (&mut absolutes, parallels.as_deref_mut()))?;
                if above != 0
                    && let Some(piece) = items.get_mut(item).filter(|piece| piece.flags & MARGIN_FITS != 0)
                {
                    piece.flags |= above;
                }
            } else {
                open.pop();
                if set != NONE
                    && let Some(found) = parallels.as_deref_mut()
                {
                    let bottom = boxes[index].y - content_top + laid.height;
                    found.close(items, boxes, set as usize, bottom)?;
                }
                let in_parallel = open.last().is_some_and(|own| own.plan != NONE);
                let emptied = plan != NONE
                    && items.len() as u32 != boxes[index].first
                    && self.push_empty_rows(&laid, boxes[index].y - content_top, f64::INFINITY, items)?;
                // A box whose children are all absolute boxes broken on their own: cut as an empty block, its forced
                // breaks its own.
                if items.len() as u32 == boxes[index].first {
                    let flags = self.break_flags(laid.node);
                    let own = before.replace(0) | if flags & multicol_flags::AVOID_BREAK_INSIDE != 0 { TALL_AVOID } else { 0 };
                    self.empty_pieces(&laid, boxes[index].y - content_top, (own, flags & AFTER), bound, items)?;
                    let end = boxes.len() as u32;
                    let closed = &mut boxes[index];
                    (closed.last, closed.end) = (items.len() as u32, end);
                    continue;
                }
                // What its content overflows of a box that clips it in the block direction, no further than its end.
                if self.style(laid.node).overflow_y() == Overflow::Clip {
                    let first = boxes[index].first as usize;
                    let bottom = boxes[index].y - content_top + laid.height;
                    clip_overflow(&mut items[first..], bottom);
                    if let Some(found) = parallels.as_deref_mut() {
                        found.clip(first, bottom);
                    }
                }
                // Its block-end border and padding: a piece of their own after its last child's (step 2c), and its
                // height past its content before them.
                let tail = self.tail_of(&laid);
                let end = boxes[index].y - content_top + laid.height - tail;
                // The lowest bottom of its pieces, and of those of no float (`IN_FLOAT`).
                let own = &items[boxes[index].first as usize..];
                let (lowest, in_flow) = own.iter().fold((f64::NEG_INFINITY, f64::NEG_INFINITY), |(all, laid), item| {
                    (all.max(item.bottom()), if item.flags & IN_FLOAT == 0 { laid.max(item.bottom()) } else { laid })
                });
                // (After a box whose content overflows it, its content ends where that box does: `Filling::resume_at`.)
                let resumed = parallels
                    .as_deref()
                    .and_then(|found| found.resumes.last().filter(|&&(item, ..)| item as usize == items.len()))
                    .map(|&(_, from, _)| from)
                    .or_else(|| items.last().filter(|_| emptied).map(ColumnItem::bottom));
                let mut at_end = false;
                let content = items.len() - 1;
                let rest = match resumed {
                    Some(from) => (end > from + 1e-9).then(|| ColumnItem { top: from, height: end - from, ..rest_piece() }),
                    None => rest_after(own.last(), lowest, end, true),
                };
                let rest = rest.or_else(|| {
                    at_end = true;
                    end_piece(self.holds_height(&laid), own, end)
                });
                if let Some(mut rest) = rest {
                    let least = if self.holds_height(&laid).is_none() { OWN_HEIGHT_LEAST } else { 0 };
                    (rest.flags, rest.line) = (OWN_HEIGHT | least | rest.flags & OWN_HEIGHT_MOST, boxes[index].first);
                    // (A piece of no height at its end is now its last: the breaks after its last piece go after it, as
                    // they did with no such piece; WPT css-break `flexbox/multi-line-column-flex-fragmentation-024`,
                    // a flex line's `break-after: avoid`.)
                    if at_end && tail <= 0.0 {
                        let last = items.len() - 1;
                        rest.flags |= items[last].flags & AFTER;
                        items[last].flags &= !AFTER;
                    }
                    let table = &self.own_style(laid.node).table;
                    if self.own_style(laid.node).display == Display::Table && !table.collapse && rest.height <= table.spacing_y + 1e-6 {
                        rest.flags |= SPACING;
                    }
                    // (Its own bottom margin after it, as after its block-end border and padding.)
                    rest.margin_after = if tail > 0.0 { 0.0 } else { laid.margins.bottom };
                    items.try_reserve(1).map_err(|_| FlexError::AllocationFailed)?;
                    items.push(rest);
                }
                // Content below its border box's end: what follows goes on from that end (`Filling::resume_at`), and so
                // do its block-end border and padding, where its block size ends whatever overflows it, as Blink's
                // fragments consume a box's block size (`FinishFragmentation`; Chromium 152, WPT css-break
                // `block-max-height-001b`: a box 152 high whose child is 202 high, in columns 70 high, ends in the
                // third, the child in the fourth); not for a flex container broken in parallel nor in a set (what follows a
                // set goes on below its lowest flow). A row of one cell is no set (`ALONE`; WPT css-break
                // `table/section-with-overflow-001`: a footer after a row 40 high whose cell's child overflows it).
                let own_end = boxes[index].y - content_top + laid.height;
                let flex = |own: &BoxRecord| self.own_style(own.node).display == Display::Flex;
                let in_set = parallels.as_deref().is_some_and(|found| !found.open.is_empty()) || plan != NONE && flex(&laid) && self.rows_of(&laid).is_none();
                let overflows = !in_set && lowest > own_end + 1e-9;
                if lowest > own_end + 1e-9 && self.holds_height(&laid).is_some() {
                    let first = &mut items[boxes[index].first as usize];
                    let height = own_end - first.top;
                    first.held = if first.held > 0.0 { first.held.min(height) } else { height };
                }
                let own_tail = u32::try_from(items.len()).map_err(|_| FlexError::AllocationFailed)?;
                // (Not past floats alone: what clears them is below them.)
                let told = passed_end(self.holds_height(&laid).filter(|_| !in_set), in_flow, end);
                if let Some(told) = told {
                    items.try_reserve(1).map_err(|_| FlexError::AllocationFailed)?;
                    let margin_after = if tail > 0.0 { 0.0 } else { laid.margins.bottom };
                    items.push(ColumnItem { margin_after, flags: OWN_HEIGHT, line: boxes[index].first, ..told });
                }
                if tail > 0.0 {
                    items.try_reserve(1).map_err(|_| FlexError::AllocationFailed)?;
                    items.push(ColumnItem::tail(end, tail, laid.margins.bottom, 0));
                }
                // A forced break after its last child is after it: its own height and its block-end edges come first
                // (Chromium 152, probed: a block 50 high whose last child, 10 high, has one is 50 high in the same column).
                if items.len() - 1 > content {
                    let forced = items[content].flags & multicol_flags::BREAK_AFTER;
                    items[content].flags &= !forced;
                    let last = items.len() - 1;
                    items[last].flags |= forced;
                }
                if let Some(found) = parallels.as_deref_mut()
                    && overflows
                {
                    let next = u32::try_from(items.len()).map_err(|_| FlexError::AllocationFailed)?;
                    for (item, from) in [(own_tail, end), (next, own_end)] {
                        if item == next || tail > 0.0 || told.is_some() {
                            // (The outermost box's end, of boxes that end together.)
                            if found.resumes.last().is_some_and(|&(last, ..)| last == item) {
                                found.resumes.pop();
                            }
                            found.resumes.try_reserve(1).map_err(|_| FlexError::AllocationFailed)?;
                            found.resumes.push((item, from, in_flow <= own_end + 1e-9));
                        }
                    }
                }
                // A float's pieces (`IN_FLOAT`).
                if self.floating(laid.node) {
                    for item in &mut items[boxes[index].first as usize..] {
                        item.flags |= IN_FLOAT;
                    }
                }
                let end = boxes.len() as u32;
                let closed = &mut boxes[index];
                closed.last = items.len() as u32;
                closed.end = end;
                let after = closed.after;
                // Edges that are a piece of their own break with the first row or item after them too (Chromium 152, probed: a
                // grid whose first item has `break-before: column` starts in the next column, that item in the one after it).
                if let Some([head, next, ..]) = items.get_mut(closed.first as usize..)
                    && self.head_apart(&laid).is_some()
                {
                    head.flags |= next.flags & multicol_flags::BREAK_BEFORE;
                }
                // One with none of its own, under the edges of the boxes around it: it goes on whole with what is kept whole in
                // it (Chromium 152, probed: a grid in a box of 20 of padding, its first item too high under them).
                if self.parts_edges(laid.node)
                    && items.get(closed.first as usize + 1).is_some_and(|next| next.flags & UNDER_EDGES != 0)
                    && self.head_of(&laid) <= 0.0
                {
                    closed.first += 1;
                }
                // (A split box that avoids breaks inside it is taller than the columns: `TALL_AVOID`.)
                if self.break_flags(laid.node) & multicol_flags::AVOID_BREAK_INSIDE != 0
                    && let Some(first) = items.get_mut(closed.first as usize)
                {
                    first.flags |= TALL_AVOID;
                }
                if let Some(last) = items.last_mut()
                    && closed.last > closed.first
                {
                    last.flags |= after;
                    // An item of a container broken in parallel ends with its own block-end margin, as Blink places
                    // an item (`Parallels::close`; WPT css-break `flexbox/single-line-row-flex-fragmentation-040`).
                    if in_parallel {
                        last.margin_after = last.margin_after.max(laid.margins.bottom);
                    }
                }
            }
        }
        Ok(())
    }

    /// The container's first and last baselines once its content is in its columns, from its border box's top (as
    /// `place_pieces` placed the pieces; none when nothing in its columns or spanners has one): the highest first
    /// baseline of its columns and spanners and the lowest last one, as Blink's `ColumnLayoutAlgorithm` propagates its
    /// fragments' (`PropagateBaselineFromChild`; Chromium 152, WPT css-multicol `baseline-002`: of a line below a block
    /// in the first column and one at the second's top, the second's). A line gives its own baseline; a box kept whole
    /// its record's, in the column the piece holding it goes to; so does a flex, grid or table box the columns break,
    /// its content none (its baselines are its own algorithm's); a float and an absolute box none, nor what they hold.
    fn column_baselines(
        &self,
        boxes: &[ColumnBox],
        (items, runs): (&[ColumnItem], &[RunPiece]),
        (placement, tops): (&[(u32, u32)], &[Tops]),
        rows: &[RowPlan],
        placed: &Placed,
    ) -> Result<[Option<f64>; 2], FlexError> {
        let mut found: [Option<f64>; 2] = [None, None];
        let row_at = |item: usize| rows.partition_point(|row| (row.end as usize) <= item).min(rows.len().saturating_sub(1));
        // The single column's `y` (from the content box's top) of piece `item`, in its column: the last of those a
        // piece cut across columns goes to whose top is above `y`.
        let place = |item: usize, y: f64| -> Option<f64> {
            let &(start, end) = placement.get(item)?;
            let row = rows.get(row_at(item))?;
            let in_row = tops.get(row.tops_start as usize..row.tops_end as usize)?;
            let (mut low, mut high) = (start, end.max(start));
            while low < high {
                let middle = low + (high - low).div_ceil(2);
                if top_of(in_row, middle) <= y + 1e-9 {
                    low = middle;
                } else {
                    high = middle - 1;
                }
            }
            Some(placed.y_in(tops, row, low, y + placed.content_top))
        };
        let take = |found: &mut [Option<f64>; 2], which: usize, y: Option<f64>| {
            if let Some(y) = y.filter(|y| y.is_finite()) {
                found[which] = Some(found[which].map_or(y, |own| if which == 0 { own.min(y) } else { own.max(y) }));
            }
        };
        // The piece of `first..last` a block offset is in (from the content box's top).
        let piece_at = |first: usize, last: usize, y: f64| {
            first + items[first..last].partition_point(|item| item.bottom() <= y + 1e-9).min(last - first - 1)
        };
        // Whether a box gives no baseline, nor what it holds (`skipped`), or gives its own for what it holds.
        let container = |laid_box: &ColumnBox| {
            laid_box.split
                && matches!(
                    self.own_style(self.ws.records[laid_box.record as usize].node).display,
                    Display::Flex
                        | Display::Grid
                        | Display::Table
                        | Display::TableRowGroup
                        | Display::TableHeaderGroup
                        | Display::TableFooterGroup
                        | Display::TableRow
                )
        };
        let mut skipped: Vec<bool> = Vec::new();
        skipped.try_reserve(boxes.len()).map_err(|_| FlexError::AllocationFailed)?;
        for laid_box in boxes {
            let record = &self.ws.records[laid_box.record as usize];
            let parent = boxes.get(laid_box.parent as usize);
            let skip = parent.is_some_and(|parent| skipped.get(laid_box.parent as usize).copied().unwrap_or(true) || container(parent))
                || laid_box.inline
                || record.node == NONE
                || record.flags & PENDING != 0
                || self.laid_absolute(record)
                || self.floating(record.node);
            skipped.push(skip);
            if skip {
                continue;
            }
            let (high, low) = (record.first_baseline(), self.ws.last_baseline(record));
            if laid_box.spanner {
                let top = placed.content_top + laid_box.span_top;
                take(&mut found, 0, high.map(|high| top + high));
                take(&mut found, 1, low.map(|low| top + low));
                continue;
            }
            let (first, last) = (laid_box.first as usize, (laid_box.last as usize).min(items.len()));
            if last <= first {
                continue;
            }
            if laid_box.lines != NONE {
                let Some(set) = self.ws.line_sets.get(laid_box.lines as usize) else {
                    continue;
                };
                let lines = self.ws.line_boxes.get(set.start as usize..set.start as usize + set.count as usize).unwrap_or(&[]);
                for (line, &[top, _, baseline]) in lines.iter().enumerate().take(last - first) {
                    let y = (!baseline.is_nan()).then(|| place(first + line, items[first + line].top + items[first + line].lead + baseline - top)).flatten();
                    take(&mut found, 0, y);
                    take(&mut found, 1, y);
                }
            } else if !laid_box.split || container(laid_box) {
                let y = laid_box.y - placed.content_top;
                take(&mut found, 0, high.and_then(|high| place(piece_at(first, last, y + high), y + high)));
                take(&mut found, 1, low.and_then(|low| place(piece_at(first, last, y + low), y + low)));
            }
        }
        for run in runs {
            if boxes.get(run.parent as usize).is_some_and(|parent| skipped.get(run.parent as usize).copied().unwrap_or(true) || container(parent)) {
                continue;
            }
            let lines = self.ws.line_boxes.get(run.lines as usize..run.lines as usize + run.count as usize).unwrap_or(&[]);
            for (line, &[top, _, baseline]) in lines.iter().enumerate() {
                let item = run.first as usize + line;
                if let Some(piece) = items.get(item).filter(|_| !baseline.is_nan()) {
                    let y = place(item, piece.top + piece.lead + baseline - top);
                    take(&mut found, 0, y);
                    take(&mut found, 1, y);
                }
            }
        }
        Ok(found)
    }

    /// Moves the collected boxes to their columns (the pieces' `placement`, each row's columns' `tops`, the `rows`): a
    /// box in one column moves with it; a box in several fragments is their union, as Edge's `getBoundingClientRect`
    /// (in each row it is in, from its first column there to its last: its first fragment from where the single column
    /// put it, its last to where it ends, the others the row's height); a spanner goes across the content box below
    /// the row before it. The children of a split box are copies placed again from it (records below a box are shared
    /// with the layout cache, so are never changed in place); a container's own children are its placed copies,
    /// changed in place.
    fn place_pieces(
        &mut self,
        boxes: &mut [ColumnBox],
        (items, pieces): (&[ColumnItem], &mut [RunPiece]),
        placement: &[(u32, u32)],
        tops: &[Tops],
        rows: &[RowPlan],
        placed: &Placed,
        (orders, own_statics): (&[u32], &mut [OwnStatic]),
    ) -> Result<Vec<ColumnRun>, PassError> {
        let Placed { columns, content_top, content_left, .. } = *placed;
        // The layout identities given below (a split box's children's list, a cut empty block's entry) start where
        // the list of children ends; so does an empty record's made before, with nothing in it: one entry first, that
        // no record counts, so that none of them is the same (audit of step 2c, C2: a block 10 high after an empty
        // block cut in two was painted with that block's fragments).
        if self.ws.record_children.len() >= NONE as usize {
            return Err(allocation_failed());
        }
        push(&mut self.ws.record_children, NONE)?;
        let pitch = columns.width + columns.gap;
        // With `column-wrap`, a column goes below the row before at its place in its own row (`Placed::lift`).
        let lift = |row: &RowPlan, column: u32| placed.lift(row, column);
        // (In the container's frame, from its inline start: `share_own_lines`.)
        let shift = |row: &RowPlan, column: u32| placed.shift(row, column, pitch);
        // The row of piece `item` (rows hold the pieces in order, an empty one none), and of a row's columns.
        let row_at = |item: u32| rows.partition_point(|row| row.end <= item).min(rows.len().saturating_sub(1));
        let flow_in = |row: &RowPlan, column: u32| top_of(&tops[row.tops_start as usize..row.tops_end as usize], column);
        // A column's top in the single column, less how far below the first row its own row is: what a piece in it
        // moves up by.
        let top_in = |row: &RowPlan, column: u32| flow_in(row, column) - lift(row, column);
        // Where the single column's `y` goes in `column` of `row`, from the container's border-box origin.
        let y_in = |row: &RowPlan, column: u32, y: f64| placed.y_in(tops, row, column, y);
        // Where piece `item` of `row` ends in `column` (a spanner after it ends the row there: Edge 158 ends a box's
        // last fragment before a spanner with its content, not at the row's end).
        let piece_end = |row: &RowPlan, column: u32, item: u32| {
            layout_unit(content_top + row.row_top + items[item as usize].bottom() - top_in(row, column))
        };
        // The box of the row of columns `column` is in, as high as its content goes in the last one.
        let row_box = |row: &RowPlan, column: u32| {
            let top = layout_unit(content_top + row.row_top + lift(row, column));
            (top, top + placed.row_height(row, column, row.height))
        };
        // The pieces not to be cut that overflow their columns: each with its column, where it ends, and the innermost box of a
        // block size of its own it is in, which ends there whatever overflows it.
        let mut overflows: Vec<(u32, u32, f64, u32)> = Vec::new();
        for (piece, _) in items.iter().enumerate().filter(|(_, item)| !item.sliceable && item.height > 0.0 && item.group == NONE) {
            let (row, column) = (&rows[row_at(piece as u32)], placement[piece].0);
            let down = piece_end(row, column, piece as u32);
            if down > row_box(row, column).1 + 1e-6 {
                overflows.try_reserve(1).map_err(|_| allocation_failed())?;
                overflows.push((piece as u32, column, down, NONE));
            }
        }
        let rows_of = rows;
        if !overflows.is_empty() {
            for (index, own) in boxes.iter().enumerate().filter(|(_, own)| own.last > own.first) {
                let from = overflows.partition_point(|&(piece, ..)| piece < own.first);
                if overflows.get(from).is_some_and(|&(piece, ..)| piece < own.last)
                    && (own.split || own.lines != NONE)
                {
                    // (Nor does a grid or a line count what overflows its rows: `OVER_ROW`.)
                    let record = &self.ws.records[own.record as usize];
                    let holds = self.holds_height(record).is_some();
                    let rows = matches!(self.own_style(record.node).display, Display::Grid | Display::Flex);
                    // (One that ends lower goes on in the next column: it is as high as that piece here.)
                    let bottom = own.y + own.height - content_top;
                    let ends = |piece: u32| {
                        let row = &rows_of[row_at(piece)];
                        let item = &items[piece as usize];
                        holds && bottom - row.row_top + row.delta < item.bottom() - 1e-6 || rows && item.flags & OVER_ROW != 0
                    };
                    overflows[from..].iter_mut().take_while(|(piece, ..)| *piece < own.last).filter(|(piece, ..)| ends(*piece)).for_each(|piece| piece.3 = index as u32);
                }
            }
        }
        // Those of one box, by their row and column, for its fragments.
        let mut own_overflows: Vec<(u32, u32, f64)> = Vec::new();
        // Whether a box whose last piece is `piece` ends with `column`, though it would go down to `bottom`: a piece that may be
        // cut goes no further than its column.
        let ends_cut = |row: &RowPlan, column: u32, piece: u32, bottom: f64| {
            items[piece as usize].sliceable && items[piece as usize].flags & CLIPPED == 0 && placement[piece as usize].1 == column && bottom > row_box(row, column).1 + 1e-6
        };
        // What of a box `text-box-trim` takes: over its first line when that starts a column, under its last one when it
        // ends one it does not fit in whole (`trim_costs`).
        let trimmed = |laid_box: &ColumnBox| {
            if laid_box.inline || laid_box.last <= laid_box.first || laid_box.last as usize > items.len() {
                return [0.0; 2];
            }
            let (first, last) = (laid_box.first as usize, laid_box.last as usize - 1);
            let (item, end) = (&items[first], &items[last]);
            let mut taken = [0.0; 2];
            if item.trims[0] != 0.0 && !item.trimmed {
                let row = &rows[row_at(laid_box.first)];
                if laid_box.first > row.first && (flow_in(row, placement[first].0) - (item.top - item.clone_head)).abs() < 1e-6 {
                    taken[0] = item.trims[0];
                }
            }
            if end.trims[1] != 0.0 && (laid_box.y + laid_box.height - content_top - end.bottom()).abs() < 1e-6 {
                let row = &rows[row_at(last as u32)];
                if end.bottom() + end.clone_tail + end.trims[1] - flow_in(row, placement[last].1) > row.height + 1e-6 {
                    taken[1] = end.trims[1];
                }
            }
            taken
        };
        // Each box's new border box, from the container's border-box origin, and its runs of fragments: (row, first
        // column, last column, last piece) in `spans[runs[box].0..runs[box].1]`.
        let mut rects: Vec<Rect> = Vec::new();
        rects.try_reserve(boxes.len()).map_err(|_| allocation_failed())?;
        // How high each was laid out.
        let mut heights: Vec<f64> = Vec::new();
        heights.try_reserve(boxes.len()).map_err(|_| allocation_failed())?;
        heights.extend(boxes.iter().map(|own| self.ws.records[own.record as usize].height));
        let mut runs: Vec<(u32, u32)> = Vec::new();
        runs.try_reserve(boxes.len()).map_err(|_| allocation_failed())?;
        let mut spans: Vec<(u32, u32, u32, u32)> = Vec::new();
        let mut parts: Vec<(u32, u32, u32, u32)> = Vec::new();
        // How many spanners are before each box in the tree: a box after `k` of them starts in row `k`, and one that
        // holds some goes on in the rows after them.
        let mut spanners_before: Vec<u32> = Vec::new();
        if rows.len() > 1 {
            spanners_before.try_reserve(boxes.len() + 1).map_err(|_| allocation_failed())?;
            let mut count = 0u32;
            for laid_box in boxes.iter() {
                spanners_before.push(count);
                count += u32::from(laid_box.spanner);
            }
            spanners_before.push(count);
        }
        // Where an empty box ends in its first of two columns, above its block-end border and padding, which go on whole, and so
        // do the blocks around it whose own fit there (Chromium 152, probed: 70 down columns 100 high, one 20 high over 60 of
        // padding, and the block that holds it, are 20 high in the first); NaN for the others, which reach the column's end.
        let ended_above = |laid_box: &ColumnBox, piece: usize| {
            !laid_box.split && laid_box.lines == NONE && items[piece].tail && items[piece].flags & EMPTY != 0
        };
        let mut cuts: Vec<f64> = Vec::new();
        if items.iter().any(|item| item.tail && item.flags & EMPTY != 0) {
            cuts.try_reserve(boxes.len()).map_err(|_| allocation_failed())?;
            cuts.resize(boxes.len(), f64::NAN);
            for index in 0..boxes.len() {
                let (above, end) = (boxes[index].first as usize, boxes[index].last as usize);
                if boxes[index].spanner || end != above + 2 || !ended_above(&boxes[index], above + 1) || row_at(boxes[index].first) != row_at(boxes[index].last - 1) {
                    continue;
                }
                let row = &rows[row_at(boxes[index].first)];
                let columns = (placement[above].0, placement[above].0 + 1);
                // (Cut itself, what is above them goes to the column's end.)
                if placement[above].1 != columns.0 {
                    continue;
                }
                let (cut, row_bottom) = (piece_end(row, columns.0, above as u32), row_box(row, columns.0).1);
                let mut around = index;
                while let Some(own) = boxes.get(around).filter(|own| (placement[own.first as usize].0, placement[own.last as usize - 1].1) == columns) {
                    let laid = &self.ws.records[own.record as usize];
                    if around != index {
                        let style = self.own_style(laid.node);
                        let stacks = style.display == Display::Block || style.display == Display::Flex && style.direction == FlexDirection::Column;
                        if !stacks || own.lines != NONE || self.holds_height(laid).is_some() || cut + self.tail_of(laid) > row_bottom + 1e-9 {
                            break;
                        }
                    }
                    cuts[around] = cut;
                    around = own.parent as usize;
                }
            }
        }
        for (index, laid_box) in boxes.iter().enumerate() {
            let box_index = index as u32;
            let cut = cuts.get(index).copied().unwrap_or(f64::NAN);
            let laid = self.ws.records[laid_box.record as usize];
            let from = spans.len() as u32;
            // The rows a box that holds spanners is in, from the one it starts in to the one after its last spanner.
            let spanned = spanners_before
                .get(index)
                .zip(spanners_before.get(laid_box.end as usize))
                .map(|(&first, &last)| (first as usize, last as usize))
                .filter(|&(first, last)| !laid_box.spanner && first < last && last < rows.len());
            if laid_box.spanner {
                runs.push((from, from));
                rects.push(Rect {
                    x: layout_unit(content_left + laid.margins.left) + laid_box.span_shift.0,
                    y: layout_unit(content_top + laid_box.span_top) + laid_box.span_shift.1,
                    width: laid.width,
                    height: laid.height,
                });
                continue;
            }
            // A table's repeated footer whose grid goes on past the column it starts in: at the end of that column, its
            // first fragment (Blink 158 gives a repeated section the box of its first; WPT css-break
            // `table/repeated-section/header-footer`: the footer 20 high of a block 240 high, in columns 100 high, 80
            // down the first).
            if laid_box.repeated[0] != NONE
                && laid_box.last > laid_box.first
                && let Some(&(column, _)) = placement.get(laid_box.repeated[0] as usize)
                && row_at(laid_box.repeated[0]) == row_at(laid_box.first)
                && placement[laid_box.first as usize].0 > column
            {
                let row = &rows[row_at(laid_box.repeated[0])];
                let table = laid_box.parent as usize;
                let y = match self.table_grid_end(&boxes[..], (table, index), column, placement) {
                    Some(piece) => {
                        let style = self.own_style(self.ws.records[boxes[table].record as usize].node);
                        piece_end(row, column, piece) + if style.table.collapse { 0.0 } else { style.table.spacing_y.max(0.0) }
                    }
                    None => row_box(row, column).1 - laid.height,
                };
                runs.push((from, from));
                rects.push(Rect { x: layout_unit(laid_box.x + shift(row, column)), y: layout_unit(y), width: laid.width, height: laid.height });
                continue;
            }
            // A box around spanners alone: its fragments are all empty but for its block-start border and padding, and
            // the union keeps the last (`union_of`; Chromium 152, probed; WPT css-multicol
            // `multicol-span-all-015`: a block around a spanner is its empty fragment below it).
            if laid_box.last <= laid_box.first
                && let Some((first, last)) = spanned
            {
                let head = self.head_of(&laid);
                let mut union = None;
                for row in first..=last {
                    let top = if row == first { y_in(&rows[row], 0, laid_box.y) } else { row_box(&rows[row], 0).0 };
                    let left = shift(&rows[row], 0);
                    union_of(&mut union, [left, left, top, top + if row == first { head } else { 0.0 }], laid.width);
                }
                let [left, right, top, bottom] = union.unwrap_or_default();
                runs.push((from, from));
                rects.push(Rect { x: layout_unit(laid_box.x + left), y: top, width: right - left + laid.width, height: (bottom - top).max(0.0) });
                continue;
            }
            if laid_box.last <= laid_box.first {
                // No pieces: where the single column put it, in the first column of its row; an absolute box an
                // ancestor lays out in the column the piece before it in its parent ends in, else the one its
                // parent's first piece starts in (`placeholder`: Blink lays its static position out in the
                // fragmentainer its parent's layout reached it in).
                let first = laid_box.first as usize;
                let (index, column) = match boxes.get(laid_box.parent as usize) {
                    // (A grid's is in the grid's box, whatever is before it: where the grid starts.)
                    Some(parent) if self.grid_placeholder(&laid, parent.record) && (parent.first as usize) < placement.len() => {
                        (row_at(parent.first), placement[parent.first as usize].0)
                    }
                    Some(parent) if laid.flags & PENDING != 0 && first > parent.first as usize && first <= placement.len() => {
                        (row_at(laid_box.first - 1), placement[first - 1].1)
                    }
                    Some(_) if laid.flags & PENDING != 0 && first < placement.len() => (row_at(laid_box.first), placement[first].0),
                    _ => (row_at(laid_box.first), 0),
                };
                let row = &rows[index];
                // (Rows hold their columns in order, the first at 0.)
                let column = column.max(placement.get(row.first as usize).map_or(0, |&(start, _)| start));
                runs.push((from, from));
                rects.push(Rect {
                    x: layout_unit(laid_box.x + shift(row, column)),
                    y: y_in(row, column, match boxes.get(laid_box.parent as usize) {
                        Some(parent) if self.grid_placeholder(&laid, parent.record) => parent.y + laid.y,
                        _ => laid_box.y,
                    }),
                    width: laid.width,
                    height: laid.height,
                });
                continue;
            }
            // A nested multi-column container whose rows are not known yet (`BAND_PROBE`): in the column it starts in,
            // as it was laid out, until the columns are laid out again with its rows.
            if laid_box.band == BAND_PROBE {
                let row = &rows[row_at(laid_box.first)];
                let column = placement[laid_box.first as usize].0;
                runs.push((from, from));
                rects.push(Rect { x: layout_unit(laid_box.x + shift(row, column)), y: y_in(row, column, laid_box.y), width: laid.width, height: laid.height });
                continue;
            }
            let (first, last) = (laid_box.first, laid_box.last);
            let (row_first, row_last) = (row_at(first), row_at(last - 1));
            // A table's column of no width: its fragments are all empty, the last one where the first is in its column
            // (Chromium 152, probed: one 5 below its table's top is 5 below the top of the last column).
            if laid.width <= 0.0 && self.is_column(&laid) {
                let row = &rows[row_first];
                let (start, end) = (placement[first as usize].0, placement[last as usize - 1].1);
                runs.push((from, from));
                rects.push(Rect { x: layout_unit(laid_box.x + shift(&rows[row_last], end)), y: y_in(row, start, laid_box.y), width: 0.0, height: 0.0 });
                continue;
            }
            // A split box of no height whose content goes on in later columns: its fragments are all empty, and Blink's
            // union of a box's fragments skips an empty one but for the last (`gfx::RectF::Union`, in
            // `getBoundingClientRect`): the last, at the top of the column its content ends in (WPT css-break
            // `float-in-self-collapsing-block-000`: around a float broken in two columns, at the second's top).
            // (Its content's end, not its own past that: `passed_end`.)
            if laid.height <= 0.0 && laid_box.split && !laid_box.holds_runs {
                let content = (first as usize..last as usize).rev().find(|&piece| items[piece].flags & OWN_HEIGHT == 0 || items[piece].height > 0.0);
                let end = placement[content.unwrap_or(last as usize - 1)].1;
                if row_first != row_last || end > placement[first as usize].0 {
                    let row = &rows[row_last];
                    let (above, _) = self.clone_around(boxes, laid_box, items);
                    runs.push((from, from));
                    rects.push(Rect {
                        x: layout_unit(laid_box.x + shift(row, end)),
                        y: row_box(row, end).0 + above,
                        width: laid.width,
                        height: 0.0,
                    });
                    continue;
                }
            }
            // A box in one row of columns whose height is definite, or whose last piece goes on below its own end,
            // ends where its own block size runs out, each fragment but its last taking the rest of its column, not
            // where the single column put its end (Blink 158 fragments a box's block size, which only an automatic
            // height grows with its content: WPT css-break `flexbox/single-line-column-flex-fragmentation-008`, a box
            // 100 high whose item a break pushes on ends in its first column, the item going on in the second). Its
            // last column and bottom, from the container's border-box origin.
            // (A table's column has neither: along the rows.)
            let along = self.is_column(&laid);
            // (A table's parts grow with their content; but a cell that spans rows ends with its height when the row it starts
            // in did not grow with it: Chromium 152, probed.)
            let table_part = along || self.is_table_part(&laid);
            let kept = table_part
                && self.is_spanning(boxes, laid_box)
                && laid_box.height - laid.height > {
                    let row = &boxes[laid_box.parent as usize];
                    row.height - self.ws.records[row.record as usize].height + 1e-6
                };
            let definite = kept || !table_part && !matches!(self.style(laid.node).height, Length::Auto);
            let head = if along { 0.0 } else { self.head_of(&laid) };
            // In `clone` boxes: its fragments after its first start below their border and padding, those before its
            // last end above them; one of its own repeats its own in each fragment (Blink 158, WPT css-break
            // `box-decoration-break-clone-001`: a child 140 high in a box of 15 at both ends, 70 in each column).
            let (above, below) = self.clone_around(boxes, laid_box, items);
            let (own_head, own_tail) = match self.own_style(laid.node).box_sizing {
                BoxSizing::BorderBox => (0.0, 0.0),
                BoxSizing::ContentBox => self.own_clone(laid_box, items),
            };
            let [over, under] = trimmed(laid_box);
            let own_end = (row_first == row_last).then(|| {
                let row = &rows[row_first];
                let (start, end) = (placement[first as usize].0, placement[last as usize - 1].1);
                let bottom = laid_box.y + laid_box.height - content_top - row.row_top + row.delta;
                // (Its last piece with a height: an empty box after a bottom margin collapsed through it overflows
                // nothing.)
                let reached = items[first as usize..last as usize].iter().rev().find(|item| item.height > 0.0).map_or(f64::NEG_INFINITY, ColumnItem::bottom);
                let overflows = !table_part && bottom < reached - 1e-9;
                let row_height = placed.row_height(row, start, row.height);
                let per_row = placed.per_row(row);
                if !(definite || overflows) || start / per_row != end / per_row || row_height <= 0.0 {
                    return None;
                }
                // Each fragment but its last takes the rest of its column, or as far as a piece of the box overflows
                // it (a monolithic child taller than the room: WPT css-break `monolithic-overflow-005`, a box 100 high
                // around a child 300 high in columns 60 high ends in its first column), the first at least its
                // block-start border and padding (`fieldset-003`). Its own height, not what breaks among its items
                // grew it by (`flexbox/multi-line-row-flex-fragmentation-008`).
                let row_top = layout_unit(content_top + row.row_top + lift(row, start));
                let (mut left, mut piece) = (laid.height, first as usize);
                for column in start..=end {
                    let top = if column == start {
                        y_in(row, start, laid_box.y) + over
                    } else if above > 0.0 {
                        row_top + above
                    } else {
                        row_top
                    };
                    let room = if below > 0.0 { row_top + row_height - below } else { row_top + row_height };
                    let mut reach = room.max(if column == start { top + head } else { top });
                    while piece < last as usize && placement[piece].1 <= column {
                        if placement[piece].1 == column {
                            reach = reach.max(piece_end(row, column, piece as u32));
                        }
                        piece += 1;
                    }
                    // (An empty box ends there above its block-end border and padding, which go on whole.)
                    if piece > first as usize && piece < last as usize && ended_above(laid_box, piece) && placement[piece - 1].1 == column {
                        reach = piece_end(row, column, piece as u32 - 1);
                    }
                    let repeated = if column > start { own_head } else { 0.0 };
                    if left + repeated <= reach - top + 1e-9 {
                        return Some((column, top + left + repeated));
                    }
                    left -= reach - top - repeated - own_tail;
                }
                None
            });
            let own_end = own_end.flatten();
            // Its pieces in row `index`: (row, first column, last column, last piece), none when it has none there.
            // In its last row, a box whose last piece goes on below its own end (a child overflowing a `max-height`)
            // ends in the column its border box ends in, the overflow going on in columns of its own (Edge 158, WPT
            // css-break `block-max-height-001`: a box 160 high in columns 70 high ends in the third column, its child
            // 206 high in the fourth). The columns' tops grow with the columns: halved, not walked.
            let end_column = |row: &RowPlan, start: u32, end: u32, piece: u32| {
                if let Some((column, _)) = own_end {
                    return column;
                }
                let bottom = laid_box.y + laid_box.height - content_top - row.row_top + row.delta;
                if bottom >= items[piece as usize].bottom() - 1e-9 {
                    return end;
                }
                let (mut low, mut high) = (start, end);
                while low < high {
                    let middle = low + (high - low).div_ceil(2);
                    if flow_in(row, middle) < bottom {
                        low = middle;
                    } else {
                        high = middle - 1;
                    }
                }
                low
            };
            let span_of = |index: usize| {
                let row = &rows[index];
                let (low, high) = (first.max(row.first), last.min(row.end));
                (low < high).then(|| {
                    let (mut start, mut end) = (placement[low as usize].0, placement[high as usize - 1].1);
                    // (Pieces broken side by side, a flex line's or a grid row's, may end in an earlier column than the
                    // first starts: the box is in the columns from the first any of them is in to the last.)
                    if start > end {
                        let pieces = placement[low as usize..high as usize].iter();
                        (start, end) = pieces.fold((u32::MAX, 0), |(start, end), &(first, last)| (start.min(first), end.max(last)));
                    }
                    let end = if index == row_last { end_column(row, start, end, high - 1).max(start) } else { end };
                    (index as u32, start, end, high - 1)
                })
            };
            let (mut count, mut fragments) = (0usize, 0u64);
            let (mut first_span, mut last_span) = (None, None);
            for index in row_first..=row_last {
                if let Some(span) = span_of(index) {
                    for (_, start, end, _) in wrapped(span, placed.per_row(&rows[span.0 as usize])) {
                        count += 1;
                        fragments += u64::from(end - start) + 1;
                    }
                    first_span.get_or_insert(span.0);
                    last_span = Some(span.0);
                }
            }
            // Its runs of fragments, for the painter, when they are few: a box in more rows is drawn over the union of
            // them (the pre-audit of the nested spanners, S2: 120 nested blocks across 19 600 spanners kept 2.35
            // million runs, 321 MB).
            if count <= MAX_FRAGMENT_RUNS {
                spans.try_reserve(count).map_err(|_| allocation_failed())?;
                for span in (row_first..=row_last).filter_map(span_of).flat_map(|span| wrapped(span, placed.per_row(&rows[span.0 as usize]))) {
                    if table_part {
                        self.between_rows(boxes, index, span, placement, &mut spans);
                    } else {
                        spans.push(span);
                    }
                }
            }
            runs.push((from, spans.len() as u32));
            if fragments <= 1 && spanned.is_none() {
                let Some((index, column, _, _)) = first_span.and_then(|index| span_of(index as usize)) else {
                    return Err(allocation_failed());
                };
                let row = &rows[index as usize];
                let y = y_in(row, column, laid_box.y) + over;
                // (A table is as high as its rows and the border spacing its column's end leaves it: `SPACING`.)
                // (So is a box of one piece that a row's break made higher: `grow_pieces`.)
                let height = if table_part || !laid_box.split && laid_box.lines == NONE && last == first + 1 { laid_box.height } else { laid.height } - over - under;
                // (One that ends with its line or its row, which what is not to be cut overflows: `Filling::end_stretched`.)
                let height = if ends_cut(row, column, last - 1, y + height) { row_box(row, column).1 - y } else { height };
                rects.push(Rect { x: layout_unit(laid_box.x + shift(row, column)), y, width: laid.width, height });
                continue;
            }
            // The spacing of a row group's table, or a column's.
            let spacing = if table_part {
                let mut table = laid_box;
                while let Some(around) = boxes.get(table.parent as usize).filter(|_| self.own_style(self.ws.records[table.record as usize].node).display != Display::Table) {
                    table = around;
                }
                let style = self.own_style(self.ws.records[table.record as usize].node);
                if style.table.collapse || style.display != Display::Table { 0.0 } else { style.table.spacing_y.max(0.0) }
            } else {
                0.0
            };
            // The union of its fragments (`union_of`), those of the rows between its spanners with none of its pieces
            // empty at their tops (its first, from its top with its block-start border and padding); and its last
            // one's column, top and bottom.
            let mut union = None;
            let mut last_fragment = None;
            let (from_row, to_row) = spanned.map_or((row_first, row_last), |(first, last)| (first.min(row_first), last.max(row_last)));
            let mut parts_at = 0usize;
            own_overflows.clear();
            let past = overflows[overflows.partition_point(|&(piece, ..)| piece < first)..].iter().take_while(|&&(piece, ..)| piece < last);
            for &(piece, column, down, _) in past.filter(|&&(.., within)| within == NONE || within < box_index) {
                own_overflows.try_reserve(1).map_err(|_| allocation_failed())?;
                own_overflows.push((row_at(piece) as u32, column, down));
                #[cfg(test)]
                OVERFLOWS_READ.set(OVERFLOWS_READ.get() + 1);
            }
            own_overflows.sort_by_key(|&(row, column, _)| (row, column));
            for row_index in from_row..=to_row {
                if spanned.is_some() && span_of(row_index).is_none() {
                    let row = &rows[row_index];
                    let top = if parts_at == 0 { y_in(row, 0, laid_box.y) } else { row_box(row, 0).0 };
                    let bottom = top + if parts_at == 0 { head } else { 0.0 };
                    let left = shift(row, 0);
                    union_of(&mut union, [left, left, top, bottom], laid.width);
                    last_fragment = Some((left, top, bottom));
                    parts_at += 1;
                }
                parts.clear();
                for part in span_of(row_index).into_iter().flat_map(|span| wrapped(span, placed.per_row(&rows[span.0 as usize]))) {
                    if table_part {
                        self.between_rows(boxes, index, part, placement, &mut parts);
                    } else {
                        parts.push(part);
                    }
                }
                for &(index, start, end, piece) in &parts {
                    let at = parts_at;
                    parts_at += 1;
                    let row = &rows[index as usize];
                    let (row_top, row_bottom) = row_box(row, start);
                    let (a, b) = (shift(row, start), shift(row, end));
                    let first_top = if at == 0 { y_in(row, start, laid_box.y) + over } else { row_top };
                    // A part that a row's end cuts (column-wrap) ends there.
                    let last_bottom = if piece == NONE {
                        row_bottom
                    } else if table_part && piece + 1 < last {
                        // (The spacing below its last row there with it, as far as the column goes: Chromium 152, probed.)
                        (piece_end(row, end, piece) + spacing).min(row_bottom - below)
                    } else if Some(index) == last_span {
                        own_end.map_or_else(|| y_in(row, end, laid_box.y + laid_box.height) - under, |(_, bottom)| bottom)
                    } else {
                        piece_end(row, end, piece)
                    };
                    let told = own_end.is_some() && Some(index) == last_span;
                    let last_bottom = if piece != NONE && !told && ends_cut(row, end, piece, last_bottom) { row_bottom - below } else { last_bottom };
                    // (Its last fragment empty, at the top of the column a forced break starts: left out, `union_of`.)
                    let bare = if above > 0.0 { row_top + above } else { row_top };
                    let (end, last_bottom, b) = if end > start && laid.width > 0.0 && last_bottom <= bare + 1e-9 && (end > start + 1 || first_top < row_bottom) {
                        (end - 1, row_bottom - below, shift(row, end - 1))
                    } else {
                        (end, last_bottom, b)
                    };
                    let several = end > start;
                    // (Within the border and padding of the `clone` boxes around it.)
                    let (row_top, row_bottom) =
                        if above > 0.0 || below > 0.0 { (row_top + above, row_bottom - below) } else { (row_top, row_bottom) };
                    let top = if several { first_top.min(row_top) } else { first_top };
                    let ended = if end == start + 1 && !cut.is_nan() { cut } else { row_bottom };
                    let mut bottom = if several { last_bottom.max(ended) } else { last_bottom };
                    last_fragment = Some((b, if several { row_top } else { first_top }, last_bottom));
                    // Its block-start border and padding are not broken: a first fragment at a column's top overflows it
                    // with them (Blink 158, WPT css-break `fieldset-003`: a border 60 wide in columns 40 high). But for a
                    // grid container's, a piece of their own.
                    if at == 0 && several && !self.head_apart(&laid).is_some_and(|head| head.sliceable) {
                        bottom = bottom.max(first_top + head);
                    }
                    // And what of it is not to be cut and overflows a column before its last (WPT css-break
                    // `grid/monolithic-overflow-005`, `-006`).
                    if several {
                        let from = own_overflows.partition_point(|&(row, column, _)| (row, column) < (index, start));
                        let own = own_overflows[from..].iter().take_while(|&&(row, column, _)| (row, column) < (index, end));
                        for &(.., down) in own {
                            bottom = bottom.max(down);
                            #[cfg(test)]
                            OVERFLOWS_READ.set(OVERFLOWS_READ.get() + 1);
                        }
                    }
                    union_of(&mut union, [a.min(b), a.max(b), top, bottom], laid.width);
                }
            }
            // A split box of no width: its fragments are all empty, and the union keeps the last, as for one of no
            // height above (WPT css-break `flexbox/multi-line-row-flex-fragmentation-005`: an item of no width stretched
            // 400 high in four columns 100 high is its fourth fragment).
            if laid.width <= 0.0
                && let Some((x, top, bottom)) = last_fragment
            {
                rects.push(Rect { x: layout_unit(laid_box.x + x), y: top, width: laid.width, height: (bottom - top).max(0.0) });
                continue;
            }
            let [left, right, top, bottom] = union.unwrap_or_default();
            rects.push(Rect {
                x: layout_unit(laid_box.x + left),
                y: top,
                width: right - left + laid.width,
                height: (bottom - top).max(0.0),
            });
        }
        // The container's own absolute boxes: in the column the box before them in their row ends in, where its own
        // block size runs out (its last fragment's, `own_end`), not where content overflowing it goes on; after a run,
        // in the column its last piece ends in; else in the row's first column (Blink 158 lays a multi-column
        // container's content out column by column, its absolute boxes' static positions where that layout reached
        // them, after a box at its end; WPT css-break `flexbox/flex-container-fragmentation-003`: after content that
        // ends in a fifth column of four, one there; `flexbox/single-line-column-flex-fragmentation-032`: after a
        // column flex container 50 high whose items a forced break pushes on to the second column, 50 down the first).
        for own in own_statics.iter_mut() {
            let Some(row) = rows.get(own.row as usize) else {
                continue;
            };
            let ended = runs
                .get(own.before as usize)
                .and_then(|&(from, to)| spans.get(from as usize..to as usize))
                .and_then(<[_]>::last)
                .filter(|&&(index, ..)| index == own.row)
                .map(|&(_, _, end, _)| end);
            let column = match ended {
                Some(end) if own.first > row.first => end,
                _ if own.first > row.first && (own.first as usize) <= placement.len() => placement[own.first as usize - 1].1,
                _ => placement.get(row.first as usize).filter(|_| row.end > row.first).map_or(0, |&(start, _)| start),
            };
            own.moved = Some([shift(row, column), row.delta - top_in(row, column), columns.width]);
        }
        for index in 0..boxes.len() {
            let rect = rects[index];
            let parent = boxes[index].parent;
            let current = boxes[index].record;
            let own = &spans[runs[index].0 as usize..runs[index].1 as usize];
            let several = own.len() > 1 || own.first().is_some_and(|&(_, start, end, _)| end > start);
            let [over, under] = trimmed(&boxes[index]);
            // (Its lines are not where its new top would have them.)
            let moved = several || over != 0.0 && !own.is_empty();
            if parent == NONE {
                // A child of the container: its placed copy (moved by its relative offset: `relative_shift`).
                let (dx, dy) = if boxes[index].spanner { (0.0, 0.0) } else { boxes[index].span_shift };
                let record = &mut self.ws.records[current as usize];
                (record.x, record.y, record.width, record.height) = (rect.x + dx, rect.y + dy, rect.width, rect.height);
            }
            if boxes[index].lines != NONE {
                // A block split between its lines (in one row: a spanner is never among its lines): its lines are
                // broken again in its first fragment and moved.
                // (One that holds absolute boxes of its run is placed again unmoved: their copies, `run_absolutes`.)
                if (moved || boxes[index].end as usize > index + 1) && !own.is_empty() {
                    let (row, first, _, _) = own[0];
                    let row = &rows[row as usize];
                    let top_of = |column: u32| top_in(row, column);
                    let flow_top = |column: u32| flow_in(row, column);
                    let shift = |column: u32| shift(row, column);
                    let moves =
                        Moves { first, placement, items, shift: &shift, top_of: &top_of, flow_top: &flow_top, delta: row.delta };
                    self.place_lines(&boxes[index], rect, &moves)?;
                }
            } else if boxes[index].split {
                // A split box's children, copied and placed again from its new border box.
                let start = self.ws.record_children.len();
                let count = self.ws.records[current as usize].child_count as usize;
                if start + count >= NONE as usize {
                    return Err(allocation_failed());
                }
                let mut child = index + 1;
                while child < boxes[index].end as usize {
                    let own = rects[child];
                    let laid = self.ws.records[boxes[child].record as usize];
                    // (An absolute box an ancestor lays out: its column from the union's left, and its parent's width in
                    // a column, `COLUMN_X`.)
                    let (flags, width) =
                        if self.placeholder(&laid) { (laid.flags | COLUMN_X, boxes[index].width) } else { (laid.flags, own.width) };
                    // (A grid's: its height too, and the columns it goes on in, `COLUMN_X`.)
                    let (mut width, mut height, mut padding) = (width, own.height, laid.padding);
                    if self.grid_placeholder(&laid, boxes[index].record) {
                        let first = boxes[index].first;
                        let row = &rows[row_at(first)];
                        let column = placement.get(first as usize).map_or(0, |place| place.0);
                        let room = placed.row_height(row, column, row.height);
                        let top = own.y - row_box(row, column).0;
                        // (Down to where its last piece ends: what breaks pushed on made it higher.)
                        let last = boxes[index].last - 1;
                        let end = placement.get(last as usize).map_or(column, |place| place.1);
                        let down = f64::from(end - column) * room + piece_end(row, end, last) - row_box(row, end).0 - (top - laid.y);
                        (width, height) = if column_x(laid.flags) { (laid.width, laid.height) } else { (width, down) };
                        padding = Edges { left: pitch, top, right: 0.0, bottom: room };
                    }
                    // (A flex container's: from where that starts, as high as it was, or as the breaks made it for one aligned to
                    // its end, `static_in_flex`.)
                    let mut from = (own.x, own.y);
                    if self.flex_placeholder(&laid, boxes[index].record) {
                        let (first, last) = (boxes[index].first, boxes[index].last - 1);
                        let row = &rows[row_at(first)];
                        let (start, end) = (placement[first as usize].0, placement[last as usize].1.max(placement[first as usize].0));
                        let room = placed.row_height(row, start, row.height);
                        from = (boxes[index].x + shift(row, start), y_in(row, start, boxes[index].y));
                        let top = from.1 - row_box(row, start).0;
                        let down = f64::from(end - start) * room + piece_end(row, end, last) - row_box(row, end).0 - top;
                        let container = self.ws.records[boxes[index].record as usize].node;
                        height = if self.static_at_end(container, laid.node, heights[index]) { down.max(heights[index]) } else { heights[index] };
                        padding = Edges { left: pitch, top, right: 0.0, bottom: room };
                    }
                    // (Moved by its relative offset, from where the columns put it: `relative_shift`.)
                    let (dx, dy) = if boxes[child].spanner { (0.0, 0.0) } else { boxes[child].span_shift };
                    let copy = self.push_record(BoxRecord {
                        x: from.0 - rect.x + dx,
                        y: from.1 - rect.y + dy,
                        width,
                        height,
                        padding,
                        flags,
                        ..laid
                    })?;
                    push(&mut self.ws.record_children, copy)?;
                    boxes[child].record = copy;
                    child = boxes[child].end as usize;
                }
                // Visited in another order (`Pass::visual_order`): its children's list in theirs again, the order
                // they are painted in.
                let order = boxes[index].order as usize;
                if boxes[index].order != NONE
                    && self.ws.record_children.len() == start + count
                    && let Some(own) = orders.get(order..order + count)
                {
                    let mut visited: Vec<u32> = Vec::new();
                    visited.try_reserve(count).map_err(|_| allocation_failed())?;
                    visited.extend_from_slice(&self.ws.record_children[start..start + count]);
                    for (&copy, &at) in visited.iter().zip(own) {
                        if let Some(slot) = self.ws.record_children.get_mut(start + at as usize) {
                            *slot = copy;
                        }
                    }
                }
                let record = &mut self.ws.records[current as usize];
                record.children = start as u32;
                if boxes[index].holds_runs && moved {
                    // Its runs' lines are broken again in its first column, as wide as its content box (`ColumnRun`).
                    let laid = self.ws.records[current as usize];
                    let border = self.style(laid.node).border;
                    let horizontal = border.left + border.right + laid.padding.left + laid.padding.right;
                    let vertical = border.top + border.bottom + laid.padding.top + laid.padding.bottom;
                    let laid_box = boxes[index];
                    let frame = [
                        layout_unit(laid_box.x + shift(&rows[own[0].0 as usize], own[0].1)) - rect.x,
                        0.0,
                        (laid_box.width - horizontal).max(0.0),
                        (laid_box.height - vertical).max(0.0),
                    ];
                    let size = [(rect.width - horizontal).max(0.0), (rect.height - vertical).max(0.0)];
                    self.ws.column_lines.try_reserve(1).map_err(|_| allocation_failed())?;
                    self.ws.column_lines.push(ColumnLines {
                        children: start as u32,
                        frame: painted(self.frame, frame, size),
                        start: self.ws.column_shifts.len() as u32,
                        count: 0,
                    });
                }
            } else if boxes[index].band < BAND_PROBE && several {
                // A nested multi-column container in rows that go on in these columns (`Band`): its own columns laid
                // its children out from its first fragment's origin, which is below the union's.
                let laid_box = boxes[index];
                let row = &rows[row_at(laid_box.first)];
                let column = placement[laid_box.first as usize].0;
                let (dx, dy) = (layout_unit(laid_box.x + shift(row, column)) - rect.x, y_in(row, column, laid_box.y) - rect.y);
                let laid = self.ws.records[current as usize];
                let (from, count) = (laid.children as usize, laid.child_count as usize);
                let start = self.ws.record_children.len();
                if start + count >= NONE as usize || from + count > start {
                    return Err(allocation_failed());
                }
                // (Its own absolute boxes these columns break, `collect_pieces`, after it in the order of its children:
                // theirs, as they place them.)
                let own_absolutes = &boxes[index + 1..(boxes[index].end as usize).clamp(index + 1, boxes.len())];
                let mut next_absolute = 0;
                for at in from..from + count {
                    let record = self.ws.record_children[at];
                    if own_absolutes.get(next_absolute).is_some_and(|own| own.record == record) {
                        next_absolute += 1;
                        push(&mut self.ws.record_children, record)?;
                        continue;
                    }
                    let child = self.ws.records[record as usize];
                    let copy = self.push_record(BoxRecord { x: child.x + dx, y: child.y + dy, ..child })?;
                    push(&mut self.ws.record_children, copy)?;
                }
                // (An empty one keeps an identity of its own, an entry it does not count.)
                if count == 0 {
                    push(&mut self.ws.record_children, current)?;
                }
                self.ws.share_painter_tables(laid.children, start as u32)?;
                self.ws.records[current as usize].children = start as u32;
            } else if several && !boxes[index].inline {
                // An empty block cut anywhere: a layout identity of its own for its fragments (two empty boxes may
                // have the same), an entry of the children's list that it does not count.
                let start = self.ws.record_children.len();
                if start >= NONE as usize {
                    return Err(allocation_failed());
                }
                push(&mut self.ws.record_children, current)?;
                self.ws.records[current as usize].children = start as u32;
            }
            // In several fragments: where each of them is, for the painter (step 2c), a run for each row it is in. Its
            // first runs from where the single column put it to its row's end, the ones between are their rows'
            // height, its last ends where it ends (Edge 158's `getClientRects`).
            // A run's child is drawn on its lines, which the painter moves (`ColumnRun`).
            if several && !boxes[index].inline && own.len() <= self.ws.runs_left {
                self.ws.runs_left -= own.len();
                let laid_box = boxes[index];
                let within = |value: f64| (value - rect.y).max(0.0).min(rect.height.max(0.0));
                let left =
                    own.iter().map(|&(row, start, end, _)| shift(&rows[row as usize], start).min(shift(&rows[row as usize], end))).fold(f64::INFINITY, f64::min);
                let start = self.ws.fragment_runs.len();
                self.ws.fragment_runs.try_reserve(own.len()).map_err(|_| allocation_failed())?;
                let (above, below) = self.clone_around(boxes, &laid_box, items);
                for (at, &(row, first, last, piece)) in own.iter().enumerate() {
                    let row = &rows[row as usize];
                    let (row_top, row_bottom) = row_box(row, first);
                    // (Within the border and padding of the `clone` boxes around it.)
                    let (row_top, row_bottom) =
                        if above > 0.0 || below > 0.0 { (row_top + above, row_bottom - below) } else { (row_top, row_bottom) };
                    let top = if at == 0 { y_in(row, first, laid_box.y) + over } else { row_top };
                    let bottom = if at + 1 == own.len() {
                        y_in(row, last, laid_box.y + laid_box.height) - under
                    } else if piece == NONE {
                        row_bottom
                    } else {
                        piece_end(row, last, piece)
                    };
                    self.ws.fragment_runs.push(FragmentRun {
                        count: last - first + 1,
                        x: shift(row, first) - left,
                        step: pitch,
                        width: laid_box.width,
                        top: within(top),
                        bottom: within(bottom),
                        row_top: within(row_top),
                        row_bottom: within(row_bottom),
                        turned: (self.frame != super::frame::Frame::HORIZONTAL).then_some((self.frame, [rect.width, rect.height])),
                    });
                }
                self.ws.box_fragments.try_reserve(1).map_err(|_| allocation_failed())?;
                self.ws.box_fragments.push(BoxFragments {
                    children: self.ws.records[current as usize].children,
                    start: start as u32,
                    count: own.len() as u32,
                });
            }
        }
        let row_of = |item: u32| rows[row_at(item)];
        let own = self.place_runs((boxes, &|laid_box| trimmed(laid_box)[0] != 0.0), pieces, &rects, (&spans, &runs), placement, (&shift, &row_of, &top_in, &y_in), content_top)?;
        // The absolute boxes of runs (`run_absolutes`): their placed records, sorted.
        let origins = self.ws.run_absolute_origins.len();
        for index in 0..boxes.len() {
            if self.holds_run_absolutes(&boxes[index]) && boxes[index].end as usize > index + 1 {
                self.detach_run_absolutes(boxes, index)?;
            }
        }
        self.ws.run_absolute_origins[origins..].sort_unstable_by_key(|&(record, _, _)| record);
        Ok(own)
    }

    /// Where the runs between blocks went (`runs`, from `Pass::push_run`), for the painter: a [`ColumnRun`] for each
    /// run of the container (given back, its record gives their `children`) or of a split box in several fragments
    /// (in `Workspace::column_runs`, by the layout identity it was given; boxes split in one column are drawn as they
    /// were laid out). Each run's coordinates start where the single column put them, moved to its first line's
    /// column, from its block's content box's top; then each line moves by its column's shift and top less the first
    /// line's. Each line once. (So does a run of a box the columns trimmed over its first line, `trimmed`.)
    #[allow(clippy::too_many_arguments)]
    fn place_runs(
        &mut self,
        (boxes, trimmed): (&[ColumnBox], &dyn Fn(&ColumnBox) -> bool),
        runs: &mut [RunPiece],
        rects: &[Rect],
        (spans, spans_of): (&[(u32, u32, u32, u32)], &[(u32, u32)]),
        placement: &[(u32, u32)],
        (shift, row_of, top_in, y_in): RunMoves<'_>,
        content_top: f64,
    ) -> Result<Vec<ColumnRun>, PassError> {
        // By block, in the order the identities were given (the boxes' order), the container's last; a block's in
        // the order of their children.
        runs.sort_by_key(|run| run.parent);
        let mut own: Vec<ColumnRun> = Vec::new();
        for run in runs.iter() {
            let (children, frame_top, base) = if run.parent == NONE {
                (NONE, content_top, 0)
            } else {
                let parent = run.parent as usize;
                let fragments = &spans[spans_of[parent].0 as usize..spans_of[parent].1 as usize];
                let several = fragments.len() > 1 || fragments.first().is_some_and(|&(_, start, end, _)| end > start);
                if !boxes[parent].split || fragments.is_empty() || !several && !trimmed(&boxes[parent]) {
                    continue;
                }
                let laid = self.ws.records[boxes[parent].record as usize];
                let border = self.style(laid.node).border;
                (laid.children, rects[parent].y + border.top + laid.padding.top, fragments[0].1)
            };
            let row = row_of(run.first);
            let first = placement[run.first as usize].0;
            let top = y_in(&row, first, run.origin) - frame_top;
            let start = self.ws.column_shifts.len();
            if start + run.count as usize >= NONE as usize {
                return Err(allocation_failed());
            }
            let mut previous = None;
            for (line, item) in (run.first..run.first + run.count).enumerate() {
                let column = placement[item as usize].0;
                if previous != Some(column) {
                    self.ws.column_shifts.try_reserve(1).map_err(|_| allocation_failed())?;
                    self.ws.column_shifts.push(LineShift {
                        from: line as u32,
                        dx: painted_dx(self.frame, shift(&row, column) - shift(&row, base)),
                        dy: top_in(&row, first) - top_in(&row, column),
                    });
                    previous = Some(column);
                }
            }
            let entry = ColumnRun {
                children,
                lead: run.lead,
                top,
                start: start as u32,
                count: (self.ws.column_shifts.len() - start) as u32,
            };
            if run.parent == NONE {
                own.try_reserve(1).map_err(|_| allocation_failed())?;
                own.push(entry);
            } else {
                self.ws.column_runs.try_reserve(1).map_err(|_| allocation_failed())?;
                self.ws.column_runs.push(entry);
            }
        }
        Ok(own)
    }

    /// Places a block the columns broke between its lines (`laid_box`, its new border box `rect`, the union of its
    /// fragments): its first fragment's frame is where the single column put it, moved to its first column; its
    /// children (the run's boxes, copied) are placed again from `rect` where that frame puts them; and each later
    /// line moves by its column's shift less the first's (`Workspace::column_lines`, for the painter).
    fn place_lines(&mut self, laid_box: &ColumnBox, rect: Rect, moves: &Moves<'_>) -> Result<(), PassError> {
        let Moves { first, placement, items, shift, top_of, flow_top, delta } = *moves;
        let laid = self.ws.records[laid_box.record as usize];
        let (dx, dy) = (shift(first), delta - top_of(first));
        // Its first fragment's content box from its own: its border box's move, less its border and padding.
        let border = self.style(laid.node).border;
        let frame = [
            layout_unit(laid_box.x + dx) - rect.x,
            layout_unit(laid_box.y + dy) - rect.y,
            (laid_box.width - border.left - border.right - laid.padding.left - laid.padding.right).max(0.0),
            (laid_box.height - border.top - border.bottom - laid.padding.top - laid.padding.bottom).max(0.0),
        ];
        let start = self.ws.record_children.len();
        let count = laid.child_count as usize;
        if start + count >= NONE as usize {
            return Err(allocation_failed());
        }
        // Its lines (from its border box's top) and where each went from its first fragment's frame: its column's
        // shift, and what the fill moved it by more than its first line (in parallel flows, `fill_flows`).
        let set = self.ws.line_sets.get(laid_box.lines as usize).copied();
        let mut lines: Vec<[f64; 2]> = Vec::new();
        if let Some(set) = set {
            let own = &self.ws.line_boxes[set.start as usize..(set.start + set.count) as usize];
            lines.try_reserve(own.len()).map_err(|_| allocation_failed())?;
            lines.extend(own.iter().map(|&[top, height, _]| [top, height]));
        }
        let first_top = items.get(laid_box.first as usize).map_or(0.0, |item| item.top + item.lead);
        let moved = |line: usize| {
            let item = laid_box.first as usize + line;
            let column = placement[item].0;
            // (A line an `overflow: clip` moved to its box's end, `clip_overflow`, is drawn where it was.)
            let extra = match (lines.get(line), lines.first()) {
                (Some(&[top, height]), Some(&[first, _])) if items[item].height > 0.0 || height <= 0.0 => {
                    (items[item].top + items[item].lead - first_top) - (top - first)
                }
                _ => 0.0,
            };
            (column, shift(column) - dx, delta - top_of(column) - dy + extra)
        };
        let line_count = lines.len().min((laid_box.last - laid_box.first) as usize);
        let line_at = |y: f64| lines[..line_count].partition_point(|&[top, height]| top + height <= y + 1e-6).min(line_count - 1);
        // (Inline boxes that hold boxes moving with their lines: their copies and their tops from the block's, whose
        // children are placed again below, once the block's are.)
        let mut nested: Vec<(u32, f64)> = Vec::new();
        for index in 0..count {
            let child = self.ws.record_children[laid.children as usize + index];
            let own = self.ws.records[child as usize];
            let (mut x, mut y) = (own.x + frame[0], own.y + frame[1]);
            let line_of = || line_at(own.y);
            // An atomic inline or an absolute box moves with its line, the first that ends below its top (`lines_of`).
            if line_count > 0 && self.moves_with_line(&own) {
                let (_, line_dx, line_dy) = moved(line_of());
                (x, y) = (x + line_dx, y + line_dy);
            } else if line_count > 0 && self.is_forced_break(own.node) {
                // A `<br>` on a later fragment's line: as far below its first fragment's top as it is below the top of
                // the fragment it is in (that column's), at its first fragment's left. Chromium places a text's box
                // in its block's fragment and maps it through the block's first fragment (Edge 158, WPT css-break
                // `break-inside-avoid-trailing-empty-block-002`: the third line's break at 91, the first fragment's 84
                // and 7 into the second column, not at 141 or 41).
                let line = line_of();
                let item = laid_box.first as usize + line;
                let column = placement[item].0;
                if column != placement[laid_box.first as usize].0 {
                    y = frame[1] + (items[item].top - flow_top(column)) + (own.y - lines[line][0]);
                }
            }
            let copy = self.push_record(BoxRecord { x, y, ..own })?;
            push(&mut self.ws.record_children, copy)?;
            if line_count > 0 && self.holds_line_movers(&own) {
                push(&mut nested, (copy, own.y))?;
            }
        }
        // Their children, from their inline box's place (which the painter keeps in its first fragment): a box that moves
        // with its line by its line's move, the others where they are. Each record below the block once at most.
        let mut at = 0;
        while let Some(&(copy, top)) = nested.get(at) {
            at += 1;
            let own = self.ws.records[copy as usize];
            let start = self.ws.record_children.len();
            if start + own.child_count as usize >= NONE as usize {
                return Err(allocation_failed());
            }
            for index in 0..own.child_count as usize {
                let child = self.ws.records[self.ws.record_children[own.children as usize + index] as usize];
                let (mut x, mut y) = (child.x, child.y);
                if self.moves_with_line(&child) {
                    let (_, line_dx, line_dy) = moved(line_at(top + child.y));
                    (x, y) = (x + line_dx, y + line_dy);
                }
                let placed = self.push_record(BoxRecord { x, y, ..child })?;
                push(&mut self.ws.record_children, placed)?;
                if self.holds_line_movers(&child) {
                    push(&mut nested, (placed, top + child.y))?;
                }
            }
            self.ws.records[copy as usize].children = start as u32;
        }
        let shifts = self.ws.column_shifts.len();
        let mut previous = (first, 0.0);
        for line in 0..line_count {
            let (column, line_dx, line_dy) = moved(line);
            let extra = line_dy - (delta - top_of(column) - dy);
            if column != previous.0 || extra != previous.1 {
                self.ws.column_shifts.try_reserve(1).map_err(|_| allocation_failed())?;
                self.ws.column_shifts.push(LineShift { from: line as u32, dx: painted_dx(self.frame, line_dx), dy: line_dy });
                previous = (column, extra);
            }
        }
        // (On the page for the painter, which sets a vertical frame's lines in its terms: `paint::Turn`.)
        let size = [
            (rect.width - border.left - border.right - laid.padding.left - laid.padding.right).max(0.0),
            (rect.height - border.top - border.bottom - laid.padding.top - laid.padding.bottom).max(0.0),
        ];
        self.ws.column_lines.try_reserve(1).map_err(|_| allocation_failed())?;
        self.ws.column_lines.push(ColumnLines {
            children: start as u32,
            frame: painted(self.frame, frame, size),
            start: shifts as u32,
            count: (self.ws.column_shifts.len() - shifts) as u32,
        });
        self.ws.records[laid_box.record as usize].children = start as u32;
        Ok(())
    }
}

/// Adds a fragment of a box `width` wide (left and right column offsets, top, bottom) to the union of those before it,
/// as Blink's union of a box's fragments (`gfx::RectF::Union`, in `getBoundingClientRect`): an empty one adds nothing,
/// but stands for the union while all before it are empty, so that the union of empty fragments is the last.
fn union_of(union: &mut Option<[f64; 4]>, part: [f64; 4], width: f64) {
    let empty = |&[left, right, top, bottom]: &[f64; 4]| bottom <= top || width <= 0.0 && right <= left;
    *union = Some(match *union {
        Some(own) if !empty(&own) && empty(&part) => own,
        Some(own) if !empty(&own) => [own[0].min(part[0]), own[1].max(part[1]), own[2].min(part[2]), own[3].max(part[3])],
        _ => part,
    });
}

/// A box's run of fragments in a row of columns (`(row, first column, last column, last piece)`) in parts, one for
/// each row of `per_row` columns it reaches (`column-wrap`, `Pass::place_pieces`): the last keeps its piece, the
/// others end at their row's end (`NONE`). One part without wrapping (`per_row` [`u32::MAX`]).
fn wrapped(span: (u32, u32, u32, u32), per_row: u32) -> impl Iterator<Item = (u32, u32, u32, u32)> {
    let (row, start, end, piece) = span;
    let (first, last) = (start / per_row, end / per_row);
    (first..=last).map(move |part| {
        let low = start.max(part.saturating_mul(per_row));
        let high = end.min(part.saturating_mul(per_row).saturating_add(per_row - 1));
        (row, low, high, if part == last { piece } else { NONE })
    })
}

/// What `Pass::place_runs` moves the runs' lines with: each column's shift, the row of a piece, the top of a row's
/// column (in the single column) and where a single-column offset goes in a row's column.
type RunMoves<'a> = (
    &'a dyn Fn(&RowPlan, u32) -> f64,
    &'a dyn Fn(u32) -> RowPlan,
    &'a dyn Fn(&RowPlan, u32) -> f64,
    &'a dyn Fn(&RowPlan, u32, f64) -> f64,
);

/// What `Pass::place_lines` moves a block's lines with: its first column, where the pieces went, and each column's
/// shift (inline) and top (in the single column).
#[derive(Clone, Copy)]
struct Moves<'a> {
    first: u32,
    placement: &'a [(u32, u32)],
    /// The pieces, as the fill moved them.
    items: &'a [ColumnItem],
    shift: &'a dyn Fn(u32) -> f64,
    top_of: &'a dyn Fn(u32) -> f64,
    /// A column's top in the single column, as the pieces' (`top_of` less nothing for the rows `column-wrap` makes).
    flow_top: &'a dyn Fn(u32) -> f64,
    /// The row's top less where its content starts in the single column (0 without spanners).
    delta: f64,
}

/// How the columns may break a box (`Pass::fragmentation`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fragmentation {
    /// Kept whole: a piece moved to one column.
    Whole,
    /// Split between its children.
    Split,
    /// An empty block: cut anywhere, a piece in as many columns as it reaches.
    Slice,
    /// Split between its lines: its line set (`Workspace::line_sets`), a piece per line.
    Lines(u32),
    /// A flex or grid container whose items are broken side by side (`ParallelSet`): its rows' items (false), or its
    /// lines (true: a multi-line column flex container).
    Parallel(bool),
}

/// A box the columns place (`Pass::collect_pieces`): its record (the container's placed copy, or once its parent is
/// placed again, a copy of its own), its parent among the boxes (`NONE` for a child of the container), its border box
/// in the single column from the container's border-box origin, its pieces (`first..last` in the items), the boxes
/// below it (`index + 1..end`), whether it is split, and a forced break after it.
#[derive(Clone, Copy, Debug)]
struct ColumnBox {
    record: u32,
    parent: u32,
    x: f64,
    y: f64,
    first: u32,
    last: u32,
    end: u32,
    split: bool,
    after: u32,
    /// Its line set when it is split between its lines (`NONE` otherwise).
    lines: u32,
    /// Its border box's size in the single column.
    width: f64,
    height: f64,
    /// A spanner (`column-span: all`): across the content box, `span_top` from its top (`Pass::share_columns`).
    spanner: bool,
    span_top: f64,
    /// A relative spanner's offset, after its place (verification of 939d3e4, C3); a relative box's, which its
    /// fragments move by once the columns broke it where it would be without it (`Pass::relative_shift`).
    span_shift: (f64, f64),
    /// A child of a run between blocks (`Pass::push_run`): on the run's lines, which the painter moves.
    inline: bool,
    /// A split box with runs between its blocks: the painter breaks their lines again in its first column.
    holds_runs: bool,
    /// A flex or grid container whose children the columns visit in another order than theirs (`Pass::visual_order`):
    /// where it starts in `Parallels::orders` (`NONE`: theirs).
    order: u32,
    /// A table's footer group repeated in each of its fragments (`Pass::repeat_costs`): the piece its table's grid
    /// starts with, in whose column its box is, that of its first fragment, and its grid's first piece below its header
    /// (`NONE`: none). Its table's: no piece, and the footer.
    repeated: [u32; 2],
    /// A multi-column container nested in these columns, in rows that go on in them: its `Band` in `Workspace::bands`,
    /// or `BAND_PROBE` before they are known (`NONE`: none).
    band: u32,
    /// The piece that ends the row it is stretched over (`Pass::stretch_in_rows`; `NONE`: none).
    row: u32,
}

impl ColumnBox {
    /// A box with no piece among them, before the `first`th: laid out as `laid`, its parent's border box at `x`, `y`.
    fn without_pieces(record: u32, parent: u32, (x, y): (f64, f64), laid: &BoxRecord, first: u32) -> Self {
        ColumnBox {
            record,
            parent,
            x: x + laid.x,
            y: y + laid.y,
            first,
            last: first,
            end: 0,
            split: false,
            after: 0,
            lines: NONE,
            width: laid.width,
            height: laid.height,
            spanner: false,
            span_top: 0.0,
            span_shift: (0.0, 0.0),
            inline: false,
            holds_runs: false,
            order: NONE,
            repeated: [NONE; 2],
            band: NONE,
            row: NONE,
        }
    }
}

/// A multi-column container's own absolute box (`Pass::share_columns`): its index in `Workspace::statics`, how many
/// pieces and how many spanners come before it, and once the pieces are placed (`Pass::place_pieces`), the column its
/// static position goes to: that column's left from the content box's, what the single column's static block position
/// moves by, its width.
#[derive(Clone, Copy, Debug)]
struct OwnStatic {
    index: usize,
    first: u32,
    row: u32,
    /// The box of the child before it (`NONE`: none, or a run between blocks).
    before: u32,
    moved: Option<[f64; 3]>,
}

/// A box `Pass::collect_pieces` is splitting (its `open` list).
#[derive(Clone, Copy, Debug)]
struct Open {
    index: usize,
    next: u32,
    spanners: bool,
    plan: u32,
    set: u32,
    depth: u32,
    /// The order its children are visited in (`ColumnBox::order`).
    order: u32,
    /// Whether the children in flow visited so far are all empty blocks (`Pass::is_hollow`); none yet.
    led: Option<bool>,
    /// The top of the outermost box around it, or its own, that starts with its first piece.
    from: f64,
    /// A table's: what `Pass::empty_grid` has looked at of its boxes and pieces.
    grid: GridScan,
}

/// What `Pass::empty_grid` has looked at of a table's boxes and pieces: the boxes up to `boxes` (whether one of them is
/// a part other than a caption, with pieces: `parts`), the pieces up to `items` and how far down they reach.
#[derive(Clone, Copy, Debug)]
struct GridScan {
    boxes: u32,
    parts: bool,
    items: u32,
    reached: f64,
}

impl Default for GridScan {
    fn default() -> Self {
        Self { boxes: 0, parts: false, items: 0, reached: f64::NEG_INFINITY }
    }
}

/// Whether a flex container's lines are columns of items side by side.
fn column_lines(style: &Style) -> bool {
    matches!(style.direction, FlexDirection::Column | FlexDirection::ColumnReverse) && style.wrap != FlexWrap::NoWrap
}

/// A child of a container broken in parallel that starts a set (`Pass::plan_parallel`), and one that starts a flow.
const SET_STARTS: u8 = 1;
const FLOW_STARTS: u8 = 2;
/// A child of a table part alone in the band it is in (a row of one cell, a row group or a block among a table's rows):
/// no set, its pieces broken as a block's in the flow around it, where the repeated header and footer of its table hold
/// (`Pass::repeat_costs`; a set's flows keep them only between whole pieces).
const ALONE: u8 = 4;
/// The first item of a set of a grid's items when all those in its first row are below that row's top (`Pass::plan_grid`).
const ROOM_ABOVE: u8 = 8;

/// The most containers broken in parallel one in another (`fill_flows` walks each set's flows in turn, nested ones
/// within): one deeper is kept whole.
const MAX_PARALLEL_DEPTH: u32 = 16;

/// How deep `Pass::carried_avoids` looks for a box kept whole's first and last descendants.
const MAX_CARRIED_DEPTH: u32 = 64;

/// Where the content of a stretched item of these pieces ends, its block-end border and padding after it: above its height
/// past its content, or none of it when it is one empty block (`whole`). Infinite when it is as high as its content.
fn natural_end(items: &[ColumnItem], whole: bool) -> f64 {
    let (rest, tail) = match items {
        [.., rest, tail] if tail.tail => (rest, tail.height),
        [.., rest] => (rest, 0.0),
        [] => return f64::INFINITY,
    };
    if !rest.sliceable {
        f64::INFINITY
    } else if rest.flags & OWN_HEIGHT != 0 {
        rest.top + tail
    } else if whole && items.len() == 1 {
        rest.top + rest.head
    } else {
        f64::INFINITY
    }
}

/// A flow of a set still open (`Parallels::open`): its set, its first item and box, whether it is a table cell that spans
/// rows, and where its box's margin box ends when it ends with its row (`Pass::ends_with_row`; NaN otherwise).
#[derive(Clone, Copy, Debug)]
struct OpenFlow {
    set: u32,
    start: u32,
    laid_box: u32,
    spans: bool,
    end: f64,
    /// The rows of a grid item, in the single column (`Pass::rows_of`).
    row: RowArea,
    /// Its item is stretched to the end of its line or row.
    stretched: bool,
    /// Where its item ends when it is of a block size of its own; infinite otherwise.
    held: f64,
}

/// The parallel sets `Pass::collect_pieces` found (`ParallelSet`, in the order of their first items), their flows'
/// first items, and its plans of the containers it breaks in parallel (`Pass::plan_parallel`).
#[derive(Debug, Default)]
struct Parallels {
    sets: Vec<ParallelSet>,
    starts: Vec<u32>,
    /// The flows of table cells that span rows (`Flows::spans`).
    spans: Vec<u32>,
    /// Where the flows' content ends (`Flows::naturals`), one for each of `starts`.
    naturals: Vec<f64>,
    /// The rows of the flows of grids' sets (`ParallelSet::rows`).
    rows: Vec<RowArea>,
    /// The flows of the sets still open, those of a set nested in another after those of that one so far: a set's go to
    /// `starts` together when it is closed.
    open: Vec<OpenFlow>,
    marks: Vec<u8>,
    /// Where the fill resumes after a box whose content overflows it (`Flows::resumes`).
    resumes: Vec<(u32, f64, bool)>,
    /// The orders of the containers whose children are visited in another order than theirs (`Pass::visual_order`):
    /// for each, the index of each child it visits, in turn.
    orders: Vec<u32>,
}

impl Parallels {
    /// `clip_overflow` for what is known of the sets among the pieces from `first` on.
    fn clip(&mut self, first: usize, bottom: f64) {
        for set in self.sets.iter().rev().take_while(|set| set.first as usize >= first).filter(|set| set.rows != NONE) {
            for row in &mut self.rows[set.rows as usize..][..set.count as usize] {
                (row.top, row.bottom) = (row.top.min(bottom), row.bottom.min(bottom));
            }
        }
        for (_, from, _) in self.resumes.iter_mut().rev().take_while(|(item, ..)| *item as usize > first) {
            *from = from.min(bottom);
        }
    }

    /// Ends set `set` after the last of `items`, with its join where the lowest of its flows ends in the single column
    /// (its last piece's bottom margin after it): a forced break before a flow's first piece goes before the set, and one
    /// after a flow's last piece after it, as Blink breaks before or after a flex line or a grid row whose item has
    /// one; so do breaks to avoid (Blink joins its items' break values: WPT css-break
    /// `flexbox/single-line-row-flex-fragmentation-019`). A set with no piece is dropped.
    /// `bottom`: its container's, where a table row's set ends however far the cells that span rows go.
    fn close(&mut self, items: &mut Vec<ColumnItem>, boxes: &mut [ColumnBox], set: usize, bottom: f64) -> Result<(), FlexError> {
        let from = self.open.iter().rposition(|flow| flow.set as usize != set).map_or(0, |before| before + 1);
        let first = self.sets[set].first as usize;
        if first >= items.len() || from == self.open.len() {
            self.sets.truncate(set);
            self.open.truncate(from);
            return Ok(());
        }
        let lowest = || items[first..].iter().map(|item| item.bottom() + item.margin_after.max(0.0)).fold(f64::NEG_INFINITY, f64::max);
        // (A set of a grid's ends with its rows, whatever overflows them.)
        let by_rows = !self.open[from].row.top.is_nan();
        let end = if self.open[from..].iter().any(|flow| flow.spans) {
            bottom
        } else if by_rows {
            self.open[from..].iter().map(|flow| flow.row.bottom).fold(f64::NEG_INFINITY, f64::max)
        } else {
            lowest()
        };
        let overflows = by_rows && self.open[from..].iter().any(|flow| !flow.row.grows) || by_rows && lowest() > end + 1e-9;
        let rows = self.rows.len();
        if by_rows {
            self.rows.try_reserve(self.open.len() - from).map_err(|_| FlexError::AllocationFailed)?;
            self.rows.extend(self.open[from..].iter().map(|flow| flow.row));
            self.sets[set].rows = rows as u32;
        }
        let flows = self.starts.len()..self.starts.len() + self.open.len() - from;
        self.starts.try_reserve(flows.len()).map_err(|_| FlexError::AllocationFailed)?;
        self.naturals.try_reserve(flows.len()).map_err(|_| FlexError::AllocationFailed)?;
        for at in from..self.open.len() {
            let flow = self.open[at];
            let stop = self.open.get(at + 1).map_or(items.len(), |next| next.start as usize);
            let whole = boxes.get(flow.laid_box as usize).is_some_and(|laid_box| !laid_box.split && laid_box.lines == NONE);
            self.naturals.push(if flow.stretched { natural_end(&items[flow.start as usize..stop], whole) } else { f64::INFINITY });
        }
        if by_rows {
            // (A row does not grow with what overflows an item of a height of its own.)
            for at in from..self.open.len() {
                let flow = self.open[at];
                let stop = self.open.get(at + 1).map_or(items.len(), |next| next.start as usize);
                let lowest = items[flow.start as usize..stop].iter().map(ColumnItem::bottom).fold(f64::NEG_INFINITY, f64::max);
                self.rows[rows + at - from].grows &= !(lowest > flow.held + 1e-6);
                if lowest > flow.row.bottom + 1e-6 {
                    items[flow.start as usize..stop].iter_mut().filter(|item| item.bottom() > flow.row.bottom + 1e-6).for_each(|item| item.flags |= OVER_ROW);
                }
            }
        }
        for flow in self.open.drain(from..) {
            // (Where its closing piece goes: `join`.)
            if (flow.end - end).abs() < 1e-6 && let Some(laid_box) = boxes.get_mut(flow.laid_box as usize) {
                laid_box.row = items.len() as u32;
            }
            if flow.spans {
                self.spans.try_reserve(1).map_err(|_| FlexError::AllocationFailed)?;
                self.spans.push(self.starts.len() as u32);
            }
            self.starts.push(flow.start);
        }
        (self.sets[set].flows, self.sets[set].count) = (flows.start as u32, flows.len() as u32);
        let (mut before, mut after) = (0u32, 0u32);
        for flow in flows.clone() {
            let start = self.starts[flow] as usize;
            let stop = if flow + 1 < flows.end { self.starts[flow + 1] as usize } else { items.len() };
            if start < stop && by_rows {
                // Before the first flow of its row, and before the first row after its own.
                let (rows, own) = (&self.rows[rows..], &self.rows[rows + flow - flows.start]);
                let first_of = |top: f64| rows.partition_point(|row| row.top < top - 1e-6);
                let lead = self.starts[flows.start + first_of(own.top)] as usize;
                if start != lead {
                    let breaks = items[start].flags & BEFORE;
                    items[start].flags &= !BEFORE;
                    items[lead].flags |= breaks;
                }
                let breaks = items[stop - 1].flags & AFTER;
                if breaks != 0 {
                    items[stop - 1].flags &= !AFTER;
                    match self.starts[flows.clone()].get(first_of(own.bottom)) {
                        Some(&next) if (stop..items.len()).contains(&(next as usize)) => items[next as usize].flags |= as_before(breaks),
                        _ => after |= breaks,
                    }
                }
            } else if start < stop {
                if start != first {
                    before |= items[start].flags & BEFORE;
                    items[start].flags &= !BEFORE;
                }
                after |= items[stop - 1].flags & AFTER;
                items[stop - 1].flags &= !AFTER;
            }
        }
        items[first].flags |= before;
        // (Floats' set, all a block holds: its end is theirs, below which what clears them goes on: `IN_FLOAT`.)
        let floats = if items[first..].iter().all(|item| item.flags & IN_FLOAT != 0) { IN_FLOAT } else { 0 };
        items.try_reserve(1).map_err(|_| FlexError::AllocationFailed)?;
        items.push(ColumnItem { tail: false, flags: (after & AFTER) | floats, ..ColumnItem::tail(end, 0.0, 0.0, after) });
        let (join, inner) = (items.len() - 1, self.sets.len() - set - 1);
        let (Ok(join), Ok(inner)) = (u32::try_from(join), u32::try_from(inner)) else {
            return Err(FlexError::AllocationFailed);
        };
        (self.sets[set].join, self.sets[set].inner) = (join, inner);
        // What overflows a grid's rows is beside what follows them (`Filling::resume_at`; in another set, `grid_rows` goes
        // back itself).
        if overflows && self.open.is_empty() {
            self.resumes.try_reserve(1).map_err(|_| FlexError::AllocationFailed)?;
            self.resumes.push((join + 1, end, false));
        }
        Ok(())
    }
}

/// Makes the pieces `grown` (`Flows::grown`) as much higher, with the boxes that are each such a piece or end with one of
/// their own. (Not those that `Pass::stretch_in_rows` is about to.)
fn grow_pieces(items: &mut [ColumnItem], boxes: &mut [ColumnBox], grown: &[(u32, f64)], shifts: &[f64]) {
    if grown.is_empty() {
        return;
    }
    for laid_box in boxes.iter_mut().filter(|own| own.last > own.first) {
        let last = laid_box.last - 1;
        if let Ok(at) = grown.binary_search_by_key(&last, |&(piece, _)| piece)
            && (laid_box.row == NONE || shifts[laid_box.row as usize] <= shifts[last as usize] + 1e-6)
        {
            items[last as usize].height += grown[at].1;
            laid_box.height += grown[at].1;
        }
    }
}

/// Moves the collected pieces and boxes by what the fills moved them in the single column (`fill_flows`): a box with
/// pieces from its first one's top to its last one's bottom, one without with the piece after it. Spanners stay.
fn shift_pieces(items: &mut [ColumnItem], boxes: &mut [ColumnBox], shifts: &[f64]) {
    for (item, shift) in items.iter_mut().zip(shifts) {
        item.top += shift;
    }
    for index in 0..boxes.len() {
        // (One with no pieces, after others in its parent: with the one before it.)
        let after = boxes.get(boxes[index].parent as usize).is_some_and(|parent| parent.first < boxes[index].first);
        let laid_box = &mut boxes[index];
        if laid_box.spanner {
            continue;
        }
        let (first, last) = (laid_box.first as usize, laid_box.last as usize);
        if last > first && last <= shifts.len() {
            let (top, bottom) = (shifts[first], shifts[last - 1]);
            laid_box.y += top;
            laid_box.height += bottom - top;
        } else if let Some(&shift) = shifts.get(first - usize::from(after)).or(shifts.last()) {
            laid_box.y += shift;
        }
    }
}

/// An absolute box `Pass::share_absolute` broke between the columns, with absolute boxes of its own to break in turn: its
/// boxes (placed), theirs among them (`ColumnBox` index and record as laid out), where its parent's border box is from
/// the container's, and its columns' tops in the single column, up to its last.
struct NestedAbsolutes {
    boxes: Vec<ColumnBox>,
    absolutes: Vec<(u32, u32)>,
    origin: (f64, f64),
    tops: Vec<Tops>,
    last: u32,
}

/// What `Pass::place_pieces` places the pieces with: the columns, and the container's content box's top and left in
/// its frame; with `column-wrap`, how many columns a row holds before the next one goes below it
/// (`u32::MAX`: one row), how far below (its height and the row gap), and the last row's index and the height of its
/// content (balanced shorter than the row: Chromium 152 ends a box's fragments there, WPT css-multicol
/// `column-height-014`). In rows that go on in the columns around it (`Band`): where they are, `per_row` its column
/// count.
#[derive(Clone, Copy, Debug)]
struct Placed<'a> {
    columns: Columns,
    content_top: f64,
    content_left: f64,
    per_row: u32,
    row_pitch: f64,
    last_row: (u32, f64),
    band: Option<BandRows>,
    /// Its rows of columns when each is of its own height (`RowPart`), empty else.
    parts: &'a [RowPart],
}

impl Placed<'_> {
    /// The part of a row of columns `column` is in, when they are of their own heights.
    fn part(&self, row: &RowPlan, column: u32) -> Option<RowPart> {
        if row.band.is_some() {
            return None;
        }
        let at = (row.parts + column / self.per_row.max(1)) as usize;
        self.parts.get(at).or(self.parts.last()).copied()
    }

    /// Where the single column's `y` (from the container's border-box origin) goes in `column` of `row`, whose
    /// columns' tops are in `tops`.
    fn y_in(&self, tops: &[Tops], row: &RowPlan, column: u32, y: f64) -> f64 {
        let top_in = top_of(&tops[row.tops_start as usize..row.tops_end as usize], column) - self.lift(row, column);
        layout_unit(y - top_in + row.delta)
    }

    /// How many columns a row of `row`'s holds.
    fn per_row(&self, row: &RowPlan) -> u32 {
        row.band.map_or(self.per_row, |own| own.per_row).max(1)
    }

    /// How far below the first row of columns `column`'s row is (`row`'s own `row_top` below it for a segment's first:
    /// `SegmentBand`).
    fn lift(&self, row: &RowPlan, column: u32) -> f64 {
        if let (Some(part), Some(band)) = (self.part(row, column), self.band) {
            return part.top + if part.outer > 0 { band.lift } else { 0.0 };
        }
        if let (Some(own), Some(band)) = (row.band, self.band) {
            let at = column / own.per_row.max(1);
            let lift = if own.outer + at > 0 { band.lift + f64::from(own.outer + at) * band.down } else { 0.0 };
            return if at > 0 { lift - row.row_top } else { lift };
        }
        let row = column / self.per_row.max(1);
        match self.band {
            Some(band) if row > 0 => band.lift,
            Some(_) => 0.0,
            None => f64::from(row) * self.row_pitch,
        }
    }

    /// How far right of the first column `column` of `row` is, columns `pitch` apart.
    fn shift(&self, row: &RowPlan, column: u32, pitch: f64) -> f64 {
        if let (Some(part), Some(band)) = (self.part(row, column), self.band) {
            return f64::from(column % self.per_row.max(1)) * pitch + f64::from(part.outer) * band.pitch;
        }
        if let (Some(own), Some(band)) = (row.band, self.band) {
            let per_row = own.per_row.max(1);
            return f64::from(column % per_row) * pitch + f64::from(own.outer + column / per_row) * band.pitch;
        }
        let per_row = self.per_row.max(1);
        let rows = self.band.map_or(0.0, |band| f64::from(column / per_row) * band.pitch);
        f64::from(column % per_row) * pitch + rows
    }

    /// How high `column`'s row is, `height` but for the first of rows that go on in other columns and the last.
    fn row_height(&self, row: &RowPlan, column: u32, height: f64) -> f64 {
        if let Some(own) = row.band {
            let at = column / own.per_row.max(1);
            return if at == own.last.0 { own.last.1 } else if at == 0 { own.first } else { height };
        }
        if let Some(part) = self.part(row, column) {
            return part.height;
        }
        let row = column / self.per_row.max(1);
        match self.band {
            _ if row == self.last_row.0 => self.last_row.1,
            Some(band) if row == 0 => band.first,
            _ => height,
        }
    }
}

/// A row of columns `Pass::share_columns` shared out: its pieces (`first..end` in the items), its columns' tops
/// (`tops_start..tops_end` in the rows' tops), its top from the content box's top, its columns' height, and its top
/// less where its content starts in the single column (what its pieces move by, besides their columns' tops).
#[derive(Clone, Copy, Debug)]
struct RowPlan {
    first: u32,
    end: u32,
    tops_start: u32,
    tops_end: u32,
    row_top: f64,
    height: f64,
    delta: f64,
    band: Option<SegmentBand>,
    /// Where its parts start in `Placed::parts`, when its rows are of their own heights.
    parts: u32,
}

/// A row of columns or a spanner of a container with spanners laid out in rows that go on in the columns around it
/// (`Band`, `Pass::share_banded_spans`): the outer column its first row is in (`row_top` down it), its columns to a
/// row (one for a spanner, its content box wide), how high its first row is, and its last's index and height. Its
/// rows after the first are at the outer columns' tops.
#[derive(Clone, Copy, Debug, PartialEq)]
struct SegmentBand {
    outer: u32,
    per_row: u32,
    first: f64,
    last: (u32, f64),
}

/// The rows of columns of a container with spanners (`Pass::note_row`): its record's children and their count (its
/// layout identity, [`NONE`] until the record is made; an empty record's `children` may be another's, never with
/// children: verification of 939d3e4, C1) and its rows in `Workspace::row_boxes` (top from the content box's top,
/// height, columns filled).
#[derive(Clone, Copy, Debug)]
pub(crate) struct ColumnRows {
    pub children: u32,
    pub child_count: u32,
    pub start: u32,
    pub count: u32,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The painter's tables of the committed era (`CommittedEra`, the fragments of boxes among them): when an era
    /// whose layout is committed ends, what the painter reads by its identities stays readable by them, never by a
    /// later era's; eras whose layouts are all refused end without dropping them (P1: two refused batches in a row lost
    /// them, when only the era before was kept); they go when a later committed era ends.
    #[test]
    fn the_committed_era_s_painter_tables_are_read_by_its_identities() {
        let mut ws = Workspace::default();
        ws.column_rows.push(ColumnRows { children: 4, child_count: 2, start: 0, count: 1 });
        ws.row_boxes.push([0.0, 40.0, 3.0]);
        ws.column_lines.push(ColumnLines { children: 7, frame: [0.0, 0.0, 92.0, 20.0], start: 0, count: 1 });
        ws.column_shifts.push(LineShift { from: 2, dx: 104.0, dy: -40.0 });
        let run = FragmentRun {
            count: 2,
            x: 0.0,
            step: 104.0,
            width: 92.0,
            top: 0.0,
            bottom: 20.0,
            row_top: 0.0,
            row_bottom: 40.0,
            turned: None,
        };
        ws.fragment_runs.push(run);
        ws.box_fragments.push(BoxFragments { children: 9, start: 0, count: 1 });
        let fragments: &[FragmentRun] = &[run];
        let rows: &[[f64; 3]] = &[[0.0, 40.0, 3.0]];
        let era = ws.era();
        ws.note_committed();
        for (when, at) in [("this era", era), ("one refused era later", era), ("three refused eras later", era)] {
            assert_eq!(ws.column_rows(at, 4, 2), Some(rows), "{when}");
            assert_eq!(ws.column_rows(at, 4, 0), None, "{when}: an empty record");
            assert_eq!(ws.column_lines(at, 7).map(|(_, shifts)| shifts.len()), Some(1), "{when}");
            assert_eq!(ws.box_fragments(at, 9), Some(fragments), "{when}");
            assert_eq!(ws.column_rows(ws.era(), 4, 2), if when == "this era" { Some(rows) } else { None }, "{when}");
            // Eras whose layouts are refused: nothing committed in them.
            let times = if when == "this era" { 1 } else { 2 };
            for _ in 0..times {
                ws.clear();
            }
            assert_ne!(ws.era(), era);
        }
        // A later era committed, then ended: the committed tables are its own (empty here).
        ws.note_committed();
        ws.clear();
        assert_eq!(ws.column_rows(era, 4, 2), None, "a later committed era");
        assert_eq!(ws.column_lines(era, 7), None, "a later committed era");
        assert_eq!(ws.box_fragments(era, 9), None, "a later committed era");
    }

    /// The bands' places (`Workspace::index_bands`): the last asked for of a nested container, in any outer one's
    /// columns or in a given one's, whether an outer one's columns asked for any, and dropped with that one's rows;
    /// a box's fragments shared with its copy's identity by a binary search (`Workspace::share_painter_tables`), the
    /// list staying sorted by its children.
    #[test]
    fn bands_and_fragments_are_found_without_a_walk() {
        let mut ws = Workspace::default();
        let band = |outer, node, room| Band { outer, node, room, height: 100.0, pitch: 50.0, rows: 0, last: 0.0, pushed: false };
        ws.bands.extend([band(3, 8, 10.0), band(1, 5, 20.0), band(3, 5, 30.0), band(1, 9, 40.0)]);
        ws.index_bands().unwrap();
        assert_eq!(ws.band_of_node(5, None), Some(2), "the last asked for");
        assert_eq!(ws.band_of_node(5, Some(1)), Some(1));
        assert_eq!(ws.band_of_node(8, Some(1)), None);
        assert_eq!(ws.band_of_node(7, None), None);
        assert!(ws.holds_bands(1) && ws.holds_bands(3) && !ws.holds_bands(2) && !ws.holds_bands(4));
        ws.drop_bands(3).unwrap();
        assert_eq!(ws.bands.iter().map(|band| band.room).collect::<Vec<_>>(), [20.0, 40.0]);
        assert_eq!((ws.band_of_node(5, None), ws.band_of_node(9, None), ws.band_of_node(8, None)), (Some(0), Some(1), None));
        assert!(!ws.holds_bands(3) && ws.holds_bands(1));

        for (children, start) in [(2, 0), (6, 1), (6, 2), (11, 3)] {
            ws.box_fragments.push(BoxFragments { children, start, count: 1 });
        }
        ws.share_painter_tables(6, 20).unwrap();
        ws.share_painter_tables(4, 21).unwrap();
        let shared = ws.box_fragments.iter().map(|of| (of.children, of.start)).collect::<Vec<_>>();
        assert_eq!(shared, [(2, 0), (6, 1), (6, 2), (11, 3), (20, 1), (20, 2)]);
    }

    fn item(top: f64, height: f64) -> ColumnItem {
        ColumnItem {
            top,
            height,
            margin_after: 0.0,
            flags: 0,
            sliceable: false,
            head: 0.0,
            lead: 0.0,
            group: NONE,
            line: 0,
            lines: 0,
            orphans: 2,
            widows: 2,
            tail: false,
            clone_head: 0.0,
            clone_tail: 0.0,
            clone_end: 0.0,
            trims: [0.0; 2],
            trimmed: false,
            held: 0.0,
        }
    }

    /// `balanced_height` with each item's first column in `starts`.
    fn balanced_height_of(
        items: &[ColumnItem],
        count: u32,
        limit: Option<f64>,
        starts: &mut [u32],
    ) -> Result<f64, FlexError> {
        let mut placement = vec![(0, 0); items.len()];
        let mut tops = Vec::new();
        let height = balanced_height(items, count, limit, &mut placement, &mut tops)?;
        for (start, &(first, _)) in starts.iter_mut().zip(&placement) {
            *start = first;
        }
        Ok(height)
    }

    #[test]
    fn the_used_columns_are_those_of_blink() {
        let multicol = |count: u32, width: f64| Multicol { count, width, ..Multicol::default() };
        // column-count: 3 in 300 with 12 between: (300 + 12) / 3 - 12 = 92.
        assert_eq!(used_columns(&multicol(3, 0.0), 300.0, 12.0), Columns { count: 3, width: 92.0, gap: 12.0 });
        // column-width: 100px in 330 with 10 between: (330 + 10) / 110 = 3 columns of 103.333 (1/64 px).
        let three = used_columns(&multicol(0, 100.0), 330.0, 10.0);
        assert_eq!(three.count, 3);
        assert_eq!(three.width, (340.0f64 * 64.0 / 3.0).floor() / 64.0 - 10.0);
        // Both: the fewer; a width wider than the room is one column; a count of 0 with a tiny width is 1 px wide.
        assert_eq!(used_columns(&multicol(2, 100.0), 330.0, 10.0).count, 2);
        assert_eq!(used_columns(&multicol(0, 500.0), 330.0, 10.0).count, 1);
        assert_eq!(used_columns(&multicol(0, 0.25), 3.0, 0.0).count, 3);
        // Columns wider than the room squeeze to nothing, never negative.
        assert_eq!(used_columns(&multicol(4, 0.0), 10.0, 20.0).width, 0.0);
        // Hostile: a huge count or room stays within the limits.
        assert_eq!(used_columns(&multicol(0, 1.0), 1e300, 0.0).count, Multicol::MAX_COUNT);
        assert_eq!(used_columns(&multicol(Multicol::MAX_COUNT, 0.0), 0.0, 0.0).width, 0.0);
    }

    #[test]
    fn columns_balance_as_blink_balances_them() {
        // Six 20 high items with 10 below each (Edge 158, probed): 180 of content in 3 columns is 60, two in each.
        let items: Vec<ColumnItem> =
            (0..6).map(|i| ColumnItem { margin_after: 10.0, ..item(f64::from(i) * 30.0, 20.0) }).collect();
        let mut placement = vec![0; items.len()];
        assert_eq!(balanced_height_of(&items, 3, None, &mut placement).unwrap(), 60.0);
        assert_eq!(placement, [0, 0, 1, 1, 2, 2]);
        // Without the last margin, 170 / 3 rounds up to 1/64 px.
        let mut placement = vec![0; items.len()];
        let bare: Vec<ColumnItem> = (0..6).map(|i| item(f64::from(i) * 30.0, 20.0)).collect();
        assert_eq!(balanced_height_of(&bare, 3, None, &mut placement).unwrap(), (170.0f64 / 3.0 * 64.0).ceil() / 64.0);
        // An item taller than the estimate: the columns are at least its height.
        let tall = [item(0.0, 100.0), item(100.0, 10.0), item(110.0, 10.0)];
        let mut placement = vec![0; 3];
        assert_eq!(balanced_height_of(&tall, 3, None, &mut placement).unwrap(), 100.0);
        assert_eq!(placement, [0, 1, 1]);
        // Stretched by the smallest shortage: 3 items of 40 in 2 columns, 120 / 2 = 60 fits one each; stretch to 80.
        let three = [item(0.0, 40.0), item(40.0, 40.0), item(80.0, 40.0)];
        let mut placement = vec![0; 3];
        assert_eq!(balanced_height_of(&three, 2, None, &mut placement).unwrap(), 80.0);
        assert_eq!(placement, [0, 0, 1]);
        // A limit keeps the columns shorter; more columns then overflow.
        let mut placement = vec![0; 3];
        assert_eq!(balanced_height_of(&three, 2, Some(50.0), &mut placement).unwrap(), 50.0);
        assert_eq!(placement, [0, 1, 2]);
        // A forced break before the third: two runs.
        let mut forced = three;
        forced[2].flags = multicol_flags::BREAK_BEFORE;
        let mut placement = vec![0; 3];
        balanced_height_of(&forced, 2, None, &mut placement).unwrap();
        assert_eq!(placement, [0, 0, 1]);
    }

    /// The search gives the height Blink's scan gives (`DistributeImplicitBreaks`: each break to the first tallest run),
    /// on seeded runs and counts, ties and runs shorter than the tallest item included (audit of 2026-11-25, A2).
    #[test]
    fn implicit_breaks_are_blink_s() {
        fn scan(runs: &[f64], count: u32) -> f64 {
            let mut parts: Vec<(f64, u32)> = runs.iter().map(|&content| (content, 1)).collect();
            for _ in runs.len() as u32..count {
                let mut tallest = 0;
                for index in 1..parts.len() {
                    if part_size(parts[index].0, parts[index].1) > part_size(parts[tallest].0, parts[tallest].1) {
                        tallest = index;
                    }
                }
                parts[tallest].1 += 1;
            }
            parts.iter().map(|&(content, parts)| part_size(content, parts)).fold(0.0, f64::max)
        }
        let mut seed = 0xa2_u64;
        let mut next = |below: u64| {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (seed >> 33) % below
        };
        for _ in 0..400 {
            let runs: Vec<f64> = (0..1 + next(12)).map(|_| (next(6) * 25 + next(3)) as f64 / 3.0).collect();
            // Most counts a little over the runs; one case in twenty up to the most columns.
            let count = runs.len() as u32 + if next(20) == 0 { next(65_535 - 12) as u32 } else { next(40) as u32 };
            let floor = (next(4) * 10) as f64;
            let tallest = scan(&runs, count).max(floor);
            assert_eq!(distribute_implicit_breaks(&runs, count, floor).unwrap().max(floor), tallest, "{runs:?} {count} {floor}");
        }
    }

    /// `fill` checks its own steps in test builds (at most two per item: a break takes at most one line back); here
    /// on the shapes that take lines back the most: one paragraph of 10 000 lines in columns one line high and one and
    /// a half high (every break violates `orphans` or `widows`), 3 000 paragraphs of three lines (two lines never fit
    /// on both sides) and of two. Every line is placed, in order, each column after the one before.
    /// A paragraph's lines as column items: `count` lines 20 high from `at`, of block `group`.
    fn lines_of(count: u32, group: u32, at: f64, orphans: u16, widows: u16) -> Vec<ColumnItem> {
        (0..count)
            .map(|line| ColumnItem { group, line, lines: count, orphans, widows, ..item(at + f64::from(line) * 20.0, 20.0) })
            .collect()
    }

    /// The audit of document ABI 45, F2: `orphans` 0 reaches `fill` through the Rust API only (the C ABI takes 0 as
    /// 2), where it is 1 (`line_break`), or a column would start again at its own first line for ever: paragraphs
    /// of `orphans` 0 and `widows` 0 to 9 000 in columns of every height end, each line placed once, in order.
    #[test]
    fn orphans_of_zero_end() {
        for widows in [0u16, 1, 2, 3, 7, 9_000] {
            for lines in [1u32, 2, 3, 7, 40] {
                let items = lines_of(lines, 0, 0.0, 0, widows);
                for height in [1.0, 19.0, 20.0, 30.0, 40.0, 60.0, 100.0, 1e6] {
                    let mut placement = vec![(0u32, 0u32); items.len()];
                    let (used, _, _) = fill(&items, height, &mut placement, None).unwrap();
                    assert!(used >= 1 && used <= lines, "widows {widows}, {lines} lines in {height}: {used}");
                    assert!(placement.windows(2).all(|pair| pair[0].0 <= pair[1].0), "widows {widows}, {lines} in {height}");
                }
            }
        }
    }

    /// The audit of document ABI 45, M14 and M29: a break that violates a block's `orphans` is a column that does not
    /// fit, in the search of the lattice too (`least_fitting`: seven lines of `orphans` 1 000 fit three columns 60
    /// high, each break violating: the least height without one is the whole paragraph's, 140), and the break taken
    /// before a split box's block-end border reports it (two lines of `orphans` 3 and a border 10 high in columns 45
    /// high: the border takes the second line along, one line left where three are asked).
    #[test]
    fn violating_breaks_do_not_fit() {
        let items = lines_of(7, 0, 0.0, 1_000, 2);
        let mut placement = vec![(0u32, 0u32); items.len()];
        assert_eq!(fill(&items, 60.0, &mut placement, None).unwrap(), (3, Some(20.0), true));
        assert_eq!(least_fitting((&items, Flows::default()), 3, 20.0, 140.0, &mut placement, &mut []).unwrap(), 140.0);
        // Without the paragraph's wish, 60 fits.
        let plain = lines_of(7, 0, 0.0, 1, 1);
        assert_eq!(least_fitting((&plain, Flows::default()), 3, 20.0, 140.0, &mut placement, &mut []).unwrap(), 60.0);

        let mut bordered = lines_of(2, 0, 0.0, 3, 2);
        bordered.push(ColumnItem::tail(40.0, 10.0, 0.0, 0));
        let mut placement = vec![(0u32, 0u32); bordered.len()];
        let (used, _, violating) = fill(&bordered, 45.0, &mut placement, None).unwrap();
        assert_eq!((used, violating), (2, true));
        assert_eq!(placement.iter().map(|&(first, _)| first).collect::<Vec<_>>(), [0, 1, 1]);
        // With lines enough before the break (orphans 1), none.
        let mut kept = lines_of(2, 0, 0.0, 1, 1);
        kept.push(ColumnItem::tail(40.0, 10.0, 0.0, 0));
        assert!(!fill(&kept, 45.0, &mut placement, None).unwrap().2);
    }

    #[test]
    fn line_breaks_take_one_line_back_at_most() {
        let paragraph = |count: u32, group: u32, at: f64| -> Vec<ColumnItem> {
            (0..count)
                .map(|line| ColumnItem {
                    group,
                    line,
                    lines: count,
                    ..item(at + f64::from(line) * 20.0, 20.0)
                })
                .collect()
        };
        let mut shapes: Vec<Vec<ColumnItem>> = vec![paragraph(10_000, 0, 0.0)];
        for lines in [3u32, 2] {
            let mut items = Vec::new();
            for group in 0..3_000u32 {
                items.extend(paragraph(lines, group, f64::from(group * lines) * 20.0));
            }
            shapes.push(items);
        }
        for items in &shapes {
            for height in [20.0, 30.0, 45.0, 60.0, 1.0] {
                let mut placement = vec![(0, 0); items.len()];
                let mut tops = Vec::new();
                let (used, _, _) = fill(items, height, &mut placement, Some(&mut tops)).unwrap();
                assert!(placement.windows(2).all(|pair| pair[0].0 <= pair[1].0));
                assert_eq!(placement.last().map(|place| place.1 + 1), Some(used));
                assert!(used as usize <= items.len());
            }
        }
    }

    /// Step 2c: a break before a box's block-end border and padding takes the box's last piece along (a last resort,
    /// as Blink's `FinishFragmentation`), its last line with the one before it when `widows` asks for it. Then 3 000
    /// boxes of a block 30 high and a border 10 high, and of three lines and such a border, in columns 35, 40, 45, 20
    /// and 1 high: every piece placed in order, a pass at most three steps per piece (test builds count them).
    #[test]
    fn tails_take_their_box_s_last_piece_along() {
        let items = [item(0.0, 30.0), item(30.0, 30.0), ColumnItem::tail(60.0, 10.0, 0.0, 0)];
        let mut placement = vec![(0, 0); items.len()];
        fill(&items, 60.0, &mut placement, None).unwrap();
        assert_eq!(placement, [(0, 0), (1, 1), (1, 1)]);
        let line = |group: u32, line: u32, lines: u32, at: f64| ColumnItem { group, line, lines, ..item(at, 20.0) };
        let items: Vec<ColumnItem> =
            (0..4).map(|index| line(0, index, 4, f64::from(index) * 20.0)).chain([ColumnItem::tail(80.0, 10.0, 0.0, 0)]).collect();
        let mut placement = vec![(0, 0); items.len()];
        fill(&items, 80.0, &mut placement, None).unwrap();
        assert_eq!(placement, [(0, 0), (0, 0), (1, 1), (1, 1), (1, 1)]);
        let mut shapes: Vec<Vec<ColumnItem>> = vec![Vec::new(), Vec::new()];
        for group in 0..3_000u32 {
            let at = f64::from(group) * 40.0;
            shapes[0].extend([item(at, 30.0), ColumnItem::tail(at + 30.0, 10.0, 0.0, 0)]);
            let at = f64::from(group) * 70.0;
            shapes[1].extend((0..3).map(|index| line(group, index, 3, at + f64::from(index) * 20.0)));
            shapes[1].push(ColumnItem::tail(at + 60.0, 10.0, 0.0, 0));
        }
        for items in &shapes {
            for height in [35.0, 40.0, 45.0, 20.0, 1.0] {
                let mut placement = vec![(0, 0); items.len()];
                let mut tops = Vec::new();
                let (used, _, _) = fill(items, height, &mut placement, Some(&mut tops)).unwrap();
                assert!(placement.windows(2).all(|pair| pair[0].0 <= pair[1].0));
                assert_eq!(placement.last().map(|place| place.1 + 1), Some(used));
                assert!(used as usize <= items.len());
            }
        }
    }

    /// Audit of step 2c, C1: balancing stretches the columns by the smallest shortage for `STRETCH_PASSES`, then
    /// searches the lattice. In two columns, m whole blocks 1 high, one m high and m more 1 high need columns 2 m high
    /// (the tall block shares a column with m small ones): from 1.5 m, stretching takes m / 2 passes of 3 m pieces each
    /// (1.4 s for 20 000 children in release). The search finds 2 m for m of 20 (stretched only), 100 and 20 000, in
    /// bounded time.
    #[test]
    fn balancing_searches_once_stretching_takes_too_many_passes() {
        for m in [20u32, 100, 20_000] {
            let mut items: Vec<ColumnItem> = Vec::new();
            let mut at = 0.0;
            for index in 0..2 * m + 1 {
                let height = if index == m { f64::from(m) } else { 1.0 };
                items.push(item(at, height));
                at += height;
            }
            let mut placement = vec![(0, 0); items.len()];
            let mut tops = Vec::new();
            let started = std::time::Instant::now();
            let height = balanced_height(&items, 2, None, &mut placement, &mut tops).unwrap();
            assert!(started.elapsed().as_secs() < 5, "{m}: {:?}", started.elapsed());
            assert_eq!(height, f64::from(2 * m), "{m}");
            assert_eq!(placement.last().map(|place| place.1), Some(1), "{m}");
        }
    }

    /// The counter-check of the audit of step 2c: the search counts the lattice in integers (C1-bis: m blocks 1e13 px
    /// high, one 1e15 high and m more, in two columns, searched forever in floats), tries its lower bound (C1-ter: m of
    /// 31 and 32 gave 62 and 64 and 1/64), and goes up to the lowest piece's bottom (C1-ter: a last piece above the
    /// others, pulled up by a negative margin, left the content in three columns of two).
    #[test]
    fn the_balancing_search_ends_and_is_exact() {
        let pattern = |m: u32, small: f64| -> Vec<ColumnItem> {
            let mut items = Vec::new();
            let mut at = 0.0;
            for index in 0..2 * m + 1 {
                let height = if index == m { f64::from(m) * small } else { small };
                items.push(item(at, height));
                at += height;
            }
            items
        };
        let balance = |items: &[ColumnItem], count: u32| {
            let mut placement = vec![(0, 0); items.len()];
            let mut tops = Vec::new();
            let started = std::time::Instant::now();
            let height = balanced_height(items, count, None, &mut placement, &mut tops).unwrap();
            assert!(started.elapsed().as_secs() < 5, "{:?}", started.elapsed());
            (height, placement.last().map_or(0, |place| place.1) + 1)
        };
        for m in [31u32, 32, 100] {
            assert_eq!(balance(&pattern(m, 1.0), 2), (f64::from(2 * m), 2), "{m}");
        }
        // 100 blocks 1e13 high, one 1e15 high, 100 more: past 2^47 px.
        let (height, used) = balance(&pattern(100, 1e13), 2);
        assert!(height.is_finite() && height >= 2e15 && used <= 2, "{height} {used}");
        // A last piece pulled up above the others' bottom: the columns hold everything in two all the same.
        let mut items = pattern(100, 1.0);
        let end = items.last().map_or(0.0, |item| item.bottom());
        items.push(item(end - 150.0, 1.0));
        let (_, used) = balance(&items, 2);
        assert_eq!(used, 2);
    }

    /// An item that may be cut runs on into at most `MAX_SLICED_COLUMNS` more columns, counted at once: one block
    /// 1e9 high in columns 1/64 px high fills 131 071 columns in one step, with two segments of tops; its rest
    /// overflows the last.
    #[test]
    fn a_cut_item_runs_into_max_sliced_columns_at_most() {
        let block = ColumnItem { sliceable: true, ..item(0.0, 1e9) };
        let mut placement = vec![(0, 0)];
        let mut tops = Vec::new();
        let (used, shortage, _) = fill(&[block], 1.0 / 64.0, &mut placement, Some(&mut tops)).unwrap();
        assert_eq!(used, MAX_SLICED_COLUMNS + 1);
        assert_eq!(placement[0], (0, MAX_SLICED_COLUMNS));
        assert_eq!(tops.len(), 2);
        assert_eq!(top_of(&tops, MAX_SLICED_COLUMNS), f64::from(MAX_SLICED_COLUMNS) / 64.0);
        // (It lacks what its last column holds, which balancing makes the columns taller by.)
        let last = 1e9 - f64::from(MAX_SLICED_COLUMNS) / 64.0;
        assert!(shortage.is_some_and(|short| (short - last).abs() < 1e-3));
        // A column 0 high cuts nothing.
        let (used, _, _) = fill(&[block], 0.0, &mut placement, None).unwrap();
        assert_eq!(used, 1);
    }

    /// A piece that may be cut is not cut in its block-start border and padding (`head`): 50 high after a block 50
    /// high in columns 60 high, it goes whole to the second column (Chromium 158, WPT css-break
    /// `increase-fragmentainer-size-tall-border`); with no head, it is cut at the first's end; at a column's top, it
    /// stays there whatever its head.
    #[test]
    fn a_cut_item_s_head_is_not_cut() {
        let place = |head: f64, before: bool| {
            let mut items = if before { vec![item(0.0, 50.0)] } else { Vec::new() };
            let at = items.len() as f64 * 50.0;
            items.push(ColumnItem { sliceable: true, head, ..item(at, 50.0) });
            let mut placement = vec![(0, 0); items.len()];
            fill(&items, 60.0, &mut placement, None).unwrap();
            *placement.last().unwrap()
        };
        assert_eq!(place(50.0, true), (1, 1));
        assert_eq!(place(0.0, true), (0, 1));
        assert_eq!(place(70.0, false), (0, 0));
    }

    #[test]
    fn hostile_columns_end() {
        // Thousands of tiny items in the most columns, and items far apart, end with every item placed.
        let items: Vec<ColumnItem> = (0..5000).map(|i| item(f64::from(i) * 1e6, 1.0)).collect();
        let mut placement = vec![0; items.len()];
        let height = balanced_height_of(&items, Multicol::MAX_COUNT, None, &mut placement).unwrap();
        assert!(height.is_finite());
        assert!(placement.windows(2).all(|pair| pair[0] <= pair[1]));
        let mut placement = vec![0; items.len()];
        balanced_height_of(&items, 2, None, &mut placement).unwrap();
        assert!(placement.iter().all(|&column| column <= 5000));
    }
}
