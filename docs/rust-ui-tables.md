# Tables in the Rust UI core

CSS 2.1 §17 tables, laid out by the core (`src/flex/pass/table.rs`): what turns `<table>`, `<thead>`, `<tr>`, `<td>`
into a grid instead of a line of blocks. Document ABI 15 carries them (`rust-ui-retained-abi.md`: display values 7 to
16 and the table fields). This page is how the auto and fixed table layouts and collapsed borders work, and what they
do not do yet.

## The parts

- A **table** (`Display::Table`; `inline` makes it an `inline-table`, one unbreakable box in a line) holds captions,
  columns and column groups, row groups and rows. Its border and padding go around its grid; its captions are
  outside them, above or below, as wide as its border box (CSS puts them in the table's wrapper box; the core has one
  box for both, as Chromium's element box: its rect holds the captions and the grid). Its own height and height
  limits are its grid box's (border, padding and grid), a minimum (never below its content); a height its parent
  gives it (a flex item's, stretched or flexed) is its wrapper's, captions included. It paints its background and
  border around its grid box.
- **Row groups** (`TableRowGroup`, `TableHeaderGroup`, `TableFooterGroup`) hold rows. The first header group's rows go
  first and the first footer group's last, whatever their place among the children; other header and footer groups
  are ordinary groups. Consecutive rows directly in the table form one anonymous group.
- **Rows** hold **cells** (`TableCell`): block containers that start a formatting context, so their content is laid
  out as any block's (text, inline content, nested blocks or tables).
- **Columns** and **column groups** take part only through their widths and spans; they get boxes over their columns
  for painting.
- Anonymous boxes (CSS 2.1 §17.2.1, as Edge 158):
  - a table whose children are none of a table's parts holds them all in an anonymous cell, in an anonymous row of
    an anonymous group; so does a row of no cell (the cell a variant of the table or row styled as a cell, its
    children's records moved into their parent's);
  - in a row that has cells, each run of other children between them is in an anonymous cell of its own (a variant
    of the row that holds only that run: `VariantRecord::run`, kept in the run's first child's cell slot; its
    children's records go back at their places among the row's). A run of white space only and hidden boxes makes
    no cell, white space kept by `white-space: pre` too: Chromium makes no box for it in a table part (WPT CSS2
    `table-anonymous-objects-087`, `table-anonymous-whitespace-001`);
  - cells directly in a table or a row group, while they follow one another, make an anonymous row.
  - a block whose children are all table parts (white space between them aside) holds them in an anonymous table
    (a variant of the block, its record flattened into the block's).
  Not yet: table parts mixed with other content outside a table, in an inline box or in a cell (laid out as blocks);
  a table's or a row's content mixed with its parts (a block between rows) is laid out as hidden boxes.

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
   the columns); its max-content width uses each column's widest (fixed width, else max-content). Its border box is
   at least as wide as its captions' min-content (their margin boxes).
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
heights. A table given a height, or a minimum height, taller than its content gives its rows the rest the same way;
a maximum height never makes it shorter than its content (WPT css-tables 88 -> 91 of 156 compiled: `min-height-table`,
`min-height-table-2`, `max-height-table`). A cell without a baseline has its content box's bottom as one.

A cell's, row's or row group's `min-height` and `max-height` do nothing (CSS 2.1 §17.5.3 leaves them undefined;
Chromium ignores them): WPT CSS2 normal-flow 629 -> 635 of 695 compiled (`min-height-applies-to-001` to `-004` and
`-007`, `max-height-applies-to-007`), css-tables 91 -> 92 of 158 (`table-cell-overflow-explicit-height-002`).

A cell's own height is the least its rows get (CSS 2.1 §17.5.3): the cell is measured without it (a variant of it,
with its collapsed borders if any), and counts the larger of the two in its rows.

Every cell is then laid out again at its rows' height (and the spacing between them) and its content moved in it:
top, middle, bottom (by the height its content takes, not its own height, as Chromium), or so that its baseline is
the row's. The table's baseline is its first row's.

## Collapsed borders

`border-collapse: collapse` (`LF_UI_BORDER_COLLAPSE`, CSS 2.1 §17.6.2): neighbouring cells share the line between
them instead of each having its own border with spacing between.

1. There is no border spacing, and the table has no padding.
2. Each edge of the grid between two slots is as wide as the widest border on it: the cells on either side (the right
   border of the one before and the left border of the one after, and so on), and on the outside of the grid the
   table's own. Rows, row groups, columns and column groups are candidates too (CSS 2.1 §17.6.2.1): a row's top and
   bottom borders are on its top and bottom edges, a row group's on its first row's top and its last row's bottom,
   their left and right borders on the table's left and right edges along them; a column's (or a column group's)
   left and right borders are on its first column's left and its last one's right edges, its top and bottom on the
   table's top and bottom along it (`row_edge`, `column_edge`; WPT CSS2 `collapsing-table-borders-*`,
   `border-conflict-element-*`). A cell spanning several slots takes, on each side, the widest of the edges along
   it. An empty slot has no border.
3. Each cell is laid out with half of each of its edges as its border (the other half is in its neighbour, or in the
   table): its min- and max-content widths, its columns and its rows count those halves. A column is as wide as its
   widest cell, so cells of one column whose borders differ have the same box but not the same content width, as in
   Chromium.
4. The table's border is half the widest edge along each of its sides (half its own when it has no cell), and its
   grid goes inside that (its captions outside).
5. Each cell draws its own whole border, centred on its box's edges: the `BORDER` command's rect is its box grown by
   half its widths on each side, its band those widths. Neighbours with the same border draw the same line; a wider
   border painted later covers a narrower one; the table draws its own border around the grid at half its outer
   edges. The cell's background, clip and content stay in its box, inside half of its own border.

## Boxes

The table's children keep their order: captions above (or below, `caption_bottom`) its border, at its border box's
width; row groups from their first row's top to their last row's bottom, across the columns (border spacing outside
them); rows in their groups; cells in their rows at their columns; columns and column groups over their columns, from
the first row's top to the last row's bottom. Painting follows the tree, so a table paints its column groups, columns,
row groups, rows and cells in that order (the layers of CSS 2.1 §17.5.1).

## Not yet

- Collapsed borders: there are no border styles (`hidden` winning, `none` losing, wider wins then style; the ABI
  carries none, and a host sends a `hidden` border as 0 wide), so on an edge where two cells differ in color, the
  one painted last shows; a row's, a group's or a column's border widens its edges but is not drawn; a cell paints its own border, not the edge's
  resolved one (a narrower one is covered, not widened), and its clip and content use half its own border, not half
  the edges'.
- Percentage heights of rows and cells; `visibility: collapse`; a row group's or a row's own height spread over a
  rowspan.
- A table's min-content including its columns' percentages as Chromium does.
- A table's absolute children have its whole box (captions included) as their containing block, and a table that
  clips its overflow clips its captions too.

## Tests

`src/retained/paint/tests.rs`: a 2 × 2 table with border spacing (its width, rows, row group and cells, worked out by
hand); a cell spanning two columns, a 200 px table sharing the rest among its auto columns, a cell spanning two rows
taking the slot below it; a cell's content in the middle of a taller row and a caption above the grid; a table as a
flex item at its max- and min-content widths; twenty rows with spans laid out again at three widths with no
allocation; the fixed layout (first-row widths and auto columns sharing the rest, a long word overflowing, column
widths, fixed columns growing in proportion, columns wider than the table, no width laid out as auto); collapsed
borders (a 2 × 2 table of 1 px borders with its spacing ignored, a table's 2 px border winning its outer edges, a
cell's 3 px border winning every edge it is on, the painted border centred on the cell's edges), and the twenty rows
laid out again collapsed with no allocation; cells 60 high aligning one line top, middle and bottom, with separate
and with collapsed borders; captions outside a table's border and padding (their boxes, the table's background and
border painted around its grid box only, a caption wider than the grid making the table as wide).
`src/ffi/document/tests.rs`: the ABI 15 fields decoded, encoded back and refused when malformed. C#
(`RustUiPaintTests.ATableSizesItsColumnsToItsCells`): a table with a spanning cell through the ABI.
