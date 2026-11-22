# Tables in the Rust UI core

CSS 2.1 §17 tables, laid out by the core (`src/flex/pass/table.rs`): what turns `<table>`, `<thead>`, `<tr>`, `<td>`
into a grid instead of a line of blocks. Document ABI 15 carries them (`rust-ui-retained-abi.md`: display values 7 to
16 and the table fields). This page is how the auto table layout works and what it does not do yet.

## The parts

- A **table** (`Display::Table`; `inline` makes it an `inline-table`, one unbreakable box in a line) holds captions,
  columns and column groups, row groups and rows. Its border and padding go around everything, captions included
  (CSS puts captions outside the table box, in its wrapper; the core has one box for both).
- **Row groups** (`TableRowGroup`, `TableHeaderGroup`, `TableFooterGroup`) hold rows. The first header group's rows go
  first and the first footer group's last, whatever their place among the children; other header and footer groups
  are ordinary groups. Consecutive rows directly in the table form one anonymous group.
- **Rows** hold **cells** (`TableCell`): block containers that start a formatting context, so their content is laid
  out as any block's (text, inline content, nested blocks or tables).
- **Columns** and **column groups** take part only through their widths and spans; they get boxes over their columns
  for painting.
- Anonymous boxes are the host's (CSS 2.1 §17.2.1): a cell outside a row, or a row outside a group or a table, lays out
  as a block. Children of a row that are not cells, and of a group that are not rows, are laid out as hidden boxes.

## The grid

Each row's cells take, in order, the first column the row has free: a cell above may still span down into a column.
A cell takes its `column_span` columns and `row_span` rows (0 is 1), and a row span ends with its row group, as HTML's
slots do. The table has as many columns as its cells reach or its columns declare.

## Column widths (the auto layout)

1. Each cell's min- and max-content widths come from its content (border box: padding and borders included). Its own
   width raises both, as CSS 2.1 §17.5.2.2 says, and makes its column fixed; a percentage width is kept.
2. Cells spanning one column size their columns: the largest min and max of their cells, fixed widths and
   percentages. A fixed column's max is its width (never below its min).
3. Spanning cells then spread what they need more over their columns, narrowest spans first, in proportion to the
   columns' max-content widths (evenly when they have none), the spacing between those columns counted.
4. The table's min-content width is its columns' minimums with the spacing (border-spacing before, between and after
   the columns), and at least its captions' min-content; its max-content width uses each column's widest (fixed
   width, else max-content).
5. The table's width is its own (never below its min-content), else its max-content within the line it is in
   (fit-content): a block container does not stretch it, as it would a block.
6. The columns' room (that width less the spacing) is shared in Chromium's stages: up to every column's minimum; then
   percentage columns up to their percentage of the room; then fixed columns up to their widths; then auto columns
   toward their max-content widths, in proportion to what they lack; past all that, the rest goes to the auto columns
   in proportion to their widths (else the fixed ones, else the percentage ones, else all, evenly when they have none).

## The fixed layout

`table-layout: fixed` (CSS 2.1 §17.5.2.1) applies to a table with a width (without one it is laid out as auto, as
Chromium does). The columns' room is that width less the spacing; a column takes its own width (its column's or
column group's length, or percentage of the room), else its share of the first row's cell over it with a width (the
cell's width split over its columns); the columns without one share what is left evenly. When every column has a
width and they fall short, they grow in proportion to their widths; when they need more than the room, the table is
wider. Cells' content no longer sizes the columns (a long word overflows its cell), only the rows.

## Rows

Each cell is laid out at its columns' width (and the spacing between them). A row is as tall as its own height and
its single-row cells: cells aligned on the baseline (`vertical-align` baseline, the default, or a value that is not
top, middle or bottom) share the row's baseline, the tallest ascent above it and the deepest descent below; the
others count their height. A cell spanning rows then spreads what it needs more over them, in proportion to their
heights. A table given a height taller than its content gives its rows the rest the same way. A cell without a
baseline has its content box's bottom as one.

Every cell is then laid out again at its rows' height (and the spacing between them) and its content moved in it:
top, middle, bottom, or so that its baseline is the row's. The table's baseline is its first row's.

## Boxes

The table's children keep their order: captions above (or below, `caption_bottom`) the grid at the table's inner
width; row groups from their first row's top to their last row's bottom, across the columns (border spacing outside
them); rows in their groups; cells in their rows at their columns; columns and column groups over their columns, from
the first row's top to the last row's bottom. Painting follows the tree, so a table paints its column groups, columns,
row groups, rows and cells in that order (the layers of CSS 2.1 §17.5.1).

## Not yet

- `border-collapse: collapse` (laid out as `separate`): next.
- Percentage heights of rows and cells; `visibility: collapse`; a row group's or a row's own height spread over a
  rowspan.
- Captions outside the table's border; a table's min-content including its columns' percentages as Chromium does.

## Tests

`src/retained/paint/tests.rs`: a 2 × 2 table with border spacing (its width, rows, row group and cells, worked out by
hand); a cell spanning two columns, a 200 px table sharing the rest among its auto columns, a cell spanning two rows
taking the slot below it; a cell's content in the middle of a taller row and a caption above the grid; a table as a
flex item at its max- and min-content widths; twenty rows with spans laid out again at three widths with no
allocation; the fixed layout (first-row widths and auto columns sharing the rest, a long word overflowing, column
widths, fixed columns growing in proportion, columns wider than the table, no width laid out as auto).
`src/ffi/document/tests.rs`: the ABI 15 fields decoded, encoded back and refused when malformed. C#
(`RustUiPaintTests.ATableSizesItsColumnsToItsCells`): a table with a spanning cell through the ABI.
