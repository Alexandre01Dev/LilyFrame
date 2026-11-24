# Inline formatting in the Rust UI core

A block container (`display: block` or `flow-root`) lays each run of consecutive inline-level children out in line
boxes, as CSS 2.1 §9.4.2 does with an anonymous block box around them. This is what turns an HTML page's paragraphs,
links, `<br>`s, badges and buttons into lines instead of a column of blocks. Document ABI 13 exposes it
(`rust-ui-retained-abi.md`); this page is how it works and what it does not do yet.

## The model

- **Outer and inner display.** `flex::Style.inline` is the outer display; `display` stays the inner one. Inline with
  `Block` is `display: inline`: a text leaf is a *text run*, a box with children an *inline box* whose children join
  the line in its place. Inline with `FlowRoot` is `inline-block`, with `Flex` `inline-flex`: one unbreakable
  *atomic inline*, laid out as its inner display says. A measured leaf (an image) or an inline leaf with a size of
  its own (a width, a height or an aspect ratio: a replaced element) is atomic too; an inline leaf without one is an
  empty inline box, placed where its line puts it (on no line, at the aligned start of an empty line with no size,
  as Chromium places an empty span). A forced break (`Style.line_break`, `<br>`) is an inline leaf with nothing in it; its font
  (its strut fields), when it has one, is on its line, and its box is that font's content area at the end of its
  line's text.
- **Where it applies.** Only in a block container. A flex container blockifies its items: `inline` changes nothing
  there, so an inline text leaf in a flex row is a flex item as before. An absolutely positioned box is out of flow
  wherever it is; out-of-flow boxes between inline-level siblings do not end their run.
- **Runs and the block flow.** A run is placed where the next block box would be, at the container's content box
  width, without margins of its own. A run with at least one line ends the margin collapsing through the container
  (it is in-flow content); a run of only collapsible white space makes no line and is skipped, as CSS's. The first
  line's baseline is the container's first baseline if nothing before it has one.
- **The strut.** A container's own font (`Style.strut`: font, size, line height) starts every line it lays out at the
  height of an empty line in that font, half-leading included, as CSS's line boxes do. Without one, a line is as tall
  as what it holds. The strut's `align` is the container's `text-align` for its lines.
- **An inline box's own box.** Its left margin, border and padding make its *start edge*, its right ones its *end
  edge* (`box-decoration-break: slice`): they take room on the lines the box starts and ends on. Its own font (the
  same `Style.strut` fields) gives the lines its edges are on its line box, and its *content area* (the font's ascent
  and descent): its background and borders go around that area, within its padding, on every line it is on. Vertical
  margins, borders and padding do not change the line's height, as in CSS (they overflow it). An empty inline box with
  horizontal edges is on the line too; one without them takes no room.

## Line breaking

`inline::Breaker` (`src/inline.rs`) walks a run through a `Source` (the tree as it reads it) and reports to a `Sink`.
The layout pass and the painter each implement both, so the same code decides lines in both places.

- White space collapses across item boundaries: a space after a space takes no room, nor does one at the start or the
  end of a line (it hangs). `white-space` is per text run: a `nowrap` or `pre` run's spaces and inner breaks join
  what is around them; a run that keeps spaces (`pre`, `pre-wrap`, `break-spaces`) gives them as kept spaces, which
  never collapse, indent a line at the run's start or after a forced break, and hang at a line's end; a run that keeps
  newlines makes each a forced break, and an empty line in it (or the run, when it is empty) holds an empty word with
  the run's height.
- Opportunities: each text run's own (spaces, zero-width spaces, after a hyphen or a slash before a letter, UAX #14's
  rules of `crate::text`), before and after an atomic inline, and after a forced break. Words of two runs with
  nothing between them are one word (`<b>bold</b>er` does not break). An inline box's start edge is glued to what
  follows it and its end edge to what precedes it; a start edge followed by white space stays where it opens, so a
  box that starts with a space can begin at the end of one line and go on on the next.
- Lines fill greedily. A piece wider than the line overflows it on a line of its own, at the start.
- Kerning across texts: a text's last character kerns with the next text's first (the font's pair, in the first
  one's advance) when only inline box edges that take no room come between them and the next is set in the same
  font, size, letter and word spacing at the same place (Edge 158 shapes such texts as one run: `P<span>A</span>`
  kerns P and A; padding, a margin, a border, another font or spacing, or a `vertical-align` keeps them apart).
- Text widths in 1/64 px: Chromium's line breaker takes each text item's part on a line (a text's words and the
  spaces between them, up to an inline box edge, an atomic inline, a break, another text or the line's end) at its
  width rounded up to its layout unit, 1/64 px (`ShapeResult::SnappedWidth`), and places what follows after that
  width. The breaker keeps the item open at each point of the line (`Snap`): where it ends, the rounding goes in
  before the next piece, in measuring, fitting and placing alike, and the line's width ends with its last item's.
  A collapsed space is in the item of the text it comes from (the first of the spaces that collapse). An atomic
  inline after "ab" set 16.2 wide starts at 16.203125, as in Edge 158; "ab ab" is one item, rounded once
  (`what_follows_a_text_starts_after_its_width_rounded_up_to_a_64th`). The min-content width rounds each unbreakable
  piece as a line of its own.
- Vertical: every piece sits on the line's baseline (`vertical-align: baseline`). A text run gives its line box
  (its line height with the glyphs centered in it); an atomic inline its margin box, its baseline (below) if it has
  one and `overflow` is visible, else its bottom margin edge; the strut its empty line. The line is as tall as the
  highest ascent plus the deepest descent; line height 0 is honoured (lines of no height).
- An inline-block's baseline is the baseline of its last line box in the normal flow (CSS 2.1 §10.8.1), as Chromium
  takes it: its own last line, else its last in-flow child's that has one, where a block child (or a text leaf)
  gives its last baseline, a flex container or a table its first, and a scroll container (`overflow` other than
  visible or clip) its bottom margin edge. Deeper down, each box gives its last baseline: a block container its last
  line's or last child's, a text leaf its last line's, a flex container its last line's endmost item's (synthesized
  from its border box's bottom without one), a table its first row's. An inline-flex or inline-table sits on its
  first baseline. Records keep a last baseline only where it is not the first (an index into a pool, so a record
  stays 128 bytes); a text leaf's lines are as high as the measurer makes them without the height a request may
  enforce (`ContentMeasurer::last_baseline`, `text::last_baseline`).
- Alignment: the container's `text-align` places each line; a justified line but the last (and one a forced break
  ends) shares its room among its collapsed spaces. A line wider than the content box starts at its left.
- `text-indent` (document ABI 38, the container's strut field): the first line of the run the container's content
  starts with (its first child that is shown, in flow and not a float is in it) starts that far in, its room that
  much less; text-align places the rest. A percentage is of the container's width (none in a max-content size, as
  Edge 158 sizes `float: left; text-indent: 20%`). The indent counts in the first line's max-content width, and a
  length's in the min-content width with the first piece. A negative one pulls the line out.
- `vertical-align` (document ABI 14): each piece has a place, a shift above its parent's baseline or an anchor to
  the line box's top or bottom. The cursor keeps the context of the innermost open inline box (its place and the font
  its children align to) and finds its parent's again when the box ends, walking up the tree, so it stays a few words
  of state. A line's height is set by the pieces on its baseline first; then a piece aligned to its top that reaches
  below its bottom grows it down, and one aligned to its bottom that reaches above its top grows it up (the baseline
  moves down with it), as Blink does. The x-height is half the font size.

Each line is walked twice, once to measure it and once to place it, without allocating: the cursor is a few words of
state, and the pieces of a line are found again rather than stored.

## The layout pass

`src/flex/pass/inline_run.rs` adds the runs to the block layout of `pass.rs`:

1. `collect_inline` lists the run's nodes in tree order (inline boxes and their content) in a workspace stack, so
   runs nested in an inline-block's own block layout stack above the outer one.
2. `prepare_run` sizes the atomic inlines: in layout, with `compute` at the content width minus their margins (their
   `fit-content` width, as CSS's shrink-to-fit); in intrinsic sizing, from their intrinsic sizes.
3. The breaker lays the run out; its sink records where each word, atomic inline and line goes.
4. Each node gets a box: a text run the union of its words' content areas (ascent to descent of its font), an inline
   box the union of its fragments' border boxes, widened to what it holds but not made taller by it (Chromium's
   bounding box of `<a>Text <img></a>` is the text's height; an inline box without a font of its own is bounded by
   what it holds both ways), its first baseline its first fragment's; an atomic inline its border box from its margin
   box. They are stored relative to their parents like every other
   record, so the scene, the cache and hit-testing need nothing new.

Intrinsic sizes: in a row (inline axis), a run's max-content contribution is its longest line (forced breaks
included) and its min-content contribution its widest unbreakable piece; in a column, its height at the given width.
A block of inline content therefore shrinks to fit its lines in a flex row, an absolute box or an inline-block.

## Painting

The display list keeps one `Text` command per text node and line, with its glyphs. The painter does not store the
lines: when it reaches a block container it runs the breaker again over each run (`paint_runs`), with the committed
boxes as its source (atomic inlines' sizes and baselines from their committed rects and `Node.baseline`, an
inline-block's last baseline), and anchors
the run vertically on its first word's node (its box's top plus its first baseline). An inline box or a text run set
in its container's lines paints nothing itself: an inline box's children are set by the container's lines, not by the
box (a block container that is not in a line, such as an inline-block, sets its own). An inline-block, inline-flex
or measured leaf paints as the box it is, where the layout put it, and stacks as an in-flow box (CSS 2 Appendix E
step 5 and 6 are not told apart yet).

A run with an inline box (or a text run with a background or borders) is walked once more before its text, by
`FragmentPainter`: each line's fragments are painted in tree order, outer boxes under inner ones. A fragment is its
box's border box on that line, from its left border edge where the box starts (else the line's first content) to its
right border edge where it ends (else the line's last content), around its content area; it has the background, the
top and bottom borders, the left border and left corner radii on the line the box starts on and the right ones on the
line it ends on. The painter keeps up to 32 nested open boxes and 64 fragments a line on its stack (beyond them,
deeper boxes are not painted and a line's further fragments are painted as they come), so painting still allocates
nothing.

## Not yet

- `vertical-align: top` or `bottom` on an inline box aligns its own line box to the line's edge; what it holds is
  placed from it, and what reaches beyond that edge (above a top-aligned box, below a bottom-aligned one) does not
  grow the line.
- Fonts carry no x-height: `middle` uses half the font size.
- An inline box without a font of its own has a content area of no height: its background covers its padding only
  (hosts give inline boxes their font).
- Floats, `::first-line`, bidirectional text, hyphenation, `white-space: pre*`, `word-break`, `overflow-wrap`.
- Text runs are placed by words: a word wider than the line overflows rather than breaking inside it.

## Cost

A document without inline-level boxes pays one style check per block child. On the bench's recorded pages
(`rust-ui-layout-speed.md`), medians of three rotated rounds, each recording in a process of its own, ms summed over
the pages (Windows, release; runs vary by up to 20 % on this machine):

| pages | first layout: before | after | relayout: before | after | one change: before | after | KB a page |
|---|---|---|---|---|---|---|---|
| WPT css-flexbox (339) | 19.8 | 19.9 | 2.75 | 2.92 | 2.31 | 2.10 | 104, unchanged |
| Taffy fixtures (850) | 13.0 | 13.4 | 0.97 | 0.87 | 2.19 | 2.02 | 26, unchanged |

Before is `0ebc8ae` (document ABI 12). The differences go both ways and stay within the noise. The bench's pages
have no inline content yet (the host's compiler does not emit it), so these time the check only; a page of
paragraphs is laid out and painted again with no allocation (the tests below).

## Inline boxes' own boxes (a later commit)

The edges and fragments came after the first commit of this page, with no ABI change (the styles already carried
margins, borders, padding, background and the strut fields). They cost a document without inline boxes nothing: the
breaker meets no edge, and the painter's extra pass runs only for runs with an inline box or a painted text run. The
bench's pages have none yet, so its results and timings are those above.

## Tests

- `src/inline/tests.rs` (14): runs across items, words glued across runs, atomic inlines on the baseline, breaks and
  the strut, the four alignments, inline boxes, `nowrap` and blank runs, line height 0; inline boxes' edges glued to
  their content, a box that starts with a space spanning lines, atomic inlines and empty boxes with edges, edges of no
  width that make no line; every `vertical-align` value on an atomic inline (its top, the line's height and
  baseline, worked out by hand), top- and bottom-aligned boxes taller than the line, a superscript inline box moving
  its text; kept spaces and newlines in `pre-wrap` and `pre` runs, a newline ending a run's line, a `nowrap` run not
  breaking after a hyphen, empty lines of a run keeping their height.
- `src/retained/paint/tests.rs`: a block of text, an inline-block and a break laid out and painted end to end (boxes,
  `Text` commands, glyph positions, then a narrower block); intrinsic sizes of a block of inline content (max-content
  76, min-content the inline-block's 20); breaks and struts validated; an inline box with margins, borders, padding,
  a background and its own font on one line then on two (its boxes, its fragments' fills and borders, its text set
  once); a middle-aligned inline-block and a superscript in a paragraph, then patched back to the baseline (boxes and
  painted baselines agree); 60 paragraphs with a painted inline box and an inline-block of two lines laid out again
  at three widths and painted with no allocation; an inline-block on its last line (two lines of text; a clipping
  text with a margin and a block after it; the clipping text alone, its baseline its bottom; a flex child on its
  first baseline, a flex container in a block on its endmost item's last; a text leaf as the inline-block), each
  painted on the baselines its boxes have.
- `src/ffi/document/tests.rs`: every `LF_UI_VERTICAL_ALIGN_*` decoded and encoded back, refused outside its mask, a
  keyword with a value malformed, an infinite length invalid.
- The C# binding (`RustUiPaintTests.ABlockLaysItsInlineChildrenOutInLines`) builds the same paragraph through the ABI
  and centers it with a `CONTENT` patch; `VerticalAlignRaisesASuperscriptAndPatchesWithAlignSelf` raises a
  superscript, then lowers it by a length with an `ALIGN_SELF` patch.

## Relatively positioned inline boxes

An inline box with `position: relative` moves, with everything it holds (its text, the inline boxes and atomic
inlines inside it, its fragments' backgrounds and borders), by its insets (CSS 2 §9.4.3); its line is laid out as if it
had not moved. Its percentages refer to its container's content box, the vertical ones only when the container's height
is a length (else 0): the layout moves its record (what it holds follows, records being relative to their parent) and
the painter moves its words and fragments the same way, finding the lines' vertical anchor from where its first word
would be unmoved. WPT css-position 65 -> 67 of 86 compiled (`position-relative-003`, `-005`), CSS2 positioning 330 ->
335 of 417, css-flexbox 576 -> 577; Taffy unchanged.
