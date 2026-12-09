# Study: the Rust core's layout by Taffy

The plan asks, before any layout dependency is chosen, to "compare with the L5 layout already written and measure
before replacing code". This branch (`lily/taffy-layout-study`, from `lily/ui-rust-paint` at 6cef477, document ABI 4)
does that for [Taffy](https://github.com/DioxusLabs/taffy) 0.15.0: the retained document is laid out by Taffy instead
of the core's own pass (`flex::pass`, the port of L5), behind a cargo feature, and both are measured on the same
conformance bench, the same Rust tests and the same timing. Nothing is merged; the default build is unchanged.

## What was built

- `native/vendor/taffy`: Taffy 0.15.0 at 1abd8ee, its `src/` unchanged, its MIT `LICENSE`, a manifest trimmed to the
  features the study builds (`std`, `flexbox`, `block_layout`, `content_size`): no other crate is pulled, nothing is
  downloaded at build time.
- `native/lilyframe-ui`, feature `taffy`: `src/retained/taffy_layout.rs` implements Taffy's low-level traits on the
  document's own staged arena (no copy into a Taffy tree): every live slot is a Taffy node, its children are its staged
  children, measured leaves (texts, host content) are measured by the core's measurer, out-of-flow boxes are placed
  against the containing block Taffy hoists them to. Styles are converted from `flex::Style` at each layout; results
  are written into the staged nodes as the core's pass writes its own. `layout_staged` calls it when the feature is on.
- `src/retained/perf_tests.rs`: a timing of a large page, run with either engine.

Build: `cargo build --release --features taffy` in `native/lilyframe-ui`, then point the FrogEngine host's
conformance bench at that `lilyframe_ui.dll` (`LILYFRAME_RUST_UI_LIBRARY`).

## Conformance against Chromium

The FrogEngine host's bench (`Tools/LilyFrameConformance`, FrogEngine-Csharp `lf-lily-desktop-host` at 26660922): the
same compiled pages, laid out by Edge 158 and by the core, every element's box compared within 0.5 px.

| Suite | Core's own pass | Taffy |
|---|---|---|
| Taffy fixtures, all compiled (848) | 683 (80.5%) | **796 (93.9%)** |
| — flex (602 compiled) | 527 (87.5%) | 568 (94.4%) |
| — block (223 compiled) | 140 (62.8%) | 206 (92.4%) |
| — leaf, blockflex (23 compiled) | 16 | 22 |
| WPT css-flexbox, compiled (337) | 62 (18.5%) | **286 (85.1%)** |

Taffy passes 136 Taffy fixtures and 227 WPT pages the core fails, mostly block margin collapsing (which also moved
nearly every WPT page: the body's margin collapsing with its first paragraph's), baseline alignment, negative free
space, wrapped intrinsic sizes and scrollbar gutters. The core passes 23 Taffy fixtures and 3 WPT pages that Taffy
fails:

- `order` (WPT `flex-order`, `order-with-column-reverse`, one shared fixture): Taffy has no `order` property.
- The intrinsic size of an absolutely positioned root (the bench's Taffy fixtures are roots absolutely positioned in
  the page): `max_width_overrides_width` (200 px against the browser's 100: the child's `max-width` is not applied to
  its contribution), `flex_basis_unconstraint_row`, the `intrinsic_sizing_main_size_*_negative_margin_*` family, and
  three block percentage-margin cases.
- `aspect-ratio` with `max-height` (4), percentage insets in block (`block_inset_percentage`,
  `block_relative_inset_percentage_auto_height`), `gap_row_gap_percentage_wrapping`, `flex-minimum-size-002`.

The one integration choice that mattered: the core's default `align-content` (`Stretch`, which is CSS's `normal`) must
be Taffy's `normal`; an explicit `stretch` makes every block an independent formatting context (css-align-3 §5.1.1),
and no margin collapses (the first run gave 62.8% → 80.3% on block instead of 92.4%).

## The core's Rust tests

`cargo test --release`: 177 passed on the core's pass. With `--features taffy`: 155 passed, 22 failed, of three kinds:

- Bit-for-bit comparisons with the core's own engine (by design they cannot hold): the stateless-engine checks of
  random batches, the seeded paint test, the shared L5 fixtures through the document (also `order`), L5's exact
  measurement requests (Taffy asks a leaf `AtMost` where L5 asks `Exactly`), and Taffy's `f32` (19.80000114 where the
  core computes 19.8). The commit verifier's comparison with the stateless engine is skipped under the feature.
- What the study does not do yet: naming the node of a failed measurement or of a geometry limit (5 tests), and
  reusing layout between batches (3 tests: untouched subtrees computed again, measurer answers asked again).
- Allocation: the three "steady-state batches allocate nothing" tests fail; the study builds its view (styles,
  children) at every layout, and Taffy's algorithms allocate their own working lists.

## Time and size

`perf_tests::layout_time_of_a_large_page` (release, Windows, three runs each, a page of 1,500 wrapping rows of five
cells, 9,001 nodes):

| | Core's own pass | Taffy (this study) |
|---|---|---|
| Build and first layout | 16.5 ms | 13.4 ms |
| Whole relayout (the page's width changes) | 5.5 ms | 6.8 ms |
| One cell changes | 0.42 ms | 6.6 ms |

The last line is the study's integration, not Taffy: it lays everything out again at every batch, where the core
reuses every result the batch did not invalidate. Taffy has a per-node cache for exactly that (`CacheTree`): keeping the
view and its caches between batches and clearing the cache of every invalidated node and its ancestors (which the
document already computes) should bring it to the same order as the core; that is to measure, not assumed.

`lilyframe_ui.dll` (release): 278 KB → 364 KB (+86 KB).

## Licence

Taffy is MIT (copyright Visly Inc. 2018, Taffy Authors 2026): use, modification and closed distribution allowed; the
copyright notice and the licence text go with every copy (a third-party notice in what ships). The features used need
no other crate. Its optional `parse` feature would pull `cssparser` (MPL-2.0): not needed, LilyFrame has its own parser.

## What Taffy has that the core's ABI cannot express yet

Taffy 0.15 also lays out what the document's style (ABI 4) has no field for, so neither the bench nor the core can use
it yet: `position: static` (and so absolute boxes against their nearest positioned ancestor), floats and `clear`,
grid, `flex-wrap: balance`, `safe` alignment and `start`/`end` on reversed axes, `display: flow-root`. These are most
of what the HTML/CSS compiler refuses today (on WPT: floats 177 pages, absolute boxes in a static parent 135).

## Since: the core's own pass caught up

The side session's `lily/ui-rust-layout-conformance` (ecbf651, on `lily/ui-rust-a11y`, document ABI 7) fixed the
core's own pass where this bench showed it differing (zero-width spaces, safe center, baseline alignment, fit-content
wrapping rows, block margin collapsing and static positions, aspect-ratio limits, `align-content` on blocks). The same bench
(same compiler, same pages), run on it here:

| Suite | Core at 6cef477 | Taffy (this study) | Core at ecbf651 |
|---|---|---|---|
| Taffy fixtures, of 848 compiled | 683 (80.5%) | 796 (93.9%) | **816 (96.2%)** |
| WPT css-flexbox, of 337 compiled | 62 (18.5%) | 286 (85.1%) | **298 (88.7%)** |

The core's own pass is now ahead of Taffy on both suites, and keeps `order`, `f64`, reuse between batches and its
allocation contract. Taffy stays useful as a reference (its fixtures, its margin-collapsing rules) and for the modes the
core lacks (grid, floats), which can be ported or studied one at a time.

## Reading

On conformance Taffy is far ahead (WPT 85.1% against 18.5% of the compiled pages, Taffy's own fixtures 93.9% against
80.5%) and brings layout modes the core does not have; the core keeps `order`, `f64`, exact incremental reuse and zero
steady-state allocation, and a few intrinsic-size cases. What a switch would need: persistent Taffy caches with the
document's invalidation, error nodes, `order` (upstream or in the document's child order), a decision on allocation
(the zero-allocation contract, or a bounded per-batch budget), and the ABI fields above to reach Taffy's other modes.
The choice is the user's.
