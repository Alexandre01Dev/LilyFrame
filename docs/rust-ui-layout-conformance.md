# Rust UI core: layout conformance against Chromium

The Rust core's layout (`native/lilyframe-ui/src/flex/pass.rs`) was compared box by box with Chromium on Taffy's test
fixtures, and the differences that mattered were fixed. `LilyFrame.Layout`, the C# engine the core was ported from
and the oracle its random comparisons use, follows every fix but one (baseline alignment, below).

## The bench

`Tools/LilyFrameConformance` in FrogEngine-Csharp (branch `lf-lily-desktop-host`) reads each fixture's HTML, compiles
it with the HTML/CSS compiler of `LilyFrame.FrogEngine`, lays it out with the Rust core through the document ABI, lays
the same page out in headless Edge, and compares every element's border box with a 0.5 px tolerance. The fixtures are
Taffy's `test_fixtures` (1009 files: flex, block, leaf and block-in-flex) with the Ahem font, so text widths are exact.
166 fixtures are not compiled yet (`flex-wrap: balance`, `direction: rtl`, `height: stretch`, `overflow-y: scroll`,
grid and a few more); the pass rate counts the 843 others.

```sh
LILYFRAME_ROOT=<lilyframe checkout> LilyFrameConformance --taffy <taffy>/test_fixtures [--filter <name>] [--out <dir>]
```

`--out` writes `results.json` (each fixture's boxes, from the core and from the browser) and an HTML report. The runs
below used Edge 158 on Windows and the release build of `lilyframe_ui.dll`.

| Commit on `lily/ui-rust-layout-conformance` | Same boxes as Chromium |
|---|---|
| before (`lily/ui-rust-a11y`, `d4b8951`) | 678 / 843 |
| `29aeadd` zero-width spaces, safe center, text measured in the inline space it has | 698 |
| `464b3c5` baseline alignment, fit-content wrapping rows | 740 |
| `083e6eb` block margin collapsing, static positions in block flow | 793 |
| `e051ca1` aspect-ratio limits and ratio heights | 805 |
| `9014422` `align-content` on block containers | 811 (96.2 %) |

No fixture that matched before a step stopped matching after it.

## What changed

- **Text** (`text.rs`). U+200B is a break opportunity that takes no room.
- **Justification** (`distribution`). Negative free space with `space-around` or `space-evenly` falls back to safe
  center (start), as Chromium does, not to center.
- **Intrinsic block sizes.** A measured leaf's height is measured within the inline space it has: its containing
  block's width less its margins, within its maximum width (Chromium lays text out before sizing its container).
- **Automatic minimum size** (Flexbox §4.5). With a ratio, the content size suggestion is clamped by the definite
  minimum and maximum cross sizes converted through the ratio.
- **Wrapping rows sized by their content** are fit-content wide: every item on one line, within the space they have,
  never less than their widest item (L5 used the longest line).
- **Baseline alignment** (Flexbox §8.5, §9.4 step 8). Every box record carries its first baseline: a text leaf's first
  line (`text::first_baseline`, through the new provided `ContentMeasurer::baseline`), a flex container's first
  line's shared baseline or first item's, a block's first in-flow child's that has one, from where that child is
  before its relative offset (as Chromium: `block_container_baseline_ignores_relative_offset`, Taffy 1407 to 1408 of
  1425); a scroll container clamps it to its box. Baseline-aligned items of a row line share the line's baseline, the line is as tall as the largest
  distance above it plus the largest below it, a box without a baseline gets one at its border-box bottom,
  `wrap-reverse` measures from the bottom, and a column aligns baseline items at the start.
- **Block margin collapsing** (CSS 2.1 §8.3.1). Adjoining margins collapse into the largest positive one plus the most
  negative one: between siblings, between a box and its first child (no border or padding between them) and its last
  child (auto height as well), and through empty boxes (no border, padding, height, minimum height or line box).
  The root, flex items, scroll containers and blocks with an `align-content` other than normal start formatting
  contexts of their own; flex containers bring their own margins. Two Chromium rules on top of Taffy's algorithm: a
  minimum or maximum height that changes a box's height drops its last child's bottom margin (neither inside the
  box nor after it, as LayoutNG drops the end margin strut), and
  margins that collapsed through every child into a box's top margin do not count again at its bottom. Layout cache
  keys carry whether a block is laid out inside its parent's formatting context.
- **Static positions in block flow.** An absolute box without insets in a block container sits where it would have
  been in the flow: after the in-flow boxes before it and the margins they leave pending.
- **Aspect ratio.** Transferred minimum and maximum sizes (CSS Sizing 4 §5.2.1): the other axis's limits, through the
  ratio, bound an automatic size before the box's own limits (a size the parent gives, a leaf's content width, a
  block's natural width, a flex item's main-axis limits). A block child with a ratio and a definite height takes
  its width from the ratio instead of filling the line; a block whose height comes from its ratio grows to fit its
  content (its automatic minimum height, within its maximum); an absolute box with four insets takes its width
  from the insets and its height from the ratio.
- **`align-content` on block containers** (CSS Box Alignment §5.4). Other than normal (the style spells it
  `stretch`, as the compiler does), it moves the content as a whole within the free space: end, center, and the
  distributed values' fallbacks (start, center), never above the content box.
- **Shrink-to-fit floors at min-content** (CSS 2.1 §10.3.5). A box sized to fit its content within the room (an
  inline-block, a float, a block aligned start, end or center) is the room within its min-content and max-content
  widths: in a room narrower than its min-content it no longer shrinks under it. WPT css-flexbox 621 -> 623 of 694
  compiled (`align-content-wrap-002`, `flexbox-align-self-vert-003`), css-sizing one page each way; Taffy and the
  other suites unchanged. Mirrored in `LilyFrame.Layout`.
- **Compressible replaced boxes** (CSS Sizing 3 §5.2.2). A replaced box (content the host measures, or a box without
  children or text that has a ratio of its own: an image, a canvas) with a percentage width or maximum width
  contributes as if they resolved against zero to a min-content width. WPT css-sizing 129 -> 130 of 206 compiled
  (`intrinsic-percent-replaced-028`), css-grid 845 -> 847 of 910 (`percentage-size-indefinite-replaced`,
  `replaced-element-014`); css-flexbox, CSS2 normal-flow and visudet, css-display and Taffy unchanged.
  `FlexTree::set_replaced` marks such a node for the stateless engine.
- **Column flex containers sized by their content** take their items' intrinsic contributions (fit-content within the
  room) before the items are flexed, as Chromium: an item whose ratio widens it once flexed overflows the container
  (WPT css-sizing `aspect-ratio/flex-aspect-ratio-013`, `-014`, `-024`). A contribution takes the limits a ratio
  transfers from the other axis (a min-height makes a min-width, CSS Sizing 4 §5.2.1).

This reverses one documented L5 choice: L5 stacked blocks without collapsing their margins, on purpose. The shared
fixture that encoded it (`tests/LilyFrame.Layout.Tests/Fixtures/flex.json`) now has CSS's boxes and a root that is a
formatting context of its own (`overflow: hidden`, as the bench's roots are), so the fixture oracle checks it like the
others.

## Evidence

- Rust: 207 tests (`cargo test --offline`, debug and release), among them Chromium's boxes for the min-height and
  border cases of margin collapsing, the block static position, three baseline tests and a wrapping-row test.
- The shared fixtures, read by Rust (`every_shared_fixture_*`, also through the ABI and the retained document) and by
  `FixtureTests.cs`: 34 fixtures, 6 of them new for this step. `oracle.mjs` in headless Edge 158: 34 of 34 fixtures,
  109 boxes, max difference 0 px. On Windows `msedge.exe` hands the browser to a child process and exits, so the
  oracle's endpoint has to come from the profile's `DevToolsActivePort` file rather than the launcher's stderr; the
  run used a copy patched that way (the script itself is unchanged). Its two "standard CSS" outline checks fail in
  Edge; they are about a Tailwind stylesheet, not layout.
- C#: `LilyFrame.sln` 412/412 (Layout.Tests 102). The interop tests' random Rust/C# comparisons (which draw block
  containers, vertical margins and `align-content`) pass: 125 of 141, the 16 failures being the known POSIX-only ones.

## Where the engines differ

`LilyFrame.Layout` still lays baseline alignment out as flex-end: it has no baseline in its measurement contract, and
its random comparisons with the core do not use baseline alignment.

## Exact to Chromium's layout unit

The bench passes a page when each element's box is within 0.5 px of Edge 158's; the goal is the same boxes, to the
64th of a pixel (Chromium's `LayoutUnit`), and from there the same pixels. The core rounds where Chromium does:

- each text item's part on a line takes its width rounded up to 1/64 px (`ShapeResult::SnappedWidth`), in the line
  breaker and in a measured text leaf alike (`rust-ui-inline.md`);
- a length is truncated to 1/64 px toward zero, a percentage taken in floats first (`LayoutUnit(float)`,
  `MinimumValueForLength`: `flex::style::layout_unit`, mirrored in `LilyFrame.Layout`'s `Length.LayoutUnit`); a line
  height that is a number is floored to 1/64 px, one that is a length rounded (`ComputedLineHeightAsFixed`);
- a line holds what is up to 1/64 px wider than its room (`AvailableWidthToFit`, `text::UNIT`);
- free space shared out (`justify-content`, `align-content`: center, space-between, space-around, space-evenly) and
  centered self alignment (flex items, grid items, absolute boxes, a table cell's `middle`) divide 64ths and truncate,
  as a `LayoutUnit` divided by a whole number (`unit_div`, mirrored in `Length.UnitDiv`).

The bench's `results.json` gives each page's largest difference (`worst`): a page is exact when it is 0.

## Still different from Chromium (10 Taffy fixtures, 12 WPT pages)

Since the table above, positioning (document ABI 8), scrollbars (9), block alignment and flow roots (10), definite
sizes after flexing (Flexbox §9.8), a block item's definite height in its content width, text in a scroll
container's scrollable overflow and line breaks after hyphens and slashes inside words (UAX #14) brought the bench (host
`bb8643d8`, Edge 158) to 840 of the 850 compiled Taffy fixtures and 327 of the 339 compiled WPT css-flexbox pages,
with no regression at any step. What is left:

- **Intrinsic sizes through ratios and stretched sizes**: a ratio on a flex container sized by its content, an item's
  contribution through a stretched cross size (`aspect_ratio_flex_column_fill_max_width`,
  `intrinsic_sizing_main_size_aspect_ratio_stretched_row`, `xaspect_ratio_flex_row_stretch_fill_min_width`; WPT
  `aspect-ratio-transferred-max-size`), an item's own height as its children's percentage basis in its min-content
  contribution (`blockflex_min_content_ignores_own_height_as_percentage_basis`).
- **Automatic minimum sizes**: WPT `flex-minimum-height-flex-items-012` and `-029`,
  `flex-minimum-size-single-axis-scroll-container`.
- **The intrinsic width of a wrapping column** is one line's (`multiline_column_max_height`); Chromium lays the lines
  out. WPT `align-content-wrap-002`.
- **Baselines**: `flex_container_baseline_column_reverse_wrap_reverse`, WPT `align-baseline`.
- **The compiler's**: `flexbox-mbp-horiz-003` and `-reverse` are XHTML whose `<style>` holds an XML comment, which
  the XML parser drops and an HTML parser does not.
- Small ones: `bevy_issue_8017`, `xflex_basis_zero_undefined_main_size_hidden`,
  `xpadding_border_overrides_size_flex_basis_0`, `block_absolute_safe_static_outer_cb_tentative`; WPT
  `align-self-015` (0.9 px), `negative-flex-margins-crash` (1.5 px), `abspos/flexbox_inline-abspos` (1.2 px),
  `flexbox-align-self-vert-003`.

Intrinsic block sizes of block containers still add their children's margins without collapsing them; no fixture
shows it yet.

## Speed

What these rules cost, and the core against Taffy on the same documents: [rust-ui-layout-speed.md](rust-ui-layout-speed.md).

## Next: positioning (`lily/ui-rust-positioning`, document ABI 8)

The bench's compiler refuses an absolute box whose parent is static (135 WPT pages) because, until ABI 7, every box
was a containing block. ABI 8 adds `position: static` and lays an absolute box out in the nearest ancestor that is
not static (or the root), with its static position measured in its parent; see
[rust-ui-retained-abi.md](rust-ui-retained-abi.md). Three shared fixtures check it in both engines and in Edge (36
of 36). The bench gains from it once its compiler maps `static` to `LF_UI_POSITION_STATIC` and stops refusing
those pages.

On WPT css-flexbox, the bench with this branch's core matches 298 of the 337 compiled pages (62 with ABI 4). Most of
the 38 differences are scrollbars (15 px on Windows), `body { overflow: hidden }` (Chromium propagates it to the
viewport, so the body stays `visible` and its margins collapse) and quirks mode; the last two are the compiler's.
