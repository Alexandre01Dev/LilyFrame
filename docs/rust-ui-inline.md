# Inline formatting in the Rust UI core

A block container (`display: block` or `flow-root`) lays each run of consecutive inline-level children out in line
boxes, as CSS 2.1 §9.4.2 does with an anonymous block box around them. This is what turns an HTML page's paragraphs,
links, `<br>`s, badges and buttons into lines instead of a column of blocks. Document ABI 13 exposes it
(`rust-ui-retained-abi.md`); this page is how it works and what it does not do yet.

## The model

- **Outer and inner display.** `flex::Style.inline` is the outer display; `display` stays the inner one. Inline with
  `Block` is `display: inline`: a text leaf is a *text run*, a box with children an *inline box* whose children join
  the line in its place. Inline with `FlowRoot` is `inline-block`, with `Flex` `inline-flex`: one unbreakable
  *atomic inline*, laid out as its inner display says. A measured leaf (an image) or an inline leaf that is neither
  text nor a break is atomic too. A forced break (`Style.line_break`, `<br>`) is an inline leaf with nothing in it.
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

## Line breaking

`inline::Breaker` (`src/inline.rs`) walks a run through a `Source` (the tree as it reads it) and reports to a `Sink`.
The layout pass and the painter each implement both, so the same code decides lines in both places.

- White space collapses across item boundaries: a space after a space takes no room, nor does one at the start or the
  end of a line (it hangs). `white-space: nowrap` is per text run: its spaces join what is around them.
- Opportunities: each text run's own (spaces, zero-width spaces, after a hyphen or a slash before a letter, UAX #14's
  rules of `crate::text`), before and after an atomic inline, and after a forced break. Words of two runs with
  nothing between them are one word (`<b>bold</b>er` does not break).
- Lines fill greedily. A piece wider than the line overflows it on a line of its own, at the start.
- Vertical: every piece sits on the line's baseline (`vertical-align: baseline`). A text run gives its line box
  (its line height with the glyphs centered in it); an atomic inline its margin box, its baseline its first baseline
  if it has one and `overflow` is visible, else its bottom margin edge; the strut its empty line. The line is as tall
  as the highest ascent plus the deepest descent; line height 0 is honoured (lines of no height).
- Alignment: the container's `text-align` places each line; a justified line but the last (and one a forced break
  ends) shares its room among its collapsed spaces. A line wider than the content box starts at its left.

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
   box the union of its content, an atomic inline its border box from its margin box. They are stored relative to
   their parents like every other record, so the scene, the cache and hit-testing need nothing new.

Intrinsic sizes: in a row (inline axis), a run's max-content contribution is its longest line (forced breaks
included) and its min-content contribution its widest unbreakable piece; in a column, its height at the given width.
A block of inline content therefore shrinks to fit its lines in a flex row, an absolute box or an inline-block.

## Painting

The display list keeps one `Text` command per text node and line, with its glyphs. The painter does not store the
lines: when it reaches a block container it runs the breaker again over each run (`paint_runs`), with the committed
boxes as its source (atomic inlines' sizes and baselines from their committed rects and `Node.baseline`), and anchors
the run vertically on its first word's node (its box's top plus its first baseline). A text leaf set in its
container's lines does not paint itself. An inline-block, inline-flex or measured leaf paints as the box it is, where
the layout put it, and stacks as an in-flow box (CSS 2 Appendix E step 5 and 6 are not told apart yet).

## Not yet

- An inline box's own margins, borders, padding and background (its fragments on each line) are not in the lines;
  its children are laid out as if it had none.
- `vertical-align` other than `baseline`; an `inline-block`'s baseline is its first line's (CSS: its last line's).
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

## Tests

- `src/inline/tests.rs` (8): runs across items, words glued across runs, atomic inlines on the baseline, breaks and
  the strut, the four alignments, inline boxes, `nowrap` and blank runs, line height 0.
- `src/retained/paint/tests.rs`: a block of text, an inline-block and a break laid out and painted end to end (boxes,
  `Text` commands, glyph positions, then a narrower block); intrinsic sizes of a block of inline content (max-content
  76, min-content the inline-block's 20); breaks and struts validated; 60 paragraphs laid out again at three widths
  and painted with no allocation.
- The C# binding (`RustUiPaintTests.ABlockLaysItsInlineChildrenOutInLines`) builds the same paragraph through the ABI
  and centers it with a `CONTENT` patch.
