//! Multi-column layout (CSS Multi-column Layout 1, document ABI 44), first step: a multi-column container's in-flow
//! block-level children are laid out at the width of a column, then shared out between the columns whole (none is
//! split between two), the columns balanced as Blink balances them.
//!
//! As Blink: `third_party/blink/renderer/core/layout/column_layout_algorithm.cc` and `length_utils.cc`
//! (`ResolveUsedColumnCount`, `ResolveUsedColumnInlineSize`) @158.0.8127.100, read and reimplemented.
//!
//! Not yet: content split between columns (lines of a paragraph, a block's children), `column-span: all`, floats and
//! absolute boxes inside the columns (they stay where the single column puts them), columns in a vertical writing
//! mode, a container whose content is inline-level (laid out as one column).

use super::*;
use crate::flex::style::layout_unit;
use crate::flex::{Direction, Multicol, multicol_flags};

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

/// A child placed in the single column: its record, its border box's top (from the content box's top) and height,
/// its bottom margin, and how it breaks.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ColumnItem {
    pub record: u32,
    pub top: f64,
    pub height: f64,
    pub margin_after: f64,
    pub flags: u32,
}

impl ColumnItem {
    fn bottom(&self) -> f64 {
        self.top + self.height
    }
}

/// Where each item goes: `columns[i]` is item `i`'s column. The first column starts at the content box's top (its
/// first item's top margin in it), the others at their first item's border box (the margin truncated at the break, as
/// Blink's block fragmentation does). Returns the number of columns used and the smallest amount by which a taller
/// column would have kept an item in its column (none when every item fits).
fn fill(items: &[ColumnItem], height: f64, columns: &mut [u32]) -> (u32, Option<f64>) {
    let mut column = 0u32;
    let mut start = 0usize;
    let mut column_top = 0.0;
    let mut shortage: Option<f64> = None;
    for (index, item) in items.iter().enumerate() {
        if index > start {
            let forced = item.flags & multicol_flags::BREAK_BEFORE != 0
                || items[index - 1].flags & multicol_flags::BREAK_AFTER != 0;
            let used = item.bottom() - column_top;
            if forced || used > height + 1e-9 {
                if !forced {
                    let short = used - height;
                    shortage = Some(shortage.map_or(short, |known: f64| known.min(short)));
                }
                column += 1;
                start = index;
                column_top = item.top;
            }
        }
        columns[index] = column;
    }
    (column + u32::from(!items.is_empty()), shortage)
}

/// The block size `content` needs when broken into `parts` columns, rounded up to 1/64 px from a float division
/// (Blink's `ContentRun::ColumnBlockSize`, `LayoutUnit::FromFloatCeil`).
fn part_size(content: f64, parts: u32) -> f64 {
    let size = content as f32 / parts as f32;
    (f64::from(size) * 64.0).ceil() / 64.0
}

/// Blink's `ContentRuns::DistributeImplicitBreaks` and `ColumnBlockSize`: the runs between forced breaks (`runs`, their
/// block sizes) with one implicit break after the other assumed in the run whose parts are tallest so far, until they
/// make `count` columns; returns the tallest part. Through a heap, and done as soon as the tallest part is no taller
/// than `floor` (the tallest item, which the columns are at least anyway): the same height as Blink's scan of every
/// run for every break, which took 1e9 comparisons for 65 535 columns of 32 768 runs (audit of 2026-11-25, A2).
/// Which of two equally tall runs takes a break does not change the result: giving each break to a tallest run gives
/// the smallest tallest part any distribution can.
fn distribute_implicit_breaks(runs: &[f64], count: u32, floor: f64) -> Result<f64, FlexError> {
    use std::cmp::Ordering;
    use std::collections::BinaryHeap;
    #[derive(Clone, Copy)]
    struct Run {
        size: f64,
        content: f64,
        parts: u32,
    }
    impl PartialEq for Run {
        fn eq(&self, other: &Self) -> bool {
            self.size.total_cmp(&other.size) == Ordering::Equal
        }
    }
    impl Eq for Run {}
    impl PartialOrd for Run {
        fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
            Some(self.cmp(other))
        }
    }
    impl Ord for Run {
        fn cmp(&self, other: &Self) -> Ordering {
            self.size.total_cmp(&other.size)
        }
    }
    let mut heap = BinaryHeap::new();
    heap.try_reserve(runs.len()).map_err(|_| FlexError::AllocationFailed)?;
    for &content in runs {
        heap.push(Run { size: part_size(content, 1), content, parts: 1 });
    }
    for _ in runs.len() as u32..count {
        let Some(mut tallest) = heap.peek_mut() else { break };
        if tallest.size <= floor {
            break;
        }
        tallest.parts += 1;
        tallest.size = part_size(tallest.content, tallest.parts);
    }
    Ok(heap.peek().map_or(0.0, |run| run.size))
}

/// The balanced column height for `items` in `count` columns, within `limit` (a definite or maximum height of the
/// container's content box): Blink's initial estimate (`ResolveColumnAutoBlockSizeInternal`: the content between
/// forced breaks split by implicit breaks assumed in the tallest run, never below the tallest item), then stretched
/// by the smallest shortage until every item fits in `count` columns (the balancing passes of `LayoutLine`).
pub(crate) fn balanced_height(
    items: &[ColumnItem],
    count: u32,
    limit: Option<f64>,
    columns: &mut [u32],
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
    let tallest_item = items.iter().map(|item| item.height).fold(0.0, f64::max);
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
    // Each pass either fits or makes the columns taller by at least the smallest item that did not fit: at most one
    // pass per item.
    for _ in 0..=items.len() {
        let (used, shortage) = fill(items, height, columns);
        if used <= count || count <= forced_breaks + 1 {
            break;
        }
        let Some(shortage) = shortage else { break };
        let taller = constrain(height + shortage);
        if taller <= height {
            break;
        }
        height = taller;
    }
    fill(items, height, columns);
    Ok(height)
}

/// A multi-column container's min-content or max-content width from its content's as one column (Blink's
/// `ColumnLayoutAlgorithm::ComputeMinMaxSizes`, after the old CSS Sizing 3 draft): times the column count (`auto` is
/// 1), with the gaps between them (a percentage of nothing); a `column-width` caps the min-content width and, with an
/// automatic count, is the max-content width (`MulticolColumnWidthMaxContentClamp`).
pub(crate) fn intrinsic_width(multicol: &Multicol, style: &Style, content: f64, minimum: bool) -> f64 {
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
    /// them (`content_top` its content box's top, `available` its width): moves their records to their columns and
    /// returns the columns' height and how many columns hold content (at most `u16::MAX`, which the display list's
    /// rules use: audit of 2026-11-25, A1). `definite` is the content box's definite height (then the columns are
    /// that tall when `column-fill: auto`, at most that tall when balanced), `maximum` its maximum.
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
    ) -> Result<(f64, u16), PassError> {
        let mut items: Vec<ColumnItem> = Vec::new();
        for index in 0..child_count {
            let child = self.ws.children[child_base + index];
            let placed = self.ws.results[result_base + index];
            if placed == NONE || !self.in_flow(child) || self.floating(child) {
                continue;
            }
            let record = &self.ws.records[placed as usize];
            let flags = self.source.multicol(self.source_of(child)).map_or(0, |own| own.flags);
            items.try_reserve(1).map_err(|_| self.fail(node, FlexError::AllocationFailed))?;
            items.push(ColumnItem {
                record: placed,
                top: record.y - content_top,
                height: record.height,
                margin_after: record.margins.bottom,
                flags,
            });
        }
        if items.is_empty() {
            return Ok((0.0, 0));
        }
        let mut placement = Vec::new();
        placement
            .try_reserve(items.len())
            .map_err(|_| self.fail(node, FlexError::AllocationFailed))?;
        placement.resize(items.len(), 0u32);
        let height = match definite {
            // `column-fill: auto` in a definite height: one column after the other, as many as the content needs.
            Some(definite) if multicol.fills_sequentially() => {
                let height = definite.max(items.iter().map(|item| item.height).fold(0.0, f64::max));
                fill(&items, height, &mut placement);
                definite.max(0.0)
            }
            _ => balanced_height(&items, columns.count, definite.or(maximum), &mut placement)
                .map_err(|error| self.fail(node, error))?,
        };
        // Each column's content starts at the top of its first item (its margin truncated at the break, as Blink's
        // block fragmentation does).
        let rtl = style.text_direction == Direction::Rtl;
        let mut start = 0usize;
        for index in 0..items.len() {
            if index == 0 || placement[index] != placement[index - 1] {
                start = index;
            }
            let column = f64::from(placement[index]);
            let shift_x = if rtl {
                (available - columns.width) - column * (columns.width + columns.gap)
            } else {
                column * (columns.width + columns.gap)
            };
            let shift_y = if start == 0 { 0.0 } else { items[start].top };
            let record = &mut self.ws.records[items[index].record as usize];
            record.x = layout_unit(record.x + shift_x);
            record.y = layout_unit(record.y - shift_y);
        }
        // Placement only grows: the last item's column is the last column.
        let filled = placement.last().map_or(0, |&column| column.saturating_add(1));
        Ok((height, u16::try_from(filled).unwrap_or(u16::MAX)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(top: f64, height: f64) -> ColumnItem {
        ColumnItem { record: 0, top, height, margin_after: 0.0, flags: 0 }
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
        assert_eq!(balanced_height(&items, 3, None, &mut placement).unwrap(), 60.0);
        assert_eq!(placement, [0, 0, 1, 1, 2, 2]);
        // Without the last margin, 170 / 3 rounds up to 1/64 px.
        let mut placement = vec![0; items.len()];
        let bare: Vec<ColumnItem> = (0..6).map(|i| item(f64::from(i) * 30.0, 20.0)).collect();
        assert_eq!(balanced_height(&bare, 3, None, &mut placement).unwrap(), (170.0f64 / 3.0 * 64.0).ceil() / 64.0);
        // An item taller than the estimate: the columns are at least its height.
        let tall = [item(0.0, 100.0), item(100.0, 10.0), item(110.0, 10.0)];
        let mut placement = vec![0; 3];
        assert_eq!(balanced_height(&tall, 3, None, &mut placement).unwrap(), 100.0);
        assert_eq!(placement, [0, 1, 1]);
        // Stretched by the smallest shortage: 3 items of 40 in 2 columns, 120 / 2 = 60 fits one each; stretch to 80.
        let three = [item(0.0, 40.0), item(40.0, 40.0), item(80.0, 40.0)];
        let mut placement = vec![0; 3];
        assert_eq!(balanced_height(&three, 2, None, &mut placement).unwrap(), 80.0);
        assert_eq!(placement, [0, 0, 1]);
        // A limit keeps the columns shorter; more columns then overflow.
        let mut placement = vec![0; 3];
        assert_eq!(balanced_height(&three, 2, Some(50.0), &mut placement).unwrap(), 50.0);
        assert_eq!(placement, [0, 1, 2]);
        // A forced break before the third: two runs.
        let mut forced = three;
        forced[2].flags = multicol_flags::BREAK_BEFORE;
        let mut placement = vec![0; 3];
        balanced_height(&forced, 2, None, &mut placement).unwrap();
        assert_eq!(placement, [0, 0, 1]);
    }

    /// The heap gives the height Blink's scan gives (`DistributeImplicitBreaks`: each break to the first tallest run),
    /// on seeded runs and counts, ties and runs shorter than the tallest item included (audit of 2026-11-25, A2).
    #[test]
    fn implicit_breaks_through_a_heap_are_blink_s() {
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
            let count = runs.len() as u32 + next(40) as u32;
            let floor = (next(4) * 10) as f64;
            let tallest = scan(&runs, count).max(floor);
            assert_eq!(distribute_implicit_breaks(&runs, count, floor).unwrap().max(floor), tallest, "{runs:?} {count} {floor}");
        }
    }

    #[test]
    fn hostile_columns_end() {
        // Thousands of tiny items in the most columns, and items far apart, end with every item placed.
        let items: Vec<ColumnItem> = (0..5000).map(|i| item(f64::from(i) * 1e6, 1.0)).collect();
        let mut placement = vec![0; items.len()];
        let height = balanced_height(&items, Multicol::MAX_COUNT, None, &mut placement).unwrap();
        assert!(height.is_finite());
        assert!(placement.windows(2).all(|pair| pair[0] <= pair[1]));
        let mut placement = vec![0; items.len()];
        balanced_height(&items, 2, None, &mut placement).unwrap();
        assert!(placement.iter().all(|&column| column <= 5000));
    }
}
