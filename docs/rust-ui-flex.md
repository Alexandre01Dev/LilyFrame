# Flexbox in the Rust UI core

The Rust core placed fixed boxes only: every node carried its own size, and children were stacked in a row or a
column with a gap. Real flexbox lived only in C#, in `LilyFrame.Layout` (L5), which is checked against Chromium. This
step ports L5 into the crate as `lilyframe_ui::flex`, so that the UI core the plan asks for (one Rust core for layout,
style, state and events) starts from a layout that already agrees with the browser. It is the first step of N1.

## What is ported

`native/lilyframe-ui/src/flex.rs` (the API), `flex/style.rs` (the resolved style) and `flex/pass.rs` (the layout pass)
are a step-by-step port of `src/LilyFrame.Layout/{LayoutEngine,IntrinsicSizing,FlexLayout,Positioning}.cs`:

- CSS Flexbox §9: line collection and wrap, flex base sizes without main-axis min/max (§9.2), flexible lengths with
  freezing (§9.7, scaled shrink weights on the content box), `justify-content` and `align-content` with their
  negative-space fallbacks, `align-items`/`align-self` with stretch, main and cross auto margins, gaps (percentages
  against the content box), `order`, `row-reverse`/`column-reverse`/`wrap-reverse` with physical margins;
- sizing: `box-sizing`, min/max (min wins), percentages, `aspect-ratio` in the selected sizing box, the automatic
  minimum size (content-based unless overflow is hidden, scroll or auto, capped by the specified and max sizes, raised
  by a transferred aspect-ratio suggestion), intrinsic min- and max-content contributions;
- `display: block` flow with vertical margin collapsing (see `rust-ui-layout-conformance.md`), `display: none`
  (empty boxes for the whole subtree), relative insets, absolute positioning in the padding box of the nearest
  ancestor that is not static (or the root; document ABI 8), with static positions from the parent's flex
  alignment (in a block container, from the flow);
- measured leaves through a `ContentMeasurer` (text, images), measured again after flexing and after a max-width.

The operations and sums keep L5's order, so both engines round alike. What C# rejects when a value is built (a length
that is not finite) is rejected by validation here, with the node named: `FlexError::InvalidStyle(node)`. A measurer
that returns a negative or non-finite size, arithmetic that leaves the finite range, and a tree deeper than 128 levels
(`MAX_FLEX_DEPTH`, the same limit as L5) are errors, never a partial layout.

The API is a tree builder (`FlexTree::new`, `add`, `add_measured`) and one call,
`compute_layout(&tree, Constraints, Option<&mut dyn ContentMeasurer>)`, which returns one `NodeLayout` per node:
the border box relative to the parent's border-box origin, and the used padding, border and margins.

## Evidence of parity

`cargo test --locked --offline` in `native/lilyframe-ui` (51 tests for this module when it was ported, 56 since the
workspace below):

- **The shared fixtures.** The test reads `tests/LilyFrame.Layout.Tests/Fixtures/flex.json`, the very file L5's
  `FixtureTests.cs` reads and whose expected boxes `oracle.mjs` checks in headless Chromium (all but one, marked
  `"oracle": false` then: block stacking without margin collapse; block margins collapse since, and it is checked
  too). It converts styles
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

On Windows x64 the whole crate passed in debug and release when the engine was ported (118 tests; 67 for the existing
modules, unchanged), and passes with the retained document on it (128 tests).

## The workspace: incremental layout without allocation

The retained document lays itself out with this engine (document ABI 2, see
[rust-ui-retained-abi.md](rust-ui-retained-abi.md#document-abi-2-flexbox-styles-n1)), so the pass no longer
allocates per call. Everything it creates lives in a `flex::pass::Workspace` the caller keeps:

- boxes are `BoxRecord`s in an arena, a box's children a range of record indices (no `Rc`); the lists C# allocates per
  call are stacks the pass pushes and pops;
- the caches outlive the call: per node, layout results keyed by its six constraints (containing block, forced and
  limit sizes, each optional), intrinsic contributions and, separately, content sizes (an item's automatic minimum
  asks for its content size on every layout of its parent; without that cache, each layout of a container walked all
  its items' children again), and L5's base-size variants. A node's result depends only on its subtree and its
  constraints, so a caller that changes a node invalidates it and its ancestors (`Workspace::invalidate`) and every
  other result stays valid;
- the measurer's answers, per measured leaf, keyed by the request (both modes and sizes as bits), most recently used
  first and eight at most: a measurer is deterministic, so a request it answered is answered again without calling it
  (L5 calls its measurer whenever its own caches miss, which gives the same sizes). Invalidating a leaf forgets them;
  an era does not (it copies the live ones into a spare pool), so laying everything out again asks the host nothing;
- records are freed by era: when a pool outgrows three times what the full layout that opened the era used (plus 1,024
  entries), the workspace is cleared and the next layout computes everything, then reserves the whole era's growth.

`compute_layout` is `compute_layout_in` with a fresh workspace, and stays the reference: a reused workspace gives
bit-identical results (tested on random trees and mutations, with eras), an unchanged tree computes nothing, a change
recomputes exactly the node and its ancestors (and the children whose constraints changed), and a warm workspace lays
out without allocating (counting allocator). The measured costs are in the document's ABI notes.

## Known limits

- **Stack.** Like L5, the pass recurses once per tree level. Measured on Windows x64 with the deepest auto-sized tree
  (129 levels): about 11 KB per level in a debug build (1.4 MB in all) and 3.8 KB in release (0.5 MB) for flex
  containers, 6.9 KB and 1.6 KB for block ones. A release build fits a 1 MiB thread; a debug build needs about 2 MiB,
  which the test sets explicitly. The C header now states this for the document ABI (the host's thread is not ours to
  size); making the pass iterative is still open.
- **Cost per box.** Re-laying out a container runs the whole algorithm over its children, about 120 ns per child on the
  machine measured, several times the fixed-box placement it replaced; see the document's ABI notes.
- **Baseline** alignment is treated as `flex-end`, as in L5; there is no text baseline yet.

## What is next

1. Done: the retained document and the C ABI on this engine (document ABI 2), with the C# binding and oracle tests
   against L5.
2. Text: done across the ABI (document ABI 3: measured leaves sized by a host callback, see
   [rust-ui-retained-abi.md](rust-ui-retained-abi.md#document-abi-3-measured-leaves-and-the-measure-callback-n1)).
   The measurer is in the core too (`lilyframe_ui::text`, text ABI 1, see [rust-ui-text.md](rust-ui-text.md)): line
   breaking over glyph metrics the host supplies, and text leaves the document sets itself (document ABI 4). Next:
   the FrogEngine adapter (its FreeType advances and line metrics into a font), then text runs inside a leaf (inline
   layout), which L5 does not have either.
3. Paint: done, the display list a renderer draws (document ABI 4, [rust-ui-paint.md](rust-ui-paint.md)).
   Input: done, hit-testing as the list draws, press, click and bubbling paths (document ABI 5,
   [rust-ui-input.md](rust-ui-input.md)); focus and keyboard: done (document ABI 6, [rust-ui-focus.md](rust-ui-focus.md));
   the accessibility tree: done (document ABI 7, [rust-ui-accessibility.md](rust-ui-accessibility.md)).
   Layout conformance against Chromium: done ([rust-ui-layout-conformance.md](rust-ui-layout-conformance.md));
   positioning, `position: static` and the nearest positioned ancestor as containing block: done (document ABI 8);
   layout speed against Taffy: [rust-ui-layout-speed.md](rust-ui-layout-speed.md).
4. Resolved styles and the CSS subset (see `lilly/ui-rust-css`, not merged), then pointer capture.
5. The FrogEngine renderer: the display list submitted through the existing batching (L6), first from the C# host
   (`desktop-managed`, L7).
