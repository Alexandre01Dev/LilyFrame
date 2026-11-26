//! CSS tables (CSS 2.1 §17), separate borders: a table's grid (its row groups in display order, HTML's slots for
//! cells and their spans), the auto table layout as Chromium sizes its columns (each column's min- and max-content
//! widths from its cells, distributed over the table's width in stages: percentages, fixed widths, then auto
//! columns), rows as tall as their cells (baseline-aligned cells on a common baseline, spanning cells spread over
//! their rows), border spacing, captions above or below, and cells' vertical alignment in their rows; and the fixed
//! table layout (CSS 2.1 §17.5.2.1) of a table with a width: its columns' widths and its first row's.
//!
//! Collapsed borders (CSS 2.1 §17.6.2): each edge of the grid is as wide as the widest border on it (the cells on
//! either side, the table's on the outside); a cell is laid out with half of each of its edges as its border (a
//! variant of it), and the table with half of its widest outer edges, no padding and no spacing.
//!
//! A cell's own height is the least its rows get (CSS 2.1 §17.5.3): it is measured without it (a variant), and its
//! content is aligned in its rows by the height that content takes, as Chromium does.

use super::*;
use crate::flex::{InlineContent, TableStyle, VerticalAlign};

/// A cell's index among its row's children that stands for an anonymous cell: one that holds all of its parent's
/// children (CSS 2.1 §17.2.1), a table's or a row's that has no part of a table among them.
const ANONYMOUS: u32 = NONE;

/// A part of a table: what an anonymous cell never holds.
fn table_part(display: Display) -> bool {
    matches!(
        display,
        Display::TableRow
            | Display::TableRowGroup
            | Display::TableHeaderGroup
            | Display::TableFooterGroup
            | Display::TableColumn
            | Display::TableColumnGroup
            | Display::TableCaption
            | Display::TableCell
    )
}

/// A row group in display order: a real one, or the consecutive rows directly in the table (`node` `NONE`).
#[derive(Clone, Copy, Debug)]
pub(super) struct Group {
    node: u32,
    first_row: u32,
    row_count: u32,
}

/// A row of the grid.
#[derive(Clone, Copy, Debug)]
pub(super) struct Row {
    node: u32,
    first_cell: u32,
    cell_count: u32,
    /// Its own height, then its used height; its baseline-aligned cells' extents above and below the baseline; its
    /// top in the table.
    height: f64,
    ascent: f64,
    descent: f64,
    y: f64,
}

/// Where a cell's content sits in its rows (its `vertical-align`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CellAlign {
    Baseline,
    Top,
    Middle,
    Bottom,
}

/// A cell of the grid.
#[derive(Clone, Copy, Debug)]
pub(super) struct Cell {
    node: u32,
    /// Its index among its row's children, its row (an index in the workspace's rows), its first column, its spans.
    index: u32,
    row: u32,
    column: u32,
    columns: u32,
    rows: u32,
    /// Its min- and max-content widths (border box), its own width (a length; NaN when it has none) and percentage.
    min: f64,
    max: f64,
    fixed: f64,
    percent: f64,
    /// Its height for its rows (its content's at its columns' width, at least its own height), its content's height
    /// (what `vertical-align` moves in its rows) and its baseline (from its top).
    height: f64,
    content: f64,
    baseline: f64,
    align: CellAlign,
    /// An anonymous cell's first child among its parent's (0 when it holds them all).
    run: u32,
}

/// A column of the grid.
#[derive(Clone, Copy, Debug)]
pub(super) struct Column {
    min: f64,
    max: f64,
    /// Its fixed width and percentage, NaN when it has none; those its column element gives (the fixed layout's).
    fixed: f64,
    percent: f64,
    declared: f64,
    declared_percent: f64,
    width: f64,
    x: f64,
    /// Its column element and column group (`NONE` without), whose borders collapse with its cells'.
    element: u32,
    group: u32,
    /// The fixed layout gave it a percentage of the room.
    from_percent: bool,
    /// Its column element (or group) gives it a width or a percentage above 0: not mergeable, as Blink names a column
    /// without (`TableTypes::CreateColumn`), which an automatic table drops past its last cell.
    definite: bool,
    /// An automatic table's column that neither a width nor a cell of its own holds open (Blink's `is_mergeable`): it
    /// is 0 wide and takes no spacing, and the cells that span it are in their other columns.
    mergeable: bool,
}

impl Column {
    const EMPTY: Column = Column {
        min: 0.0,
        max: 0.0,
        fixed: f64::NAN,
        percent: f64::NAN,
        declared: f64::NAN,
        declared_percent: f64::NAN,
        width: 0.0,
        x: 0.0,
        element: NONE,
        group: NONE,
        from_percent: false,
        definite: false,
        mergeable: false,
    };

    /// The width it takes when the table has room for everything: its max-content width (a fixed column's is its
    /// width, at least its minimum and what the cells that span it gave it).
    fn widest(&self) -> f64 {
        f64::max(self.max, self.min)
    }
}

/// A table's grid in the workspace, from these indices, and its columns' min- and max-content widths with spacing.
#[derive(Clone, Copy, Debug)]
struct Grid {
    groups: usize,
    group_count: usize,
    rows: usize,
    row_count: usize,
    cells: usize,
    cell_count: usize,
    columns: usize,
    column_count: usize,
    min: f64,
    max: f64,
    /// Its max-content width with what its columns' percentages ask (`percent_max`): what an automatic table is laid
    /// out within, and its max-content width where Blink allows column percentages.
    max_percent: f64,
    /// A collapsing table's own border (half its widest outer edges); `None` when borders are separate.
    collapsed: Option<Edges>,
    /// Its captions' widest min-content (margin box): they are outside its border, and it is at least that wide.
    captions: f64,
}

/// The larger of two values when the second may be NaN (none).
fn max_of(value: f64, other: f64) -> f64 {
    if value.is_nan() {
        other
    } else if other.is_nan() {
        value
    } else {
        f64::max(value, other)
    }
}

impl<S: LayoutSource> Pass<'_, '_, '_, S> {
    /// Collect `node`'s grid and size its columns' min- and max-content widths.
    fn table_grid(&mut self, node: u32, depth: usize) -> Result<Grid, PassError> {
        let style = self.style(node);
        // Collapsed borders have no spacing.
        let spacing = if style.table.collapse {
            0.0
        } else {
            whole_spacing(style.table.spacing_x)
        };
        let mut grid = Grid {
            groups: self.ws.table_groups.len(),
            group_count: 0,
            rows: self.ws.table_rows.len(),
            row_count: 0,
            cells: self.ws.table_cells.len(),
            cell_count: 0,
            columns: self.ws.table_columns.len(),
            column_count: 0,
            min: 0.0,
            max: 0.0,
            max_percent: 0.0,
            collapsed: None,
            captions: 0.0,
        };
        let (child_base, child_count) = self.push_children(node)?;
        // The first header group goes first and the first footer group last (CSS 2.1 §17.2).
        let (mut header, mut footer) = (NONE, NONE);
        for index in 0..child_count {
            let child = self.ws.children[child_base + index];
            match self.source.style(child).display {
                Display::TableHeaderGroup if header == NONE => header = child,
                Display::TableFooterGroup if footer == NONE => footer = child,
                _ => {}
            }
        }
        if header != NONE {
            self.table_group(header)?;
        }
        let mut direct = NONE;
        // The anonymous row of the cells directly in the table that follow one another.
        let mut loose = NONE;
        let mut captions_min = 0.0f64;
        for index in 0..child_count {
            let child = self.ws.children[child_base + index];
            let display = self.source.style(child).display;
            match display {
                Display::TableRow | Display::TableCell => {
                    // Rows directly in the table: one anonymous row group while they follow one another; cells, one
                    // anonymous row in it while they do (CSS 2.1 §17.2.1).
                    if direct == NONE {
                        direct = self.ws.table_groups.len() as u32;
                        push(
                            &mut self.ws.table_groups,
                            Group {
                                node: NONE,
                                first_row: self.ws.table_rows.len() as u32,
                                row_count: 0,
                            },
                        )?;
                    }
                    if display == Display::TableRow {
                        loose = NONE;
                        self.table_row(child)?;
                        self.ws.table_groups[direct as usize].row_count += 1;
                    } else {
                        if loose == NONE {
                            loose = self.anonymous_row()?;
                            self.ws.table_groups[direct as usize].row_count += 1;
                        }
                        self.push_cell(child, index, loose as usize)?;
                    }
                }
                Display::None => {}
                Display::TableRowGroup | Display::TableHeaderGroup | Display::TableFooterGroup => {
                    direct = NONE;
                    loose = NONE;
                    if child != header && child != footer {
                        self.table_group(child)?;
                    }
                }
                Display::TableCaption => {
                    direct = NONE;
                    loose = NONE;
                    // The table is at least as wide as its captions' min-content.
                    let caption = self.intrinsic(child, depth + 1, true, true, None, None)?;
                    let margins = self.source.style(child).margin.resolve(None);
                    captions_min = captions_min.max(caption + margins.horizontal());
                }
                // White space between table parts is nothing (CSS 2.1 §17.2.1).
                _ if self.blank(child) => {}
                _ => (direct, loose) = (NONE, NONE),
            }
        }
        // A table that holds none of a table's parts holds its content in an anonymous cell, in an anonymous row of
        // an anonymous row group (CSS 2.1 §17.2.1, as Edge 158 lays out `display: table` around a block).
        if self.anonymous_content(child_base, child_count) {
            let group = self.ws.table_groups.len();
            push(
                &mut self.ws.table_groups,
                Group {
                    node: NONE,
                    first_row: self.ws.table_rows.len() as u32,
                    row_count: 1,
                },
            )?;
            let row = self.anonymous_row()? as usize;
            self.push_anonymous_cell(node, row, NO_RUN, 0)?;
            debug_assert_eq!(self.ws.table_groups[group].row_count, 1);
        }
        if footer != NONE {
            self.table_group(footer)?;
        }
        grid.group_count = self.ws.table_groups.len() - grid.groups;
        grid.row_count = self.ws.table_rows.len() - grid.rows;
        grid.cell_count = self.ws.table_cells.len() - grid.cells;
        // Slots: each cell takes the first column its row has free (a cell above may span down into it), for its
        // spans; a row span ends with its group.
        let mut columns = 0usize;
        for group in grid.groups..grid.groups + grid.group_count {
            let Group {
                first_row,
                row_count,
                ..
            } = self.ws.table_groups[group];
            let spans = self.ws.table_spans.len();
            for row in first_row..first_row + row_count {
                let Row {
                    first_cell,
                    cell_count,
                    ..
                } = self.ws.table_rows[row as usize];
                let mut column = 0usize;
                for cell in first_cell..first_cell + cell_count {
                    while spans + column < self.ws.table_spans.len()
                        && self.ws.table_spans[spans + column] > 0
                    {
                        column += 1;
                    }
                    let entry = &mut self.ws.table_cells[cell as usize];
                    entry.column = column as u32;
                    entry.rows = entry.rows.min(first_row + row_count - row);
                    let (width, height) = (entry.columns as usize, entry.rows);
                    while self.ws.table_spans.len() < spans + column + width {
                        push(&mut self.ws.table_spans, 0)?;
                    }
                    for slot in spans + column..spans + column + width {
                        self.ws.table_spans[slot] = self.ws.table_spans[slot].max(height);
                    }
                    column += width;
                    columns = columns.max(column);
                }
                for slot in spans..self.ws.table_spans.len() {
                    self.ws.table_spans[slot] = self.ws.table_spans[slot].saturating_sub(1);
                }
            }
            self.ws.table_spans.truncate(spans);
        }
        // Columns and column groups: their spans and widths.
        let mut declared = 0usize;
        for index in 0..child_count {
            let child = self.ws.children[child_base + index];
            declared += self.declared_columns(child, None)?;
        }
        grid.column_count = columns.max(declared);
        for _ in 0..grid.column_count {
            push(&mut self.ws.table_columns, Column::EMPTY)?;
        }
        let mut column = grid.columns;
        for index in 0..child_count {
            let child = self.ws.children[child_base + index];
            let span = self.declared_columns(child, Some(column))?;
            column += span;
        }
        // An automatic table drops the columns past its last cell that have neither a width nor a percentage (as
        // Blink, `table_layout_utils.cc`: "Trim mergeable columns off the end"; Edge 158, WPT css-tables
        // `col-definite-size-001`: four columns `calc(100px + 1%)` over two cells space two columns, a table 56 wide).
        if !style.table.fixed {
            while grid.column_count > columns && !self.ws.table_columns[grid.columns + grid.column_count - 1].definite {
                grid.column_count -= 1;
            }
            self.ws.table_columns.truncate(grid.columns + grid.column_count);
        }
        self.ws.children.truncate(child_base);
        if style.table.collapse {
            grid.collapsed = Some(self.collapse_borders(&grid, style.border)?);
        } else {
            for cell in grid.cells..grid.cells + grid.cell_count {
                let node = self.ws.table_cells[cell].node;
                if !self.style(node).height.is_auto() {
                    self.ws.table_cells[cell].node = self.cell_variant(node, None)?;
                }
            }
        }
        // Each cell's min- and max-content widths, as its content gives them and its own width raises them (CSS 2.1
        // §17.5.2.2); single-column cells size their columns first, then spanning ones spread what they need more
        // over their columns, the narrowest spans first.
        for cell in grid.cells..grid.cells + grid.cell_count {
            let node = self.ws.table_cells[cell].node;
            let cell_style = self.style(node);
            let extra = extra_of(&cell_style, true, None);
            self.cells += 1;
            let measured = self
                .intrinsic_content(node, depth + 1, true, true, None, None, None)
                .and_then(|min| {
                    Ok((
                        min,
                        self.intrinsic_content(node, depth + 1, true, false, None, None, None)?,
                    ))
                });
            self.cells -= 1;
            let (min, max) = measured?;
            let (min, max) = (min + extra, max + extra);
            let (fixed, percent) = match table_width(cell_style.width) {
                width @ Length::Points(_) => (
                    dimension(width, None, extra, &cell_style).unwrap_or(f64::NAN),
                    f64::NAN,
                ),
                Length::Percent(percent) => (f64::NAN, percent),
                _ => (f64::NAN, f64::NAN),
            };
            // As Blink's `TableTypes::CreateCellInlineConstraint` (`table_layout_algorithm_types.cc` @158.0.8127.100,
            // BSD): its minimum is its content's and its `min-width`, never its width (Edge 158: a table `width: 50px`
            // of one cell `width: 100px` around 20 px is 50 wide); its maximum is its width, else its content's; its
            // `max-width` caps both (an empty cell `min-width: 96px` makes a 96 wide column, `width: 288px;
            // max-width: 96px` one too, in an automatic table layout as in a fixed one).
            let limit = |length: Length| match length {
                Length::Points(_) => dimension(length, None, extra, &cell_style),
                _ => None,
            };
            let least = limit(cell_style.min_width);
            let most = limit(cell_style.max_width).map(|most| most.max(least.unwrap_or(most)));
            let mut min = min.max(least.unwrap_or(0.0));
            let mut widest = if fixed.is_nan() { max } else { fixed };
            if let Some(most) = most {
                widest = widest.min(most);
                min = min.min(most);
            }
            let max = f64::max(min, widest);
            let fixed = if fixed.is_nan() { fixed } else { max };
            let entry = &mut self.ws.table_cells[cell];
            (entry.min, entry.max, entry.fixed, entry.percent) = (min, max, fixed, percent);
        }
        // An automatic table's columns are mergeable until a width of their own, a cell of their own or a spanning
        // cell's first column holds them open (Blink's `ApplyCellConstraintsToColumnConstraints` and
        // `EnsureDistributableColumnExists`, `table_layout_utils.cc` @158.0.8127.100, BSD).
        let automatic = !style.table.fixed;
        if automatic {
            for column in &mut self.ws.table_columns[grid.columns..grid.columns + grid.column_count] {
                column.mergeable = !column.definite;
            }
        }
        // The spanning cells' indices, at the end of the slots' scratch.
        let spanning = self.ws.table_spans.len();
        for cell in grid.cells..grid.cells + grid.cell_count {
            let entry = self.ws.table_cells[cell];
            let column = &mut self.ws.table_columns[grid.columns + entry.column as usize];
            column.mergeable = false;
            if entry.columns != 1 {
                push(&mut self.ws.table_spans, cell as u32)?;
                continue;
            }
            column.min = column.min.max(entry.min);
            column.max = column.max.max(entry.max);
            column.fixed = max_of(column.fixed, entry.fixed);
            column.percent = max_of(column.percent, entry.percent);
        }
        for column in grid.columns..grid.columns + grid.column_count {
            let column = &mut self.ws.table_columns[column];
            column.max = column.max.max(column.min);
            if !column.fixed.is_nan() {
                column.min = column.min.max(0.0);
                column.max = f64::max(column.fixed, column.min);
            }
        }
        // Spanning cells give their columns what they need more, the narrowest spans first, then by their first column
        // (Blink sorts them so: `ApplyCellConstraintsToColumnConstraints`); sorted in place, the cell's index last so
        // that equal cells keep their order.
        {
            let cells = &self.ws.table_cells;
            self.ws.table_spans[spanning..].sort_unstable_by_key(|&cell| {
                let entry = &cells[cell as usize];
                (entry.columns, entry.column, cell)
            });
        }
        for index in spanning..self.ws.table_spans.len() {
            let entry = self.ws.table_cells[self.ws.table_spans[index] as usize];
            let first = grid.columns + entry.column as usize;
            let last = (first + entry.columns as usize).min(grid.columns + grid.column_count);
            let columns = &mut self.ws.table_columns[first..last];
            if automatic {
                span_columns(columns, &entry, spacing);
                continue;
            }
            // A fixed table's: what the cell needs more than its columns have, in proportion to their maximums.
            let inside = spacing * f64::from(entry.columns - 1);
            let (mut sum_min, mut sum_max) = (0.0, 0.0);
            for column in columns.iter() {
                sum_min += column.min;
                sum_max += column.max;
            }
            let spread = |columns: &mut [Column], extra: f64, minimum: bool, weight: f64| {
                let count = columns.len() as f64;
                for column in columns {
                    let share = if weight > 0.0 {
                        extra * column.max / weight
                    } else {
                        extra / count
                    };
                    if minimum {
                        column.min += share;
                        column.max = column.max.max(column.min);
                    } else {
                        column.max += share;
                    }
                }
            };
            if entry.min > sum_min + inside {
                spread(columns, entry.min - sum_min - inside, true, sum_max);
            }
            let sum_max: f64 = columns.iter().map(|column| column.max).sum();
            if entry.max > sum_max + inside {
                spread(columns, entry.max - sum_max - inside, false, sum_max);
            }
        }
        self.ws.table_spans.truncate(spanning);
        let columns = &mut self.ws.table_columns[grid.columns..grid.columns + grid.column_count];
        // An automatic table's percentages are at most 100% together: a column has what those before it leave (Blink's
        // `ApplyCellConstraintsToColumnConstraints`; Edge 158: columns of 30%, 40% and 50% in 400 px beside a 10 px
        // one are 117, 156 and 117 wide).
        if automatic {
            let mut total = 0.0f64;
            for column in columns.iter_mut().filter(|column| !column.percent.is_nan()) {
                if column.percent + total > 100.0 {
                    column.percent = (100.0 - total).max(0.0);
                }
                total += column.percent;
            }
        }
        let spacing_total = spacing_of(columns, spacing);
        let columns = &self.ws.table_columns[grid.columns..grid.columns + grid.column_count];
        grid.min = columns.iter().map(|column| column.min).sum::<f64>() + spacing_total;
        grid.max = columns.iter().map(Column::widest).sum::<f64>() + spacing_total;
        grid.max = grid.max.max(grid.min);
        grid.max_percent = percent_max(columns, grid.max - spacing_total).max(grid.min - spacing_total) + spacing_total;
        grid.captions = captions_min;
        Ok(grid)
    }

    /// Collapse the grid's borders: each cell becomes a variant laid out with half of each of its edges (the widest
    /// border on it: its own, its neighbours' across it, the table's on the outside); returns the table's own border,
    /// half its widest outer edges (half its own when it has no cell).
    fn collapse_borders(&mut self, grid: &Grid, table: Edges) -> Result<Edges, PassError> {
        let (rows, columns) = (grid.row_count, grid.column_count);
        let slots = self.ws.table_slots.len();
        for _ in 0..rows * columns {
            push(&mut self.ws.table_slots, NONE)?;
        }
        for cell in grid.cells..grid.cells + grid.cell_count {
            let entry = self.ws.table_cells[cell];
            let row = entry.row as usize - grid.rows;
            for r in row..(row + entry.rows as usize).min(rows) {
                for c in entry.column as usize..(entry.column + entry.columns) as usize {
                    if c < columns {
                        self.ws.table_slots[slots + r * columns + c] = cell as u32;
                    }
                }
            }
        }
        // A neighbour already made a variant has its own border in its source.
        let border_of = |pass: &Self, cell: u32| {
            let node = pass.source_of(pass.ws.table_cells[cell as usize].node);
            pass.source.style(node).border
        };
        let mut outer = Edges {
            left: f64::NAN,
            top: f64::NAN,
            right: f64::NAN,
            bottom: f64::NAN,
        };
        for cell in grid.cells..grid.cells + grid.cell_count {
            let entry = self.ws.table_cells[cell];
            let own = if entry.index == ANONYMOUS {
                Edges::default()
            } else {
                self.source.style(entry.node).border
            };
            let (row, column) = (entry.row as usize - grid.rows, entry.column as usize);
            let (last_row, last_column) = (
                (row + entry.rows as usize).min(rows),
                (column + entry.columns as usize).min(columns),
            );
            let slot =
                |pass: &Self, r: usize, c: usize| pass.ws.table_slots[slots + r * columns + c];
            let mut edges = own;
            for c in column..last_column {
                // Rows', row groups', columns' and column groups' borders on these edges (CSS 2.1 §17.6.2.1).
                edges.top = edges.top.max(self.row_edge(grid, row, c));
                edges.bottom = edges.bottom.max(self.row_edge(grid, last_row, c));
            }
            for r in row..last_row {
                edges.left = edges.left.max(self.column_edge(grid, column, r));
                edges.right = edges.right.max(self.column_edge(grid, last_column, r));
            }
            for c in column..last_column {
                edges.top = f64::max(
                    edges.top,
                    if row == 0 {
                        table.top
                    } else {
                        let above = slot(self, row - 1, c);
                        if above == NONE {
                            0.0
                        } else {
                            border_of(self, above).bottom
                        }
                    },
                );
                edges.bottom = f64::max(
                    edges.bottom,
                    if last_row == rows {
                        table.bottom
                    } else {
                        let below = slot(self, last_row, c);
                        if below == NONE {
                            0.0
                        } else {
                            border_of(self, below).top
                        }
                    },
                );
            }
            for r in row..last_row {
                edges.left = f64::max(
                    edges.left,
                    if column == 0 {
                        table.left
                    } else {
                        let before = slot(self, r, column - 1);
                        if before == NONE {
                            0.0
                        } else {
                            border_of(self, before).right
                        }
                    },
                );
                edges.right = f64::max(
                    edges.right,
                    if last_column == columns {
                        table.right
                    } else {
                        let after = slot(self, r, last_column);
                        if after == NONE {
                            0.0
                        } else {
                            border_of(self, after).left
                        }
                    },
                );
            }
            if row == 0 {
                outer.top = max_of(outer.top, edges.top);
            }
            if last_row == rows {
                outer.bottom = max_of(outer.bottom, edges.bottom);
            }
            if column == 0 {
                outer.left = max_of(outer.left, edges.left);
            }
            if last_column == columns {
                outer.right = max_of(outer.right, edges.right);
            }
            let half = Edges {
                left: edges.left / 2.0,
                top: edges.top / 2.0,
                right: edges.right / 2.0,
                bottom: edges.bottom / 2.0,
            };
            let variant = if entry.index == ANONYMOUS {
                let run = self.variant_run(entry.node).unwrap_or(NO_RUN);
                self.anonymous_cell(self.source_of(entry.node), Some(half), run)?
            } else {
                self.cell_variant(entry.node, Some(half))?
            };
            self.ws.table_cells[cell].node = variant;
        }
        self.ws.table_slots.truncate(slots);
        let half = |value: f64, own: f64| {
            if value.is_nan() {
                own / 2.0
            } else {
                value / 2.0
            }
        };
        Ok(Edges {
            left: half(outer.left, table.left),
            top: half(outer.top, table.top),
            right: half(outer.right, table.right),
            bottom: half(outer.bottom, table.bottom),
        })
    }

    /// A table part's own border widths (none for an anonymous one).
    fn part_border(&self, node: u32) -> Edges {
        if node == NONE {
            Edges::default()
        } else {
            self.source.style(node).border
        }
    }

    /// The widest border of a collapsing table's rows, row groups, columns and column groups on the horizontal edge
    /// above its row `edge` (from its first; its row count for the bottom edge), at column `column`: a row's top
    /// and bottom borders are on its edges, a group's on its first row's top and its last row's bottom, a column's
    /// and a column group's top and bottom on the table's.
    fn row_edge(&self, grid: &Grid, edge: usize, column: usize) -> f64 {
        let mut widest = 0.0f64;
        if edge < grid.row_count {
            widest = widest.max(self.part_border(self.ws.table_rows[grid.rows + edge].node).top);
        }
        if edge > 0 {
            let above = self.ws.table_rows[grid.rows + edge - 1].node;
            widest = widest.max(self.part_border(above).bottom);
        }
        for group in &self.ws.table_groups[grid.groups..grid.groups + grid.group_count] {
            if group.row_count == 0 {
                continue;
            }
            let first = group.first_row as usize - grid.rows;
            if first == edge {
                widest = widest.max(self.part_border(group.node).top);
            }
            if first + group.row_count as usize == edge {
                widest = widest.max(self.part_border(group.node).bottom);
            }
        }
        if (edge == 0 || edge == grid.row_count) && column < grid.column_count {
            let entry = self.ws.table_columns[grid.columns + column];
            for part in [entry.element, entry.group] {
                let border = self.part_border(part);
                widest = widest.max(if edge == 0 { border.top } else { border.bottom });
            }
        }
        widest
    }

    /// The same on the vertical edge before column `edge` (its column count for the right edge), at row `row`: a
    /// column's (or a column group's) left and right borders on its first column's left and its last one's right, a
    /// row's and a row group's on the table's.
    fn column_edge(&self, grid: &Grid, edge: usize, row: usize) -> f64 {
        let columns = &self.ws.table_columns[grid.columns..grid.columns + grid.column_count];
        let mut widest = 0.0f64;
        if let Some(after) = columns.get(edge) {
            let before = edge.checked_sub(1).map(|index| columns[index]);
            if before.is_none_or(|before| before.element != after.element) {
                widest = widest.max(self.part_border(after.element).left);
            }
            if before.is_none_or(|before| before.group != after.group) {
                widest = widest.max(self.part_border(after.group).left);
            }
        }
        if let Some(before) = edge.checked_sub(1).and_then(|index| columns.get(index)) {
            let after = columns.get(edge);
            if after.is_none_or(|after| after.element != before.element) {
                widest = widest.max(self.part_border(before.element).right);
            }
            if after.is_none_or(|after| after.group != before.group) {
                widest = widest.max(self.part_border(before.group).right);
            }
        }
        if (edge == 0 || edge == grid.column_count) && row < grid.row_count {
            let absolute = grid.rows + row;
            let group = self.ws.table_groups[grid.groups..grid.groups + grid.group_count]
                .iter()
                .find(|group| {
                    (group.first_row as usize..(group.first_row + group.row_count) as usize)
                        .contains(&absolute)
                })
                .map_or(NONE, |group| group.node);
            for part in [self.ws.table_rows[absolute].node, group] {
                let border = self.part_border(part);
                widest = widest.max(if edge == 0 { border.left } else { border.right });
            }
        }
        widest
    }

    /// A cell laid out with `border` (its collapsed border) in place of its own and without a height of its own (the
    /// least its rows get): a variant, kept while its style stays the same; the cell itself when it needs neither.
    fn cell_variant(&mut self, node: u32, border: Option<Edges>) -> Result<u32, PassError> {
        let original = self.style(node);
        let style = Style {
            border: border.unwrap_or(original.border),
            height: Length::Auto,
            ..*original
        };
        if style == *original {
            return Ok(node);
        }
        let kept = self.ws.sources[node as usize].cell;
        if kept != NONE && self.ws.variants[kept as usize].style == style {
            return Ok(VARIANT | kept);
        }
        let index = self.ws.variants.len();
        if index >= (VARIANT - 2) as usize {
            return Err(allocation_failed());
        }
        push(
            &mut self.ws.variants,
            VariantRecord {
                source: node,
                heads: Heads::EMPTY,
                style,
                frame: self.frame,
                run: NO_RUN,
            },
        )?;
        self.ws.sources[node as usize].cell = index as u32;
        Ok(VARIANT | index as u32)
    }

    /// Whether `child` is a part of a table: a replaced element is none, whatever its display (as Edge 158 lays out
    /// `<iframe style="display: table-column-group">` at its natural size).
    fn part(&self, child: u32) -> bool {
        table_part(self.source.style(child).display) && !self.source.is_measured(child)
    }

    /// Whether `parent`'s children at `child_base` are content no part of a table wraps: none is a table part and one
    /// is shown. An anonymous cell holds them all (CSS 2.1 §17.2.1).
    fn anonymous_content(&self, child_base: usize, child_count: usize) -> bool {
        let children = &self.ws.children[child_base..child_base + child_count];
        children.iter().all(|&child| !self.part(child))
            && children
                .iter()
                .any(|&child| self.source.style(child).display != Display::None)
    }

    /// The anonymous cell that holds `parent`'s children (a table's or a row's), all of them or the `run` of them (its
    /// first and how many): a variant of `parent` styled as a cell that inherits from it, with no size, edges or
    /// position of its own, and `border` its collapsed border; kept while it stays the same (in `parent`'s source's cell
    /// slot, a table or a row being no cell, or in the run's first child's, which is no cell either). A `parent` that
    /// is itself a variant (a table flex item's base-size variant) has its source's children and slot.
    fn anonymous_cell(
        &mut self,
        parent: u32,
        border: Option<Edges>,
        run: (u32, u32),
    ) -> Result<u32, PassError> {
        let original = self.style(parent);
        let parent = self.source_of(parent);
        let style = Style {
            display: Display::TableCell,
            border: border.unwrap_or_default(),
            writing_mode: original.writing_mode,
            text_direction: original.text_direction,
            table: TableStyle {
                column_span: 1,
                row_span: 1,
                ..original.table
            },
            ..Style::DEFAULT
        };
        let slot = if run == NO_RUN { parent } else { run.0 };
        let kept = self.ws.sources[slot as usize].cell;
        if kept != NONE
            && self.ws.variants[kept as usize].source == parent
            && self.ws.variants[kept as usize].run == run
            && self.ws.variants[kept as usize].style == style
        {
            return Ok(VARIANT | kept);
        }
        let index = self.ws.variants.len();
        if index >= (VARIANT - 2) as usize {
            return Err(allocation_failed());
        }
        push(
            &mut self.ws.variants,
            VariantRecord {
                source: parent,
                heads: Heads::EMPTY,
                style,
                frame: self.frame,
                run,
            },
        )?;
        self.ws.sources[slot as usize].cell = index as u32;
        Ok(VARIANT | index as u32)
    }

    /// Whether `node`'s children at `child_base` are table parts no table holds (CSS 2.1 §17.2.1, as Edge 158): `node`
    /// is a block container (not a cell, whose variant slot is taken) whose in-flow children are all rows, cells,
    /// groups, captions or columns, but for collapsible white space and hidden boxes. One anonymous table holds them.
    pub(super) fn wraps_table_parts(
        &self,
        node: u32,
        child_base: usize,
        child_count: usize,
    ) -> bool {
        if !matches!(
            self.source.style(node).display,
            Display::Block | Display::FlowRoot | Display::TableCaption
        ) {
            return false;
        }
        let mut parts = false;
        for &child in &self.ws.children[child_base..child_base + child_count] {
            let style = self.source.style(child);
            if style.display == Display::None {
                continue;
            }
            if self.part(child) && !style.position.out_of_flow() && style.float == Float::None {
                parts = true;
                continue;
            }
            if !self.blank(child) {
                return false;
            }
        }
        parts
    }

    /// Whether `node` is text of white space only, kept or not: Chromium makes no box for it directly in a table
    /// part (Edge 158 lays out WPT CSS2 `table-anonymous-whitespace-001` so, `white-space: pre` between cells).
    fn spaces_only(&self, node: u32) -> bool {
        matches!(
            self.measurer.as_ref().and_then(|measurer| measurer.inline_content(NodeId(node))),
            Some(InlineContent::Text { text, .. })
                if text.bytes().all(|byte| matches!(byte, b' ' | b'\t' | b'\n' | b'\r' | 0x0c))
        )
    }

    /// Whether `node` is text of white space only, kept or not, and some: no flex or grid item (CSS Flexbox 1 §4;
    /// Edge 158, WPT css-flexbox `whitespace-in-flexitem-001`, `white-space: pre`). An empty text, as a host shows an
    /// empty form field, keeps its line.
    pub(super) fn white_space_only(&self, node: u32) -> bool {
        matches!(
            self.measurer.as_ref().and_then(|measurer| measurer.inline_content(NodeId(node))),
            Some(InlineContent::Text { text, .. })
                if !text.is_empty() && text.bytes().all(|byte| matches!(byte, b' ' | b'\t' | b'\n' | b'\r' | 0x0c))
        )
    }

    /// Whether `node` is text of collapsible white space only, which table parts ignore around them (CSS 2.1
    /// §17.2.1).
    fn blank(&self, node: u32) -> bool {
        matches!(
            self.measurer.as_ref().and_then(|measurer| measurer.inline_content(NodeId(node))),
            Some(InlineContent::Text { text, style, .. })
                if !style.white_space.keeps_spaces()
                    && text.bytes().all(|byte| matches!(byte, b' ' | b'\t' | b'\n' | b'\r' | 0x0c))
        )
    }

    /// Whether the pass node `node` is the anonymous table of a block of table parts (see [`Self::table_wrapper`]).
    pub(super) fn is_table_wrapper(&self, node: u32) -> bool {
        node & VARIANT != 0
            && self.ws.variants[(node & !VARIANT) as usize].style.display == Display::Table
            && self.source.style(self.source_of(node)).display != Display::Table
    }

    /// The anonymous table that holds the table parts of the block `node` (CSS 2.1 §17.2.1): a variant of `node` styled
    /// as a table that inherits from it, with no size, edges or position of its own; kept while it stays the same (in
    /// `node`'s cell slot: a block is no cell).
    pub(super) fn table_wrapper(&mut self, node: u32) -> Result<u32, PassError> {
        let original = self.style(node);
        let style = Style {
            display: Display::Table,
            writing_mode: original.writing_mode,
            text_direction: original.text_direction,
            table: TableStyle {
                fixed: false,
                column_span: 1,
                row_span: 1,
                ..original.table
            },
            ..Style::DEFAULT
        };
        let kept = self.ws.sources[node as usize].cell;
        if kept != NONE && self.ws.variants[kept as usize].style == style {
            return Ok(VARIANT | kept);
        }
        let index = self.ws.variants.len();
        if index >= (VARIANT - 2) as usize {
            return Err(allocation_failed());
        }
        push(
            &mut self.ws.variants,
            VariantRecord {
                source: node,
                heads: Heads::EMPTY,
                style,
                frame: self.frame,
                run: NO_RUN,
            },
        )?;
        self.ws.sources[node as usize].cell = index as u32;
        Ok(VARIANT | index as u32)
    }

    /// `record` without its anonymous table, when its one child is one: the table's children, moved to where they are
    /// in it, become its own (their indices are its children's).
    pub(super) fn without_wrapper(&mut self, record: u32) -> Result<u32, PassError> {
        let laid = self.ws.records[record as usize];
        if laid.child_count != 1 {
            return Ok(record);
        }
        let table = self.ws.records[self.ws.record_children[laid.children as usize] as usize];
        if !self.is_table_wrapper(table.node) {
            return Ok(record);
        }
        let base = self.ws.results.len();
        for index in 0..table.child_count as usize {
            let child = self.ws.record_children[table.children as usize + index];
            let mut moved = self.ws.records[child as usize];
            moved.x += table.x;
            moved.y += table.y;
            let moved = self.push_record(moved)?;
            push(&mut self.ws.results, moved)?;
        }
        let flat = self.with_children(laid, base, table.child_count as usize)?;
        if laid.last != NONE {
            let last = self.ws.last_baseline(&laid);
            self.set_last_baseline(flat, last)?;
        }
        self.ws.results.truncate(base);
        Ok(flat)
    }

    /// The anonymous cell of `parent` in the row at `row` (an index in the workspace's rows): of all its children, or
    /// of the `run` of them (its first and how many) that starts at its `start`-th child.
    fn push_anonymous_cell(
        &mut self,
        parent: u32,
        row: usize,
        run: (u32, u32),
        start: u32,
    ) -> Result<(), PassError> {
        let node = self.anonymous_cell(parent, None, run)?;
        push(
            &mut self.ws.table_cells,
            Cell {
                node,
                index: ANONYMOUS,
                row: row as u32,
                column: 0,
                columns: 1,
                rows: 1,
                min: 0.0,
                max: 0.0,
                fixed: f64::NAN,
                percent: f64::NAN,
                height: 0.0,
                content: 0.0,
                baseline: 0.0,
                align: CellAlign::Baseline,
                run: start,
            },
        )?;
        self.ws.table_rows[row].cell_count += 1;
        Ok(())
    }

    /// The children of a laid-out anonymous cell, moved by `dx` and `dy`, as its parent's children at `base` in the
    /// workspace's results (the cell holds them all, so their indices are the parent's).
    fn spread_cell(
        &mut self,
        record: u32,
        (dx, dy): (f64, f64),
        base: usize,
    ) -> Result<(), PassError> {
        let laid = self.ws.records[record as usize];
        for index in 0..laid.child_count as usize {
            let child = self.ws.record_children[laid.children as usize + index];
            let mut moved = self.ws.records[child as usize];
            moved.x += dx;
            moved.y += dy;
            self.ws.results[base + index] = self.push_record(moved)?;
        }
        Ok(())
    }

    /// A row group's rows.
    fn table_group(&mut self, group: u32) -> Result<(), PassError> {
        let entry = self.ws.table_groups.len();
        push(
            &mut self.ws.table_groups,
            Group {
                node: group,
                first_row: self.ws.table_rows.len() as u32,
                row_count: 0,
            },
        )?;
        let (child_base, child_count) = self.push_children(group)?;
        // Cells in the group that follow one another: one anonymous row (CSS 2.1 §17.2.1).
        let mut loose = NONE;
        for index in 0..child_count {
            let child = self.ws.children[child_base + index];
            match self.source.style(child).display {
                Display::TableRow => {
                    loose = NONE;
                    self.table_row(child)?;
                    self.ws.table_groups[entry].row_count += 1;
                }
                Display::TableCell => {
                    if loose == NONE {
                        loose = self.anonymous_row()?;
                        self.ws.table_groups[entry].row_count += 1;
                    }
                    self.push_cell(child, index, loose as usize)?;
                }
                Display::None => {}
                _ if self.blank(child) => {}
                _ => loose = NONE,
            }
        }
        self.ws.children.truncate(child_base);
        Ok(())
    }

    /// A row's cells.
    fn table_row(&mut self, row: u32) -> Result<(), PassError> {
        let entry = self.ws.table_rows.len();
        push(
            &mut self.ws.table_rows,
            Row {
                node: row,
                first_cell: self.ws.table_cells.len() as u32,
                cell_count: 0,
                height: 0.0,
                ascent: 0.0,
                descent: 0.0,
                y: 0.0,
            },
        )?;
        let (child_base, child_count) = self.push_children(row)?;
        let cells = (0..child_count).any(|index| {
            self.source.style(self.ws.children[child_base + index]).display == Display::TableCell
        });
        if cells {
            // Between its cells, each run of other children that holds something but white space and hidden boxes
            // is in an anonymous cell of its own (CSS 2.1 §17.2.1, as Edge 158 lays out WPT CSS2
            // `table-anonymous-objects-087`: inline spans beside `display: table-cell` spans in a row).
            let mut run: Option<(usize, bool)> = None;
            for index in 0..=child_count {
                let child = (index < child_count).then(|| self.ws.children[child_base + index]);
                let cell = child.is_some_and(|child| {
                    self.source.style(child).display == Display::TableCell
                });
                match child {
                    Some(child) if !cell => {
                        let held = self.source.style(child).display != Display::None
                            && !self.spaces_only(child);
                        run = Some(run.map_or((index, held), |(start, any)| (start, any || held)));
                    }
                    _ => {
                        if let Some((start, true)) = run.take() {
                            let first = self.ws.children[child_base + start];
                            let count = (index - start) as u32;
                            self.push_anonymous_cell(row, entry, (first, count), start as u32)?;
                        }
                        if let Some(child) = child {
                            self.push_cell(child, index, entry)?;
                        }
                    }
                }
            }
        } else if self.anonymous_content(child_base, child_count) {
            // A row of no cell holds its content in an anonymous cell (CSS 2.1 §17.2.1).
            self.push_anonymous_cell(row, entry, NO_RUN, 0)?;
        }
        self.ws.children.truncate(child_base);
        Ok(())
    }

    /// The cell `child`, its parent's `index`-th child, in the row at `row` (an index in the workspace's rows).
    fn push_cell(&mut self, child: u32, index: usize, row: usize) -> Result<(), PassError> {
        let style = self.source.style(child);
        let align = match style.vertical_align {
            VerticalAlign::Top | VerticalAlign::TextTop => CellAlign::Top,
            VerticalAlign::Middle => CellAlign::Middle,
            VerticalAlign::Bottom | VerticalAlign::TextBottom => CellAlign::Bottom,
            _ => CellAlign::Baseline,
        };
        push(
            &mut self.ws.table_cells,
            Cell {
                node: child,
                index: index as u32,
                row: row as u32,
                column: 0,
                columns: style.table.column_span.max(1),
                rows: style.table.row_span.max(1),
                min: 0.0,
                max: 0.0,
                fixed: f64::NAN,
                percent: f64::NAN,
                height: 0.0,
                content: 0.0,
                baseline: 0.0,
                align,
                run: 0,
            },
        )?;
        self.ws.table_rows[row].cell_count += 1;
        Ok(())
    }

    /// A new anonymous row (no node: its cells are its parent's children), its index in the workspace's rows.
    fn anonymous_row(&mut self) -> Result<u32, PassError> {
        let row = self.ws.table_rows.len() as u32;
        push(
            &mut self.ws.table_rows,
            Row {
                node: NONE,
                first_cell: self.ws.table_cells.len() as u32,
                cell_count: 0,
                height: 0.0,
                ascent: 0.0,
                descent: 0.0,
                y: 0.0,
            },
        )?;
        Ok(row)
    }

    /// How many columns a table child declares (a column's span, a column group's columns'); with `first`, give
    /// those columns (from that index in the workspace) its widths.
    fn declared_columns(&mut self, child: u32, first: Option<usize>) -> Result<usize, PassError> {
        let style = self.source.style(child);
        match style.display {
            Display::TableColumn => {
                let span = style.table.column_span.max(1) as usize;
                if let Some(first) = first {
                    self.column_widths(child, first, span, None);
                }
                Ok(span)
            }
            Display::TableColumnGroup => {
                let (child_base, child_count) = self.push_children(child)?;
                let mut count = 0usize;
                for index in 0..child_count {
                    let column = self.ws.children[child_base + index];
                    let column_style = self.source.style(column);
                    if column_style.display != Display::TableColumn {
                        continue;
                    }
                    let span = column_style.table.column_span.max(1) as usize;
                    if let Some(first) = first {
                        self.column_widths(column, first + count, span, Some(child));
                    }
                    count += span;
                }
                self.ws.children.truncate(child_base);
                if count == 0 {
                    // A group without columns is its span's columns.
                    count = style.table.column_span.max(1) as usize;
                    if let Some(first) = first {
                        self.column_widths(child, first, count, None);
                    }
                }
                Ok(count)
            }
            _ => Ok(0),
        }
    }

    /// Give columns `first..first + span` the width of `column` (or of its `group` when it has none), at least its
    /// minimum width (or its group's): a column's `min-width` is its width when larger, its `max-width` nothing (Edge
    /// 158: `min-width: 96px` makes a 96 wide column with or without `width: 50px`, `width: 200px; max-width: 96px` a
    /// 200 wide one; WPT CSS2 `normal-flow/min-width-applies-to-005`, `-006`).
    fn column_widths(&mut self, column: u32, first: usize, span: usize, group: Option<u32>) {
        let mut width = self.source.style(column).width;
        let mut minimum = self.source.style(column).min_width;
        // A column without a width has its group's in an automatic table, with the group's minimum; in a fixed table
        // (`table-layout: fixed` and a width) it has none (Blink's `ColumnConstraintsBuilder::VisitCol`,
        // `table_layout_utils.cc` @158.0.8127.100, BSD: the group's width is the default "!is_fixed_layout_" only;
        // Edge 158, WPT CSS2 `fixed-table-layout-013`: a 50 px group's column of a 200 px table is 100 wide).
        let fixed_table = group
            .and_then(|group| self.source.parent(group))
            .is_some_and(|table| {
                let style = self.source.style(table);
                style.table.fixed && !style.width.is_auto()
            });
        if let Some(group) = group.filter(|_| !fixed_table) {
            if width == Length::Auto {
                width = self.source.style(group).width;
                if !matches!(minimum, Length::Points(_)) {
                    minimum = self.source.style(group).min_width;
                }
            }
        }
        // A width or a percentage above 0 (not a `min-width` alone, nor a `calc()` of a length, which a column takes as
        // `auto`: `table_width`).
        let width = table_width(width);
        let definite = match width {
            Length::Points(value) | Length::Percent(value) => value > 0.0,
            _ => false,
        };
        let width = match (width, minimum) {
            (Length::Points(value), Length::Points(least)) => Length::Points(value.max(least)),
            (Length::Auto, Length::Points(least)) => Length::Points(least),
            (width, _) => width,
        };
        let end = (first + span).min(self.ws.table_columns.len());
        // A column group without columns stands for its columns.
        let (element, group) = if self.source.style(column).display == Display::TableColumnGroup {
            (NONE, column)
        } else {
            (column, group.unwrap_or(NONE))
        };
        for index in first..end {
            let entry = &mut self.ws.table_columns[index];
            if entry.element == NONE && entry.group == NONE {
                (entry.element, entry.group) = (element, group);
            }
            entry.definite |= definite;
            match width {
                Length::Points(value) => {
                    let value = crate::flex::style::layout_unit(value);
                    entry.fixed = max_of(entry.fixed, value);
                    entry.declared = max_of(entry.declared, value);
                }
                Length::Percent(value) => {
                    entry.percent = max_of(entry.percent, value);
                    entry.declared_percent = max_of(entry.declared_percent, value);
                }
                _ => {}
            }
        }
    }

    /// Forget a grid.
    fn end_grid(&mut self, grid: Grid) {
        self.ws.table_groups.truncate(grid.groups);
        self.ws.table_rows.truncate(grid.rows);
        self.ws.table_cells.truncate(grid.cells);
        self.ws.table_columns.truncate(grid.columns);
    }

    /// The columns' widths for `room` (their area less the spacing): `distribute`'s, a table's width being one its
    /// fixed columns grow into.
    fn distribute_columns(&mut self, grid: Grid, room: f64) {
        distribute(&mut self.ws.table_columns[grid.columns..grid.columns + grid.column_count], room, true);
    }

    /// The fixed table layout's columns for `room` (CSS 2.1 §17.5.2.1): a column's own width (a length, or a
    /// percentage of the room), else its share of the first row's cell over it with a width; the columns without one
    /// share what is left evenly; when every column has one and they fall short, they grow in proportion. Returns
    /// their total, which may pass the room (the table is then wider).
    fn fixed_columns(&mut self, grid: Grid, room: f64) -> f64 {
        let range = grid.columns..grid.columns + grid.column_count;
        for column in &mut self.ws.table_columns[range.clone()] {
            column.from_percent = column.declared.is_nan() && !column.declared_percent.is_nan();
            column.width = if !column.declared.is_nan() {
                column.declared
            } else if !column.declared_percent.is_nan() {
                column.declared_percent / 100.0 * room
            } else {
                f64::NAN
            };
        }
        if grid.row_count > 0 {
            let first = self.ws.table_rows[grid.rows];
            for cell in first.first_cell..first.first_cell + first.cell_count {
                let entry = self.ws.table_cells[cell as usize];
                let style = self.style(entry.node);
                // A percentage is of the room, for the cell's box as `box-sizing` says: a content box's padding and
                // border come on top (Edge 158: `width: 50%` in a 190 wide room, padding 1 and border 1, is 99 wide).
                let extra = extra_of(&style, true, None);
                let length = table_width(style.width);
                let width = match length {
                    Length::Points(_) => dimension(length, None, extra, &style),
                    Length::Percent(_) => dimension(length, Some(room), extra, &style),
                    _ => None,
                };
                // Within its minimum and maximum widths, its minimum alone a width (Edge 158: a first-row cell
                // `min-width: 96px` makes a 96 wide column, `width: 288px; max-width: 96px` one too; WPT CSS2
                // `normal-flow/min-width-applies-to-007`, `max-width-applies-to-007`).
                let least = dimension(style.min_width, Some(room), extra, &style);
                let most = dimension(style.max_width, Some(room), extra, &style);
                let width = match (width, least) {
                    (Some(width), _) => Some(width.min(most.unwrap_or(f64::INFINITY)).max(least.unwrap_or(0.0))),
                    (None, Some(least)) => Some(least),
                    (None, None) => None,
                };
                let Some(width) = width else {
                    continue;
                };
                let first_column = grid.columns + entry.column as usize;
                let last = (first_column + entry.columns as usize).min(range.end);
                let share = width / (last - first_column).max(1) as f64;
                let percent = matches!(length, Length::Percent(_));
                for column in &mut self.ws.table_columns[first_column..last] {
                    if column.width.is_nan() {
                        column.width = share;
                        column.from_percent = percent;
                    }
                }
            }
        }
        let columns = &mut self.ws.table_columns[range];
        let auto = columns
            .iter()
            .filter(|column| column.width.is_nan())
            .count();
        let given: f64 = columns
            .iter()
            .filter(|column| !column.width.is_nan())
            .map(|column| column.width)
            .sum();
        if auto > 0 {
            let share = ((room - given) / auto as f64).max(0.0);
            for column in columns.iter_mut().filter(|column| column.width.is_nan()) {
                column.width = share;
            }
        } else if given < room {
            // The excess goes to the columns of a fixed width, in proportion to their widths (evenly when they have
            // none), and only without them to the percentage ones (CSS Tables 3; Edge 158, WPT css-tables
            // `fixed-layout-excess-width-distribution-001`: 20px, 10px and 10% columns in 300 are 180, 90 and 30).
            let fixed = columns.iter().filter(|column| !column.from_percent).count();
            let fixed_width: f64 = columns
                .iter()
                .filter(|column| !column.from_percent)
                .map(|column| column.width)
                .sum();
            let excess = room - given;
            if fixed > 0 {
                for column in columns.iter_mut().filter(|column| !column.from_percent) {
                    column.width += if fixed_width > 0.0 {
                        excess * column.width / fixed_width
                    } else {
                        excess / fixed as f64
                    };
                }
            } else {
                let count = columns.len() as f64;
                for column in columns.iter_mut() {
                    column.width = if given > 0.0 {
                        column.width * room / given
                    } else {
                        room / count
                    };
                }
            }
        }
        columns.iter().map(|column| column.width).sum()
    }

    /// A table's min- or max-content inline size (`row`), or its block size at the width it would take, without
    /// its border and padding: its intrinsic content size.
    pub(super) fn table_content(
        &mut self,
        node: u32,
        depth: usize,
        row: bool,
        minimum: bool,
        cb_width: Option<f64>,
        cb_height: Option<f64>,
    ) -> Result<f64, PassError> {
        if row {
            let grid = self.table_grid(node, depth)?;
            self.end_grid(grid);
            let value = if minimum {
                grid.min
            } else if self.column_percentages(node) {
                grid.max_percent
            } else {
                grid.max
            };
            // `intrinsic` adds the style's border and padding; a collapsing table has its collapsed border instead.
            // Its captions are outside both: its border box is at least as wide as they are.
            let style = self.style(node);
            let style_extra = extra_of(&style, true, cb_width);
            let value = match grid.collapsed {
                Some(border) => value + border.horizontal() - style_extra,
                None => value,
            };
            return Ok(value.max(grid.captions - style_extra).max(0.0));
        }
        let style = self.style(node);
        let record = self.compute(
            node, depth, cb_width, cb_height, None, None, cb_width, None, false, false,
        )?;
        let extra = extra_of(&style, false, cb_width) + scroll_gutter(&style);
        Ok((self.ws.records[record as usize].height - extra).max(0.0))
    }

    /// The least a table's border box contributes to its container's inline size, whatever its width and its maximum
    /// width: its columns' minimums and its captions' (Blink's `ComputeMinAndMaxContentContributionInternal`,
    /// `length_utils.cc` @158.0.8127.100, BSD: "Tables can't shrink below their min-intrinsic size"; Edge 158, WPT
    /// css-tables `table-intrinsic-size-001`: a table `inline-size: 30px` around 60 px makes a `min-content` block
    /// 100 wide with its borders and margins). `extra` is its style's border and padding.
    pub(super) fn table_floor(&mut self, node: u32, depth: usize, extra: f64) -> Result<f64, PassError> {
        let grid = self.table_grid(node, depth)?;
        self.end_grid(grid);
        let extra = grid.collapsed.map_or(extra, |border| border.horizontal());
        Ok((grid.min + extra).max(grid.captions))
    }

    /// Whether a box is a flex or a grid item: its parent is a flex or a grid container.
    fn flex_or_grid_item(&self, node: u32) -> bool {
        self.source
            .parent(self.source_of(node))
            .is_some_and(|parent| matches!(self.source.style(parent).display, Display::Flex | Display::Grid))
    }

    /// Whether a table's max-content width takes its columns' percentages (Blink's `TableNode::AllowColumnPercentages`,
    /// `table_node.cc` @158.0.8127.100, BSD): not for `width: max-content`, nor inside a table cell, a flex or a grid
    /// container, where its size is measured for another algorithm.
    fn column_percentages(&self, node: u32) -> bool {
        if self.style(node).width == Length::MaxContent {
            return false;
        }
        let mut current = self.source.parent(self.source_of(node));
        let mut steps = self.source.capacity();
        while let Some(ancestor) = current {
            let display = self.source.style(ancestor).display;
            if matches!(display, Display::TableCell | Display::Flex | Display::Grid) {
                return false;
            }
            let Some(rest) = steps.checked_sub(1) else { return false };
            steps = rest;
            current = self.source.parent(ancestor);
        }
        true
    }

    /// `record` with its children moved down by `dy` (a cell's content aligned in its row): a new record.
    fn shifted(&mut self, record: u32, dy: f64) -> Result<u32, PassError> {
        if dy == 0.0 {
            return Ok(record);
        }
        let laid = self.ws.records[record as usize];
        let base = self.ws.results.len();
        for index in 0..laid.child_count as usize {
            let child = self.ws.record_children[laid.children as usize + index];
            let mut moved = self.ws.records[child as usize];
            moved.y += dy;
            let moved = self.push_record(moved)?;
            push(&mut self.ws.results, moved)?;
        }
        let shifted = self.with_children(
            BoxRecord {
                baseline: laid.baseline + dy,
                ..laid
            },
            base,
            laid.child_count as usize,
        )?;
        if laid.last != NONE {
            let last = self.ws.last_baseline(&laid).map(|last| last + dy);
            self.set_last_baseline(shifted, last)?;
        }
        self.ws.results.truncate(base);
        Ok(shifted)
    }

    /// Lay a table out (CSS 2.1 §17.5, the auto layout, separate borders).
    pub(super) fn table(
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
            given_height,
            ..
        } = sizes;
        let style = self.style(node);
        let grid = self.table_grid(node, depth)?;
        // Collapsed borders: the table's own border is half its widest outer edges, with no padding or spacing.
        let (spacing_x, spacing_y) = if grid.collapsed.is_some() {
            (0.0, 0.0)
        } else {
            (whole_spacing(style.table.spacing_x), whole_spacing(style.table.spacing_y))
        };
        let (border, padding, extra_width, extra_height) = match grid.collapsed {
            Some(border) => (
                border,
                Edges::default(),
                border.horizontal(),
                border.vertical(),
            ),
            None => (style.border, padding, extra_width, extra_height),
        };
        // A collapsing table's own `content-box` width and height come with its collapsed border, not with its
        // style's border and padding, which it has not (Blink sizes it with `TableBorders::TableBorder`, `ComputeBorders`
        // in `length_utils.cc` @158.0.8127.100, BSD; Edge 158, WPT css-tables `tentative/td-box-sizing-002`: `width:
        // 100px`, borders of 20 and 40 px, padding 10 px, is 130 wide). The sizes its style gave are told from those
        // its container gave by their value.
        let (width, height) = if grid.collapsed.is_some() && style.box_sizing == BoxSizing::ContentBox {
            let own = |given: Option<f64>, length: Length, reference: Option<f64>, styled: f64, collapsed: f64| {
                let from_style = dimension(length, reference, styled, &style);
                given.map(|given| match from_style {
                    Some(size) if (size - given).abs() < 1e-6 => given - styled + collapsed,
                    _ => given,
                })
            };
            let own_height = if given_height {
                height
            } else {
                own(height, style.height, cb_height, sizes.extra_height, extra_height)
            };
            (own(width, style.width, cb_width, sizes.extra_width, extra_width), own_height)
        } else {
            (width, height)
        };
        // Its width: its own, never narrower than its columns' minimum; else as wide as its content, within the
        // line it is in (fit-content).
        let outer_min = (grid.min + extra_width + gutter_width).max(grid.captions);
        // The fixed layout needs the table's width; without one, the table is laid out as auto.
        let fixed_layout = style.table.fixed && width.is_some();
        let mut used_width = match width {
            Some(width) if fixed_layout => width,
            Some(width) => width.max(outer_min),
            None => {
                // What its columns' percentages ask: Blink's layout pass always takes them (Edge 158, WPT css-tables
                // `percent-width-ignored-001`: a table in a cell, its cell of 1% as wide as the room), but for
                // `width: max-content`, and for a flex or a grid item, which Blink lays out at the width its container
                // gave it and the core measures here without one (WPT css-flexbox
                // `table-with-infinite-max-intrinsic-width`: cells of 100% and auto keep the item 100 wide, not 10^6).
                let max = if style.width == Length::MaxContent || self.flex_or_grid_item(node) {
                    grid.max
                } else {
                    grid.max_percent
                };
                let widest = max + extra_width + gutter_width;
                let fit = limit_width.map_or(widest, |limit| widest.min(limit));
                clamp_dimension(fit, &style, true, cb_width, extra_width).max(outer_min)
            }
        };
        let mut inner_width = (used_width - extra_width - gutter_width).max(0.0);
        let column_count = grid.column_count;
        let spacing_total =
            spacing_of(&self.ws.table_columns[grid.columns..grid.columns + column_count], spacing_x);
        if fixed_layout {
            let total = self.fixed_columns(grid, (inner_width - spacing_total).max(0.0));
            if total + spacing_total > inner_width {
                inner_width = total + spacing_total;
                used_width = inner_width + extra_width + gutter_width;
            }
        } else {
            self.distribute_columns(grid, (inner_width - spacing_total).max(0.0));
        }
        let content_left = border.left + padding.left;
        // Each column after the spacing that follows the one before it; a mergeable column, 0 wide, is where the one
        // before it ends and takes no spacing (Blink's `ComputeLocationsFromColumns`, `table_layout_algorithm.cc`
        // @158.0.8127.100, BSD).
        let mut x = content_left + spacing_x;
        let mut open = false;
        for column in grid.columns..grid.columns + column_count {
            let column = &mut self.ws.table_columns[column];
            if column.mergeable {
                column.width = 0.0;
                column.x = x;
                continue;
            }
            if open {
                x += spacing_x;
            }
            open = true;
            column.x = x;
            x += column.width;
        }
        let grid_width = if column_count > 0 {
            x + spacing_x - content_left
        } else {
            0.0
        };
        // Captions above the grid, outside the table's border (in CSS, the table's wrapper box), as wide as the
        // table's border box.
        let (child_base, child_count) = self.push_children(node)?;
        let mut top_captions = 0.0;
        for index in 0..child_count {
            let child = self.ws.children[child_base + index];
            let child_style = self.source.style(child);
            if child_style.display == Display::TableCaption && !child_style.table.caption_bottom {
                let record = self.table_caption(child, depth, used_width)?;
                let margins = child_style.margin.resolve(Some(used_width));
                top_captions += self.ws.records[record as usize].height + margins.vertical();
            }
        }
        // Rows: as tall as their own height and their cells laid out at their columns' width.
        for row in grid.rows..grid.rows + grid.row_count {
            let row_node = self.ws.table_rows[row].node;
            // An anonymous row has no height of its own.
            if row_node == NONE {
                self.ws.table_rows[row].height = 0.0;
                continue;
            }
            let row_style = self.style(row_node);
            self.ws.table_rows[row].height =
                dimension(row_style.height, None, 0.0, &row_style).unwrap_or(0.0);
        }
        for cell in grid.cells..grid.cells + grid.cell_count {
            let entry = self.ws.table_cells[cell];
            let width = self.span_width(grid, entry, spacing_x);
            let record = self.compute(
                entry.node,
                depth + 1,
                Some(inner_width),
                None,
                Some(width),
                None,
                None,
                None,
                false,
                false,
            )?;
            let laid = self.ws.records[record as usize];
            let cell_style = self.style(entry.node);
            let cell_padding = cell_style.padding.resolve(Some(inner_width));
            // A cell without a baseline has its content box's bottom as one.
            let baseline = laid
                .first_baseline()
                .unwrap_or(laid.height - cell_padding.bottom - cell_style.border.bottom);
            // Its own height (its source's; a percentage is not resolved yet), with its border and padding.
            let own_height = if entry.index == ANONYMOUS {
                Length::Auto
            } else {
                self.source.style(self.source_of(entry.node)).height
            };
            let extra = cell_style.border.vertical() + cell_padding.vertical();
            let own = dimension(own_height, None, extra, &cell_style).unwrap_or(0.0);
            let entry = &mut self.ws.table_cells[cell];
            entry.height = laid.height.max(own);
            entry.content = laid.height;
            entry.baseline = baseline;
            if entry.rows == 1 {
                let (height, align) = (entry.height, entry.align);
                let row = &mut self.ws.table_rows[entry.row as usize];
                if align == CellAlign::Baseline {
                    row.ascent = row.ascent.max(baseline);
                    row.descent = row.descent.max(height - baseline);
                } else {
                    row.height = row.height.max(height);
                }
            }
        }
        for row in grid.rows..grid.rows + grid.row_count {
            let row = &mut self.ws.table_rows[row];
            row.height = row.height.max(row.ascent + row.descent);
        }
        // Spanning cells spread what they need more over their rows, in proportion to their heights.
        for cell in grid.cells..grid.cells + grid.cell_count {
            let entry = self.ws.table_cells[cell];
            if entry.rows < 2 {
                continue;
            }
            let rows = entry.row as usize..(entry.row + entry.rows) as usize;
            let available: f64 = self.ws.table_rows[rows.clone()]
                .iter()
                .map(|row| row.height)
                .sum::<f64>()
                + spacing_y * f64::from(entry.rows - 1);
            if entry.height > available {
                self.spread_rows(rows, entry.height - available);
            }
        }
        // A row group's own height is a minimum for its rows, the rest spread over them as a table's (as Edge 158
        // lays out WPT CSS2 `height-applies-to-001`: a 1in high row group makes its one row 96 high).
        for group in grid.groups..grid.groups + grid.group_count {
            let Group {
                node,
                first_row,
                row_count,
            } = self.ws.table_groups[group];
            if node == NONE || row_count == 0 {
                continue;
            }
            let group_style = self.style(node);
            let Some(own) = dimension(group_style.height, None, 0.0, &group_style) else {
                continue;
            };
            let rows = first_row as usize..(first_row + row_count) as usize;
            let have: f64 = self.ws.table_rows[rows.clone()]
                .iter()
                .map(|row| row.height)
                .sum::<f64>()
                + spacing_y * f64::from(row_count - 1);
            if own > have {
                self.spread_rows(rows, own - have);
            }
        }
        let row_count = grid.row_count;
        let rows_height: f64 = self.ws.table_rows[grid.rows..grid.rows + row_count]
            .iter()
            .map(|row| row.height)
            .sum();
        let spacing_rows = if row_count > 0 {
            spacing_y * (row_count + 1) as f64
        } else {
            0.0
        };
        let mut bottom_captions = 0.0;
        for index in 0..child_count {
            let child = self.ws.children[child_base + index];
            let child_style = self.source.style(child);
            if child_style.display == Display::TableCaption && child_style.table.caption_bottom {
                let record = self.table_caption(child, depth, used_width)?;
                let margins = child_style.margin.resolve(Some(used_width));
                bottom_captions += self.ws.records[record as usize].height + margins.vertical();
            }
        }
        // The table's own height (its border box's, and its limits) is its grid's, without the captions.
        let content = rows_height + spacing_rows;
        // A table taller than its content gives its rows the rest, in proportion to their heights.
        // A height is a minimum: the grid box is never shorter than its content (CSS 2.1 §17.5.3). One the parent
        // gave (a flex item's, stretched or flexed) is the wrapper's: the grid box has it less the captions.
        let box_height = match height {
            Some(height) => {
                let height = if given_height {
                    height - top_captions - bottom_captions
                } else {
                    height
                };
                let room = height - extra_height - gutter_height - content;
                if room > 0.0 && row_count > 0 {
                    self.spread_rows(grid.rows..grid.rows + row_count, room);
                }
                height.max(content + extra_height + gutter_height)
            }
            None => {
                // A minimum height above the content gives the rows the rest too (as Chromium); a maximum never
                // makes the grid box shorter than its content.
                let natural = content + extra_height + gutter_height;
                let clamped =
                    clamp_dimension(natural, &style, false, cb_height, extra_height).max(natural);
                let room = clamped - natural;
                if room > 0.0 && row_count > 0 {
                    self.spread_rows(grid.rows..grid.rows + row_count, room);
                }
                clamped
            }
        };
        let used_height = top_captions + box_height + bottom_captions;
        let grid_top = top_captions + border.top + padding.top;
        let mut y = grid_top + spacing_y;
        for row in grid.rows..grid.rows + row_count {
            self.ws.table_rows[row].y = y;
            y += self.ws.table_rows[row].height + spacing_y;
        }
        let rows_bottom = if row_count > 0 {
            y - spacing_y
        } else {
            grid_top
        };
        // The records: captions, columns, row groups and rows in the table's child order.
        let result_base = self.ws.results.len();
        for _ in 0..child_count {
            push(&mut self.ws.results, NONE)?;
        }
        let row_left = content_left + spacing_x;
        let row_width = (grid_width - 2.0 * spacing_x).max(0.0);
        let rows_top = if row_count > 0 {
            grid_top + spacing_y
        } else {
            grid_top
        };
        let (mut caption_top, mut caption_bottom) = (0.0, top_captions + box_height);
        let mut column_cursor = grid.columns;
        let mut first_baseline: Option<f64> = None;
        // A table of content only: its anonymous cell's children are its own, at the cell's place.
        let anonymous = row_count == 1
            && self.ws.table_rows[grid.rows].node == NONE
            && self
                .ws
                .table_cells
                .get(self.ws.table_rows[grid.rows].first_cell as usize)
                .is_some_and(|cell| cell.index == ANONYMOUS);
        if anonymous {
            let cell = self.ws.table_rows[grid.rows].first_cell as usize;
            let (record, x) = self.laid_cell(cell, depth, grid, (inner_width, spacing_x))?;
            let y = self.ws.table_rows[grid.rows].y;
            self.spread_cell(record, (x, y), result_base)?;
        }
        let parts = if anonymous { 0 } else { child_count };
        for index in 0..parts {
            let child = self.ws.children[child_base + index];
            let child_style = self.source.style(child);
            let placed = match child_style.display {
                Display::TableCaption => {
                    let record = self.table_caption(child, depth, used_width)?;
                    let margins = child_style.margin.resolve(Some(used_width));
                    let height = self.ws.records[record as usize].height + margins.vertical();
                    let top = if child_style.table.caption_bottom {
                        let top = caption_bottom;
                        caption_bottom += height;
                        top
                    } else {
                        let top = caption_top;
                        caption_top += height;
                        top
                    };
                    self.place(
                        record,
                        margins.left,
                        top + margins.top,
                        margins,
                        Some(used_width),
                        None,
                    )?
                }
                Display::TableColumn | Display::TableColumnGroup => {
                    let span = self.declared_columns(child, None)?;
                    let record = self.column_record(
                        child,
                        depth,
                        grid,
                        column_cursor,
                        span,
                        (rows_top, rows_bottom),
                    )?;
                    column_cursor += span;
                    record
                }
                Display::TableRowGroup | Display::TableHeaderGroup | Display::TableFooterGroup => {
                    match (grid.groups..grid.groups + grid.group_count)
                        .find(|&group| self.ws.table_groups[group].node == child)
                    {
                        Some(group) => self.group_record(
                            group,
                            depth,
                            grid,
                            (row_left, row_width),
                            (inner_width, spacing_x),
                            specified_height(&style),
                        )?,
                        None => NONE,
                    }
                }
                Display::TableRow => match (grid.rows..grid.rows + row_count)
                    .find(|&row| self.ws.table_rows[row].node == child)
                {
                    Some(row) => {
                        let record =
                            self.row_record(row, depth, grid, row_width, (inner_width, spacing_x))?;
                        let y = self.ws.table_rows[row].y;
                        self.place(
                            record,
                            row_left,
                            y,
                            Edges::default(),
                            Some(inner_width),
                            None,
                        )?
                    }
                    None => NONE,
                },
                // A cell directly in the table, in an anonymous row: at its column and its row.
                Display::TableCell => match (grid.groups..grid.groups + grid.group_count)
                    .map(|group| self.ws.table_groups[group])
                    .filter(|group| group.node == NONE)
                    .find_map(|group| {
                        let first = group.first_row as usize;
                        self.loose_cell(first..first + group.row_count as usize, index)
                    }) {
                    Some(cell) => {
                        let (record, x) =
                            self.laid_cell(cell, depth, grid, (inner_width, spacing_x))?;
                        let y = self.ws.table_rows[self.ws.table_cells[cell].row as usize].y;
                        self.place(record, x, y, Edges::default(), Some(inner_width), None)?
                    }
                    None => NONE,
                },
                _ => NONE,
            };
            self.ws.results[result_base + index] = placed;
        }
        // The table's baseline is its first row's.
        if row_count > 0 {
            let first = self.ws.table_rows[grid.rows];
            if first.ascent > 0.0 || first.descent > 0.0 {
                first_baseline = Some(first.y + first.ascent);
            }
        }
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
            false,
        )?;
        self.finish(depth, child_base, child_count, result_base)?;
        if self.contains_absolutes(node, &style) {
            self.resolve_escaping(
                node,
                depth,
                result_base,
                child_count,
                (used_width, used_height),
                (gutter_width, gutter_height),
                None,
            )?;
        }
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
        // A table's last baseline is its first too (Chromium's): its record's `last` stays `NONE`.
        self.ws.records[record as usize].baseline = first_baseline.unwrap_or(f64::NAN);
        self.ws.results.truncate(result_base);
        self.ws.children.truncate(child_base);
        self.end_grid(grid);
        Ok(record)
    }

    /// A cell's width: its columns' and the spacing between them.
    fn span_width(&self, grid: Grid, cell: Cell, spacing: f64) -> f64 {
        let first = grid.columns + cell.column as usize;
        let last = (first + cell.columns as usize).min(grid.columns + grid.column_count);
        let columns = &self.ws.table_columns[first.min(last)..last];
        let widths: f64 = columns.iter().map(|column| column.width).sum();
        // No spacing around a mergeable column.
        let open = columns.iter().filter(|column| !column.mergeable).count();
        widths + spacing * open.saturating_sub(1) as f64
    }

    /// Give `rows` `extra` more height, in proportion to their heights (evenly when they have none), dealt in 64ths as
    /// Chromium deals it.
    fn spread_rows(&mut self, rows: std::ops::Range<usize>, extra: f64) {
        let weights: i64 = self.ws.table_rows[rows.clone()]
            .iter()
            .map(|row| units(row.height))
            .fold(0i64, i64::saturating_add);
        let mut dealer = Dealer::new(extra, weights, rows.len());
        for row in &mut self.ws.table_rows[rows] {
            row.height += dealer.share(units(row.height));
        }
    }

    /// A caption laid out at the table's inner width.
    fn table_caption(&mut self, caption: u32, depth: usize, width: f64) -> Result<u32, PassError> {
        let margins = self.source.style(caption).margin.resolve(Some(width));
        self.compute(
            caption,
            depth + 1,
            Some(width),
            None,
            Some((width - margins.horizontal()).max(0.0)),
            None,
            None,
            None,
            false,
            false,
        )
    }

    /// A row's record, its cells placed in it at their columns, aligned in their rows.
    fn row_record(
        &mut self,
        row: usize,
        depth: usize,
        grid: Grid,
        row_width: f64,
        (inner_width, spacing_x): (f64, f64),
    ) -> Result<u32, PassError> {
        let entry = self.ws.table_rows[row];
        self.note_computed(entry.node);
        let (child_base, child_count) = self.push_children(entry.node)?;
        let base = self.ws.results.len();
        for _ in 0..child_count {
            push(&mut self.ws.results, NONE)?;
        }
        // The row starts at the first column.
        let row_left = self
            .ws
            .table_columns
            .get(grid.columns)
            .map_or(0.0, |column| column.x);
        for cell in entry.first_cell..entry.first_cell + entry.cell_count {
            let index = self.ws.table_cells[cell as usize].index;
            let (record, x) =
                self.laid_cell(cell as usize, depth, grid, (inner_width, spacing_x))?;
            let x = x - row_left;
            if index == ANONYMOUS {
                // An anonymous cell's children are the row's (from its run's first).
                let start = self.ws.table_cells[cell as usize].run as usize;
                self.spread_cell(record, (x, 0.0), base + start)?;
                continue;
            }
            let row_height = specified_height(&self.style(entry.node));
            let placed = self.place(
                record,
                x,
                0.0,
                Edges::default(),
                Some(inner_width),
                row_height,
            )?;
            self.ws.results[base + index as usize] = placed;
        }
        self.finish(depth + 1, child_base, child_count, base)?;
        // A positioned row is the containing block of the absolute boxes its cells hold (as Chromium).
        let style = self.style(entry.node);
        if self.contains_absolutes(entry.node, &style) {
            self.resolve_escaping(
                entry.node,
                depth,
                base,
                child_count,
                (row_width, entry.height),
                (0.0, 0.0),
                None,
            )?;
        }
        let record = self.new_box(
            entry.node,
            Size {
                width: row_width,
                height: entry.height,
            },
            Edges::default(),
            Edges::default(),
            base,
            child_count,
        )?;
        if entry.ascent > 0.0 || entry.descent > 0.0 {
            self.ws.records[record as usize].baseline = entry.ascent;
        }
        self.ws.results.truncate(base);
        self.ws.children.truncate(child_base);
        Ok(record)
    }

    /// The cell that is its parent's `index`-th child in an anonymous row among `rows` (a table's or a group's cells
    /// that no row holds), if any.
    fn loose_cell(&self, rows: std::ops::Range<usize>, index: usize) -> Option<usize> {
        self.ws.table_rows[rows]
            .iter()
            .filter(|row| row.node == NONE)
            .flat_map(|row| row.first_cell as usize..(row.first_cell + row.cell_count) as usize)
            .find(|&cell| self.ws.table_cells[cell].index == index as u32)
    }

    /// A cell of the row at `depth` laid out at its columns' width and its rows' height, its content aligned in them
    /// (its `vertical-align`): its record and its left in the table.
    fn laid_cell(
        &mut self,
        cell: usize,
        depth: usize,
        grid: Grid,
        (inner_width, spacing_x): (f64, f64),
    ) -> Result<(u32, f64), PassError> {
        let cell_entry = self.ws.table_cells[cell];
        let width = self.span_width(grid, cell_entry, spacing_x);
        // Its height: its rows' and the spacing between them.
        let last = (cell_entry.row + cell_entry.rows) as usize;
        let rows = &self.ws.table_rows[cell_entry.row as usize..last];
        let height = rows.last().map_or(0.0, |bottom| bottom.y + bottom.height) - rows[0].y;
        let record = self.compute(
            cell_entry.node,
            depth + 1,
            Some(inner_width),
            None,
            Some(width),
            Some(height),
            None,
            None,
            false,
            false,
        )?;
        // A cell is as wide as its columns, narrower than its padding and borders if they are (fixed layout; Edge 158:
        // a 100 wide column's empty cell with 60 px side padding is 100 wide, WPT CSS2 `fixed-table-layout-003a01`).
        if self.ws.records[record as usize].width > width + 1e-9 {
            self.ws.records[record as usize].width = width;
        }
        let offset = match cell_entry.align {
            CellAlign::Top => 0.0,
            CellAlign::Middle => super::unit_div(height - cell_entry.content, 2),
            CellAlign::Bottom => height - cell_entry.content,
            CellAlign::Baseline => {
                let first = &self.ws.table_rows[cell_entry.row as usize];
                if cell_entry.rows == 1 {
                    first.ascent - cell_entry.baseline
                } else {
                    0.0
                }
            }
        };
        let record = self.shifted(record, offset.max(0.0))?;
        let x = self.ws.table_columns[grid.columns + cell_entry.column as usize].x;
        Ok((record, x))
    }

    /// A row group's record, its rows placed in it, at its rows' place in the table.
    #[allow(clippy::too_many_arguments)]
    fn group_record(
        &mut self,
        group: usize,
        depth: usize,
        grid: Grid,
        (left, width): (f64, f64),
        (inner_width, spacing_x): (f64, f64),
        table_height: Option<f64>,
    ) -> Result<u32, PassError> {
        let entry = self.ws.table_groups[group];
        self.note_computed(entry.node);
        let rows = entry.first_row as usize..(entry.first_row + entry.row_count) as usize;
        let (top, bottom) = match (rows.clone().next(), rows.clone().last()) {
            (Some(first), Some(last)) => {
                let (first, last) = (self.ws.table_rows[first], self.ws.table_rows[last]);
                (first.y, last.y + last.height)
            }
            _ => (0.0, 0.0),
        };
        let (child_base, child_count) = self.push_children(entry.node)?;
        let base = self.ws.results.len();
        for _ in 0..child_count {
            push(&mut self.ws.results, NONE)?;
        }
        let mut row = rows.start;
        for index in 0..child_count {
            let child = self.ws.children[child_base + index];
            // A cell in an anonymous row of the group: at its column and its row.
            if let Some(cell) = self.loose_cell(rows.clone(), index) {
                let (record, x) =
                    self.laid_cell(cell, depth + 1, grid, (inner_width, spacing_x))?;
                let y = self.ws.table_rows[self.ws.table_cells[cell].row as usize].y - top;
                self.ws.results[base + index] = self.place(
                    record,
                    x - left,
                    y,
                    Edges::default(),
                    Some(inner_width),
                    None,
                )?;
                continue;
            }
            while row < rows.end && self.ws.table_rows[row].node == NONE {
                row += 1;
            }
            if row < rows.end && self.ws.table_rows[row].node == child {
                let record =
                    self.row_record(row, depth + 1, grid, width, (inner_width, spacing_x))?;
                let y = self.ws.table_rows[row].y - top;
                // A relative offset in percentages refers to the group's specified height (as Chromium).
                let group_height = specified_height(&self.style(entry.node));
                self.ws.results[base + index] = self.place(
                    record,
                    0.0,
                    y,
                    Edges::default(),
                    Some(inner_width),
                    group_height,
                )?;
                row += 1;
            }
        }
        self.finish(depth + 1, child_base, child_count, base)?;
        // So is a positioned row group.
        let style = self.style(entry.node);
        if self.contains_absolutes(entry.node, &style) {
            self.resolve_escaping(
                entry.node,
                depth,
                base,
                child_count,
                (width, (bottom - top).max(0.0)),
                (0.0, 0.0),
                None,
            )?;
        }
        let record = self.new_box(
            entry.node,
            Size {
                width,
                height: (bottom - top).max(0.0),
            },
            Edges::default(),
            Edges::default(),
            base,
            child_count,
        )?;
        self.ws.results.truncate(base);
        self.ws.children.truncate(child_base);
        self.place(
            record,
            left,
            top,
            Edges::default(),
            Some(inner_width),
            table_height,
        )
    }

    /// A column's or a column group's record: its columns' box, from the rows' top to their bottom.
    fn column_record(
        &mut self,
        child: u32,
        depth: usize,
        grid: Grid,
        first: usize,
        span: usize,
        (top, bottom): (f64, f64),
    ) -> Result<u32, PassError> {
        self.note_computed(child);
        // A column past the table's (one an automatic table dropped) is empty, where its parent starts: its column
        // group, or the table when the whole group is past it (Edge 158, WPT css-tables `col-definite-size-001` and
        // CSS2 `separated-border-model-006`: no geometry, as Blink gives none, `ColumnGeometriesBuilder`).
        let bounds = |pass: &Self, first: usize, span: usize| {
            let end = (first + span).min(grid.columns + grid.column_count);
            if first >= end {
                return None;
            }
            let left = pass.ws.table_columns[first].x;
            let last = &pass.ws.table_columns[end - 1];
            Some((left, last.x + last.width - left))
        };
        // A column box as wide as nothing is as high as nothing (Edge 158: columns 0 wide over no cell).
        let tall = |width: f64| if width > 0.0 { (bottom - top).max(0.0) } else { 0.0 };
        let own = bounds(self, first, span);
        let (left, width) = own.unwrap_or((0.0, 0.0));
        let (child_base, child_count) = self.push_children(child)?;
        let base = self.ws.results.len();
        for _ in 0..child_count {
            push(&mut self.ws.results, NONE)?;
        }
        if self.source.style(child).display == Display::TableColumnGroup {
            let mut column = first;
            for index in 0..child_count {
                let inner = self.ws.children[child_base + index];
                let inner_style = self.source.style(inner);
                if inner_style.display != Display::TableColumn {
                    continue;
                }
                let inner_span = inner_style.table.column_span.max(1) as usize;
                let (inner_left, inner_width) = bounds(self, column, inner_span).unwrap_or((left, 0.0));
                self.note_computed(inner);
                let record = self.new_box(
                    inner,
                    Size {
                        width: inner_width,
                        height: tall(inner_width),
                    },
                    Edges::default(),
                    Edges::default(),
                    self.ws.results.len(),
                    0,
                )?;
                self.ws.results[base + index] =
                    self.place(record, inner_left - left, 0.0, Edges::default(), None, None)?;
                column += inner_span;
            }
        }
        self.finish(depth + 1, child_base, child_count, base)?;
        let record = self.new_box(
            child,
            Size {
                width,
                height: tall(width),
            },
            Edges::default(),
            Edges::default(),
            base,
            child_count,
        )?;
        self.ws.results.truncate(base);
        self.ws.children.truncate(child_base);
        let top = if own.is_some() { top } else { 0.0 };
        self.place(record, left, top, Edges::default(), None, None)
    }
}

/// A table's `border-spacing` as Blink keeps it: whole pixels, the fraction dropped (`css_properties.json5`
/// @158.0.8127.100, BSD: `HorizontalBorderSpacing` and `VerticalBorderSpacing` are `short`, converted by
/// `ConvertComputedLength<short>`; Edge 158, WPT CSS2 `border-spacing-036`: `1cm` spaces cells 37 px apart).
fn whole_spacing(spacing: f64) -> f64 {
    spacing.trunc().clamp(0.0, f64::from(i16::MAX))
}

/// The spacing a table's columns take from its width: one before each column that is not mergeable and one after the
/// last (Blink's `ComputeUndistributableTableSpace`, `table_layout_algorithm.cc` @158.0.8127.100, BSD; Edge 158: a
/// table of one cell spanning three columns, spacing 10 px around 100 px, is 120 wide); none without columns.
fn spacing_of(columns: &[Column], spacing: f64) -> f64 {
    if columns.is_empty() {
        return 0.0;
    }
    let open = columns.iter().filter(|column| !column.mergeable).count();
    spacing * (open.max(1) + 1) as f64
}

/// `target` over `columns`, into their `width`s, as Blink's `DistributeInlineSizeToComputedInlineSizeAuto`
/// (`table_layout_utils.cc` @158.0.8127.100, BSD; CSS Tables 3 §3.9.3) deals it: four guesses (every column at its
/// minimum; percentage columns at their percentage of the target; fixed columns at their widths too; auto columns at
/// their maximums too), the target between two of them going to the columns that grow from one to the next, in
/// proportion to how much they grow; past every maximum, the rest goes to the auto columns in proportion to their
/// maximums, else to the fixed ones (when the target is `constrained`: a table's width, a spanning cell's minimum or
/// its own width), else to the percentage ones in proportion to their percentages. Mergeable columns get nothing.
/// Shares are dealt in 64ths as Chromium deals them, the last column of a kind taking what is left (Edge 158: WPT
/// CSS2 `tables/table-anonymous-objects-155`). One pass over the columns for each step.
fn distribute(columns: &mut [Column], target: f64, constrained: bool) {
    let percent = |column: &Column| !column.mergeable && !column.percent.is_nan();
    let fixed = |column: &Column| !column.mergeable && column.percent.is_nan() && !column.fixed.is_nan();
    let auto = |column: &Column| !column.mergeable && column.percent.is_nan() && column.fixed.is_nan();
    let percent_target = |column: &Column, target: f64| {
        f64::max(column.min, crate::flex::style::layout_unit(column.percent * target / 100.0))
    };
    let (mut min_sum, mut percent_sum, mut fixed_sum, mut max_sum) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
    let (mut percents, mut fixeds, mut autos) = (0usize, 0usize, 0usize);
    for column in columns.iter().filter(|column| !column.mergeable) {
        let widest = column.widest();
        min_sum += column.min;
        if percent(column) {
            let size = percent_target(column, target);
            percents += 1;
            percent_sum += size;
            fixed_sum += size;
            max_sum += size;
        } else if fixed(column) {
            fixeds += 1;
            percent_sum += column.min;
            fixed_sum += widest;
            max_sum += widest;
        } else {
            autos += 1;
            percent_sum += column.min;
            fixed_sum += column.min;
            max_sum += widest;
        }
    }
    // Never under the minimums.
    let target = target.max(min_sum);
    // Each column's width at a guess: 0 the minimums, 1 with the percentages, 2 with the fixed widths, 3 the maximums.
    let at = |column: &Column, guess: u8| {
        if column.mergeable {
            0.0
        } else if percent(column) {
            if guess >= 1 { percent_target(column, target) } else { column.min }
        } else if fixed(column) {
            if guess >= 2 { column.widest() } else { column.min }
        } else if guess >= 3 {
            column.widest()
        } else {
            column.min
        }
    };
    // From the guess `low` (its sum `low_sum`) toward the next: the columns `grows` picks share what is left.
    let grow = |columns: &mut [Column], low: u8, low_sum: f64, grows: &dyn Fn(&Column) -> bool| {
        let mut count = 0;
        let mut weights = 0i64;
        for column in columns.iter().filter(|column| grows(column)) {
            count += 1;
            weights = weights.saturating_add(units(at(column, low + 1)).saturating_sub(units(at(column, low))));
        }
        let mut dealer = Dealer::new(target - low_sum, weights, count);
        for column in columns.iter_mut() {
            column.width = at(column, low);
            if grows(column) {
                let weight = units(at(column, low + 1)).saturating_sub(units(column.width));
                column.width += dealer.share(weight);
            }
        }
    };
    if target <= min_sum {
        for column in columns.iter_mut() {
            column.width = at(column, 0);
        }
    } else if target <= percent_sum {
        grow(columns, 0, min_sum, &percent);
    } else if target <= fixed_sum {
        grow(columns, 1, percent_sum, &fixed);
    } else if target <= max_sum {
        grow(columns, 2, fixed_sum, &auto);
    } else {
        let excess = target - max_sum;
        let kind: Option<&dyn Fn(&Column) -> bool> = if autos > 0 {
            Some(&auto)
        } else if fixeds > 0 && constrained {
            Some(&fixed)
        } else {
            None
        };
        if let Some(kind) = kind {
            let weights: i64 = columns
                .iter()
                .filter(|column| kind(column))
                .map(|column| units(column.widest()))
                .fold(0i64, i64::saturating_add);
            let count = if autos > 0 { autos } else { fixeds };
            let mut dealer = Dealer::new(excess, weights, count);
            for column in columns.iter_mut() {
                column.width = at(column, 3);
                if kind(column) {
                    column.width += dealer.share(units(column.width));
                }
            }
        } else {
            // Percentage columns alone grow, by their percentages; the others get nothing here (a spanning cell's
            // maximum does not widen fixed columns unless it has a width).
            let total: f64 = columns.iter().filter(|column| percent(column)).map(|column| column.percent).sum();
            let mut left = excess;
            let mut given = 0usize;
            for column in columns.iter_mut() {
                if !percent(column) {
                    column.width = 0.0;
                    continue;
                }
                given += 1;
                let share = if given == percents {
                    left
                } else if total > 0.0 {
                    crate::flex::style::layout_unit(excess * column.percent / total)
                } else {
                    crate::flex::style::layout_unit(excess / percents as f64)
                };
                left -= share;
                column.width = at(column, 3) + share;
            }
        }
    }
}

/// A spanning cell's part in its columns' widths, as Blink's `DistributeColspanCellToColumnsAuto`
/// (`table_layout_utils.cc` @158.0.8127.100, BSD): the percentage it has more than its columns goes to those without
/// one, in proportion to their maximums (evenly when they have none); then its minimum and its maximum, less the
/// spacing between its columns, are each dealt over them as a table's width is (`distribute`), and a column keeps
/// the larger of what it had and what it is dealt. Edge 158: over a 30 px column, one around 20 px and one of 20%, a
/// cell around 300 px makes them 30, 210 and 60 wide.
fn span_columns(columns: &mut [Column], cell: &Cell, spacing: f64) {
    let open = columns.iter().filter(|column| !column.mergeable).count();
    let inside = spacing * open.saturating_sub(1) as f64;
    if !cell.percent.is_nan() {
        let (mut have, mut others, mut others_max) = (0.0f64, 0usize, 0.0f64);
        for column in columns.iter().filter(|column| !column.mergeable) {
            if column.percent.is_nan() {
                others += 1;
                others_max += column.max;
            } else {
                have += column.percent;
            }
        }
        let surplus = cell.percent - have;
        if surplus > 0.0 && others > 0 {
            for column in columns.iter_mut().filter(|column| !column.mergeable && column.percent.is_nan()) {
                column.percent = if others_max > 0.0 {
                    surplus * column.max / others_max
                } else {
                    surplus / others as f64
                };
            }
        }
    }
    distribute(columns, (cell.min - inside).max(0.0), true);
    for column in columns.iter_mut() {
        column.min = column.min.max(column.width);
    }
    distribute(columns, (cell.max - inside).max(0.0), !cell.fixed.is_nan());
    for column in columns.iter_mut() {
        column.max = column.max.max(column.min).max(column.width);
    }
}

/// The widest Blink's `ComputeGridInlineMinMax` (`table_layout_utils.cc` @158.0.8127.100, BSD) lets an automatic
/// table's columns be: their max-content widths' sum `max`, and what their percentages ask (CSS Tables 3 leaves them
/// to the UA): a column of max-content width X at Y% needs a table of X / Y%; the non-percentage columns' max-content
/// widths M need M / (100% - T%), T% all the percentages (at most 100%; a table of 10^6 when they are 100% and M is not
/// 0). Edge 158, WPT css-tables `calc-percent-plus-0px-auto`: a cell of 50% beside one of 100 px makes a table of 200
/// plus its spacing.
fn percent_max(columns: &[Column], max: f64) -> f64 {
    const MOST: f64 = 1_000_000.0;
    let (mut estimate, mut others, mut sum) = (0.0f64, 0.0f64, 0.0f64);
    for column in columns {
        let widest = column.widest();
        if column.percent > 0.0 {
            if widest > 0.0 {
                estimate = estimate.max(100.0 / column.percent * widest);
            }
            sum += column.percent;
        } else {
            others += widest;
        }
    }
    let sum = sum.min(100.0);
    if sum <= 0.0 {
        return max;
    }
    let from_others = if others == 0.0 {
        0.0
    } else if sum >= 100.0 {
        MOST
    } else {
        100.0 / (100.0 - sum) * others
    };
    max.max(from_others).max(estimate).min(MOST.max(max))
}

/// A width as a table column or cell takes it (Blink's `InlineSizesFromStyle`, `table_layout_algorithm_types.cc`
/// @158.0.8127.100, BSD): a `calc()` of a percentage and 0 px is that percentage ("crbug.com/1154376 … %+0px case"),
/// any other `calc()` is `auto` (Edge 158, WPT css-tables `calc-percent-plus-0px-auto`, `auto-layout-calc-width-001`).
fn table_width(length: Length) -> Length {
    match length {
        Length::Calc { px, percent, .. } if px == 0.0 => Length::Percent(f64::from(percent)),
        Length::Calc { .. } => Length::Auto,
        other => other,
    }
}

/// A table part's specified height, in points (what its parts' relative offsets in percentages refer to, as
/// Chromium), when it has one.
fn specified_height(style: &Style) -> Option<f64> {
    match style.height {
        Length::Points(height) => Some(crate::flex::style::layout_unit(height)),
        _ => None,
    }
}

/// A length in 64ths of a pixel, Chromium's layout unit, saturated at `i64`'s ends; the sums of them saturate too
/// (the verification of e7b8b37, R2: a table 1e18 px wide of cells 2e17 wide overflowed them, a panic in a debug
/// build).
fn units(value: f64) -> i64 {
    (value * 64.0).round() as i64
}

/// Room dealt among `count` tracks in 64ths as Chromium's LayoutUnit arithmetic deals it: each its share by its weight
/// truncated (`LayoutUnit::MulDiv`), or an even share when no track weighs anything, the last what is left (Edge 158:
/// 187 among three empty columns or rows is 62.328125, 62.328125 and 62.34375; WPT CSS2 `tables/border-conflict-element-*`).
struct Dealer {
    room: i64,
    weights: i64,
    count: usize,
    dealt: i64,
    given: usize,
}

impl Dealer {
    fn new(room: f64, weights: i64, count: usize) -> Dealer {
        Dealer {
            room: units(room),
            weights,
            count,
            dealt: 0,
            given: 0,
        }
    }

    /// The next track's share, in pixels.
    fn share(&mut self, weight: i64) -> f64 {
        self.given += 1;
        let share = if self.given >= self.count {
            self.room.saturating_sub(self.dealt)
        } else if self.weights > 0 {
            (i128::from(self.room) * i128::from(weight) / i128::from(self.weights)) as i64
        } else {
            self.room / self.count as i64
        };
        self.dealt = self.dealt.saturating_add(share);
        share as f64 / 64.0
    }
}
