# Writing modes in the Rust UI core

CSS `writing-mode` (CSS Writing Modes 3) since document ABI 25: `horizontal-tb`, `vertical-rl`, `vertical-lr`,
`sideways-rl` (laid out as `vertical-rl`) and `sideways-lr` (lines run bottom to top). The host sends every node's
computed value in `lf_ui_style.writing_mode` (C# `UiStyle.WritingMode`), under `LF_UI_FIELD_DISPLAY`.

## How the pass does it (`flex/pass/frame.rs`)

The pass lays every box's content out in the box's own writing mode as if it were `horizontal-tb`. A frame is a
writing mode; in a frame `width` is the inline size and `height` the block size, `x` runs from the inline-start edge
and `y` from the block-start edge, and edges are top = block-start, bottom = block-end, left = inline-start,
right = inline-end. Nothing else is turned: flex, grid and alignment properties are logical already, `float`,
`clear` and `vertical-align` are line-relative.

- **Styles in a frame.** `Pass::style` reads a node's style in the frame being laid out: its sizes and their limits
  swapped, its margins, padding, border and insets turned, its ratio inverted, its `border-spacing` swapped. A box
  reads its own style and its children's in its own writing mode.
- **Frame roots.** A box whose writing mode is not its parent's is the root of a formatting context of its own
  (§3.1): a block is a flow root; the host makes an inline box an inline-block. Its parent sizes and places it in
  the parent's frame; `compute` and `intrinsic` lay it out in its own, its sizes and constraints turned across, and
  its record is turned back (`Pass::across`): sizes swapped, margins and padding turned, scrollbar flags swapped, no
  baseline, no margin collapsing through. It keeps its absolute boxes, and a flex item that is one has no base-size
  variant.
- **Orthogonal boxes.** One whose inline axis is its parent's block axis: in a block its width there is its block
  size, from its content, not the line's; its auto inline size fits its content within its containing block's block
  size, else the viewport's (§7.3).
- **Placement.** Records stay in their parent's frame. The retained document's placement and the stateless layout
  turn each into a physical rectangle from its parent's border box (`frame::physical_rect`): `vertical-rl` puts
  block offset `y` at `x = parent width − y − block size`.
- **A document of one writing mode** reads every style as it is: the document notes once whether any staged style
  had another (`LayoutSource::writing_modes`), and the pass skips all of this without.

Percentages stay physical to physical (a `height: 50%` in `vertical-rl` is half the containing block's height);
margin and padding percentages resolve against the inline size; absolute insets are physical.

## Measured

Sixteen layouts measured in Edge 158 (`writing_modes_lay_out_as_edge_does`): blocks in `vertical-rl` and
`vertical-lr`, margins collapsing in the block axis, an inline-block sized by its content, orthogonal boxes in
blocks (fitting their content, wider than the viewport, in a definite height), horizontal boxes in `vertical-rl`,
flex rows, columns and wrapping lines in vertical modes, an orthogonal flex item, percentages and padding, absolute
boxes with and without insets.

## Not yet

- Text is measured and broken along the inline axis, but painted horizontally: the display list has no glyph
  orientation yet.
- `direction: rtl` is a frame too (document ABI 27): the inline axis reversed, `float` and `clear` swapped to stay
  line-relative; a box in another direction only is placed in its parent's frame, its margins collapsing and its
  baselines kept. Text runs are not reordered (no bidi).
- Tables in a vertical writing mode read their parts' styles physically.
- Scroll containers in a vertical writing mode scroll physically; their overflow reaches right to left in
  `vertical-rl` only as far as the layout's overflow does.
- Baselines across writing modes: an orthogonal box has none in its parent's frame (its parent synthesizes one).
