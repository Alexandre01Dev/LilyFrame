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
    /// Without rows beside groups that have some: where it is, and its height in 64ths.
    empty: (f64, i64),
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
    /// What the distribution of heights knows of it.
    sizing: RowSizing,
}

/// A row in the distribution of heights (as Blink's `TableTypes::Row`, table_layout_algorithm_types.h
/// @158.0.8127.100).
#[derive(Clone, Copy, Debug)]
pub(super) struct RowSizing {
    /// A baseline-aligned cell that holds something starts in it: the row has its cells' baseline.
    aligned: bool,
    /// Its table has a height of its own (any but `auto`).
    table_height: bool,
    /// Without one: the least border and padding below its cells' content (infinite without a cell).
    below: f64,
    /// It, or a cell that spans no other row, has a height (a length or a percentage).
    constrained: bool,
    /// A cell that spans rows starts in it.
    spans: bool,
    /// The percentage it or its cells ask for (NaN without), its group's rows no more than 100 together.
    percent: f64,
    /// What it is in the distribution under way ([`DEFICIT`] and the like).
    class: u8,
    /// Its group's height in 64ths once the table's height has been dealt to it, on the group's first row; -1 for
    /// a group that keeps its rows' height.
    group: i64,
    /// It or its group is `visibility: collapse` (Blink's `TableTypes::Row::is_collapsed`): 0 high once the heights
    /// are dealt, with no spacing.
    collapsed: bool,
}

impl RowSizing {
    const NONE: RowSizing = RowSizing {
        collapsed: false,
        aligned: false,
        table_height: false,
        below: f64::INFINITY,
        constrained: false,
        spans: false,
        percent: f64::NAN,
        class: 0,
        group: -1,
    };
}

impl Row {
    /// Its baseline from its top: its baseline-aligned cells'; without one, the bottom of its cells' content, the
    /// lowest (CSS Tables 3 §3.10.4; Blink's `RowBaselineTabulator::ComputeBaseline`, table_layout_utils.cc
    /// @158.0.8127.100); the top of a row without cells.
    fn baseline(&self) -> f64 {
        if self.sizing.aligned {
            self.ascent
        } else if self.sizing.below.is_finite() {
            (self.height - self.sizing.below).max(0.0)
        } else {
            0.0
        }
    }
}

/// A row in one distribution: below its percentage of the height, a later row of a spanning cell's where another
/// spanning cell starts, without height, with a height of its own.
const DEFICIT: u8 = 1;
const ORIGIN: u8 = 2;
const EMPTY: u8 = 4;
const CONSTRAINED: u8 = 8;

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
    /// Its layout at its columns' width, its rows measured with it.
    measured: u32,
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
    /// Its column element (or group) is `visibility: collapse` (Blink's `TableTypes::Column::is_collapsed`); `shrunk`
    /// once its cells were measured with its width and it was made 0 wide (`ComputeLocationsFromColumns`).
    collapse: bool,
    shrunk: bool,
}

impl Column {
    const EMPTY: Column = Column {
        collapse: false,
        shrunk: false,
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

    /// Takes what a column element (or group) declares: the element and group its borders collapse with, when it has
    /// none yet, whether it is `definite`, and its `width`, a length or a percentage, when it is the widest so far.
    fn declare(&mut self, (element, group): (u32, u32), width: Length, definite: bool) {
        if self.element == NONE && self.group == NONE {
            (self.element, self.group) = (element, group);
        }
        self.definite |= definite;
        match width {
            Length::Points(value) => {
                let value = crate::flex::style::layout_unit(value);
                self.fixed = max_of(self.fixed, value);
                self.declared = max_of(self.declared, value);
            }
            Length::Percent(value) => {
                self.percent = max_of(self.percent, value);
                self.declared_percent = max_of(self.declared_percent, value);
            }
            _ => {}
        }
    }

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

/// A box of a collapsing table and its border, in the table's frame: its first row and column in the grid and its
/// spans, as Blink's `TableBorders::MergeBorders` takes them.
#[derive(Clone, Copy, Debug)]
struct BorderSource {
    row: usize,
    column: usize,
    rows: usize,
    columns: usize,
    border: Edges,
    /// Its `border-style: hidden` sides (`TableStyle::hidden_borders`).
    hidden: u8,
    /// A cell: one that spans keeps the edges inside it from every other box.
    cell: bool,
}

/// An edge a `hidden` side suppressed: no width, and no box's border takes it (CSS 2 §17.6.2.1).
const HIDDEN_EDGE: f64 = -1.0;

impl BorderSource {
    fn spans(&self) -> bool {
        self.cell && (self.rows > 1 || self.columns > 1)
    }

    /// The last row and column whose edges the box needs (`MergeBorders`: a box without a border needs none, one
    /// with a border at its start only needs its first; a spanning cell needs all of its own); `None` for none.
    fn fits(&self) -> Option<(usize, usize)> {
        if self.rows == 0 || self.columns == 0 {
            return None;
        }
        let (last_row, last_column) = (self.row + self.rows - 1, self.column + self.columns - 1);
        if self.spans() {
            return Some((last_row, last_column));
        }
        let Edges {
            left,
            top,
            right,
            bottom,
        } = self.border;
        let hidden = self.hidden;
        let (left, top, right, bottom) = (
            if hidden & 8 != 0 { 1.0 } else { left },
            if hidden & 1 != 0 { 1.0 } else { top },
            if hidden & 2 != 0 { 1.0 } else { right },
            if hidden & 4 != 0 { 1.0 } else { bottom },
        );
        let has = |width: f64| width > 0.0;
        if !(has(left) || has(top) || has(right) || has(bottom)) {
            return None;
        }
        Some((
            if has(left) || has(right) || has(bottom) {
                last_row
            } else {
                self.row
            },
            if has(right) || has(top) || has(bottom) {
                last_column
            } else {
                self.column
            },
        ))
    }

    /// Put the box's border on the edges around it, where it is wider than what they have (`MergeRowAxisBorder`,
    /// `MergeColumnAxisBorder`), a `hidden` side wherever it is (it wins every conflict: Blink's
    /// `IsSourceMoreSpecificThanEdge`); a spanning cell then keeps the edges inside it that have nothing
    /// (`MarkInnerBordersAsDoNotFill`). In a row of edges, a column's are the one before it, then the one above it.
    fn merge(&self, edges: &mut [u32], per_row: usize) {
        let mut raise = |index: usize, width: f64, hidden: bool| match edge(edges, index) {
            Some(have) if hidden && !have.is_nan() => set_edge(edges, index, HIDDEN_EDGE),
            Some(have) if width > 0.0 && have >= 0.0 && width > have => set_edge(edges, index, width),
            _ => {}
        };
        let hidden = |bit: u8| self.hidden & bit != 0;
        for column in self.column..self.column + self.columns {
            raise(per_row * self.row + column * 2 + 1, self.border.top, hidden(1));
            raise(per_row * (self.row + self.rows) + column * 2 + 1, self.border.bottom, hidden(4));
        }
        for row in self.row..self.row + self.rows {
            raise(per_row * row + self.column * 2, self.border.left, hidden(8));
            raise(per_row * row + (self.column + self.columns) * 2, self.border.right, hidden(2));
        }
        if self.spans() {
            self.keep_inner_edges(edges, per_row);
        }
    }

    /// A spanning cell keeps the edges inside it that have nothing (`MarkInnerBordersAsDoNotFill`): they are NaN.
    fn keep_inner_edges(&self, edges: &mut [u32], per_row: usize) {
        let mut keep = |index: usize| {
            if edge(edges, index) == Some(0.0) {
                set_edge(edges, index, f64::NAN);
            }
        };
        for row in self.row..self.row + self.rows {
            for column in self.column + 1..self.column + self.columns {
                keep(per_row * row + column * 2);
            }
            if row > self.row {
                for column in self.column..self.column + self.columns {
                    keep(per_row * row + column * 2 + 1);
                }
            }
        }
    }
}

/// The width of the edge at `index` of a collapsing table's edges (two words each); `None` past their end. NaN is an
/// edge inside a spanning cell, `HIDDEN_EDGE` one a `hidden` side suppressed.
fn edge(edges: &[u32], index: usize) -> Option<f64> {
    let words = edges.get(index.checked_mul(2)?..)?.get(..2)?;
    Some(f64::from_bits(u64::from(words[0]) | u64::from(words[1]) << 32))
}

fn set_edge(edges: &mut [u32], index: usize, width: f64) {
    let bits = width.to_bits();
    edges[index * 2] = bits as u32;
    edges[index * 2 + 1] = (bits >> 32) as u32;
}

/// The widest edges around the box at `(row, column)` that spans `(rows, columns)` in a collapsing table's edges, as
/// Blink reads them (`TableBorders::GetCellBorders`): an index past a row's end is the next row's, one past the last
/// row no edge; no edge at all for a box in a column the edges do not reach.
fn cell_edges(
    edges: &[u32],
    per_row: usize,
    (row, column): (usize, usize),
    (rows, columns): (usize, usize),
) -> Edges {
    let mut around = Edges::default();
    if per_row == 0 || column * 2 >= per_row || row >= edges.len() / 2 / per_row {
        return around;
    }
    let width = |index: usize| match edge(edges, index) {
        Some(width) if width > 0.0 => width,
        _ => 0.0,
    };
    let first = row * per_row + column * 2;
    for index in 0..rows {
        let start = first + index * per_row;
        around.left = around.left.max(width(start));
        if start >= edges.len() / 2 {
            break;
        }
        around.right = around.right.max(width(start + columns * 2));
    }
    for index in 0..columns {
        let above = column * 2 + 1 + index * 2;
        if above >= per_row {
            break;
        }
        let start = row * per_row + above;
        around.top = around.top.max(width(start));
        around.bottom = around.bottom.max(width(start + rows * per_row));
    }
    around
}

impl<S: LayoutSource> Pass<'_, '_, '_, S> {
    /// Collect `node`'s grid and size its columns' min- and max-content widths.
    fn table_grid(&mut self, node: u32, depth: usize) -> Result<Grid, PassError> {
        let style = self.style(node);
        // Collapsed borders have no spacing.
        let spacing = if style.table.collapse {
            0.0
        } else {
            used_spacing(style.table.spacing_x)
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
                                empty: (f64::NAN, 0),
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
                    let margins = self.style(child).margin.resolve(None);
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
                    empty: (f64::NAN, 0),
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
            let table = (style.border, style.table.hidden_borders);
            grid.collapsed = Some(self.collapse_borders(&grid, table, style.table.fixed)?);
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
            let measured = if self.orthogonal(node) {
                // A cell in the other writing mode: its block size, laid out in the inline size it gets (its own,
                // else the fallback room), is its min- and max-content width alike (CSS Writing Modes 3 §7.3; Chromium
                // 158 `BlockNode::ComputeMinMaxSizes` lays an orthogonal root out; Edge 158, WPT css-writing-modes
                // `line-box-direction-vlr-016`: a `vertical-lr` cell 7em high around seven lines is 420 wide).
                self.intrinsic(node, depth + 1, true, true, None, None)
                    .map(|size| ((size - extra).max(0.0), (size - extra).max(0.0)))
            } else {
                self.intrinsic_content(node, depth + 1, true, true, None, None, None)
                    .and_then(|min| {
                        Ok((
                            min,
                            self.intrinsic_content(node, depth + 1, true, false, None, None, None)?,
                        ))
                    })
            };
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
            // A spanning cell holds open its first column that does not collapse, its first if all do (Blink's
            // `EnsureDistributableColumnExists`), not to be hidden in a collapsed column it would merge into; a span
            // the cell's own measuring walks anyway.
            let first = grid.columns + entry.column as usize;
            let open = if entry.columns > 1 && self.ws.table_columns[first].collapse {
                let last = (first + entry.columns as usize).min(grid.columns + grid.column_count);
                (first..last).find(|&column| !self.ws.table_columns[column].collapse).unwrap_or(first)
            } else {
                first
            };
            self.ws.table_columns[open].mergeable = false;
            let column = &mut self.ws.table_columns[first];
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
        // In the fixed layout what the cells hold and their `min-width` make no column wider: only the widths given to
        // its columns count (Blink's `ComputeGridInlineMinMax`; Chromium 152: `width: 100%` around 30 px makes a
        // `min-content` block 0 wide, 66 with a cell `width: 50px; padding: 0 8px`).
        if fixed_by_width(&style) {
            grid.min = columns.iter().filter(|column| !column.fixed.is_nan()).map(|column| column.max).sum::<f64>() + spacing_total;
        }
        grid.max = grid.max.max(grid.min);
        grid.max_percent = percent_max(columns, grid.max - spacing_total).max(grid.min - spacing_total) + spacing_total;
        grid.captions = captions_min;
        Ok(grid)
    }

    /// Collapse the grid's borders (CSS 2.1 §17.6.2.1) as Blink does (`TableBorders::ComputeTableBorders`,
    /// third_party/blink/renderer/core/layout/table/table_borders.cc @158.0.8127.100): every box of the table (cells,
    /// rows, row groups, columns, column groups, the table) puts its border on the edges of the grid around it, each
    /// edge keeps the widest, a cell is laid out with half of the edges around it (a variant of it) and the table with
    /// half of the widest edges around the grid; returns the table's border. Borders are read in the table's frame
    /// (its inline start is the right in `rtl`).
    ///
    /// Blink keeps the edges in rows of `2 * (columns + 1)`, only as many as the boxes that have a border need
    /// (`EnsureCellColumnFits`, `EnsureCellRowFits`), and reads an edge past its row's end in the next row
    /// (`GetCellBorders`): the edges are kept and read the same way here, so that a table whose only border is its
    /// first column's has that border after its second column too (Edge 158, WPT CSS2 `column-border-001`).
    ///
    /// Of the border styles only `hidden` reaches the core (document ABI 50): a side without a width that wins every
    /// conflict, leaving its edge without one (CSS 2 §17.6.2.1; Blink's `IsSourceMoreSpecificThanEdge`, Edge 158, WPT
    /// CSS2 `border-conflict-w-002`: a cell's hidden border 10 wide leaves the edges around it 0 wide).
    fn collapse_borders(&mut self, grid: &Grid, table: (Edges, u8), fixed: bool) -> Result<Edges, PassError> {
        let rows = grid.row_count;
        let columns = self.border_columns(grid, fixed);
        // How many edges a row has and how many rows of edges there are: what the boxes with a border need.
        let (mut per_row, mut edge_rows) = (0usize, 0usize);
        self.collapse_sources(grid, table, columns, &mut |source: BorderSource| {
            if let Some((last_row, last_column)) = source.fits() {
                per_row = per_row.max((last_column + 2) * 2);
                edge_rows = edge_rows.max(last_row + 2);
            }
        });
        // Each edge's width, an `f64` in two words; NaN for an edge inside a spanning cell, which nothing fills.
        let base = self.ws.table_slots.len();
        for _ in 0..per_row * edge_rows * 2 {
            push(&mut self.ws.table_slots, 0)?;
        }
        let mut slots = std::mem::take(&mut self.ws.table_slots);
        self.collapse_sources(grid, table, columns, &mut |source: BorderSource| {
            if source.fits().is_some() {
                source.merge(&mut slots[base..], per_row);
            }
        });
        self.ws.table_slots = slots;
        for cell in grid.cells..grid.cells + grid.cell_count {
            let entry = self.ws.table_cells[cell];
            let (row, column) = (entry.row as usize - grid.rows, entry.column as usize);
            let row_span = (entry.rows.max(1) as usize).min(rows.saturating_sub(row));
            let column_span = (entry.columns.max(1) as usize).min(columns.saturating_sub(column));
            let edges = cell_edges(
                &self.ws.table_slots[base..],
                per_row,
                (row, column),
                (row_span, column_span),
            );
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
        // The table's border: half the widest edges around its grid (`UpdateTableBorder`); none without an edge.
        let outer = cell_edges(&self.ws.table_slots[base..], per_row, (0, 0), (rows, columns));
        self.ws.table_slots.truncate(base);
        Ok(Edges {
            left: outer.left / 2.0,
            top: outer.top / 2.0,
            right: outer.right / 2.0,
            bottom: outer.bottom / 2.0,
        })
    }

    /// `collapse_sources`' columns, then column groups: each column a column element spans is a box of its own
    /// (`ColBordersMarker`), each run of columns of one group one box.
    fn column_sources(&self, grid: &Grid, columns: usize, visit: &mut dyn FnMut(BorderSource)) {
        let rows = grid.row_count;
        let part = |column: usize, columns: usize, (border, hidden): (Edges, u8)| BorderSource {
            row: 0,
            column,
            rows,
            columns,
            border,
            hidden,
            cell: false,
        };
        for column in 0..columns {
            visit(part(column, 1, self.part_border(self.declared_column(grid, column).0)));
        }
        let mut first = 0usize;
        for column in 1..=columns {
            let group = self.declared_column(grid, first).1;
            if column == columns || self.declared_column(grid, column).1 != group {
                visit(part(first, column - first, self.part_border(group)));
                first = column;
            }
        }
    }

    /// A grid column's element and its group: a column group without columns stands for its columns.
    fn declared_column(&self, grid: &Grid, column: usize) -> (u32, u32) {
        let entry = self.ws.table_columns[grid.columns + column];
        if entry.element != NONE && self.source.style(entry.element).display == Display::TableColumnGroup {
            (NONE, entry.element)
        } else {
            (entry.element, entry.group)
        }
    }

    /// Blink's column count for borders: an automatic table counts a spanning cell's first column only
    /// (`ComputeMaxColumn`), then the declared columns up to the last that is not mergeable.
    fn border_columns(&self, grid: &Grid, fixed: bool) -> usize {
        let mut columns = 0usize;
        for cell in &self.ws.table_cells[grid.cells..grid.cells + grid.cell_count] {
            let span = if fixed { cell.columns.max(1) as usize } else { 1 };
            columns = columns.max(cell.column as usize + span);
        }
        columns = columns.min(grid.column_count);
        for column in (columns..grid.column_count).rev() {
            if fixed || self.ws.table_columns[grid.columns + column].definite {
                return column + 1;
            }
        }
        columns
    }

    /// The boxes of a collapsing table whose borders collapse, in Blink's order: cells, rows, row groups, columns
    /// (each column a column element spans is a box of its own, `ColBordersMarker`), column groups, the table; with
    /// their borders in the table's frame. `columns` is the column count for borders.
    fn collapse_sources(
        &self,
        grid: &Grid,
        table: (Edges, u8),
        columns: usize,
        visit: &mut dyn FnMut(BorderSource),
    ) {
        let rows = grid.row_count;
        for entry in &self.ws.table_cells[grid.cells..grid.cells + grid.cell_count] {
            let (row, column) = (entry.row as usize - grid.rows, entry.column as usize);
            if row >= rows || column >= columns {
                continue;
            }
            let (border, hidden) = if entry.index == ANONYMOUS {
                (Edges::default(), 0)
            } else {
                let style = self.style(self.source_of(entry.node));
                (style.border, style.table.hidden_borders)
            };
            visit(BorderSource {
                row,
                column,
                rows: (entry.rows.max(1) as usize).min(rows - row),
                columns: (entry.columns.max(1) as usize).min(columns - column),
                border,
                hidden,
                cell: true,
            });
        }
        if columns == 0 || rows == 0 {
            return;
        }
        let part = |row: usize, column: usize, rows: usize, columns: usize, (border, hidden): (Edges, u8)| BorderSource {
            row,
            column,
            rows,
            columns,
            border,
            hidden,
            cell: false,
        };
        for row in 0..rows {
            let border = self.part_border(self.ws.table_rows[grid.rows + row].node);
            visit(part(row, 0, 1, columns, border));
        }
        for group in &self.ws.table_groups[grid.groups..grid.groups + grid.group_count] {
            if group.row_count > 0 {
                let first = group.first_row as usize - grid.rows;
                let border = self.part_border(group.node);
                visit(part(first, 0, group.row_count as usize, columns, border));
            }
        }
        self.column_sources(grid, columns, visit);
        visit(part(0, 0, rows, columns, table));
    }

    /// A table part's own border widths in the table's frame and its `hidden` sides (none for an anonymous one).
    fn part_border(&self, node: u32) -> (Edges, u8) {
        if node == NONE {
            (Edges::default(), 0)
        } else {
            let style = self.style(node);
            (style.border, style.table.hidden_borders)
        }
    }

    /// A cell laid out with `border` (its collapsed border) in place of its own and without a height of its own (the
    /// least its rows get; that of a cell in the other writing mode is how long its lines are, and stays): a variant, kept while its style stays the same; the cell itself when it needs neither.
    fn cell_variant(&mut self, node: u32, border: Option<Edges>) -> Result<u32, PassError> {
        let original = self.style(node);
        let style = Style {
            border: border.unwrap_or(original.border),
            height: if self.orthogonal(node) && matches!(original.height, Length::Points(_)) { original.height } else { Length::Auto },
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
            // An anonymous box is not positioned: no containing block of the absolute boxes it holds (Edge 158, WPT
            // CSS2 `tables-001`: an absolute box in a row of no cell is placed in the table that is positioned).
            position: Position::Static,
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
            position: Position::Static,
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
                measured: NONE,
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
                empty: (f64::NAN, 0),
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
                sizing: RowSizing::NONE,
            },
        )?;
        let (child_base, child_count) = self.push_children(row)?;
        let cells = (0..child_count).any(|index| {
            self.source.style(self.ws.children[child_base + index]).display == Display::TableCell
        });
        if cells {
            self.push_row_cells(row, entry, (child_base, child_count))?;
        } else if self.anonymous_content(child_base, child_count) {
            // A row of no cell holds its content in an anonymous cell (CSS 2.1 §17.2.1).
            self.push_anonymous_cell(row, entry, NO_RUN, 0)?;
        }
        self.ws.children.truncate(child_base);
        Ok(())
    }

    /// The cells of a row that has some (`row`, at `entry` in the workspace's rows; its children from `child_base`).
    /// Between its cells, each run of other children that holds something but white space and hidden boxes is in an
    /// anonymous cell of its own (CSS 2.1 §17.2.1, as Edge 158 lays out WPT CSS2 `table-anonymous-objects-087`:
    /// inline spans beside `display: table-cell` spans in a row).
    fn push_row_cells(
        &mut self,
        row: u32,
        entry: usize,
        (child_base, child_count): (usize, usize),
    ) -> Result<(), PassError> {
        let mut run: Option<(usize, bool)> = None;
        for index in 0..=child_count {
            let child = (index < child_count).then(|| self.ws.children[child_base + index]);
            let cell = child.is_some_and(|child| self.source.style(child).display == Display::TableCell);
            match child {
                Some(child) if !cell => {
                    let held = self.source.style(child).display != Display::None && !self.spaces_only(child);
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
        Ok(())
    }

    /// The cell `child`, its parent's `index`-th child, in the row at `row` (an index in the workspace's rows).
    fn push_cell(&mut self, child: u32, index: usize, row: usize) -> Result<(), PassError> {
        let style = self.source.style(child);
        let align = match style.vertical_align {
            // Any other value is the baseline (CSS 2.1 §17.5.3: `sub`, `super`, `text-top`, `text-bottom`, a length
            // and a percentage do not apply to cells, which are aligned at the baseline instead; as Blink:
            // `ComputeContentAlignmentForTableCell`, block_layout_algorithm_utils.cc @158.0.8127.100).
            VerticalAlign::Top => CellAlign::Top,
            VerticalAlign::Middle => CellAlign::Middle,
            VerticalAlign::Bottom => CellAlign::Bottom,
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
                measured: NONE,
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
                sizing: RowSizing::NONE,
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
                let mut count = self.group_columns(child, first)?;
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

    /// How many columns a column group's columns declare; with `first`, give those columns (from that index in the
    /// workspace) their widths.
    fn group_columns(&mut self, group: u32, first: Option<usize>) -> Result<usize, PassError> {
        let (child_base, child_count) = self.push_children(group)?;
        let mut count = 0usize;
        for index in 0..child_count {
            let column = self.ws.children[child_base + index];
            let column_style = self.source.style(column);
            if column_style.display != Display::TableColumn {
                continue;
            }
            let span = column_style.table.column_span.max(1) as usize;
            if let Some(first) = first {
                self.column_widths(column, first + count, span, Some(group));
            }
            count += span;
        }
        self.ws.children.truncate(child_base);
        Ok(count)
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
        let collapse = self.source.style(column).table.track_collapsed;
        // (Nothing when `first` is past the columns.)
        for entry in self.ws.table_columns.iter_mut().take(end).skip(first) {
            entry.declare((element, group), width, definite);
            entry.collapse |= collapse;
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
            } else if fixed_by_width(&self.style(node)) && self.style(node).width.has_percent() {
                WIDEST_TABLE
            } else if self.column_percentages(node) {
                grid.max_percent
            } else {
                grid.max
            };
            // `intrinsic` adds the style's border and padding; a collapsing table has its collapsed border instead.
            // Its captions are outside both: its border box is at least as wide as they are.
            let style = self.style(node);
            let style_extra = extra_of(&style, true, cb_width);
            // A table without columns is measured with its spacing on both sides, though it is laid out without (as
            // Blink: `ComputeUndistributableTableSpace` counts two spaces for no column and `ComputeMinMaxSizes` takes
            // them, `table_layout_algorithm.cc` @158.0.8127.100, BSD; Edge 158, WPT CSS2 `table-anonymous-objects-021`:
            // an empty `display: table` box with a spacing of 2 makes its cell's column 4 wide and is itself 0 wide).
            let value = if grid.column_count == 0 && grid.collapsed.is_none() {
                value + 2.0 * style.table.spacing_x
            } else {
                value
            };
            // (Under nothing where its collapsed border is less than the style's: that is still to be added.)
            return Ok(match grid.collapsed {
                Some(border) => (value + border.horizontal()).max(grid.captions) - style_extra,
                None => value.max(grid.captions - style_extra).max(0.0),
            });
        }
        let style = self.style(node);
        let record = self.compute(
            node, depth, cb_width, cb_height, None, None, cb_width, None, false, false,
        )?;
        let extra = extra_of(&style, false, cb_width) + scroll_gutter_block(&style);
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

    /// A collapsing table's border alone, across: it has no padding (CSS 2.1 §17.6.2; Chromium 152, WPT CSS2
    /// `collapsing-border-model-013`: a float around an empty one 100 wide with a padding of 100 is 100 wide).
    pub(super) fn collapsing_table_edges(&mut self, node: u32, depth: usize, extra: f64) -> Result<f64, PassError> {
        let grid = self.table_grid(node, depth)?;
        self.end_grid(grid);
        Ok(grid.collapsed.map_or(extra, |border| border.horizontal()))
    }

    /// A collapsing table's own width as a border box: its `width` with its collapsed border and no padding (CSS 2.1
    /// §17.6.2), where `size` is that width with its style's border and padding (Edge 158, WPT CSS2
    /// `collapsing-border-model-013`: a float fits a table `width: 100px; padding: 100px` at 100).
    pub(super) fn collapsing_table_width(
        &mut self,
        node: u32,
        depth: usize,
        size: f64,
        basis: Option<f64>,
    ) -> Result<f64, PassError> {
        let grid = self.table_grid(node, depth)?;
        self.end_grid(grid);
        let style = self.style(node);
        Ok(match grid.collapsed {
            Some(border) => dimension(style.width, basis, border.horizontal(), &style).unwrap_or(size),
            None => size,
        })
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

    /// Whether a laid out box has a child in the flow: one that is not absolutely positioned.
    fn holds_in_flow(&self, record: u32) -> bool {
        let laid = self.ws.records[record as usize];
        (0..laid.child_count as usize).any(|index| {
            let child = self.ws.record_children[laid.children as usize + index];
            let node = self.ws.records[child as usize].node;
            !matches!(self.style(node).position, Position::Absolute | Position::Fixed)
        })
    }

    /// `record` with all its children moved by `dx` and `dy`, the absolute ones too: a new record.
    pub(super) fn shifted_whole(&mut self, record: u32, dx: f64, dy: f64) -> Result<u32, PassError> {
        let laid = self.ws.records[record as usize];
        let base = self.ws.results.len();
        for index in 0..laid.child_count as usize {
            let mut moved = self.ws.records[self.ws.record_children[laid.children as usize + index] as usize];
            moved.x += dx;
            moved.y += dy;
            let moved = self.push_record(moved)?;
            push(&mut self.ws.results, moved)?;
        }
        let shifted = self.with_children(BoxRecord { baseline: laid.baseline + dy, ..laid }, base, laid.child_count as usize)?;
        if dy != 0.0 && laid.last != NONE {
            let last = self.ws.last_baseline(&laid).map(|last| last + dy);
            self.set_last_baseline(shifted, last)?;
        }
        self.ws.results.truncate(base);
        Ok(shifted)
    }

    /// `record` with its children moved down by `dy` (a cell's content aligned in its row): a new record. The absolute
    /// boxes a block inset places in the cell stay (Chromium 152: `top: 0` in a relative cell with `vertical-align:
    /// middle` is at the cell's top; WPT css-position `position-absolute-dynamic-static-position-table-cell`).
    fn shifted(&mut self, record: u32, dy: f64) -> Result<u32, PassError> {
        if dy == 0.0 {
            return Ok(record);
        }
        let laid = self.ws.records[record as usize];
        let base = self.ws.results.len();
        let holds = self.in_own_frame(laid.node) && self.contains_absolutes(laid.node, &self.style(laid.node));
        for index in 0..laid.child_count as usize {
            let mut child = self.ws.record_children[laid.children as usize + index];
            if holds {
                if self.inset_in_block(child) {
                    push(&mut self.ws.results, child)?;
                    continue;
                }
                child = self.insets_kept(child, dy, 0)?.unwrap_or(child);
            }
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
        if self.columns_depth > 0 {
            self.copy_lines(laid.children, self.ws.records[shifted as usize].children, dy);
            push(&mut self.ws.top_cells, (shifted, record))?;
        }
        Ok(shifted)
    }

    /// A cell just laid out placed at `x` and `y` in its row, its group or its table; inside columns, with its record for
    /// when they cut it (`Workspace::top_cells`), its content as it was before `shifted` moved it.
    fn place_cell(&mut self, cell: u32, (x, y): (f64, f64), width: f64, height: Option<f64>) -> Result<u32, PassError> {
        let placed = self.place(cell, x, y, Edges::default(), Some(width), height)?;
        if let Some(&(moved, laid)) = self.ws.top_cells.last()
            && moved == cell
        {
            let (laid, own) = (self.ws.records[laid as usize], self.ws.records[placed as usize]);
            let top = self.push_record(BoxRecord { children: laid.children, child_count: laid.child_count, baseline: laid.baseline, last: laid.last, ..own })?;
            if let Some(noted) = self.ws.top_cells.last_mut() {
                *noted = (placed, top);
            }
        }
        Ok(placed)
    }

    /// Whether what `node` holds is placed along the axes of the frame being laid out.
    fn in_own_frame(&self, node: u32) -> bool {
        self.uniform || self.frame_of(node).mode == self.frame.mode
    }

    /// Whether the box of `record` is an absolute one its containing block placed by a block inset.
    fn inset_in_block(&self, record: u32) -> bool {
        let laid = &self.ws.records[record as usize];
        laid.flags & super::PENDING == 0 && {
            let style = self.style(laid.node);
            style.position == Position::Absolute && !(style.inset.top.is_auto() && style.inset.bottom.is_auto())
        }
    }

    /// The box of `record`, in the flow of a cell whose content moves down by `dy`, with the absolute boxes below it
    /// that the cell placed by a block inset kept where they were (`shifted`): a new record, none when it has none.
    fn insets_kept(&mut self, record: u32, dy: f64, depth: usize) -> Result<Option<u32>, PassError> {
        let laid = self.ws.records[record as usize];
        if depth > crate::flex::MAX_FLEX_DEPTH
            || laid.child_count == 0
            || !self.in_own_frame(laid.node)
            || self.contains_absolutes(laid.node, &self.style(laid.node))
        {
            return Ok(None);
        }
        let base = self.ws.results.len();
        let mut changed = false;
        for index in 0..laid.child_count as usize {
            let child = self.ws.record_children[laid.children as usize + index];
            let kept = if self.inset_in_block(child) {
                let mut kept = self.ws.records[child as usize];
                kept.y -= dy;
                Some(self.push_record(kept)?)
            } else {
                self.insets_kept(child, dy, depth + 1)?
            };
            changed |= kept.is_some();
            push(&mut self.ws.results, kept.unwrap_or(child))?;
        }
        let kept = if changed { Some(self.with_children(laid, base, laid.child_count as usize)?) } else { None };
        self.ws.results.truncate(base);
        Ok(kept)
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
            (used_spacing(style.table.spacing_x), used_spacing(style.table.spacing_y))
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
        // A collapsing table has no padding and its border is the collapsed one (CSS 2.1 §17.6.2): its own width and
        // height, worked out with its style's border and padding, are worked out again with those (Edge 158, WPT CSS2
        // `collapsing-border-model-011`: `width: 100px; padding: 100px` is 100 wide; one a limit or the parent changed
        // is kept).
        let (width, height) = if grid.collapsed.is_some() {
            let own = |given: Option<f64>, length: Length, basis: Option<f64>, old: f64, new: f64| match given {
                Some(size) if dimension(length, basis, old, &style) == Some(size) => {
                    dimension(length, basis, new, &style)
                }
                _ => given,
            };
            (
                own(width, style.width, cb_width, sizes.extra_width, extra_width),
                if given_height {
                    height
                } else {
                    own(height, style.height, cb_height, sizes.extra_height, extra_height)
                },
            )
        } else {
            (width, height)
        };
        // Its width: its own, never narrower than its columns' minimum; else as wide as its content, within the
        // line it is in (fit-content).
        let outer_min = (grid.min + extra_width + gutter_width).max(grid.captions);
        // The fixed layout needs the table's width; without one, the table is laid out as auto.
        let fixed_layout = style.table.fixed && width.is_some();
        let mut used_width = match width {
            Some(width) if fixed_layout => width.max(grid.captions),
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
                // Its height's limits through its ratio first, as any box's (`ratio_sizes`; Edge 159, WPT css-sizing
                // `aspect-ratio/table-element-intrinsic-contribution-001`).
                let fit = match (style.aspect_ratio, height) {
                    (Some(ratio), None) => super::transferred_limits(&style, true, ratio, cb_height, extra_height, extra_width).clamp(fit),
                    _ => fit,
                };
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
        // A collapsed column (`visibility: collapse`) is placed so too, as Blink's `shrink_collapsed` does: its cells
        // are measured with its width, then it is made 0 wide (`shrunk`, below) and the table is as wide as the
        // columns that are left, at least its captions' minimum (`ComputeTableInlineSize`, `table_layout_algorithm.cc`
        // @158.0.8127.100; Edge 158, WPT CSS2 `column-visibility-001`: three columns of 66.6, the middle one
        // collapsed, make a table 133.2 wide whose middle cells are 0 wide).
        let mut collapsed_columns = false;
        for column in grid.columns..grid.columns + column_count {
            let column = &mut self.ws.table_columns[column];
            if column.mergeable {
                column.width = 0.0;
                column.x = x;
                continue;
            }
            if column.collapse {
                collapsed_columns = true;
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
        let mut grid_width = if column_count > 0 {
            x + spacing_x - content_left
        } else {
            0.0
        };
        // A table its container lays out at a fixed width (an absolutely positioned one, a flex or a grid item) keeps
        // it, its rows as wide, the columns shrunk at its start (Blink's `IsFixedInlineSize` case of the same; Edge
        // 158, WPT css-tables `tentative/col-collapse-table-size`).
        if collapsed_columns {
            if style.position.out_of_flow() || self.flex_or_grid_item(node) {
                grid_width = grid_width.max(inner_width);
            } else {
                used_width = (grid_width + extra_width + gutter_width).max(grid.captions);
            }
        }
        // Captions above the grid, outside the table's border (in CSS, the table's wrapper box), as wide as the
        // table's border box.
        let (child_base, child_count) = self.push_children(node)?;
        let mut top_captions = 0.0;
        for index in 0..child_count {
            let child = self.ws.children[child_base + index];
            let child_style = self.source.style(child);
            if child_style.display == Display::TableCaption && !child_style.table.caption_bottom {
                let (record, margins) = self.table_caption(child, depth, used_width)?;
                top_captions += self.ws.records[record as usize].height + margins.vertical();
            }
        }
        // Rows: as tall as their own height and their cells laid out at their columns' width.
        for row in grid.rows..grid.rows + grid.row_count {
            let row_node = self.ws.table_rows[row].node;
            self.ws.table_rows[row].sizing.table_height = !style.height.is_auto();
            // An anonymous row has no height of its own.
            if row_node == NONE {
                self.ws.table_rows[row].height = 0.0;
                continue;
            }
            let row_style = self.style(row_node);
            let own = dimension(row_style.height, None, 0.0, &row_style);
            let entry = &mut self.ws.table_rows[row];
            entry.height = own.unwrap_or(0.0);
            if let Length::Percent(percent) = row_style.height {
                entry.sizing.percent = percent;
            }
            entry.sizing.constrained = own.is_some() || !entry.sizing.percent.is_nan();
            entry.sizing.collapsed = row_style.table.track_collapsed;
        }
        // A row collapses with its group (Blink's `ComputeRows`, `table_layout_utils.cc` @158.0.8127.100: the section's
        // `visibility: collapse` or the row's), an anonymous one too.
        for group in grid.groups..grid.groups + grid.group_count {
            let Group { node, first_row, row_count, .. } = self.ws.table_groups[group];
            if node != NONE && self.style(node).table.track_collapsed {
                for row in &mut self.ws.table_rows[first_row as usize..(first_row + row_count) as usize] {
                    row.sizing.collapsed = true;
                }
            }
        }
        for cell in grid.cells..grid.cells + grid.cell_count {
            let entry = self.ws.table_cells[cell];
            let width = self.span_width(grid, entry, spacing_x);
            let outer = self.restricts(entry)?;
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
            self.restricted = outer;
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
                self.style(self.source_of(entry.node)).height
            };
            let extra = cell_style.border.vertical() + cell_padding.vertical();
            let own = if cell_style.margin_trim & margin_trim::WHOLE_HEIGHT != 0 {
                own_height.resolve(None).unwrap_or(0.0)
            } else {
                dimension(own_height, None, extra, &cell_style).unwrap_or(0.0)
            };
            // A cell that holds no box takes no part in its row's baseline (as Blink:
            // `RowBaselineTabulator::ProcessCell`, `table_layout_utils.cc` @158.0.8127.100, BSD; Edge 158, WPT CSS2
            // `empty-cells-applies-to-014`: an empty cell 26 high beside a line of text makes a row 26 high, not 35).
            let aligned = entry.align == CellAlign::Baseline && self.cell_boxes(entry.node)?.0;
            let entry = &mut self.ws.table_cells[cell];
            entry.height = laid.height.max(own);
            entry.content = laid.height;
            entry.baseline = baseline;
            entry.measured = record;
            // A row's baseline is the lowest of its baseline-aligned cells that hold something (an empty cell has
            // none), a cell that spans rows included; below it, the row is as deep as the content of the cells that
            // end in it, a cell's own height being a floor of the row's height only (as Blink:
            // `RowBaselineTabulator::ProcessCell` and `ComputeMinimumRowBlockSize`, table_layout_utils.cc
            // @158.0.8127.100; Edge 158, WPT CSS2 `table-valign-001`: a cell 100 high beside a taller glyph keeps
            // its row 100 high).
            let (height, rows) = (entry.height, entry.rows);
            let row = &mut self.ws.table_rows[entry.row as usize];
            if aligned {
                row.ascent = row.ascent.max(baseline);
                if rows == 1 {
                    row.descent = row.descent.max(laid.height - baseline);
                }
                row.sizing.aligned = true;
            }
            if !row.sizing.aligned {
                row.sizing.below = row.sizing.below.min(cell_padding.bottom + cell_style.border.bottom);
            }
            // A cell that spans no other row gives its row its height, a length or a percentage (the largest of
            // its cells' percentages and its own).
            if rows == 1 {
                row.height = row.height.max(height);
                match own_height {
                    Length::Points(_) => row.sizing.constrained = true,
                    Length::Percent(percent) => {
                        row.sizing.constrained = true;
                        row.sizing.percent = max_of(row.sizing.percent, percent).max(0.0);
                    }
                    _ => {}
                }
            } else {
                row.sizing.spans = true;
            }
        }
        for row in grid.rows..grid.rows + grid.row_count {
            let row = &mut self.ws.table_rows[row];
            row.height = row.height.max(row.ascent + row.descent);
        }
        // Each group: its rows' percentages are no more than 100 together; its spanning cells give their rows what
        // they need more; its own height is a minimum for its rows, which share the rest (as Blink:
        // `ComputeSectionMinimumRowBlockSizes`, table_layout_utils.cc @158.0.8127.100; Edge 158, WPT CSS2
        // `height-applies-to-001`: a 1in high row group makes its one row 96 high).
        for group in grid.groups..grid.groups + grid.group_count {
            let Group {
                node,
                first_row,
                row_count,
                ..
            } = self.ws.table_groups[group];
            let rows = first_row as usize..(first_row + row_count) as usize;
            let mut percents = 0.0f64;
            for row in &mut self.ws.table_rows[rows.clone()] {
                if !row.sizing.percent.is_nan() {
                    row.sizing.percent = row.sizing.percent.min(100.0 - percents).max(0.0);
                    percents += row.sizing.percent;
                }
            }
            for row in rows.clone() {
                let Row {
                    first_cell,
                    cell_count,
                    ..
                } = self.ws.table_rows[row];
                for cell in first_cell as usize..(first_cell + cell_count) as usize {
                    let entry = self.ws.table_cells[cell];
                    if entry.rows > 1 {
                        let spanned = row..(row + entry.rows as usize).min(rows.end);
                        self.distribute_rows(spanned, entry.height, spacing_y, true, None);
                    }
                }
            }
            if node == NONE || row_count == 0 {
                continue;
            }
            let group_style = self.style(node);
            if let Some(own) = dimension(group_style.height, None, 0.0, &group_style) {
                self.distribute_rows(rows, own, spacing_y, false, Some(own));
            }
        }
        let row_count = grid.row_count;
        let rows_height: f64 = self.ws.table_rows[grid.rows..grid.rows + row_count]
            .iter()
            .map(|row| row.height)
            .sum();
        // (No spacing in a table without a column: Edge 159, WPT css-tables `tentative/tbody-height-redistribution`.)
        let spacing_rows = if row_count > 0 && column_count > 0 {
            spacing_y * (row_count + 1) as f64
        } else {
            0.0
        };
        let mut bottom_captions = 0.0;
        for index in 0..child_count {
            let child = self.ws.children[child_base + index];
            let child_style = self.source.style(child);
            if child_style.display == Display::TableCaption && child_style.table.caption_bottom {
                let (record, margins) = self.table_caption(child, depth, used_width)?;
                bottom_captions += self.ws.records[record as usize].height + margins.vertical();
            }
        }
        // The table's own height (its border box's, and its limits) is its grid's, without the captions.
        // In a table without rows, a row group is as high as its own height, with no spacing around it (as Blink:
        // `ComputeSectionMinimumRowBlockSizes`, `table_layout_utils.cc` @158.0.8127.100, BSD; Edge 158, WPT CSS2
        // `empty-cells-applies-to-008`: a `display: table-row-group` box 1em high and nothing else is a table 16 high).
        let mut empty_groups = 0.0;
        if row_count == 0 {
            for group in grid.groups..grid.groups + grid.group_count {
                empty_groups += self.empty_group_height(self.ws.table_groups[group].node);
            }
        } else {
            // Beside groups with rows it counts too, with no spacing of its own (Edge 159, probed: a `tbody` 20 high without
            // rows after a row of 15, 10 apart, makes 55).
            for group in grid.groups..grid.groups + grid.group_count {
                let entry = self.ws.table_groups[group];
                if entry.row_count == 0 {
                    let own = self.empty_group_height(entry.node);
                    self.ws.table_groups[group].empty.1 = units(own);
                    empty_groups += own;
                }
            }
        }
        let content = rows_height + spacing_rows + empty_groups;
        // A table taller than its content gives its row groups the rest, and they their rows (`distribute_groups`).
        // A height is a minimum: the grid box is never shorter than its content (CSS 2.1 §17.5.3). One the parent
        // gave (a flex item's, stretched or flexed) is the wrapper's: the grid box has it less the captions.
        let box_height = match height {
            Some(height) => {
                let height = if given_height {
                    height - top_captions - bottom_captions
                } else {
                    height
                };
                let inner = height - extra_height - gutter_height;
                if inner > content && row_count > 0 {
                    self.distribute_groups(grid, inner, spacing_y);
                }
                height.max(content + extra_height + gutter_height)
            }
            None => {
                // A minimum height above the content gives the rows the rest too (as Chromium); a maximum never
                // makes the grid box shorter than its content.
                let natural = content + extra_height + gutter_height;
                let clamped =
                    clamp_dimension(natural, &style, false, cb_height, extra_height).max(natural);
                if clamped > natural && row_count > 0 {
                    self.distribute_groups(grid, clamped - extra_height - gutter_height, spacing_y);
                }
                clamped
            }
        };
        // Collapsed rows are 0 high once the heights are dealt, take no spacing in their row group (which keeps its own
        // before it, all its rows collapsed or not: Chromium 152, two groups of a row each under `visibility: collapse`
        // with a spacing of 3 make a table 9 high), and the grid box is shorter by them
        // and their spacing (as Blink: `ComputeRows`, `table_layout_algorithm.cc` @158.0.8127.100, and the sections'
        // `is_first_non_collapsed_row`; Edge 158, WPT CSS2 `row-visibility-001`: two rows of 100, the first collapsed,
        // make a table 100 high whose second row is at its top).
        let mut box_height = box_height;
        let (mut removed, mut hidden, mut gaps, mut shown) = (0.0, false, 0usize, 0.0);
        for group in grid.groups..grid.groups + grid.group_count {
            let Group { first_row, row_count, .. } = self.ws.table_groups[group];
            let mut visible = 0usize;
            for row in &mut self.ws.table_rows[first_row as usize..(first_row + row_count) as usize] {
                if row.sizing.collapsed {
                    removed += row.height;
                    row.height = 0.0;
                    hidden = true;
                } else {
                    visible += 1;
                    shown += row.height;
                }
            }
            if row_count > 0 {
                let kept = visible.max(1);
                removed += spacing_y * (row_count as usize - kept) as f64;
                gaps += kept;
            }
        }
        if hidden {
            let content = shown + spacing_y * (gaps + 1) as f64;
            box_height = (box_height - removed).max(content + extra_height + gutter_height);
        }
        // The collapsed columns, their cells measured, are 0 wide where they were placed.
        if collapsed_columns {
            for column in &mut self.ws.table_columns[grid.columns..grid.columns + column_count] {
                if column.collapse && !column.mergeable {
                    (column.width, column.shrunk) = (0.0, true);
                }
            }
        }
        let used_height = top_captions + box_height + bottom_captions;
        let grid_top = top_captions + border.top + padding.top;
        // A grid without columns places its rows without spacing, across the table's content box; their heights were
        // dealt with it (as Blink: `TableLayoutAlgorithm::Layout`, `table_layout_algorithm.cc` @158.0.8127.100, BSD,
        // generates the fragment of an empty grid with no border spacing; Edge 158, WPT css-tables
        // `tentative/table-rows-with-zero-columns`).
        let no_columns = column_count == 0;
        let (place_x, place_y) = if no_columns { (0.0, 0.0) } else { (spacing_x, spacing_y) };
        // The spacing goes before each group but the first and, in it, before each row that does not collapse but its
        // first; a collapsed row is where the next one would be without it (Blink's `TableSectionLayoutAlgorithm::Layout`, `table_section_layout_algorithm.cc`
        // @158.0.8127.100; Edge 158, WPT CSS2 `row-visibility-003`: a collapsed last row at its previous row's bottom).
        let mut y = grid_top;
        let mut group_before = false;
        for group in grid.groups..grid.groups + grid.group_count {
            let Group { first_row, row_count, empty, .. } = self.ws.table_groups[group];
            if row_count == 0 {
                self.ws.table_groups[group].empty.0 = y;
                y += crate::flex::of_units(empty.1 as f64);
                continue;
            }
            y += place_y;
            group_before = true;
            let mut placed = false;
            for row in &mut self.ws.table_rows[first_row as usize..(first_row + row_count) as usize] {
                if row.sizing.collapsed {
                    row.y = y;
                    continue;
                }
                if placed {
                    y += place_y;
                }
                row.y = y;
                y += row.height;
                placed = true;
            }
        }
        let rows_bottom = if group_before { y } else { grid_top };
        // The records: captions, columns, row groups and rows in the table's child order.
        let result_base = self.ws.results.len();
        for _ in 0..child_count {
            push(&mut self.ws.results, NONE)?;
        }
        let row_left = content_left + place_x;
        let row_width = if no_columns {
            inner_width
        } else {
            (grid_width - 2.0 * spacing_x).max(0.0)
        };
        let rows_top = if row_count > 0 {
            grid_top + place_y
        } else {
            grid_top
        };
        let mut empty_top = grid_top;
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
        // That cell's children, and its place, for its lines (`Pass::copy_lines`).
        let mut lines_of = None;
        if anonymous {
            let cell = self.ws.table_rows[grid.rows].first_cell as usize;
            let (record, x) = self.laid_cell(cell, depth, grid, (inner_width, spacing_x))?;
            let y = self.ws.table_rows[grid.rows].y;
            self.spread_cell(record, (x, y), result_base)?;
            lines_of = Some((self.ws.records[record as usize].children, y));
        }
        let parts = if anonymous { 0 } else { child_count };
        // Where the last group, row and cell of its children were found: the next one is after it.
        let (mut next_group, mut next_row) = (grid.groups, grid.rows);
        let (mut loose_group, mut loose) = (grid.groups, (0, 0));
        for index in 0..parts {
            let child = self.ws.children[child_base + index];
            let child_style = self.source.style(child);
            let placed = match child_style.display {
                Display::TableCaption => {
                    let (record, margins) = self.table_caption(child, depth, used_width)?;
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
                    let groups = grid.groups..grid.groups + grid.group_count;
                    match self.found_from(groups, next_group, |ws, group| ws.table_groups[group].node == child) {
                        Some(group) => {
                            next_group = group + 1;
                            let record = self.group_record(
                                group,
                                depth,
                                grid,
                                (row_left, row_width),
                                (inner_width, spacing_x),
                                specified_height(&style),
                            )?;
                            // In a table without rows, at its own height under the groups before it.
                            if row_count == 0 {
                                let own = self.empty_group_height(child);
                                let placed = &mut self.ws.records[record as usize];
                                placed.y += empty_top;
                                placed.height = own;
                                empty_top += own;
                            }
                            record
                        }
                        None => NONE,
                    }
                }
                Display::TableRow => match self.found_from(grid.rows..grid.rows + row_count, next_row, |ws, row| ws.table_rows[row].node == child) {
                    Some(row) => {
                        next_row = row + 1;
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
                Display::TableCell => match self.loose_cell_of_table(grid, (&mut loose_group, &mut loose), index) {
                    Some(cell) => {
                        let (record, x) =
                            self.laid_cell(cell, depth, grid, (inner_width, spacing_x))?;
                        let y = self.ws.table_rows[self.ws.table_cells[cell].row as usize].y;
                        self.place_cell(record, (x, y), inner_width, None)?
                    }
                    None => NONE,
                },
                _ => NONE,
            };
            self.ws.results[result_base + index] = placed;
        }
        // The table's baseline is its first row's: its cells' common baseline; without one, the content edge's bottom
        // of the cell that ends lowest; the top of a row without cells (as Blink:
        // `RowBaselineTabulator::ComputeBaseline`, `table_layout_utils.cc` @158.0.8127.100, BSD; Edge 158, WPT CSS2
        // `border-collapse-applies-to-007`: an inline table of two empty cells 100 high sits on its line's baseline).
        if row_count > 0 {
            let first = self.ws.table_rows[grid.rows];
            first_baseline = Some(first.y + first.baseline());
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
                Edges::default(),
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
        // Its last baseline is its last row's (Chromium 152, probed: a table of two rows 50 high with cells aligned to
        // their tops, a caption below or not, gives a flex row's `last baseline` the second row's bottom, as a block
        // or a grid holding it; WPT css-flexbox `alignment/flex-align-baseline-table-001`).
        self.ws.records[record as usize].baseline = first_baseline.unwrap_or(f64::NAN);
        if self.columns_depth > 0
            && let Some((cell, y)) = lines_of
        {
            self.copy_lines(cell, self.ws.records[record as usize].children, y);
        }
        let last = row_count.checked_sub(1).map(|last| {
            let row = self.ws.table_rows[grid.rows + last];
            row.y + row.baseline()
        });
        self.set_last_baseline(record, last.or(first_baseline))?;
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
        // Over a collapsed column, once shrunk: from its first column's left to its last's right, as Blink's
        // `SetupTableCellConstraintSpaceBuilder` (0 when all collapse; a spacing before the first column left when
        // the span starts in a collapsed one).
        if columns.iter().any(|column| column.shrunk) {
            let (left, right) = (columns[0].x, columns[columns.len() - 1]);
            return (right.x + right.width - left).max(0.0);
        }
        let widths: f64 = columns.iter().map(|column| column.width).sum();
        // No spacing around a mergeable column.
        let open = columns.iter().filter(|column| !column.mergeable).count();
        widths + spacing * open.saturating_sub(1) as f64
    }

    /// Make `rows` and the spacing between them `desired` high together when they are less, as Blink deals a spanning
    /// cell's height (`spanning`), a row group's own and the share of the table's height a group got
    /// (`DistributeExcessBlockSizeToRows`, table_layout_utils.cc @158.0.8127.100, read and written anew; CSS Tables 3
    /// §3.10.5 leaves it open): first the rows with a percentage of `percent_of` up to it; then, for a spanning cell,
    /// the later rows where another spanning cell starts, evenly; else the rows that have content and no height of
    /// their own, in proportion to their heights; else the empty rows evenly (a spanning cell's last one only, and
    /// only when all are empty), those without a height of their own if there are any; else all rows that have
    /// content, in proportion. Dealt in 64ths, each share truncated and the last row of those that grow given what
    /// is left. Three passes over the rows, no allocation.
    fn distribute_rows(
        &mut self,
        rows: std::ops::Range<usize>,
        desired: f64,
        spacing: f64,
        spanning: bool,
        percent_of: Option<f64>,
    ) {
        let count = rows.len();
        if count == 0 {
            return;
        }
        let deficit = |row: &Row| match percent_of {
            Some(base) if row.sizing.percent > 0.0 => {
                truncated(row.sizing.percent * base / 100.0).saturating_sub(units(row.height)).max(0)
            }
            _ => 0,
        };
        let (mut total, mut deficits, mut loose_height) = (0i64, 0i64, 0i64);
        let (mut origins, mut short, mut loose, mut empty, mut loose_empty, mut held) =
            (0usize, 0usize, 0usize, 0usize, 0usize, 0usize);
        for index in rows.clone() {
            let row = self.ws.table_rows[index];
            let height = units(row.height);
            total = total.saturating_add(height);
            let mut class = 0u8;
            if spanning && index != rows.start && row.sizing.spans {
                class |= ORIGIN;
                origins += 1;
            }
            let mut is_empty = height == 0;
            let missing = deficit(&row);
            if missing != 0 {
                class |= DEFICIT;
                short += 1;
                deficits = deficits.saturating_add(missing);
                is_empty = false;
            }
            // A percentage that resolves against nothing is no height of its own.
            let constrained =
                row.sizing.constrained && (row.sizing.percent.is_nan() || percent_of.is_some());
            if constrained {
                class |= CONSTRAINED;
            }
            if is_empty {
                class |= EMPTY;
                empty += 1;
                if !constrained {
                    loose_empty += 1;
                }
            } else if constrained {
                held += 1;
            } else {
                loose += 1;
                loose_height = loose_height.saturating_add(height);
            }
            self.ws.table_rows[index].sizing.class = class;
        }
        let between = units(spacing).saturating_mul(count as i64 - 1);
        let mut room = units(desired).saturating_sub(between).saturating_sub(total);
        if room <= 0 {
            return;
        }
        if short > 0 {
            let give = deficits.min(room);
            let (mut left, mut last) = (give, rows.start);
            for index in rows.clone() {
                let row = &mut self.ws.table_rows[index];
                if row.sizing.class & DEFICIT == 0 {
                    continue;
                }
                let share = mul_div(give, deficit(row), deficits);
                row.height += crate::flex::of_units(share as f64);
                total = total.saturating_add(share);
                left -= share;
                last = index;
            }
            self.ws.table_rows[last].height += crate::flex::of_units(left as f64);
            room -= give;
            if room <= 0 {
                return;
            }
        }
        // Which rows grow, and whether by their heights (their sum) or evenly.
        let (grow, clear, weights, among): (u8, u8, Option<i64>, usize) = if origins > 0 {
            (ORIGIN, 0, None, origins)
        } else if loose > 0 {
            (0, EMPTY | CONSTRAINED, Some(loose_height), loose)
        } else if empty > 0 && spanning && empty == count {
            // All of it to the last row.
            self.ws.table_rows[rows.end - 1].height += crate::flex::of_units(room as f64);
            return;
        } else if empty > 0 && !spanning && empty + held == count {
            if loose_empty > 0 {
                (EMPTY, CONSTRAINED, None, loose_empty)
            } else {
                (EMPTY, 0, None, empty)
            }
        } else if empty < count {
            (0, EMPTY, Some(total), count - empty)
        } else {
            return;
        };
        let (mut left, mut last) = (room, None);
        for index in rows {
            let row = &mut self.ws.table_rows[index];
            if row.sizing.class & grow != grow || row.sizing.class & clear != 0 {
                continue;
            }
            let share = match weights {
                Some(weights) if weights > 0 => mul_div(room, units(row.height), weights),
                _ => room / among as i64,
            };
            row.height += crate::flex::of_units(share as f64);
            left -= share;
            last = Some(index);
        }
        if let Some(last) = last {
            self.ws.table_rows[last].height += crate::flex::of_units(left as f64);
        }
    }

    /// Whether a row group is a body for the distribution of the table's height (Blink's `TreatAsTBody`): any but
    /// the table's header (the first group, a header group) and its footer (the last, a footer group); its
    /// percentage height (NaN without) and whether it has a height of its own.
    fn group_kind(&self, grid: Grid, group: usize) -> (bool, f64, bool) {
        let node = self.ws.table_groups[group].node;
        if node == NONE {
            return (true, f64::NAN, false);
        }
        let style = self.style(node);
        let body = match style.display {
            Display::TableHeaderGroup => group != grid.groups,
            Display::TableFooterGroup => group + 1 != grid.groups + grid.group_count,
            _ => true,
        };
        match style.height {
            Length::Percent(percent) => (body, percent.max(0.0), true),
            Length::Points(_) => (body, f64::NAN, true),
            _ => (body, f64::NAN, false),
        }
    }

    /// A row group's height in 64ths: what the table's height gave it, else its rows' and the spacing between them.
    fn group_height(&self, group: usize, spacing: i64) -> i64 {
        let Group {
            first_row,
            row_count,
            empty,
            ..
        } = self.ws.table_groups[group];
        let rows = &self.ws.table_rows[first_row as usize..(first_row + row_count) as usize];
        match rows.first() {
            None => empty.1,
            Some(first) if first.sizing.group >= 0 => first.sizing.group,
            Some(_) => rows
                .iter()
                .map(|row| units(row.height))
                .fold(0i64, i64::saturating_add)
                .saturating_add(spacing.saturating_mul(i64::from(row_count) - 1)),
        }
    }

    /// Give the table's content height `height` to its row groups when their rows are less, and each group's share
    /// to its rows, as Blink does (`DistributeTableBlockSizeToSections`, table_layout_utils.cc @158.0.8127.100, read
    /// and written anew; CSS Tables 3 §3.10.5): the groups with a percentage height grow towards it, in proportion to
    /// what each lacks; what is left goes to the bodies if there is one (a header and a footer keep their height:
    /// WPT css-tables `height-distribution/extra-height-given-to-all-row-groups-004`), else to all groups, and among
    /// them to those without a height of their own, else to those with a length, else to those with a percentage,
    /// in proportion to their heights (evenly when they have none). A group without rows takes its share, as high as that. Linear in the groups and rows, no allocation.
    fn distribute_groups(&mut self, grid: Grid, height: f64, spacing: f64) {
        let groups = grid.groups..grid.groups + grid.group_count;
        let gap = units(spacing);
        // (A spacing beside each, those without rows too: Edge 159, probed.)
        let room = units(height).saturating_sub(gap.saturating_mul(grid.group_count as i64 + 1)).max(0);
        let wanted = |percent: f64, size: i64| size.max(truncated(percent * crate::flex::of_units(room as f64) / 100.0));
        // The groups by kind: without a height, with a length, with a percentage; then the bodies among each.
        let kind = |body: bool, percent: f64, constrained: bool| {
            let kind = if !percent.is_nan() {
                2
            } else if constrained {
                1
            } else {
                0
            };
            (kind, body.then_some(kind + 3))
        };
        let (mut counts, mut sizes) = ([0usize; 6], [0i64; 6]);
        let (mut least, mut guess) = (0i64, 0i64);
        for group in groups.clone() {
            let (body, percent, constrained) = self.group_kind(grid, group);
            let size = self.group_height(group, gap);
            least = least.saturating_add(size);
            guess = guess.saturating_add(if percent.is_nan() { size } else { wanted(percent, size) });
            let (all, bodies) = kind(body, percent, constrained);
            for slot in [Some(all), bodies].into_iter().flatten() {
                counts[slot] += 1;
                // The groups with a percentage weigh what they are once grown.
                if all != 2 {
                    sizes[slot] = sizes[slot].saturating_add(size);
                }
            }
        }
        if room <= least {
            return;
        }
        let set = |pass: &mut Self, group: usize, size: i64| {
            let entry = pass.ws.table_groups[group];
            if entry.row_count > 0 {
                pass.ws.table_rows[entry.first_row as usize].sizing.group = size;
            } else {
                pass.ws.table_groups[group].empty.1 = size;
            }
        };
        if counts[2] > 0 && guess > least {
            let give = guess.min(room) - least;
            let lacking = guess - least;
            let (mut left, mut last) = (give, None);
            for group in groups.clone() {
                let (body, percent, _) = self.group_kind(grid, group);
                if percent.is_nan() {
                    continue;
                }
                let size = self.group_height(group, gap);
                let grown = size.saturating_add(mul_div(give, wanted(percent, size) - size, lacking));
                left -= grown - size;
                set(self, group, grown);
                sizes[2] = sizes[2].saturating_add(grown);
                if body {
                    sizes[5] = sizes[5].saturating_add(grown);
                }
                last = Some((group, body, grown));
            }
            if let Some((group, body, grown)) = last {
                set(self, group, grown.saturating_add(left));
                sizes[2] = sizes[2].saturating_add(left);
                if body {
                    sizes[5] = sizes[5].saturating_add(left);
                }
            }
            least = least.saturating_add(give);
        }
        let first = if counts[3] + counts[4] + counts[5] > 0 { 3 } else { 0 };
        let chosen = (first..first + 3).find(|&slot| counts[slot] > 0);
        let rest = room - least;
        if let (Some(chosen), true) = (chosen, rest > 0) {
            let (mut left, mut last) = (rest, None);
            for group in groups.clone() {
                let (body, percent, constrained) = self.group_kind(grid, group);
                let (all, bodies) = kind(body, percent, constrained);
                if all != chosen && bodies != Some(chosen) {
                    continue;
                }
                let size = self.group_height(group, gap);
                let share = if sizes[chosen] > 0 {
                    mul_div(rest, size, sizes[chosen])
                } else {
                    rest / counts[chosen] as i64
                };
                left -= share;
                set(self, group, size.saturating_add(share));
                last = Some((group, size.saturating_add(share)));
            }
            if let Some((group, grown)) = last {
                set(self, group, grown.saturating_add(left));
            }
        }
        for group in groups {
            let Group {
                first_row,
                row_count,
                ..
            } = self.ws.table_groups[group];
            let rows = first_row as usize..(first_row + row_count) as usize;
            let Some(grown) = self.ws.table_rows[rows.clone()]
                .first()
                .map(|row| row.sizing.group)
                .filter(|&grown| grown >= 0)
            else {
                continue;
            };
            let grown = crate::flex::of_units(grown as f64);
            self.distribute_rows(rows, grown, spacing, false, Some(grown));
        }
    }

    /// A caption laid out as a block in the table's border box, and its margins: as wide as it when it has no width of its
    /// own, its automatic margins sharing what it leaves (Chromium 152, probed: `width: 100px; margin: 0 auto` in the
    /// middle of a table of 230; WPT CSS2 `floats-wrap-bfc-006`).
    fn table_caption(&mut self, caption: u32, depth: usize, width: f64) -> Result<(u32, Edges), PassError> {
        // (In the table's writing mode: a caption `width: 20px` in a vertical table is 20 px thick, and as long as the table.)
        let style = self.style(caption);
        let margins = style.margin.resolve(Some(width));
        let room = (width - margins.horizontal()).max(0.0);
        let fills = style.width.is_auto() && (style.aspect_ratio.is_none() || style.height.is_auto());
        let record = self.compute(
            caption,
            depth + 1,
            Some(width),
            None,
            fills.then_some(room),
            None,
            (!fills).then_some(room),
            None,
            false,
            false,
        )?;
        let free = width - self.ws.records[record as usize].width - margins.horizontal();
        let auto = super::auto_count(&style.margin, true);
        if auto == 0 || free <= 0.0 {
            return Ok((record, margins));
        }
        Ok((record, super::auto_margins(margins, &style.margin, true, unit_div(free, auto))))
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
        // The children of its anonymous cell of all its content, for its lines (`Pass::copy_lines`).
        let mut loose = None;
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
                loose = (entry.cell_count == 1 && start == 0).then(|| self.ws.records[record as usize].children);
                continue;
            }
            let row_height = specified_height(&self.style(entry.node));
            let placed = self.place_cell(record, (x, 0.0), inner_width, row_height)?;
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
                Edges::default(),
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
        self.ws.records[record as usize].baseline = entry.baseline();
        if self.columns_depth > 0
            && let Some(cell) = loose
        {
            self.copy_lines(cell, self.ws.records[record as usize].children, 0.0);
        }
        self.ws.results.truncate(base);
        self.ws.children.truncate(child_base);
        Ok(record)
    }

    /// The height of a row group without rows: its own (a length), 0 without one or for no group (`NONE`).
    fn empty_group_height(&self, group: u32) -> f64 {
        if group == NONE {
            return 0.0;
        }
        let style = self.style(group);
        dimension(style.height, None, 0.0, &style).unwrap_or(0.0).max(0.0)
    }

    /// Whether the cell `cell` holds a box, and one in flow: a child that is shown and is no collapsible white space
    /// (Blink's `HasDescendantsForTablePart`, `physical_box_fragment.h` @158.0.8127.100, BSD), and one of those that is
    /// not absolutely positioned.
    fn cell_boxes(&mut self, cell: u32) -> Result<(bool, bool), PassError> {
        let (child_base, child_count) = self.push_children(cell)?;
        let (mut any, mut in_flow) = (false, false);
        for &child in &self.ws.children[child_base..child_base + child_count] {
            let style = self.own_style(child);
            if style.display == Display::None || (child & VARIANT == 0 && self.blank(child)) {
                continue;
            }
            any = true;
            if !style.position.out_of_flow() {
                in_flow = true;
                break;
            }
        }
        self.ws.children.truncate(child_base);
        Ok((any, in_flow))
    }

    /// The first of `range` that `is` holds of, from `from` on, then from its start: a table's rows and groups are in the
    /// order of its children, but its header and its footer, so that each child's is right after the last one's found. (All
    /// looked at again for each child, a table of 80,000 rows took 7 s.)
    fn found_from(&mut self, range: std::ops::Range<usize>, from: usize, is: impl Fn(&super::Workspace, usize) -> bool) -> Option<usize> {
        let from = from.clamp(range.start, range.end);
        let mut steps = 0;
        let found = (from..range.end).chain(range.start..from).find(|&at| {
            steps += 1;
            is(self.ws, at)
        });
        self.ws.table_steps += steps;
        found
    }

    /// The cell that is its parent's `index`-th child in an anonymous row of the rows from `at`'s to `end` (a group's cells
    /// that no row holds), if any; `at`, a row and the place of a cell in it, is moved past what is before that child, whose
    /// parent's are asked for in order.
    fn loose_cell(&mut self, at: &mut (usize, usize), end: usize, index: usize) -> Option<usize> {
        while at.0 < end {
            self.ws.table_steps += 1;
            let row = self.ws.table_rows[at.0];
            if row.node != NONE || at.1 >= row.cell_count as usize {
                *at = (at.0 + 1, 0);
                continue;
            }
            let cell = row.first_cell as usize + at.1;
            let place = self.ws.table_cells[cell].index;
            if place != ANONYMOUS && place as usize > index {
                return None;
            }
            at.1 += 1;
            if place as usize == index {
                return Some(cell);
            }
        }
        None
    }

    /// The same of a table's own cells, in the rows of its anonymous groups: `group` the one `at` is in.
    fn loose_cell_of_table(&mut self, grid: Grid, (group, at): (&mut usize, &mut (usize, usize)), index: usize) -> Option<usize> {
        while *group < grid.groups + grid.group_count {
            let Group { node, first_row, row_count, .. } = self.ws.table_groups[*group];
            let (first, end) = (first_row as usize, (first_row + row_count) as usize);
            if node == NONE {
                at.0 = at.0.max(first);
                if let Some(cell) = self.loose_cell(at, end, index) {
                    return Some(cell);
                }
                if at.0 < end {
                    return None;
                }
            }
            self.ws.table_steps += 1;
            (*group, *at) = (*group + 1, (0, 0));
        }
        None
    }

    /// A cell about to be laid out without a height its children's percentages could be of: a child that scrolls down it
    /// and has a percentage of its height asks nothing of its row when the cell has a height (a length) or its table any
    /// (CSS Tables 3, row layout; Blink's `TableCellChildLayoutMode::kMeasureRestricted`). A box at 100 % of a cell 100
    /// high, twice as much in it, made the row 200 high. The cell that was so before, to be put back after.
    fn restricts(&mut self, cell: Cell) -> Result<u32, PassError> {
        let outer = self.restricted;
        let own = cell.index != ANONYMOUS && matches!(self.style(self.source_of(cell.node)).height, Length::Points(_));
        if !own && !self.ws.table_rows[cell.row as usize].sizing.table_height {
            return Ok(outer);
        }
        let (child_base, child_count) = self.push_children(cell.node)?;
        let found = self.ws.children[child_base..child_base + child_count].iter().any(|&child| scrolled_percentage(&self.style(child)));
        self.ws.children.truncate(child_base);
        if found {
            self.restricted = cell.node;
        }
        Ok(outer)
    }

    /// The height such a child of the cell being laid out has: its padding and borders, and its least height. None for
    /// any other box.
    pub(super) fn restricted_height(&self, node: u32, cb_width: Option<f64>) -> Option<f64> {
        let style = self.style(node);
        if !scrolled_percentage(&style) || self.source.parent(self.source_of(node)) != Some(self.source_of(self.restricted)) {
            return None;
        }
        let extra = style.border.vertical() + style.padding.resolve(cb_width).vertical();
        Some(dimension(style.min_height, None, extra, &style).unwrap_or(0.0).max(extra))
    }

    /// What the percentage heights of a replaced box in a cell with a height of its own (a length) are of: that height's
    /// content box, within the cell's own limits, while the rows are measured and once they are sized, however tall they
    /// made the cell; any other box's are of the cell its rows sized (`laid_cell`). Edge 159, probed: a canvas of 200%
    /// in a cell 50 high beside one 150 high is 100 high, a block 300; WPT css-tables
    /// `percent-height-replaced-in-percent-cell-002` to `-004`.
    pub(super) fn cell_height_for(&self, node: u32) -> Option<f64> {
        let source = self.source_of(node);
        if !self.source.is_replaced(source) || !super::percent_of_height(&self.style(node)) {
            return None;
        }
        let mut parent = self.source.parent(source)?;
        while self.inline_box(parent) || self.own_style(parent).anonymous {
            parent = self.source.parent(parent)?;
        }
        if self.own_style(parent).display != Display::TableCell {
            return None;
        }
        let cell = self.style(parent);
        if !matches!(cell.height, Length::Points(_)) {
            return None;
        }
        let extra = extra_of(&cell, false, None);
        let height = dimension(cell.height, None, extra, &cell)?;
        // (Limits that say nothing of the cell itself: `clamp_dimension` leaves them out.)
        let limit = |length: Length| dimension(length, None, extra, &cell);
        Some((within(height, (limit(cell.min_height), limit(cell.max_height))) - extra).max(0.0))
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
        // Down to its last row that does not collapse; none from a collapsed row (Blink's `ComputeCellBlockSize`,
        // `table_layout_utils.cc` @158.0.8127.100).
        let height = if rows[0].sizing.collapsed {
            0.0
        } else if rows.last().is_some_and(|bottom| bottom.sizing.collapsed) {
            let bottom = rows.iter().rev().find(|row| !row.sizing.collapsed).unwrap_or(&rows[0]);
            bottom.y + bottom.height - rows[0].y
        } else {
            height
        };
        // Its children's percentage heights are of its height when it has one of its own (a length), or when its
        // rows made it taller than its content in a table that has a height (a percentage that resolves against
        // nothing too); else they are of nothing, as when it was measured (as Blink: `ComputeCellBlockSize`,
        // table_layout_utils.cc @158.0.8127.100; Edge 158, WPT css-tables `percent-height-table-cell-child`: a
        // block of 50% around a 100 high one in a cell 100 high stays 100 high).
        let own = cell_entry.index != ANONYMOUS
            && matches!(self.style(self.source_of(cell_entry.node)).height, Length::Points(_));
        let grown = units(height) > units(cell_entry.content) && rows[0].sizing.table_height;
        let collapsed = rows[0].sizing.collapsed;
        // Its percentages in the inline axis (its padding's) are of its row's width, the table's content width less
        // its first and last spacing, where its rows were sized with them of the whole (as Blink: the row's inline
        // size in table_row_layout_algorithm.cc, the grid's in `ComputeMinimumRowBlockSize`, @158.0.8127.100; Edge
        // 158, WPT css-tables `tentative/padding-percentage` and `tentative/element-sizing`: `padding: 30%` in a
        // table 120 wide with spacings of 10 makes the row 18 + 72 high and pads the cell by 30). Its content is
        // then aligned by the height and the baseline it has with those.
        let base = cell_percentage_base(inner_width, spacing_x);
        let mut cell_entry = cell_entry;
        if units(base) != units(inner_width) && percent_padding(&self.style(cell_entry.node)) {
            let outer = self.restricts(cell_entry)?;
            let measured = self.compute(
                cell_entry.node,
                depth + 1,
                Some(base),
                None,
                Some(width),
                None,
                None,
                None,
                false,
                false,
            )?;
            self.restricted = outer;
            let laid = self.ws.records[measured as usize];
            let style = self.style(cell_entry.node);
            let below = style.padding.resolve(Some(base)).bottom + style.border.bottom;
            cell_entry.content = laid.height;
            cell_entry.measured = NONE;
            cell_entry.baseline = laid.first_baseline().unwrap_or(laid.height - below);
        }
        let record = if !(own || grown || collapsed) && self.lies_the_same(cell_entry) {
            self.stretched_cell(cell_entry, depth, (base, width, height))?
        } else {
            let outer = if own || grown { self.restricted } else { self.restricts(cell_entry)? };
            let record = self.compute(
                cell_entry.node,
                depth + 1,
                Some(base),
                None,
                Some(width),
                Some(height),
                None,
                None,
                false,
                !(own || grown),
            )?;
            self.restricted = outer;
            record
        };
        // A cell is as wide as its columns, narrower than its padding and borders if they are (fixed layout; Edge 158:
        // a 100 wide column's empty cell with 60 px side padding is 100 wide, WPT CSS2 `fixed-table-layout-003a01`).
        if self.ws.records[record as usize].width > width + 1e-9 {
            self.ws.records[record as usize].width = width;
        }
        // A cell from a collapsed row is 0 high, its padding and borders too (Edge 158, WPT CSS2 `row-visibility-004`:
        // a cell with 1 px padding, 0 high).
        if self.ws.table_rows[cell_entry.row as usize].sizing.collapsed {
            self.ws.records[record as usize].height = 0.0;
        }
        // What it holds, percentages of its height included: they were of nothing when its rows were measured (Edge 159,
        // probed: `height: 100%` in a cell 100 high fills it, whatever its `vertical-align`; WPT css-tables
        // `tentative/td-box-sizing-003`).
        let content = match self.collapse_of(&self.ws.records[record as usize]).content {
            content if (own || grown) && content > 0.0 => content,
            _ => cell_entry.content,
        };
        let offset = match cell_entry.align {
            CellAlign::Top => 0.0,
            CellAlign::Middle => super::unit_div(height - content, 2),
            CellAlign::Bottom => height - content,
            // On its first row's baseline, a cell that spans rows too; a cell that holds nothing in the flow stays (an
            // absolute box's static position is not moved to the baseline: Blink's `FinalizeTableCellLayout`,
            // table_layout_utils.cc @158.0.8127.100; WPT css-tables `table-cell-baseline-static-position`).
            CellAlign::Baseline => {
                let first = self.ws.table_rows[cell_entry.row as usize];
                if first.sizing.aligned && self.holds_in_flow(record) {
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

    /// Whether what a cell holds is where it was when its rows were measured, whatever they made its height: nothing of it is a
    /// share of that height, or held by it.
    fn lies_the_same(&mut self, cell: Cell) -> bool {
        if cell.measured == NONE || self.columns_depth > 0 || self.clamp.is_some() || !(self.uniform || self.frame_of(cell.node) == self.frame) {
            return false;
        }
        let style = self.style(cell.node);
        style.overflow == Overflow::Visible
            && matches!(style.overflow_y, None | Some(Overflow::Visible))
            && style.aspect_ratio.is_none()
            && !self.contains_absolutes(cell.node, &style)
            && !self.holds_columns(cell.node, 0)
            && !self.reads_percent_height(cell.node)
    }

    /// Such a cell, as high as its rows: its layout of when they were measured, its height theirs. (Each was laid out again whole:
    /// half of what a table costs whose columns change.)
    fn stretched_cell(&mut self, cell: Cell, depth: usize, (base, width, height): (f64, f64, f64)) -> Result<u32, PassError> {
        let laid = self.ws.records[cell.measured as usize];
        let record = self.push_record(BoxRecord { height, ..laid })?;
        #[cfg(test)]
        {
            let again = self.compute(cell.node, depth + 1, Some(base), None, Some(width), Some(height), None, None, false, true)?;
            self.assert_laid_alike(record, again);
        }
        #[cfg(not(test))]
        let _ = (depth, base, width);
        Ok(record)
    }

    /// Two layouts of a box are the same, box for box.
    #[cfg(test)]
    fn assert_laid_alike(&self, one: u32, other: u32) {
        let (a, b) = (self.ws.records[one as usize], self.ws.records[other as usize]);
        let said = |r: &BoxRecord| {
            let last = self.ws.last_baseline(r).map(f64::to_bits);
            ([r.x, r.y, r.width, r.height, r.baseline].map(f64::to_bits), last, r.node, r.child_count, r.columns, r.marks, r.flags, r.padding, r.margins)
        };
        assert_eq!(said(&a), said(&b), "a cell laid out once or twice");
        for index in 0..a.child_count as usize {
            let child = |r: &BoxRecord| self.ws.record_children[r.children as usize + index];
            self.assert_laid_alike(child(&a), child(&b));
        }
    }

    /// Where a row group without rows (`node`, its rows to start at `before`) is: where the next rows would start,
    /// without the spacing before them (as Blink, table_layout_algorithm.cc @158.0.8127.100: "There were no children
    /// inside. Omit the border-spacing"): below the rows before it, else at the grid's top.
    fn empty_group_top(&self, node: u32, before: usize, grid: &Grid) -> f64 {
        if before > grid.rows {
            let above = self.ws.table_rows[before - 1];
            return above.y + above.height;
        }
        if grid.row_count == 0 {
            return 0.0;
        }
        let spacing = match (grid.collapsed, self.source.parent(node)) {
            (None, Some(table)) => self.style(table).table.spacing_y,
            _ => 0.0,
        };
        self.ws.table_rows[grid.rows].y - spacing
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
            _ if grid.row_count > 0 && !entry.empty.0.is_nan() => (entry.empty.0, entry.empty.0 + crate::flex::of_units(entry.empty.1 as f64)),
            _ => {
                let top = self.empty_group_top(entry.node, entry.first_row as usize, &grid);
                (top, top)
            }
        };
        let (child_base, child_count) = self.push_children(entry.node)?;
        let base = self.ws.results.len();
        for _ in 0..child_count {
            push(&mut self.ws.results, NONE)?;
        }
        let mut row = rows.start;
        let mut loose = (rows.start, 0);
        for index in 0..child_count {
            let child = self.ws.children[child_base + index];
            // A cell in an anonymous row of the group: at its column and its row.
            if let Some(cell) = self.loose_cell(&mut loose, rows.end, index) {
                let (record, x) =
                    self.laid_cell(cell, depth + 1, grid, (inner_width, spacing_x))?;
                let y = self.ws.table_rows[self.ws.table_cells[cell].row as usize].y - top;
                self.ws.results[base + index] = self.place_cell(record, (x - left, y), inner_width, None)?;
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
        // Its absolute boxes, at its start without insets.
        let height = (bottom - top).max(0.0);
        self.position_absolute(entry.node, depth + 1, child_base, child_count, base, width, height, Edges::default(), None, (0.0, 0.0), false)?;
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
                Edges::default(),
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
        // A column whose columns all collapsed has no fragment: 0 by 0 where it would start, at the table's top (Edge
        // 158, WPT CSS2 `column-visibility-003`, `border-collapse-visibility-collapse-001`).
        let shrunk = |pass: &Self, first: usize, span: usize| {
            let end = (first + span).min(grid.columns + grid.column_count);
            first < end && pass.ws.table_columns[first..end].iter().all(|column| column.shrunk)
        };
        let own = bounds(self, first, span);
        let top = if own.is_some() && !shrunk(self, first, span) { top } else { 0.0 };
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
                // (What it holds is not laid out.)
                let (held_base, held_count) = self.push_children(inner)?;
                let held = self.ws.results.len();
                for _ in 0..held_count {
                    push(&mut self.ws.results, NONE)?;
                }
                self.finish(depth + 2, held_base, held_count, held)?;
                let record = self.new_box(
                    inner,
                    Size {
                        width: inner_width,
                        height: tall(inner_width),
                    },
                    Edges::default(),
                    Edges::default(),
                    held,
                    held_count,
                )?;
                self.ws.results.truncate(held);
                self.ws.children.truncate(held_base);
                // A collapsed column inside a group that keeps its room stays at the group's top (Edge 158, WPT
                // css-tables `visibility-collapse-colspan-003`: bare `<col>`s sit in an anonymous group).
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
        self.place(record, left, top, Edges::default(), None, None)
    }
}

/// Whether a box scrolls down its block axis and has a percentage as its height or its least height.
fn scrolled_percentage(style: &Style) -> bool {
    matches!(style.overflow_y(), Overflow::Auto | Overflow::Scroll)
        && (style.height.has_percent() || style.min_height.has_percent())
}

/// Whether a box's padding has a percentage.
fn percent_padding(style: &Style) -> bool {
    let padding = style.padding;
    [padding.left, padding.top, padding.right, padding.bottom]
        .iter()
        .any(|side| matches!(side, Length::Percent(_) | Length::Calc { .. } | Length::Bounded { .. }))
}

/// What a cell's percentages in the inline axis are of: the table's content width less its first and last spacing.
fn cell_percentage_base(inner_width: f64, spacing_x: f64) -> f64 {
    (inner_width - 2.0 * spacing_x).max(0.0)
}

/// A table's `border-spacing` as Edge 159 uses it, and CSS 2 §17.6.1 has it: a length, its fraction kept to the layout unit
/// (1.5 px are 1.5, `1cm` spaces cells 37.78125 px apart). Chromium 152 and Edge 158 kept whole pixels of the screen (a
/// `short`: WPT CSS2 `border-spacing-036`, 37 px).
fn used_spacing(spacing: f64) -> f64 {
    crate::flex::style::layout_unit(spacing).clamp(0.0, f64::from(i16::MAX))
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

/// The percentage `percent` a spanning cell has more than its columns, shared out over those without one in
/// proportion to their maximums (evenly when they have none); mergeable columns take none.
fn share_percent(columns: &mut [Column], percent: f64) {
    let (mut have, mut others, mut others_max) = (0.0f64, 0usize, 0.0f64);
    for column in columns.iter().filter(|column| !column.mergeable) {
        if column.percent.is_nan() {
            others += 1;
            others_max += column.max;
        } else {
            have += column.percent;
        }
    }
    let surplus = percent - have;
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
        share_percent(columns, cell.percent);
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

/// The max-content width of a table of the fixed layout whose width has a percentage (Blink's `kTableMaxInlineSize`):
/// as wide as its container may be, within its `max-width`.
const WIDEST_TABLE: f64 = 1_000_000.0;

/// Whether a table is laid out in the fixed layout by its style alone: `table-layout: fixed` and a width that is not
/// `auto` nor `max-content` (CSS 2.1 §17.5.2.1, Chromium 152).
fn fixed_by_width(style: &Style) -> bool {
    style.table.fixed && !style.width.is_auto() && style.width != Length::MaxContent
}

/// A width as a table column or cell takes it (Blink's `InlineSizesFromStyle`, `table_layout_algorithm_types.cc`
/// @158.0.8127.100, BSD): a `calc()` of a percentage and 0 px is that percentage ("crbug.com/1154376 … %+0px case"),
/// any other `calc()`, `min()`, `max()` or `clamp()` is `auto` (Edge 158, WPT css-tables `calc-percent-plus-0px-auto`, `auto-layout-calc-width-001`).
fn table_width(length: Length) -> Length {
    match length {
        Length::Calc { px, percent, .. } if px == 0.0 => Length::Percent(f64::from(percent)),
        Length::Calc { .. } | Length::Bounded { .. } => Length::Auto,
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
    crate::flex::in_units(value).round() as i64
}

/// A length in 64ths cut towards zero, as Chromium makes a layout unit of a float product.
fn truncated(value: f64) -> i64 {
    crate::flex::in_units(value) as i64
}

/// `value * weight / weights` in 64ths, cut towards zero (`LayoutUnit::MulDiv`); nothing when nothing weighs.
fn mul_div(value: i64, weight: i64, weights: i64) -> i64 {
    if weights <= 0 {
        return 0;
    }
    (i128::from(value) * i128::from(weight) / i128::from(weights)) as i64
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
        crate::flex::of_units(share as f64)
    }
}
