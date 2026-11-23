# Floats in the Rust UI core

CSS 2.1 §9.5 floats, in block containers: `flex::Style.float` (`Float::None`, `Left`, `Right`) and `flex::Style.clear`
(`Clear::None`, `Left`, `Right`, `Both`). Document ABI 21 exposes them (`lf_ui_style.float_side` and `clear`, under
`LF_UI_FIELD_POSITION`; C# `UiStyle.Float` and `UiStyle.Clear`, see `rust-ui-retained-abi.md`). The code is
`native/lilyframe-ui/src/flex/pass/float.rs`, with its uses in `block()`, the inline runs and the line breaker.

## The model

- **Where a float is one.** A child of a block container whose `float` is not `None`, in flow otherwise (an
  absolute or fixed box's `float` does nothing, as does a flex or grid item's). It is out of the flow: it takes no
  room in its parent's flow, its margins never collapse, and it is a block formatting context of its own.
- **Block formatting contexts.** Floats live in a context: the layout root, a float, a flow root, a scroll container,
  a block with `align-content`, a table, a table cell or caption, a grid, a flex item, an absolute box start one. A
  block in its parent's flow lays its floats out in its parent's context, so they push the lines and the boxes that
  come after it, even outside it. The context's floats are a list of their margin boxes in the context root's border
  box (`Exclusion`), in `Workspace::exclusions`: a context's root records where its own start, and drops them once it
  is laid out.
- **A float's box.** Its shrink-to-fit width (CSS 2.1 §10.3.5: the room, within its min-content and max-content
  widths), then its place: no higher than where it comes in the flow (where the next box would start: margins that
  collapse through the parent's top are outside the parent), nor than an earlier float's top (rule 5), nor than the
  floats its own `clear` names; as far to its side as the floats already beside it leave room for. Where it does not
  fit beside them, it goes down to where one of them ends, until it fits or none is beside it (then at its side, even
  wider than the room). A float outside the room's span (a right float past the containing block's right edge) takes
  nothing of it (rules 3 and 7: a float wider than its containing block stays where no float narrows its room).
- **Lines.** A run's lines are as wide as the room the floats leave over their height: `inline::Shape`, asked for
  the band of the container's strut height first, then again for the line's own height when it is taller and that
  room is narrower (the line broken again there, a few times at most; as Edge 158 lays out WPT CSS2
  `floats-wrap-top-below-inline-001l`); a float of no height narrows a line whose band holds it,
  `floats-zero-height-wrap-002`). A line whose first piece does not fit goes down to where a float ends. A float
  among a run's children goes where it comes: the run is laid out once to find where the content before it ends
  (`InlineExtent::line` and `line_end`, `Workspace::float_anchors`), the float goes at the top of that line when it
  fits beside the content there, else below it (at the run's top with nothing before it), and the run is laid out
  again around it. A line that got a float beside its own content keeps its place, even where its content does not
  fit beside the float (`Exclusion::pinned`; see *Floats met inside a line*).
- **Boxes that avoid floats.** A formatting context's root, measured content (an image, a measured text leaf) and a
  table in the flow never overlap a float's margin box with their border box: it goes beside the floats (an auto width
  narrowed to the room), or lower, where a float ends, when its border box does not fit beside them. Its margins may
  overlap the floats: its border box starts at the floats' edge or after its own margin, whichever is further, and
  only the border box has to fit. On a side where no float reaches into its containing block, its margin is its own,
  a negative one too (Edge 158, WPT CSS2 `float-avoids-float-with-margin-012`, `new-fc-beside-float-with-margin`,
  `zero-width-floats`; css-flexbox `flexbox_fbfc2`).
- **`clear`.** A block-level box goes below the floats it names: when its top border edge would be above their
  bottom, it goes there (clearance), and its top margin no longer collapses with the margins before it or with its
  parent's.
- **Holding floats.** A formatting context's root with an auto height is as tall as its floats' margin boxes reach
  (CSS 2.1 §10.6.7); a block in its parent's context is not.
- **Intrinsic sizes.** A block container's max-content width adds its floats up side by side, left and right, until
  a `clear`; a run of lines and a box that avoids floats go beside the floats so far, a block does not. Its
  min-content width is its widest float, as any child's. The floats inside a run's inline boxes count as the run's
  own. Edge 158 sizes the same boxes so.

## Where a child is in the context

A block's position is known only once it is laid out: its top margin may collapse with its children's. It is laid
out with an estimate (where its own top margin puts it) and laid out again, once, when it lands elsewhere and floats
are around (before it or placed by it), so its floats and its lines are where they belong. A block laid out among
floats, or one that placed floats in its parent's context (`FLOATS`), is never taken from the layout cache: a cached
layout would not place them again, nor see the floats it is beside.

## Forced breaks

A float after a forced break (`<br>`, spaces collapsed after it included) goes on the line after it, not beside the
content before the break. A break's `clear` (`br { clear: both }`) puts the next line below the floats it names that
come before it (floats that start above the break line's bottom), and the first float after it too; the floats after
that one stay on that line, beside it (rule 5 keeps them no higher). A clearing break that ends a run puts its clearance
in the run's height, as Edge 158 does (`a_clearing_break_puts_the_next_line_below_the_floats`,
`a_float_after_a_break_and_spaces_goes_on_the_next_line`). The painter replays the clearance with the rooms.

## Floats inside inline boxes

A float inside an inline box (`<span><img style="float: left"></span>`) is its container's, as one of its
children would be: the run anchors it where the text and atomic inlines before it end (the inline box's own edges do
not count: Edge 158 puts a float that starts a span before the span's padding), the container places it with its
other floats in document order and lays the run out again around it, and its record is relative to its inline box
(`a_float_inside_an_inline_box_goes_where_the_content_before_it_ends`, WPT CSS2 `float-in-inline-001`).

## Floats met inside a line

Edge 158 places a float as Chromium's line breaker meets it: on the line being broken when the content before it
there and the float fit the line's room, else below that line. The line's place was chosen before (from the floats
placed until then), so a float beside its own content never moves it down: the content after the float has the
narrower room, and a nowrap line that cannot break overflows the float (WPT CSS2 `float-nowrap-7`, `-8`, `-9`; the
core marks such a float `Exclusion::pinned`, and the room at that line's top has no change below it to go to).

When the line breaks before the float, Chromium rewinds the float with the content after the break, unless the float
comes right at the break: there it stays on the line (`<b>Some</b> <float>text` keeps the float beside "Some"). A
float inside an inline box that opens on a later line than the content before it (`InlineExtent::first_line`) is
therefore placed at that line's top, before the line, and the line goes below it when its first piece does not fit
(`float-nowrap-4`: a nowrap span starting with a float, after "Some"). A float first in a run is placed before the
first line the same way (`a_float_met_inside_a_line_keeps_that_line_where_it_is`).

## Painting

The painter breaks a run's lines again to set its glyphs. Beside floats it uses the rooms the layout gave each line
(`Workspace::float_rooms`, era-scoped as the records, found by the container's layout identity and the run's first
child), in the order the line breaker asked: the same lines, whatever moved since. A float paints in tree order with
the in-flow boxes (CSS paints floats after the in-flow blocks' backgrounds and before inline content: not yet).

## Not yet

- Painting order: floats with the in-flow boxes, in tree order.
- `float: inline-start` and `inline-end`, `clear: inline-start` and `inline-end`: the host maps them by the
  direction. Vertical writing modes.

## Tests

`src/retained/paint/tests.rs`: `floats_lay_out_as_edge_places_them` (nine pages, each checked in Edge 158: sides, a
block under the floats, a flow root beside them, `clear`, no room so lower and never above an earlier float, a flow
root holding its floats, margins, a nested block's floats pushing a later flow root, clearance swallowing a margin,
a float shrinking to its content, a float in a block whose first child's margin collapses out of it),
`lines_are_shortened_beside_floats` (lines beside a float, a word too wide going below it, a float in a run; the
glyphs painted where the layout put the words, again after a paint-only patch), `floats_add_up_in_a_shrink_to_fit_width`
(Edge's shrink-to-fit widths with floats inside). `src/ffi/document/tests.rs`: `floats_round_trip_through_the_abi`.
C#: `FloatsAndClearGoThroughTheAbi`.
