# CSS Grid in the Rust UI core

CSS Grid Layout 1, laid out by the core (`native/lilyframe-ui/src/flex/pass/grid.rs`) as Chromium lays it out.
Document ABI 16 carries a grid container's track lists, template areas and auto tracks as strings, and a grid item's
lines (`rust-ui-retained-abi.md`); `crate::grid` parses the strings. This page is how the layout works and what it
does not do yet.

## The explicit grid

- **Track lists** (`grid-template-columns`, `-rows`): each size a `minmax(min, max)` (a single breadth is both, an
  `fr`'s minimum is `auto`, `fit-content(x)` is `minmax(auto, max-content)` with its growth limit clamped at `x`);
  a fixed breadth is px, a percentage, or `calc()`, `min()`, `max()` or `clamp()` of both (document ABI 51);
  `repeat(n, …)` repeats its tracks and their line names; an automatic repeat (`auto-fill`, `auto-fit`) repeats as
  often as fits (each track counted at its fixed maximum, or its fixed minimum when that is larger or the maximum is not
  fixed, as Chromium: WPT `grid-auto-repeat-minmax`) in the content box's definite size, else its maximum size, at least once; with only a definite
  minimum size, as few times as reach it (§7.2.3.2). An `auto-fit` repeat's tracks no item lands in are collapsed: no
  size, no gutter on either side; a collapsed track's lines start what follows where the next track starts (past its
  gutter) and end what comes before where the previous one ends (as Chromium; an absolute child's area).
- **Line names** name lines; a name in a repeat names its line in every repetition, a line named twice is named once.
- **Limits** (Chromium's `kGridMaxTracks`, `LF_UI_MAX_GRID_LINE`): a repeat takes any positive count, and the explicit
  grid stops at 10,000,000 tracks (tracks and names past it are dropped); an item's lines are clamped within
  10,000,000 of the explicit grid's first line (a start at most one before the far end), its spans to as many tracks;
  so an axis has at most 20,000,000 tracks. Edge 158 gives these boxes (see the tests).
- **Template areas** make the explicit grid at least as large as they are, and name the lines at their edges
  `<area>-start` and `<area>-end`. Tracks the areas add beyond the template lists are sized by `grid-auto-*`.

## Placement (§8)

- Each end of an item's placement resolves on its own: a line number (negative from the end), a name (`<area>-start`
  for a start, `<area>-end` for an end, else the first line so named, else the first line past the explicit grid), the
  n-th line so named (lines past the explicit grid on that side counting as named when there are too few), a span (of
  tracks, or up to the n-th line so named).
- Both ends together: two lines (the smaller first; equal lines span one track), a line and a span, a line and `auto`
  (a span of 1); otherwise the item is placed automatically with its span (a named span counts as 1).
- Auto-placement in `order` then document order, by rows (`grid-auto-flow: row`) or columns, sparse or `dense`: items
  with both positions first, then those locked to a row (column), each at the first free place (after the previous
  ones in that row when sparse), then the rest at the cursor, which moves on (sparse) or starts over (dense). The
  minor axis is as wide as the explicit grid, the definite placements and the widest automatic span.
- The implicit grid holds every item: tracks before the explicit grid (negative lines) cycle `grid-auto-*` backwards,
  tracks after it forwards.

## Large grids: ranges of tracks

Nothing is held per track (as Chromium's ranges and sets): an axis's tracks are cut into ranges wherever an item, a
repeat or the explicit grid starts or ends, so that every item spans whole ranges and a range's tracks cycle through
one list of sizes (a repeat's, or the auto tracks'). A range holds one track per distinct size with how many tracks it
stands for; the sizing treats those alike (each gets what one gets, sums and shares count them), and places the
ranges, a line inside a range found from its sizes and their counts. Templates are held once, not repeated; a name in
a repeat is the lines it names, `times` of them a repetition apart, and the n-th line so named is found by counting
(each name's lines and area edges, less the lines several name, which are their ends) and halving. Auto-placement
takes cells only while the occupancy grid would hold at most 2^20 of them; past that (a huge explicit grid, lines far
apart) it places against the items, each place tried jumping past the furthest item that takes it, a row tried from
its start past the nearest end of what overlaps it. So `repeat(10000000, 1px)` costs what `1px` does: 300 auto-placed
items in it take 1.0 ms in release, as in `1fr 4fr 1fr` (1.4 to 1.5; `grid_timings`, with the stateless check of the
tests), and the pools hold the ranges, not the tracks. Ordinary grids lay out as fast as before (300 items in `1fr 4fr
1fr`, `repeat(12, minmax(0px, 1fr))` with spans, `auto-fill`, intrinsic columns: 1.0 to 1.5 ms either way; 3000 items
in ten columns 10.6 to 11.9 ms before, 9.0 to 9.9 after); a list of 42,000 tracks written out, names on each line,
26.7 ms both.

## Track sizing (§11)

Columns first, in the content box's width (under a min- or max-content constraint for the container's intrinsic
widths); then rows, each item laid out at its columns' width, in the content box's height or, when that is
indefinite, as large as their content (max-content). Percentages refer to the content box's size in their axis, or are
`auto` when it is indefinite. The steps:

1. Fixed minimums and maximums start the base sizes and growth limits; intrinsic ones start at 0 and infinity.
2. Items crossing no flexible track, by span (narrowest first): the intrinsic minimums grow to the items' minimum
   contributions, the content-based minimums to their min-content contributions, the max-content minimums to their
   max-content ones; then the intrinsic maximums to the min-content contributions and the max-content maximums to the
   max-content ones. Each item's extra space goes equally to the tracks a step affects, up to their limits, then beyond
   (to the tracks whose maximum is intrinsic too, else every affected one), the tracks keeping the largest increase
   any item of the group planned (§11.5.1).
3. Items crossing flexible tracks, all together: only the flexible tracks' base sizes grow, in proportion to their
   factors.
4. Growth limits still infinite become the base sizes; free space grows the base sizes up to their limits; `fr`
   tracks share what the others leave (§11.7.1, a track a share would leave below its base size counting as
   inflexible; under a max-content constraint, the largest fraction a track or an item needs); auto tracks share what
   is left when `justify-content` (`align-content`) is `normal` (`LF_UI_JUSTIFY_STRETCH`, `ALIGN_CONTENT_STRETCH`).

An item's minimum contribution is its min-content one when its preferred size is definite; else its minimum size,
or, with an automatic one and not a scroll container, its min-content contribution when it spans an `auto`-minimum
track (and no flexible one, beside others), within the fixed maximums it spans (never below its padding and border,
§6.6). Its row contributions are its height laid out at its columns' width. Under a min- or max-content constraint, the
intrinsic minimums take an item's limited min-content contribution (its min-content one within the fixed maximums it
spans, at least its minimum one; across flexible tracks, what exceeds its inflexible tracks scaled by their factors, at
most 1), except a scroll container's, as Chromium. A `fit-content` argument caps a base size only for a scroll
container. A growth-limit step makes every affected infinite limit finite, even with nothing to add. A grid whose height
is automatic sizes its rows again in the height they give it (or its minimum height), its percentages resolved and its
fractions shared in it (§7.2.1: so `0.5fr` takes half); a maximum height smaller than the rows leaves them as they
are, overflowing (as Chromium: WPT `grid-track-ignores-max-size-001`).

Items whose widths follow their rows' height (an aspect ratio and a percentage height) have their column
contributions asked again once the rows are sized, with that height; the columns are sized again, then the rows (CSS
Grid 2 §12.1, as Chromium; the grid's intrinsic widths do the same).

## Alignment and the items

`justify-content` and `align-content` place the tracks in what they leave (start, end, center, `space-*` widening the
gutters). Each item is laid out in its area: stretched when its `justify-self` (`justify-items`) is `normal` or
`stretch` (its height when its `align-self` is `stretch`), its size automatic, it has no ratio and no auto margin in
that axis; else fit-content in its area's width. Auto margins take the free room; else start, end or center (`safe`
falls back to the start).

Baseline alignment (§10.6, §11.5 step 1): the items `align-self: baseline` aligns (`align-items`), laid out at their
columns' width before the rows are sized, share their first row's baseline, the largest of their ascents (top margin
and first baseline, else border box bottom). Each one's shim, how far that baseline is below its own, moves it down
and adds to its row contributions; an automatic minimum is clamped by the fixed maximums it spans after the shim, never
below its padding, border and margins with the shim. An item with an auto margin in the block axis takes no part.

A grid's first baseline is its first row's baseline-aligned items' when it has any, else its first row's first item's
(its border box's bottom without one); its last baseline is its last row's last item's; both from where the items
are before their relative offsets.

`justify-self: baseline` and `last baseline` (`justify-items`; document ABI 36), as Edge 158: a box parallel to its
grid has no baseline in its columns' axis but its border box's left edge, so the items of a column (by their first
line, a spanning item with the others that start there) so justified share it, each as far right as the largest left
margin among them puts it; that shim widens their column contributions. `last baseline` puts the group at the
column's end (the widest of its border boxes and right margins after the shared edge). In block layout both are
`start`.

## Absolutely positioned children

A grid that is their containing block gives each the area its lines name (§9): the lines resolve as an item's (names,
spans, negative numbers) against the grid with its implicit tracks; an `auto` line, or one past the grid's lines, is
the padding edge. A start line is where its track starts, an end line where the track before it ends (the gutters stay
out). The child is laid out in that area as in any containing block; with `auto` insets it sits where its
`justify-self` and `align-self` put it in the area. A grid that does not contain them leaves them to its containing
block. One whose containing block is a grid but whose parent is not (static boxes between them) takes the area its
lines name all the same (CSS Grid 1 §9.1, as Chromium; the grid keeps its tracks until they are laid out).

## Subgrids (CSS Grid 2 §9, document ABI 31)

- **What is a subgrid**: a grid item that is a grid container whose `grid-template-columns` or `-rows` is `subgrid`,
  in its parent's writing mode and direction, spanning at most 1,000 tracks (`MAX_SUBGRID_SPAN`); otherwise its list
  is `none`. Its span in a subgridded axis is its placement's; without a span of its own (both ends `auto`, or one),
  as many tracks as its line names name lines, less one.
- **Placement**: its explicit grid in a subgridded axis is its span, its items clamped into it (no implicit tracks
  there). Its lines take its own names (one `[...]` a line, `repeat()`s repeated, `auto-fill` as often as the names
  fit in its lines) and its parent's names and area edges on them (`inherit_names`, `inherit_areas`: a name's text is
  in the string of the node it came from).
- **Sizing**: the parent places its subgrid's grid (`carry_subgrid_items`, the subgrid's context on
  `grid_subgrids`) and carries its items up as its own entries in the subgridded axes, on its lines, the subgrid's
  margin, border and padding extra margins of those at its edges and half the difference of its gap from the parent's
  of those at its gutters (accumulating through nested subgrids); an empty item carries an edge no item touches. The
  parent sizes those axes with them and without the subgrid; a carried item not in the parent's columns takes the
  width of its area in its subgrid's own columns for its row contributions (`item_width`).
- **Layout**: the subgrid fills its area in its subgridded axes (its self-alignment and size ignored there), its tracks
  its parent's (`enter_subgrid`): the first from its content edge, the last to its other one, each of its gutters (its
  own gap, `normal` its parent's) centered in its parent's. A subgrid's layouts and sizes are not cached (its parent's
  tracks are not in the keys).
- **Baselines**: a subgrid's baseline-aligned items in its parent's rows share their row's baseline with its parent's
  items, offset by the subgrid's edges and gutters before them; the subgrid aligns its items on the larger of its own
  and its parent's (each track's shared baselines come with its lines). So in its parent's columns, and in a subgrid
  whose writing mode crosses its parent's (`a_subgrids_items_share_baselines_in_both_axes`).
  Known difference (2026-12-24): of 1,536 cases probed in Edge 159 (an item of the grid and one of a subgrid in the same
  track, by alignment, writing mode, direction and padding), 430 are placed otherwise. In 128 Edge puts the item
  33,554,432 px away, an overflow of its own (a subgrid of the other direction, mostly). The other 302 are in subgrids
  turned or reversed, most with a `first` baseline beside a `last` one; their rule was not found, and no WPT page that
  is counted here is known to depend on it.
- **Not yet**: subgrids across writing modes or directions, a subgrid's scrollbar gutter as an edge, percentage gaps in
  its parent's sizing, its standalone axis's min-content size as Edge sums its percentage tracks.

## Not yet

- Items with an aspect ratio filling their area's other size (`grid_aspect_ratio_fill_child_*`): two of Taffy's grid
  fixtures. The other two, automatic repeats over a list of 21,000 tracks, and three more not
  compiled yet (`repeat(10001, …)`, `repeat(32768, …)`, `repeat(40000, …)`), wait for the host to send such strings;
  the core lays the first two out as Edge does (`huge_grids_lay_out_as_chromium_does`).
- Masonry, `direction: rtl`, writing modes.

## Tests and the bench

`src/grid/tests.rs`: the strings' parser (track lists, refusals as CSS's, auto tracks, template areas as rectangles,
names). `src/retained/paint/tests.rs`: `1fr 4fr 1fr` with gaps and an item spanning three columns, template areas,
`auto-fill`, a grid's max-content width as a flex item, thirty items laid out again at three widths with no
allocation, a `0.5fr` row sized again in its grid's height, absolutely positioned children in their area and in the
padding box. The conformance bench (`rust-ui-layout-conformance.md`) runs Taffy's grid fixtures against Edge 158: grid
453 of 539 compiled, block-in-grid 14 of 14, grid-in-flex 10 of 11 at the first commit (46, 7 and 1 before, the grid
laid out as a block); 489 of 539 with the sizing fixes after it, 514 with absolutely positioned children in their
areas, 524 with baseline alignment (grid-in-flex 11 of 11), 528 with the
columns and rows sized again, 533 with the baseline details (auto margins, the shim's floor, relative offsets).

With ranges of tracks: `huge_grids_lay_out_as_chromium_does` (sixteen grids with the boxes Edge 158 gives them: lines 20,000 and
10,000,005, a span of 20,000,000, counts of 10,000,001, 2^32 and 10^14, pairs repeated 3,000,000 and 6,000,000 times,
names in repeats of 100,000 from the start, the end and as spans, auto-placement in 10,000,000 columns, automatic
repeats after 10,000 tracks and of 21,000), `repeats_lay_out_as_their_tracks_written_out` (400 random grids: repeats
of one to three sizes with names, items by numbers, names and spans, every alignment, rows or columns, sparse or dense,
the same boxes as the tracks written out one by one, and the same placed against the items as in cells; it fails when
a share forgets its count or a jump overshoots), the parser taking any count. Bench unchanged: grid 533 of 539, all
Taffy 1404 of 1422, WPT 571.
