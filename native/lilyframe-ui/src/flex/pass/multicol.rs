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
//! Not yet: lines of a run with an atomic inline (an inline-block, an image: painted from its own box, which would
//! move line by line) or a float, a box with an outline or a transformation (it stays whole), a spanner deeper than a container's own children (`column-span: all` splits the
//! columns into rows, `share_columns`), floats and absolute boxes inside the columns (they stay where the single column puts
//! them), columns in a vertical writing mode, a container whose content is inline-level (laid out as one column).

use super::*;
use crate::flex::style::layout_unit;
use crate::flex::{Direction, Multicol, Rect, multicol_flags};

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
        let fitting = ((available + gap) / (width + gap)).floor();
        let fitting = if fitting.is_finite() { fitting.clamp(1.0, f64::from(Multicol::MAX_COUNT)) as u32 } else { 1 };
        if multicol.count == 0 { fitting } else { multicol.count.min(fitting).max(1) }
    } else {
        multicol.count.max(1)
    };
    // LayoutUnit division by an integer truncates to 1/64 px.
    let width = (((available + gap) * 64.0 / f64::from(count)).floor() / 64.0 - gap).max(0.0);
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
    pub group: u32,
    pub line: u32,
    pub lines: u32,
    pub orphans: u16,
    pub widows: u16,
    /// The block-end border and padding of a box the columns split (step 2c): a break before it is a last resort, as
    /// Blink's `FinishFragmentation` has it, so the column takes the box's last piece along when it can (`fill`).
    pub tail: bool,
}

/// The line boxes a block whose content is one run got inside columns (`Pass::keep_lines`): its record's children
/// (its layout identity, [`NONE`] until the record is made) and its lines in `Workspace::line_boxes` (their tops
/// from its border box's top, and heights).
#[derive(Clone, Copy, Debug)]
pub(crate) struct LineSet {
    pub children: u32,
    pub start: u32,
    pub count: u32,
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

/// A box the columns placed over several columns (step 2c): its placed record's children (its layout identity) and
/// its `count` fragments, from its border box (the union of them): the first `x` from its left, each next one `step`
/// further (less in a right-to-left container), all `width` wide; the first from `top` to `height`, the ones between
/// from 0 to `height`, the last from 0 to `bottom`. Its block-start edge is in its first fragment only, its block-end
/// edge in its last (`box-decoration-break: slice`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct BoxFragments {
    pub children: u32,
    pub count: u32,
    pub x: f64,
    pub step: f64,
    pub top: f64,
    pub bottom: f64,
    pub width: f64,
    pub height: f64,
}

impl BoxFragments {
    /// Fragment `index`'s border box (x, y, width, height) from the box's, and whether it has the box's block-start
    /// and block-end edges.
    pub(crate) fn fragment(&self, index: u32) -> ([f64; 4], bool, bool) {
        let (first, last) = (index == 0, index + 1 == self.count);
        let top = if first { self.top } else { 0.0 };
        let bottom = if last { self.bottom } else { self.height };
        ([self.x + f64::from(index) * self.step, top, self.width, (bottom - top).max(0.0)], first, last)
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
    /// margin after it, and a forced break after the box on it (`flags`).
    fn tail(top: f64, height: f64, margin_after: f64, flags: u32) -> Self {
        ColumnItem {
            top,
            height,
            margin_after,
            flags: flags & multicol_flags::BREAK_AFTER,
            sliceable: false,
            group: NONE,
            line: 0,
            lines: 0,
            orphans: 2,
            widows: 2,
            tail: true,
        }
    }

    fn bottom(&self) -> f64 {
        self.top + self.height
    }
}

/// The most columns sliced items run on into: past them, the rest of an item overflows its last column (a column
/// 1/64 px high would otherwise cut a box 1e9 high 6.4e10 times).
const MAX_SLICED_COLUMNS: u32 = 2 * Multicol::MAX_COUNT;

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
    mut tops: Option<&mut Vec<Tops>>,
) -> Result<(u32, Option<f64>, bool), FlexError> {
    let record = |tops: &mut Option<&mut Vec<Tops>>, segment: Tops| -> Result<(), FlexError> {
        if let Some(tops) = tops.as_deref_mut() {
            tops.try_reserve(1).map_err(|_| FlexError::AllocationFailed)?;
            tops.push(segment);
        }
        Ok(())
    };
    if let Some(tops) = tops.as_deref_mut() {
        tops.clear();
    }
    record(&mut tops, Tops { column: 0, top: 0.0, step: 0.0 })?;
    let mut column = 0u32;
    let mut start = 0usize;
    let mut column_top = 0.0;
    let mut shortage: Option<f64> = None;
    let mut violating = false;
    // A column shorter than 1/64 px cuts nothing: every cut moves the content on by at least that.
    let cuts = height >= 1.0 / 64.0;
    let mut index = 0;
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
            .sum::<usize>();
    #[cfg(test)]
    let mut steps = 0usize;
    while index < items.len() {
        #[cfg(test)]
        {
            steps += 1;
            assert!(steps <= limit, "fill: {steps} steps for {} items", items.len());
        }
        let item = &items[index];
        let sliced = item.sliceable && cuts;
        if index > start {
            let forced = item.flags & multicol_flags::BREAK_BEFORE != 0
                || items[index - 1].flags & multicol_flags::BREAK_AFTER != 0;
            let used = item.bottom() - column_top;
            // An item that may be cut goes to the next column only when it starts past this one's end.
            let breaks = if sliced {
                forced || item.top >= column_top + height - 1e-9
            } else {
                forced || used > height + 1e-9
            };
            if breaks {
                // A line of a split block may take lines before it along (`orphans`, `widows`): the column starts
                // there, and they are placed again in it.
                let mut at = index;
                if !forced && !sliced {
                    let short = used - height;
                    shortage = Some(shortage.map_or(short, |known: f64| known.min(short)));
                    if item.group != NONE {
                        let violates;
                        (at, violates) = line_break(items, index, start);
                        violating |= violates;
                    } else if item.tail && index - 1 > start {
                        // A break before a box's block-end border and padding is a last resort: its last piece goes on
                        // to the next column with them when something stays in this one (Edge 158, `column-fill:
                        // auto` 60 high: two blocks 30 high in a box with a 10 px bottom border, the second and the
                        // border in the second column), `orphans` and `widows` kept when that piece is a line.
                        let before = index - 1;
                        at = if items[before].group != NONE {
                            let violates;
                            (at, violates) = line_break(items, before, start);
                            violating |= violates;
                            at
                        } else {
                            before
                        };
                    }
                }
                column += 1;
                start = at;
                column_top = items[at].top;
                record(&mut tops, Tops { column, top: column_top, step: 0.0 })?;
                index = at;
            }
        }
        // The item the column goes on with (an earlier line, when the break went back).
        let item = &items[index];
        let sliced = item.sliceable && cuts;
        let first = column;
        if sliced {
            // Cut at each column's end until the rest fits: counted, not walked, and one segment of tops for all the
            // columns it runs into, so that a pass costs one step per item however many columns it reaches.
            let over = item.bottom() - column_top - height - 1e-9;
            if over > 0.0 {
                let cuts = (over / height).ceil().min(f64::from(MAX_SLICED_COLUMNS.saturating_sub(column))) as u32;
                if cuts > 0 {
                    record(&mut tops, Tops { column: column + 1, top: column_top + height, step: height })?;
                }
                if cuts > 0 {
                    column_top += f64::from(cuts) * height;
                    column += cuts;
                    start = index;
                }
            }
        }
        placement[index] = (first, column);
        index += 1;
    }
    Ok((column + u32::from(!items.is_empty()), shortage, violating))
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

/// The block size `content` needs when broken into `parts` columns, rounded up to 1/64 px from a float division
/// (Blink's `ContentRun::ColumnBlockSize`, `LayoutUnit::FromFloatCeil`).
fn part_size(content: f64, parts: u32) -> f64 {
    let size = content as f32 / parts as f32;
    (f64::from(size) * 64.0).ceil() / 64.0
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
    // The fewest parts of a run no taller than `size` (part sizes only shrink as the parts grow), `count + 1` for none.
    let parts = |content: f64, size: f64| -> u64 {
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
    };
    let fits = |size: f64| {
        let mut total = 0u64;
        for &content in runs {
            total += parts(content, size);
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
    let (mut low, mut high) = ((floor * 64.0).floor().max(0.0) as u64, (ceiling * 64.0).ceil() as u64);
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
        if fits(middle as f64 / 64.0) {
            high = middle;
        } else {
            low = middle;
        }
    }
    Ok(high as f64 / 64.0)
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
    if items.is_empty() {
        return Ok(0.0);
    }
    // Content runs between forced breaks: the first from the content box's top, the last to its last item's bottom
    // margin (a multi-column container holds its content's margins, as the root of a formatting context; Edge 158:
    // six 20 high blocks with 10 below each in three columns are 60 high, 180 / 3).
    let mut runs: Vec<f64> = Vec::new();
    let mut start_top = 0.0;
    for index in 1..=items.len() {
        let last = index == items.len();
        let forced = last
            || items[index].flags & multicol_flags::BREAK_BEFORE != 0
            || items[index - 1].flags & multicol_flags::BREAK_AFTER != 0;
        if forced {
            let end = items[index - 1].bottom() + if last { items[index - 1].margin_after.max(0.0) } else { 0.0 };
            runs.try_reserve(1).map_err(|_| FlexError::AllocationFailed)?;
            runs.push(end - start_top);
            if !last {
                start_top = items[index].top;
            }
        }
    }
    let forced_breaks = runs.len() as u32 - 1;
    // What cannot be cut: the columns are at least as tall as the tallest whole item.
    let tallest_item = items.iter().filter(|item| !item.sliceable).map(|item| item.height).fold(0.0, f64::max);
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
    for pass in 0..=items.len() {
        let (used, shortage, violating) = fill(items, height, placement, None)?;
        if (used <= count && !violating) || count <= forced_breaks + 1 {
            break;
        }
        let Some(shortage) = shortage else { break };
        let taller = constrain(height + shortage);
        if taller <= height {
            break;
        }
        if pass + 1 >= STRETCH_PASSES {
            // Up to where every run fits in a column of its own: its lowest piece's bottom, which may not be its last
            // one's (a negative margin; counter-check of the audit, C1-ter: 116 px in three columns, not 200 in two).
            let lowest = items.iter().map(|item| item.bottom() + item.margin_after.max(0.0)).fold(0.0, f64::max);
            height = least_fitting(items, count, taller, constrain(tallest_run.max(lowest).max(taller)), placement)?;
            break;
        }
        height = taller;
    }
    fill(items, height, placement, Some(tops))?;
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
    items: &[ColumnItem],
    count: u32,
    low: f64,
    high: f64,
    placement: &mut [(u32, u32)],
) -> Result<f64, FlexError> {
    // At most `count` columns, and no break that violates a block's `orphans` or `widows` (`balanced_height`).
    let mut fits = |height: f64| -> Result<bool, FlexError> {
        let (used, _, violating) = fill(items, height, placement, None)?;
        Ok(used <= count && !violating)
    };
    if !fits(high)? {
        return Ok(high);
    }
    // The lattice points from `low` to `high`, `low` itself the first when it is one; past 2^53 of them, `high`.
    let (first, last) = ((low.max(0.0) * 64.0).ceil(), (high * 64.0).floor());
    if !(first <= last && last < 9_007_199_254_740_992.0) {
        return Ok(high);
    }
    let (mut lower, mut upper) = (first as u64, last as u64);
    let mut best = high;
    while lower <= upper {
        let middle = lower + (upper - lower) / 2;
        if fits(middle as f64 / 64.0)? {
            best = middle as f64 / 64.0;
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
    /// A box's multi-column container record: a block container whose `column-count` or `column-width` is set.
    pub(super) fn multicol_of(&self, node: u32) -> Option<Multicol> {
        let style = self.own_style(node);
        let block_container = style.display.is_block() && !(style.inline && style.display == Display::Block);
        let multicol = *self.source.multicol(self.source_of(node))?;
        (block_container && multicol.is_container()).then_some(multicol)
    }

    /// A multi-column container's used columns in its content width `available`, when its children can be shared
    /// out whole: none of its in-flow children is inline-level (content in lines stays one column for now).
    pub(super) fn columns_of(
        &self,
        node: u32,
        style: &Style,
        available: f64,
        (child_base, child_count): (usize, usize),
    ) -> Option<Columns> {
        let multicol = self.multicol_of(node)?;
        for index in child_base..child_base + child_count {
            let child = self.ws.children[index];
            if self.in_flow(child) && !self.floating(child) && self.inline_level(child) {
                return None;
            }
        }
        Some(columns_for(&multicol, style, available))
    }

    /// Share a multi-column container's in-flow children out between its columns, from where the single column put
    /// them (`content_top` its content box's top, `available` its width): splits those the columns may split
    /// ([`Self::fragmentation`]), moves the records to their columns and returns the columns' height and how many
    /// columns hold content (at most `u16::MAX`, which the display list's rules use: audit of 2026-11-25, A1), and
    /// with spanners, its entry of rows (`Workspace::column_rows`), which its record completes.
    /// `definite` is the content box's definite height (then the columns are that tall when `column-fill: auto`, at
    /// most that tall when balanced), `maximum` its maximum.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn share_columns(
        &mut self,
        node: u32,
        style: &Style,
        multicol: Multicol,
        columns: Columns,
        (child_base, child_count, result_base): (usize, usize, usize),
        (content_top, available): (f64, f64),
        definite: Option<f64>,
        maximum: Option<f64>,
    ) -> Result<(f64, u16, Option<usize>), PassError> {
        let mut boxes: Vec<ColumnBox> = Vec::new();
        let mut items: Vec<ColumnItem> = Vec::new();
        let rtl = style.text_direction == Direction::Rtl;
        // Rows of columns between spanners (`column-span: all`, CSS Multi-column 1 §6, as Blink's column rows): each
        // balanced on its own, a spanner below the row before it across the content box, its margins its own (Edge
        // 158: six blocks 20 high in three columns, a spanner 30 high with margins of 10, three blocks: rows 40 and 20
        // high, the spanner at 50, the container 110 high). `row_top` is where the next row starts, from the content
        // box's top; `flow_top` where its content starts in the single column.
        let (mut row_top, mut flow_top, mut filled) = (0.0, 0.0, 0u16);
        // This container's own entry of rows, opened at its first row (verification of 939d3e4, C2: an absolute box
        // with spanners laid out after its container's rows went into the container's entry, still open).
        let mut entry: Option<usize> = None;
        let limit = definite.or(maximum);
        let remaining = |limit: Option<f64>, row_top: f64| limit.map(|limit| (limit - row_top).max(0.0));
        let mut spanned = false;
        for index in 0..child_count {
            let child = self.ws.children[child_base + index];
            let placed = self.ws.results[result_base + index];
            if placed == NONE || !self.in_flow(child) || self.floating(child) {
                continue;
            }
            if self.spanner(child) {
                // The row before it, balanced however its container fills (only the last row is filled in turn).
                let row = Row { columns, rtl, available, content_top, row_top, flow_top };
                let (height, used) =
                    self.share_row(node, &mut boxes, &mut items, &row, None, remaining(limit, row_top))?;
                self.note_row(&mut entry, row_top, height, used)?;
                filled = filled.max(used);
                row_top += height;
                // A relative spanner moves alone, as Edge's: its offset is no part of the rows (verification of
                // 939d3e4, C3: `top: 1000px` moved the next row 1 000 px up).
                let (_, shift) = self.style(child).relative_offset(Some(available), definite);
                let laid = self.ws.records[placed as usize];
                let record = &mut self.ws.records[placed as usize];
                record.y = layout_unit(content_top + row_top + laid.margins.top) + shift;
                row_top += laid.margins.top + laid.height + laid.margins.bottom;
                flow_top = laid.y - shift - content_top + laid.height + laid.margins.bottom;
                spanned = true;
                continue;
            }
            self.collect_pieces(placed, content_top, &mut boxes, &mut items)
                .map_err(|error| self.fail(node, error))?;
        }
        // The last row: `column-fill: auto` in a definite height fills it one column after the other, in the height
        // the rows and spanners above leave (Edge 158).
        let sequential = definite.filter(|_| multicol.fills_sequentially()).map(|definite| (definite - row_top).max(0.0));
        let row = Row { columns, rtl, available, content_top, row_top, flow_top };
        let (height, used) = self.share_row(node, &mut boxes, &mut items, &row, sequential, remaining(limit, row_top))?;
        filled = filled.max(used);
        if spanned {
            self.note_row(&mut entry, row_top, height, used)?;
        }
        let height = match sequential {
            Some(_) if !spanned => definite.unwrap_or(0.0).max(0.0),
            _ => row_top + height,
        };
        Ok((height, filled, entry))
    }

    /// Shares a row's pieces (`items`, of `boxes`, from `row.flow_top` in the single column) out between its columns
    /// and places them from `row.row_top`: balanced within `limit`, or filled in turn `sequential` high. Returns the
    /// row's height and how many columns hold content (at most `u16::MAX`); empties `boxes` and `items`.
    fn share_row(
        &mut self,
        node: u32,
        boxes: &mut Vec<ColumnBox>,
        items: &mut Vec<ColumnItem>,
        row: &Row,
        sequential: Option<f64>,
        limit: Option<f64>,
    ) -> Result<(f64, u16), PassError> {
        if items.is_empty() {
            boxes.clear();
            return Ok((0.0, 0));
        }
        for item in items.iter_mut() {
            item.top -= row.flow_top;
        }
        let mut placement = Vec::new();
        placement
            .try_reserve(items.len())
            .map_err(|_| self.fail(node, FlexError::AllocationFailed))?;
        placement.resize(items.len(), (0u32, 0u32));
        let mut tops = Vec::new();
        let height = match sequential {
            // `column-fill: auto` in a definite height: one column after the other, as many as the content needs.
            Some(definite) => {
                let whole = items.iter().filter(|item| !item.sliceable).map(|item| item.height);
                let height = definite.max(whole.fold(0.0, f64::max));
                fill(items, height, &mut placement, Some(&mut tops)).map_err(|error| self.fail(node, error))?;
                definite
            }
            None => balanced_height(items, row.columns.count, limit, &mut placement, &mut tops)
                .map_err(|error| self.fail(node, error))?,
        };
        let placed = Placed {
            columns: row.columns,
            rtl: row.rtl,
            available: row.available,
            content_top: row.content_top,
            height,
            row_top: row.row_top,
            delta: row.row_top - row.flow_top,
        };
        self.place_pieces(boxes, &placement, &tops, &placed)?;
        // Placement only grows: the last item's last column is the last column.
        let filled = placement.last().map_or(0, |&(_, last)| last.saturating_add(1));
        boxes.clear();
        items.clear();
        Ok((height, u16::try_from(filled).unwrap_or(u16::MAX)))
    }

    /// A child the columns span (`column-span: all`): in flow, block-level, not a float. Only a container's own
    /// children for now (Edge 158 also lets one deeper in a block child span, splitting that block around it).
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

    /// How the columns may break a box laid out in the single column (CSS Fragmentation 3 §4, as Edge 158 breaks
    /// them): between its children when they are all in-flow block-level boxes, between its lines when its content is
    /// one run of text and inline boxes, anywhere when it is an empty block, not at all otherwise; its border and padding
    /// are sliced at the breaks (step 2c). Not split for now (Blink splits them): a box with an outline or a
    /// transformation ([`LayoutSource::unbreakable`]: drawn once, not in each fragment), `break-inside: avoid` (Blink breaks inside when nothing better fits),
    /// a scroll container, a flex, grid, table or MathML box, a multi-column container, replaced or measured content,
    /// a box in another writing mode, an anonymous box.
    fn fragmentation(&self, record: &BoxRecord) -> Fragmentation {
        let node = record.node;
        if node & VARIANT != 0 || record.height <= 0.0 {
            return Fragmentation::Whole;
        }
        let style = self.own_style(node);
        let source = self.source_of(node);
        let flags = self.source.multicol(source).map_or(0, |own| own.flags);
        if style.display != Display::Block
            || style.inline
            || style.overflow != Overflow::Visible
            || style.writing_mode != WritingMode::HorizontalTb
            || flags & multicol_flags::AVOID_BREAK_INSIDE != 0
            || self.is_measured(node)
            || self.source.is_replaced(source)
            || self.source.unbreakable(source)
            || self.multicol_of(node).is_some()
        {
            return Fragmentation::Whole;
        }
        if record.child_count == 0 {
            return Fragmentation::Slice;
        }
        let children = record.children as usize..record.children as usize + record.child_count as usize;
        let mut inline = 0usize;
        for &child in &self.ws.record_children[children.clone()] {
            let child = &self.ws.records[child as usize];
            if child.flags & PENDING != 0 || !self.in_flow(child.node) || self.floating(child.node) {
                return Fragmentation::Whole;
            }
            inline += usize::from(self.inline_level(child.node));
        }
        match inline {
            0 => Fragmentation::Split,
            all if all == children.len() => self.lines_of(record).map_or(Fragmentation::Whole, Fragmentation::Lines),
            _ => Fragmentation::Whole,
        }
    }

    /// The line boxes a block whose content is one run kept inside columns (`keep_lines`; at least two), when its run
    /// holds only text and inline boxes (an atomic inline is painted from its own box, which would have to move with
    /// its line, and a float or an absolute box would stay where the single column put it).
    fn lines_of(&self, record: &BoxRecord) -> Option<u32> {
        let at = self.ws.line_sets.partition_point(|set| set.children < record.children);
        self.ws.line_sets.get(at).filter(|set| set.children == record.children && set.count >= 2)?;
        // Every box below: a text run or an inline box (`InlineKind::Text`, `InlineKind::Box`).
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
            if child.flags & PENDING != 0
                || child.node & VARIANT != 0
                || !matches!(self.inline_kind(child.node), super::inline_run::InlineKind::Text | super::inline_run::InlineKind::Box)
            {
                return None;
            }
            let range = child.children as usize..child.children as usize + child.child_count as usize;
            stack.try_reserve(range.len()).ok()?;
            stack.extend_from_slice(&self.ws.record_children[range]);
        }
        Some(at as u32)
    }

    /// A box's block-end border and padding (step 2c): what its last fragment ends with.
    fn tail_of(&self, record: &BoxRecord) -> f64 {
        (self.own_style(record.node).border.bottom + record.padding.bottom).max(0.0)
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
        for &[top, height, _] in &ws.run_lines {
            ws.line_boxes.push([run_top + top, height]);
        }
        ws.line_sets.push(LineSet { children: NONE, start: start as u32, count: count as u32 });
    }

    /// The boxes below a container's in-flow child `top` (a placed record) that the columns place, in document order
    /// (`boxes`: the child, and below each box they split its children), and the pieces among them they do not split
    /// further (`items`). A forced break before or after a box goes before its first piece or after its last.
    fn collect_pieces(
        &self,
        top: u32,
        content_top: f64,
        boxes: &mut Vec<ColumnBox>,
        items: &mut Vec<ColumnItem>,
    ) -> Result<(), FlexError> {
        let reserve = |boxes: &mut Vec<ColumnBox>, items: &mut Vec<ColumnItem>| {
            boxes.try_reserve(1).and_then(|()| items.try_reserve(1)).map_err(|_| FlexError::AllocationFailed)
        };
        // The open boxes being split, and the next child of each to visit.
        let mut open: Vec<(usize, u32)> = Vec::new();
        let mut before = 0u32;
        let mut visit = |pass: &Self,
                         record: u32,
                         parent: u32,
                         (x, y): (f64, f64),
                         boxes: &mut Vec<ColumnBox>,
                         items: &mut Vec<ColumnItem>,
                         open: &mut Vec<(usize, u32)>|
         -> Result<(), FlexError> {
            reserve(boxes, items)?;
            let laid = pass.ws.records[record as usize];
            let flags = pass.source.multicol(pass.source_of(laid.node)).map_or(0, |own| own.flags);
            if flags & multicol_flags::BREAK_BEFORE != 0 {
                before = multicol_flags::BREAK_BEFORE;
            }
            let index = boxes.len();
            let (x, y) = (x + laid.x, y + laid.y);
            let fragmentation = pass.fragmentation(&laid);
            boxes.push(ColumnBox {
                record,
                parent,
                x,
                y,
                first: items.len() as u32,
                last: items.len() as u32,
                end: index as u32 + 1,
                split: fragmentation == Fragmentation::Split,
                after: flags & multicol_flags::BREAK_AFTER,
                lines: match fragmentation {
                    Fragmentation::Lines(set) => set,
                    _ => NONE,
                },
                width: laid.width,
                height: laid.height,
            });
            if let Fragmentation::Lines(set) = fragmentation {
                let set = pass.ws.line_sets[set as usize];
                let lines = &pass.ws.line_boxes[set.start as usize..(set.start + set.count) as usize];
                // Its block-end border and padding: a piece of their own after its last line (step 2c).
                let tail = pass.tail_of(&laid);
                items.try_reserve(lines.len() + 1).map_err(|_| FlexError::AllocationFailed)?;
                let style = pass.style(laid.node);
                let (orphans, widows) = (style.orphans, style.widows);
                for (line, &[top, height]) in lines.iter().enumerate() {
                    let last = line + 1 == lines.len() && tail <= 0.0;
                    items.push(ColumnItem {
                        top: y - content_top + top,
                        height,
                        margin_after: if last { laid.margins.bottom } else { 0.0 },
                        flags: if line == 0 { before } else { 0 }
                            | if last { flags & multicol_flags::BREAK_AFTER } else { 0 },
                        sliceable: false,
                        group: index as u32,
                        line: line as u32,
                        lines: set.count,
                        orphans,
                        widows,
                        tail: false,
                    });
                }
                if tail > 0.0 {
                    items.push(ColumnItem::tail(y - content_top + laid.height - tail, tail, laid.margins.bottom, flags));
                }
                before = 0;
                boxes[index].last = items.len() as u32;
            } else if fragmentation == Fragmentation::Split {
                open.try_reserve(1).map_err(|_| FlexError::AllocationFailed)?;
                open.push((index, 0));
            } else {
                items.push(ColumnItem {
                    top: y - content_top,
                    height: laid.height,
                    margin_after: laid.margins.bottom,
                    flags: before | (flags & multicol_flags::BREAK_AFTER),
                    sliceable: fragmentation == Fragmentation::Slice,
                    group: NONE,
                    line: 0,
                    lines: 0,
                    orphans: 2,
                    widows: 2,
                    tail: false,
                });
                before = 0;
                boxes[index].last = items.len() as u32;
            }
            Ok(())
        };
        visit(self, top, NONE, (0.0, 0.0), boxes, items, &mut open)?;
        while let Some(&(index, next)) = open.last() {
            let laid = self.ws.records[boxes[index].record as usize];
            if next < laid.child_count {
                open.last_mut().expect("an open box").1 += 1;
                let child = self.ws.record_children[laid.children as usize + next as usize];
                let origin = (boxes[index].x, boxes[index].y);
                visit(self, child, index as u32, origin, boxes, items, &mut open)?;
            } else {
                open.pop();
                // Its block-end border and padding: a piece of their own after its last child's (step 2c).
                let tail = self.tail_of(&laid);
                if tail > 0.0 {
                    items.try_reserve(1).map_err(|_| FlexError::AllocationFailed)?;
                    let top = boxes[index].y - content_top + laid.height - tail;
                    items.push(ColumnItem::tail(top, tail, laid.margins.bottom, 0));
                }
                let end = boxes.len() as u32;
                let closed = &mut boxes[index];
                closed.last = items.len() as u32;
                closed.end = end;
                let after = closed.after;
                if let Some(last) = items.last_mut()
                    && closed.last > closed.first
                {
                    last.flags |= after;
                }
            }
        }
        Ok(())
    }

    /// Moves the collected boxes to their columns (the pieces' `placement` and the columns' `tops`, from `fill`): a
    /// box in one column moves with it; a box over several is the union of its fragments, as Edge's
    /// `getBoundingClientRect` (from its first column to its last, the columns' height high: its first fragment runs to
    /// its column's end, its last starts at its column's top). The children of a split box are copies placed again
    /// from it (records below a box are shared with the layout cache, so are never changed in place); a container's
    /// own children are its placed copies, changed in place.
    fn place_pieces(
        &mut self,
        boxes: &mut [ColumnBox],
        placement: &[(u32, u32)],
        tops: &[Tops],
        placed: &Placed,
    ) -> Result<(), PassError> {
        let Placed { columns, rtl, available, content_top, height, row_top, delta } = *placed;
        // The layout identities given below (a split box's children's list, a cut empty block's entry) start where
        // the list of children ends; so does an empty record's made before, with nothing in it: one entry first, that
        // no record counts, so that none of them is the same (audit of step 2c, C2: a block 10 high after an empty
        // block cut in two was painted with that block's fragments).
        if self.ws.record_children.len() >= NONE as usize {
            return Err(allocation_failed());
        }
        push(&mut self.ws.record_children, NONE)?;
        let pitch = columns.width + columns.gap;
        let shift = |column: u32| {
            if rtl {
                (available - columns.width) - f64::from(column) * pitch
            } else {
                f64::from(column) * pitch
            }
        };
        let top_of = |column: u32| top_of(tops, column);
        // Each box's new border box, from the container's border-box origin.
        let mut rects: Vec<Rect> = Vec::new();
        rects.try_reserve(boxes.len()).map_err(|_| allocation_failed())?;
        // Each box's first and last column.
        let mut spans: Vec<(u32, u32)> = Vec::new();
        spans.try_reserve(boxes.len()).map_err(|_| allocation_failed())?;
        for laid_box in boxes.iter() {
            let laid = self.ws.records[laid_box.record as usize];
            let (first, last) = if laid_box.last > laid_box.first {
                (placement[laid_box.first as usize].0, placement[laid_box.last as usize - 1].1)
            } else {
                (0, 0)
            };
            spans.push((first, last));
            rects.push(if first == last {
                Rect {
                    x: layout_unit(laid_box.x + shift(first)),
                    y: layout_unit(laid_box.y - top_of(first) + delta),
                    width: laid.width,
                    height: laid.height,
                }
            } else {
                let (from, to) = (shift(first), shift(last));
                Rect {
                    x: layout_unit(laid_box.x + from.min(to)),
                    y: layout_unit(content_top + row_top),
                    width: (from - to).abs() + laid.width,
                    height,
                }
            });
        }
        for index in 0..boxes.len() {
            let rect = rects[index];
            let parent = boxes[index].parent;
            let current = boxes[index].record;
            let (first, last) = spans[index];
            if parent == NONE {
                // A child of the container: its placed copy.
                let record = &mut self.ws.records[current as usize];
                (record.x, record.y, record.width, record.height) = (rect.x, rect.y, rect.width, rect.height);
            }
            if boxes[index].lines != NONE {
                // A block split between its lines: its lines are broken again in its first fragment and moved.
                if first != last {
                    let moves = Moves { first, placement, shift: &shift, top_of: &top_of, delta };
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
                    let copy = self.push_record(BoxRecord {
                        x: own.x - rect.x,
                        y: own.y - rect.y,
                        width: own.width,
                        height: own.height,
                        ..self.ws.records[boxes[child].record as usize]
                    })?;
                    push(&mut self.ws.record_children, copy)?;
                    boxes[child].record = copy;
                    child = boxes[child].end as usize;
                }
                let record = &mut self.ws.records[current as usize];
                record.children = start as u32;
            } else if first != last {
                // An empty block cut anywhere: a layout identity of its own for its fragments (two empty boxes may
                // have the same), an entry of the children's list that it does not count.
                let start = self.ws.record_children.len();
                if start >= NONE as usize {
                    return Err(allocation_failed());
                }
                push(&mut self.ws.record_children, current)?;
                self.ws.records[current as usize].children = start as u32;
            }
            // Over several columns: where each of its fragments is, for the painter (step 2c). Its first runs from
            // where the single column put it to the columns' end, the ones between are the columns' height, its last
            // ends where it ends (Edge 158's `getClientRects`).
            if first != last {
                let laid_box = boxes[index];
                let within = |value: f64| (value - rect.y).max(0.0).min(rect.height.max(0.0));
                let fragments = BoxFragments {
                    children: self.ws.records[current as usize].children,
                    count: last - first + 1,
                    x: shift(first) - shift(first).min(shift(last)),
                    step: if rtl { -pitch } else { pitch },
                    top: within(layout_unit(laid_box.y - top_of(first) + delta)),
                    bottom: within(layout_unit(laid_box.y + laid_box.height - top_of(last) + delta)),
                    width: laid_box.width,
                    height: rect.height,
                };
                self.ws.box_fragments.try_reserve(1).map_err(|_| allocation_failed())?;
                self.ws.box_fragments.push(fragments);
            }
        }
        Ok(())
    }

    /// Places a block the columns broke between its lines (`laid_box`, its new border box `rect`, the union of its
    /// fragments): its first fragment's frame is where the single column put it, moved to its first column; its
    /// children (the run's boxes, copied) are placed again from `rect` where that frame puts them; and each later
    /// line moves by its column's shift less the first's (`Workspace::column_lines`, for the painter).
    fn place_lines(&mut self, laid_box: &ColumnBox, rect: Rect, moves: &Moves<'_>) -> Result<(), PassError> {
        let Moves { first, placement, shift, top_of, delta } = *moves;
        let laid = self.ws.records[laid_box.record as usize];
        let (dx, dy) = (shift(first), delta - top_of(first));
        // Its first fragment's content box from its own: its border box's move, less its border and padding.
        let border = self.own_style(laid.node).border;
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
        for index in 0..count {
            let child = self.ws.record_children[laid.children as usize + index];
            let own = self.ws.records[child as usize];
            let copy = self.push_record(BoxRecord { x: own.x + frame[0], y: own.y + frame[1], ..own })?;
            push(&mut self.ws.record_children, copy)?;
        }
        let shifts = self.ws.column_shifts.len();
        let mut previous = first;
        for (line, item) in (laid_box.first..laid_box.last).enumerate() {
            let column = placement[item as usize].0;
            if column != previous {
                self.ws.column_shifts.try_reserve(1).map_err(|_| allocation_failed())?;
                self.ws.column_shifts.push(LineShift {
                    from: line as u32,
                    dx: shift(column) - dx,
                    dy: delta - top_of(column) - dy,
                });
                previous = column;
            }
        }
        self.ws.column_lines.try_reserve(1).map_err(|_| allocation_failed())?;
        self.ws.column_lines.push(ColumnLines {
            children: start as u32,
            frame,
            start: shifts as u32,
            count: (self.ws.column_shifts.len() - shifts) as u32,
        });
        self.ws.records[laid_box.record as usize].children = start as u32;
        Ok(())
    }
}

/// What `Pass::place_lines` moves a block's lines with: its first column, where the pieces went, and each column's
/// shift (inline) and top (in the single column).
#[derive(Clone, Copy)]
struct Moves<'a> {
    first: u32,
    placement: &'a [(u32, u32)],
    shift: &'a dyn Fn(u32) -> f64,
    top_of: &'a dyn Fn(u32) -> f64,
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
}

/// What `Pass::place_pieces` places the pieces with: the columns, the direction, the container's content width and
/// top, the columns' height, the row's top (from the content box's top) and that top less where the row's content
/// starts in the single column.
#[derive(Clone, Copy, Debug)]
struct Placed {
    columns: Columns,
    rtl: bool,
    available: f64,
    content_top: f64,
    height: f64,
    row_top: f64,
    delta: f64,
}

/// A row of columns `Pass::share_row` shares out: the columns, the direction, the container's content width and top,
/// where the row starts (from the content box's top) and where its content starts in the single column.
#[derive(Clone, Copy, Debug)]
struct Row {
    columns: Columns,
    rtl: bool,
    available: f64,
    content_top: f64,
    row_top: f64,
    flow_top: f64,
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

    /// The painter's tables of the era before (`PreviousEra`, the fragments of boxes among them): when an era ends,
    /// what the painter reads by the identities of the era before stays readable by them, never by this era's, and
    /// goes when the next era ends. A batch refused after its layout ended an era leaves the committed boxes with
    /// identities of the era before.
    #[test]
    fn the_era_before_s_painter_tables_are_read_by_its_identities() {
        let mut ws = Workspace::default();
        ws.column_rows.push(ColumnRows { children: 4, child_count: 2, start: 0, count: 1 });
        ws.row_boxes.push([0.0, 40.0, 3.0]);
        ws.column_lines.push(ColumnLines { children: 7, frame: [0.0, 0.0, 92.0, 20.0], start: 0, count: 1 });
        ws.column_shifts.push(LineShift { from: 2, dx: 104.0, dy: -40.0 });
        let fragments =
            BoxFragments { children: 9, count: 2, x: 0.0, step: 104.0, top: 0.0, bottom: 20.0, width: 92.0, height: 40.0 };
        ws.box_fragments.push(fragments);
        let rows: &[[f64; 3]] = &[[0.0, 40.0, 3.0]];
        let era = ws.era();
        for (when, at) in [("this era", era), ("the era before", era)] {
            assert_eq!(ws.column_rows(at, 4, 2), Some(rows), "{when}");
            assert_eq!(ws.column_rows(at, 4, 0), None, "{when}: an empty record");
            assert_eq!(ws.column_lines(at, 7).map(|(_, shifts)| shifts.len()), Some(1), "{when}");
            assert_eq!(ws.box_fragments(at, 9), Some(fragments), "{when}");
            if when == "this era" {
                ws.clear();
                assert_ne!(ws.era(), era);
            }
        }
        assert_eq!(ws.column_rows(ws.era(), 4, 2), None, "the new era's");
        ws.clear();
        assert_eq!(ws.column_rows(era, 4, 2), None, "two eras before");
        assert_eq!(ws.column_lines(era, 7), None, "two eras before");
        assert_eq!(ws.box_fragments(era, 9), None, "two eras before");
    }

    fn item(top: f64, height: f64) -> ColumnItem {
        ColumnItem {
            top,
            height,
            margin_after: 0.0,
            flags: 0,
            sliceable: false,
            group: NONE,
            line: 0,
            lines: 0,
            orphans: 2,
            widows: 2,
            tail: false,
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
        assert_eq!(least_fitting(&items, 3, 20.0, 140.0, &mut placement).unwrap(), 140.0);
        // Without the paragraph's wish, 60 fits.
        let plain = lines_of(7, 0, 0.0, 1, 1);
        assert_eq!(least_fitting(&plain, 3, 20.0, 140.0, &mut placement).unwrap(), 60.0);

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
        assert!(shortage.is_none());
        // A column 0 high cuts nothing.
        let (used, _, _) = fill(&[block], 0.0, &mut placement, None).unwrap();
        assert_eq!(used, 1);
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
