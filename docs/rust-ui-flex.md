# Flexbox in the Rust UI core

The Rust core placed fixed boxes only: every node carried its own size, and children were stacked in a row or a
column with a gap. Real flexbox lived only in C#, in `LillyFrame.Layout` (L5), which is checked against Chromium. This
step ports L5 into the crate as `lillyframe_ui::flex`, so that the UI core the plan asks for (one Rust core for layout,
style, state and events) starts from a layout that already agrees with the browser. It is the first step of N1.

## What is ported

`native/lillyframe-ui/src/flex.rs` (the API), `flex/style.rs` (the resolved style) and `flex/pass.rs` (the layout pass)
are a step-by-step port of `src/LillyFrame.Layout/{LayoutEngine,IntrinsicSizing,FlexLayout,Positioning}.cs`:

- CSS Flexbox §9: line collection and wrap, flex base sizes without main-axis min/max (§9.2), flexible lengths with
  freezing (§9.7, scaled shrink weights on the content box), `justify-content` and `align-content` with their
  negative-space fallbacks, `align-items`/`align-self` with stretch, main and cross auto margins, gaps (percentages
  against the content box), `order`, `row-reverse`/`column-reverse`/`wrap-reverse` with physical margins;
- sizing: `box-sizing`, min/max (min wins), percentages, `aspect-ratio` in the selected sizing box, the automatic
  minimum size (content-based unless overflow is hidden, scroll or auto, capped by the specified and max sizes, raised
  by a transferred aspect-ratio suggestion), intrinsic min- and max-content contributions;
- `display: block` stacking (no margin collapse), `display: none` (empty boxes for the whole subtree), relative
  insets, absolute positioning in the padding box with static positions from the flex alignment;
- measured leaves through a `ContentMeasurer` (text, images), measured again after flexing and after a max-width.

The operations and sums keep L5's order, so both engines round alike. What C# rejects when a value is built (a length
that is not finite) is rejected by validation here, with the node named: `FlexError::InvalidStyle(node)`. A measurer
that returns a negative or non-finite size, arithmetic that leaves the finite range, and a tree deeper than 128 levels
(`MAX_FLEX_DEPTH`, the same limit as L5) are errors, never a partial layout.

The API is a tree builder (`FlexTree::new`, `add`, `add_measured`) and one call,
`compute_layout(&tree, Constraints, Option<&mut dyn ContentMeasurer>)`, which returns one `NodeLayout` per node:
the border box relative to the parent's border-box origin, and the used padding, border and margins.

## Evidence of parity

`cargo test --locked --offline` in `native/lillyframe-ui` (51 tests for this module):

- **The shared fixtures.** The test reads `tests/LillyFrame.Layout.Tests/Fixtures/flex.json`, the very file L5's
  `FixtureTests.cs` reads and whose expected boxes `oracle.mjs` checks in headless Chromium (all but one, marked
  `"oracle": false`: block stacking without margin collapse, a deliberate difference from CSS). It converts styles
  as `FixtureTests.cs` does (kebab-case keywords, lengths as a number, `"auto"` or `"N%"`, edge objects whose missing
  edges are zero) and uses the same tolerance (0.00001). All 29 fixtures pass, every box of every fixture, and the
  test fails if a fixture is skipped or a style key is unknown. The Chromium oracle itself was not re-run for this
  step; the Rust engine is held to the same expected boxes as L5.
- **L5's behaviour tests**, ported one by one from `FlexBehaviorTests.cs` and `IntrinsicAndSizingTests.cs` with their
  expected values: justification and its overflow fallbacks, `align-self`, `align-content`, reversed margins, auto
  margins, stretch with max sizes, fractional grow and shrink, wrapping on hypothetical sizes, percentage gaps,
  negative margins, hidden and empty items, automatic minimums and overflow, text measured again after flexing,
  percentages against an indefinite size, the root's available size, aspect ratio, border-box minimums, and the seeded
  grow/shrink property test (500 random lines conserve their space; a local xorshift stands in for .NET's `Random`).
- **What only Rust has to show**: validation errors name their node; 129 levels lay out and 130 are refused; a
  measurer that misbehaves is an error; the same tree gives bit-identical results twice.

On Windows x64 the whole crate passes in debug and release (118 tests; 67 for the existing modules, unchanged).

## Known limits

- **Stack.** Like L5, the pass recurses once per tree level. Measured on Windows x64 with the deepest auto-sized tree
  (129 levels): about 11 KB per level in a debug build (1.4 MB in all) and 3.8 KB in release (0.5 MB) for flex
  containers, 6.9 KB and 1.6 KB for block ones. A release build fits a 1 MiB thread; a debug build needs about 2 MiB,
  which the test sets explicitly. Making the pass iterative, or bounding its stack, belongs to the step that puts it
  behind the C ABI, where the host's thread is not ours to size.
- **Allocation.** The port keeps L5's per-call caches and shares child boxes with `Rc`; it allocates on every call. The
  zero-allocation steady state of the retained document is not claimed for it.
- **Baseline** alignment is treated as `flex-end`, as in L5; there is no text baseline yet.

## What is next

1. Put the retained document and the C ABI on this engine: style fields in the batch format (an ABI version bump),
   incremental layout that reuses the existing selective invalidation, and the C# binding with oracle tests against
   L5 on the same fixtures.
2. Text: a measurer backed by the FrogEngine font metrics, with the same shaping on every host.
3. Resolved styles and the CSS subset (see `lilly/ui-rust-css`, not merged), then focus, keyboard, click synthesis and
   pointer capture, then the accessibility tree.
4. The FrogEngine renderer: the display list submitted through the existing batching (L6), first from the C# host
   (`desktop-managed`, L7).
