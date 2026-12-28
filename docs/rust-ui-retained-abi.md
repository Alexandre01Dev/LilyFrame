# Retained Rust UI document: C ABI, C# binding and measured costs

This step gives C# (and any C caller) a way to drive the retained Rust tree described in
[rust-ui-retained-spike.md](rust-ui-retained-spike.md). It is experimental: the ABI is versioned and checked, but it is
not frozen. FrogUI remains FrogEngine's game UI and is not involved. The C# layout (`LilyFrame.Layout`) stays an
oracle only; no UI rule is computed in C#.

## Shape of the ABI

The exports are declared in `native/lilyframe-ui/include/lilyframe_ui.h` and implemented in
`native/lilyframe-ui/src/ffi/document.rs`:

| Export | Role |
|---|---|
| `lf_ui_document_abi_version()` | Version of the document structures and exports (currently 3, measured leaves; see [Document ABI 2](#document-abi-2-flexbox-styles-n1) and [Document ABI 3](#document-abi-3-measured-leaves-and-the-measure-callback-n1)), separate from the stateless ABI 1. |
| `lf_ui_document_create(abi_version, reserve, &doc)` | Refuses any `abi_version` but its own (`LF_UI_ABI_MISMATCH`); reserves up to `LF_UI_DOCUMENT_MAX_NODES` (1,048,576) nodes, the most one document holds (the flat layout keeps `LF_UI_MAX_NODES`, 10,000, which refused a page of Wikipedia). |
| `lf_ui_document_apply(doc, expected_revision, ops, n, ids, ids_cap, commands, commands_cap, &result)` | One whole batch, one call. |
| `lf_ui_document_read_scene(doc, items, cap, &info)` | Full committed scene in painter order, for a first frame or a resynchronization. |
| `lf_ui_document_destroy(doc)` | Exactly once, before unloading the module. |

**Version check at open.** The C# binding checks the base ABI (`lf_ui_abi_version`) and the document ABI
(`lf_ui_document_abi_version`) after loading, then passes its own expected version to `create`, so a C caller that
skipped the check is refused too. A test fixture library reporting document ABI 98 is rejected and unloaded.

**Operations** are fixed-size `lf_ui_op` records (`INSERT`, `PATCH`, `MOVE`, `REMOVE_SUBTREE`): 520 bytes in ABI 2,
each carrying a 440-byte `lf_ui_style` (120 bytes with a fixed-box style in ABI 1). A node is
named by an `lf_ui_node_ref`: none, an existing `lf_ui_node_id` (document epoch, slot, generation), or the index of an
earlier insert in the same batch. Decoding is strict: unknown tags, missing or extra references, a zero epoch or
generation, and any nonzero unused field (including `-0.0`) are `LF_UI_MALFORMED_OPERATION` with the operation index.
Style values are validated later against the batch's final tree, exactly as the Rust API does.

**Outputs** go into caller buffers:

- the inserted identities, in insert-operation order (all-zero for a node inserted and removed in the same batch);
- a stream of 88-byte `lf_ui_scene_command` display-list edits. Replaying them in order onto the previous
  painter-ordered list yields the new one. Structural commands (`INSERT` after a node, `REMOVE` a run, `MOVE` a run
  after a node) come first, in operation order, and describe each intermediate step; a run is a node and its
  descendants, contiguous in painter (pre)order. `UPDATE` commands follow with the complete new box and color of each
  live node that is new or whose box or color changed. Unchanged nodes are not emitted. A batch emits no command
  exactly when its scene revision does not advance. The renderer keeps an ordered list keyed by node identity and
  recomputes nothing; the interop tests and the Rust FFI tests replay the stream onto such a list and compare it with
  `read_scene` after every batch, including 400 (Rust) and 300 (C#) seeded random batches;
- `lf_ui_batch_result`: committed revisions, required or written counts, the failing operation index
  (`LF_UI_NO_OPERATION` when none) and, for final style or geometry errors, the failing node, and `placed_count`
  (ABI 1: nodes whose box the batch computed; ABI 2: nodes whose layout the batch computed, reused layouts not
  counted).

**All or nothing.** The core now stages a batch, reports the sizes of its outputs, and only then commits
(`UiDocument::stage_batch` / `commit_staged` / `discard_staged`). On any status other than `LF_UI_OK` nothing is
committed and no identity or command is written. `LF_UI_BUFFER_TOO_SMALL` reports both required capacities; retrying
the same batch with them succeeds.

**Memory and threads.** Native retains no caller pointer, and calls back only into the measure callback an `apply`
is given, during that call (document ABI 3, below). Every used range is checked for null,
alignment, size overflow and pairwise overlap (operations, identities, commands, result, and the document object)
before anything is read or written; these checks cannot prove a pointer valid. Zero-capacity buffers may be null.
A document is not thread-safe: calls on one document are serialized (the C# binding holds a lock); separate documents
may run concurrently. An unexpected panic returns `LF_UI_PANIC` and *poisons* the document (`LF_UI_DOCUMENT_POISONED`
for every later call except destroy); the committed state is kept but no longer trusted. This is stricter than the
scratch context, which stays usable after a panic, because a retained document has state a panic may have left
half-staged.

## C# binding

`LilyFrame.UI.Interop.RustUiDocument` loads a trusted library from an absolute path, checks both versions, creates
the document, and exposes:

```csharp
UiDocumentStatus Apply(ulong expectedRevision, ReadOnlySpan<UiOperation> operations,
    Span<UiNodeId> insertedIds, Span<UiSceneCommand> commands, out UiBatchResult result);
UiDocumentStatus ReadScene(Span<UiSceneItem> items, out UiSceneInfo info);
```

Calls go through unmanaged function pointers (`delegate* unmanaged[Cdecl]`), not marshalled delegates. Spans are
pinned with `fixed` only for the duration of the one native call; the result is written through a stack local, so it
cannot alias a pinned span. Overlapping spans throw `ArgumentException` before the call. A single `SafeHandle`
destroys the document before freeing the module, including when the wrapper is abandoned and finalized. Operations
are built with `UiOperation.Insert/Patch/Move/RemoveSubtree` (in ABI 2 from a `UiStyle`, see below); user-input
errors are statuses, never exceptions.
Exception messages stay in English, like the existing binding: they are programmer-facing, not user-visible strings.

## Zero allocation in steady state

- **Managed:** `SteadyStateBatchesAllocateNoManagedMemory` runs 200 rounds of recolor, resize, move, empty, insert,
  remove, full read and a stale-revision error on a 1,001-node document and asserts
  `GC.GetAllocatedBytesForCurrentThread()` grows by exactly **0 bytes**.
- **Native:** the Rust test build installs a per-thread counting allocator (`src/test_alloc.rs`).
  `steady_state_batches_and_reads_allocate_nothing_natively` drives the exported functions with the same mix of
  batches (and malformed, stale and geometry-error batches) and asserts **0 allocations**. The per-batch vectors the
  Rust API used to allocate (`inserted_by_op`, the inserted list) are now document-owned scratch.

## Measured costs on the real C#→Rust path

`scripts/run-rust-ui-retained-bench.sh --offline-nuget 2000 7` builds the release library through the same fail-closed
helper as the other scripts (a failed `cargo build` cannot fall back to a stale dylib; the regression test
`scripts/test-rust-ui-reuse-bench-failures.sh` now covers this script too) and runs `examples/RustUiRetainedBench`.
Each kernel adds one kind of work to the cheapest round trip; a "pair" (two batches that restore the tree) counts as
one call. Managed bytes are exact; times are wall-clock medians of 7 samples × 2,000 calls on macOS 27 arm64,
.NET 10.0.3, with other build sessions running on the same machine, so they are indicative only: ranges were wide, and an
identical earlier run measured 80 µs instead of 256 µs for the 1,001-node recolor.

Increment 1 (this commit: full relayout of the candidate tree whenever the model changes):

| Kernel | 100 nodes | 1,001 nodes | 9,901 nodes | placed (last batch) | managed B/call |
|---|---:|---:|---:|---|---:|
| 0 empty loop (control) | 0.017 µs | 0.001 µs | 0.001 µs | — | 0 |
| 1 scene info only (size query) | 0.032 µs | 0.031 µs | 0.026 µs | — | 0 |
| 2 empty batch | 0.104 µs | 0.035 µs | 0.035 µs | 0 | 0 |
| 3 recolor one leaf | 7.1 µs | 256 µs | 817 µs | all nodes | 0 |
| 4 resize first leaf (its siblings shift) | 8.3 µs | 289 µs | 694 µs | all nodes | 0 |
| 5 resize first panel (all later boxes shift) | 17.0 µs | 126 µs | 1,854 µs | all nodes | 0 |
| 6 insert + remove one leaf (pair) | 13.9 µs | 76 µs | 1,398 µs | all nodes | 0 |
| 7 move a leaf to the front and back (pair) | 9.9 µs | 82 µs | 2,134 µs | all nodes | 0 |
| 8 read the full scene | 0.22 µs | 2.5 µs | 60 µs | — | 0 |

The floor of one C#→Rust call (lock, pinning, checks, function-pointer call) is about **30–40 ns**. Every
model-changing batch is O(n) here: the staging arena is copied, the candidate is flattened and validated, the whole
tree is laid out again and the scene compared. Only the emitted commands are already proportional to what changed
(1 command for a recolor, 99 for a column shift). Selective invalidation is the next increment.

## Selective invalidation (increment 2)

The staged and committed arenas are now equal between batches; a batch edits the staged arena, journals every slot it
touches, and commit copies (rollback restores) only those slots. Mutations mark *dirty parents* (insert, remove, move
source and destination, a resized node's parent and the node itself, a padding/gap/direction change). The layout pass
visits dirty parents top-down by exact depth and places their children with the same `layout::place_child` rule as
the stateless layout; it enters a child's subtree only when that child's box or depth changed. Model and scene changes
are detected from the touched slots only. `snapshot()` (Rust API) is materialized lazily; the C ABI reads the
committed arena directly.

Proof: every commit and rollback in every Rust test is checked by a test-only verifier (full traversal, links, depths,
and every committed box bit-identical to the stateless layout of the same tree); a negative test shows the verifier
catches a half-pixel error. `untouched_subtrees_are_neither_placed_nor_emitted` asserts the exact placed set and the
exact emitted set for recolor, resize, padding, insert, move, remove and panel resize; a 500-step random test asserts
that emitted updates are exactly the changed boxes and that every placed node sits under a dirty or moved parent.
The C# test `SelectiveLayoutPlacesAndEmitsOnlyWhatABatchCanChange` checks `PlacedCount` on the real path.

Same bench, same machine (medians; 0 managed bytes per call in every kernel):

| Kernel | 100 | 1,001 | 9,901 | placed at 9,901 |
|---|---:|---:|---:|---:|
| 3 recolor one leaf | 7.1 → 0.31 µs | 256 → 0.31 µs | 817 → 0.19 µs | 0 |
| 4 resize first leaf | 8.3 → 3.5 µs | 289 → 3.5 µs | 694 → 3.4 µs | 99 |
| 5 resize first panel (everything after moves) | 17.0 → 1.2 µs | 126 → 41 µs | 1,854 → 470 µs | 9,900 |
| 6 insert + remove (pair) | 13.9 → 1.4 µs | 76 → 1.1 µs | 1,398 → 1.1 µs | 99 |
| 7 move to front + back (pair) | 9.9 → 3.6 µs | 82 → 3.5 µs | 2,134 → 3.5 µs | 99 |
| 8 read full scene | 0.22 → 0.74 µs | 2.5 → 7.6 µs | 60 → 77 µs | — |

Negative result, recorded: the full read is slower (it walks the linked arena instead of copying a cached vector; a
first version with per-step link re-validation measured 200 µs at 9,901 items, the lean walk 77 µs). It is the
resynchronization path, not the per-frame path.

## Hit-testing and batched pointer events (increment 3)

Two more document-ABI-1 exports, implemented in `src/retained/pointer.rs` (core) and `src/ffi/document/pointer.rs`
(the search below is the ABI 1 one; ABI 2, where children may overflow, changed it, see the last section):

- `lf_ui_document_hit_test(doc, points, n, hits, cap, &result)`: one identity per point against the committed scene,
  all-zero where nothing is hit. A box contains a point when `x <= px < x + width` and `y <= py < y + height`
  (half-open: a shared edge belongs to the later box only). Because children always fit inside their parent's padded
  box, the topmost node is found by descending from the root into the last child, in painter order, containing the
  point. A 5,000-point test compares this with a brute-force scan of the painter-ordered scene.
- `lf_ui_document_pointer_events(doc, inputs, n, events, cap, &result)`: 32-byte `lf_ui_pointer_input` records
  (`MOVE`, `DOWN`, `UP`, `LEAVE`, host pointer id, button 0..31, scene x/y) in, 72-byte `lf_ui_pointer_event`
  records out (`ENTER`, `LEAVE`, `DOWN`, `UP`, `MOVE`, target, input index, scene and target-local coordinates,
  pressed-button mask, `TARGET_REMOVED` flag). Each pointer keeps its hover chain; every input diffs the old and new
  chains by tree position: leaves for the old tail deepest first, enters for the new tail outermost first, then the
  input's own event on the new target. `LEAVE` leaves the whole chain and releases all buttons; a pointer with
  nothing hovered and no button pressed is forgotten. At most 16 pointers are tracked (`LF_UI_POINTER_LIMIT`).

Decisions: hover only changes on inputs, not when a mutation batch moves boxes under a still pointer (a host resends
the last position after a batch if it wants hover to follow). A node removed while hovered gets its `LEAVE` on the
next input with `TARGET_REMOVED` and zero local coordinates. Strictness: unknown kinds, a nonzero reserved field,
coordinates on a `LEAVE`, a button on a `MOVE`/`LEAVE`, a button above 31 and NaN/Inf coordinates are
`LF_UI_MALFORMED_INPUT`; pressing a pressed button or releasing a released one is `LF_UI_POINTER_SEQUENCE`. As for
mutation batches, pointer batches are staged: on any error, or when the event buffer is too small
(`LF_UI_BUFFER_TOO_SMALL` with the required count), no pointer state changes and no event is written. There is no
click synthesis, pointer capture, focus or hit-test visibility flag yet; transparent nodes are hit like any other.

C#: `RustUiDocument.DispatchPointer(ReadOnlySpan<UiPointerInput>, Span<UiPointerEvent>, out UiPointerResult)` and
`HitTest(ReadOnlySpan<UiPoint>, Span<UiNodeId>, out UiPointerResult)`, same pinning and lifetime rules. Steady-state
pointer batches and hit tests allocate 0 managed bytes (C# test, 500 rounds) and 0 native allocations (Rust FFI test).

Bench kernels added (medians on a busy machine, 0 managed bytes per call; best samples in parentheses):

| Kernel | 100 nodes | 1,001 nodes | 9,901 nodes |
|---|---:|---:|---:|
| 9 hit-test one point | 0.35 µs | 0.38 µs | 0.76 µs |
| 10 two moves between leaves (6 events) | 0.92 µs | 0.96 µs | 1.66 µs |
| 11 press + release on a leaf (2 events) | 9.4 µs (0.88) | 4.2 µs (0.91) | 1.77 µs (1.50) |

Hit-testing scans siblings from the last one at each level, so the 9,901-node tree (99 panels under the root)
costs more than the small ones; there is no spatial index yet. Other kernels re-measured in the same run were 2–20×
noisier than the increment-2 run on some sizes (for example resize first leaf at 1,001 nodes: 50 µs median, 7.5 µs
best), which is machine load, not a code change: these kernels share no code with the pointer path.

## Document ABI 2: flexbox styles (N1)

Nodes now carry a flexbox style and the document is laid out by `lilyframe_ui::flex`, the Rust port of L5
([rust-ui-flex.md](rust-ui-flex.md)), instead of the fixed boxes of ABI 1. `lf_ui_document_abi_version()` returns 2;
`lf_ui_document_create` refuses 1, like any other version, with `LF_UI_ABI_MISMATCH` and writes nothing; the C# binding
expects 2 and refuses anything else when it opens the module.

### The style record

`lf_ui_style` (440 bytes) holds every field of L5's `LayoutStyle` and the color: ten `uint32` tags (display, direction,
wrap, justify-content, align-items, align-self, align-content, position, overflow, box-sizing), `order`, `rgba`, grow,
shrink, aspect ratio (0 means none), nine `lf_ui_length` (basis, width, height, min and max width and height, row and
column gaps; each a unit tag, a reserved word and a value), and four edge sets (padding, margin and inset as lengths,
border as numbers). Tags are L5's enumeration members in declaration order (`LF_UI_DIRECTION_COLUMN` is 2); the C# test
`StyleEnumerationsListTheLayoutMembersInDeclarationOrder` checks every name and number against `LilyFrame.Layout`.
`lf_ui_op` (520 bytes) is the kind, a field mask, three node references and the style. `LF_UI_FIELD_*` has one bit per
style member (28 bits; `RGBA`, bit 11, is the only one that never runs layout): an insert carries all of them, a patch
any subset.

A zero-filled record is not the CSS initial style: a zero length is `AUTO`, so its margins are auto, its shrink is 0 and
its `align_items` is `AUTO`, which is invalid. The header spells the initial style out; C# has `UiStyle.Initial`, equal
field for field to `new LayoutStyle()` (tested).

Validation fails closed, at two levels:

- decoding, per operation: `LF_UI_MALFORMED_OPERATION` with the operation index for an unknown tag in any of the ten
  enumerations or a length unit, a nonzero reserved word, an `AUTO` length with a value (compared as bits, so `-0.0`
  too), an unknown mask bit, an insert without every bit, any nonzero bit outside a patch's mask, any style on a move or
  a remove;
- values, on the final tree of the batch, as L5 checks them: `LF_UI_INVALID_NODE` (C# `UiDocumentStatus.InvalidStyle`)
  naming the node, for a non-finite number, a negative grow, shrink, size (points or percent), gap, padding or border,
  a negative or infinite aspect ratio, or `align_items` `AUTO`. Negative margins and insets, zero sizes and percentages
  are valid.

C#: `UiStyle` is a 440-byte blittable record struct with public fields, so a style is written
`UiStyle.Initial with { Width = UiLength.Points(40), Grow = 1 }`; `UiLength`, `UiEdgeLengths`, `UiEdges` and the
enumerations (`UiDisplay`, `UiFlexDirection`, ...) mirror the header. `UiOperation.Patch(target, fields, style)` copies
only the members named by `fields` and zeroes the others, as the ABI requires; an unknown field bit throws. Pinning,
lifetime and the overlap checks are unchanged.

### Layout semantics

- The root is laid out with an indefinite available size, like `LayoutEngine.Calculate(root)` without constraints;
  boxes are absolute scene coordinates.
- Overflow is legal: a child may extend beyond its parent and siblings may overlap. ABI 1 refused a child that overflowed
  its parent's content box with `LF_UI_GEOMETRY_LIMIT`; ABI 2 uses that status only for a box beyond
  `LF_UI_MAX_COORDINATE` (1e9) or a non-finite one, and names the node.
- `display: none` nodes keep their place in painter order with empty boxes, as in L5, and are not laid out.
- Depth: 128 levels including the root, as before (`LF_UI_DEPTH_LIMIT`). The pass recurses once per level: about
  0.5 MB of stack for 128 levels in a release library, 1.4 MB in a debug one (stated in the header).
- Hit-testing: the topmost node is the last one in painter order whose box contains the point (half-open boxes, as
  before). Since children may lie outside their parent, the search walks children from the last one and prunes by each
  subtree's bounds (the union of its boxes, kept current by placement) instead of by the parent's box. A hit's hover
  chain is its ancestry, whether or not the ancestors contain the point.

### Incremental layout and transactions

The pass keeps its results in a `flex::pass::Workspace` owned by the document: box records in an arena, layout and
intrinsic-size caches per node keyed by the constraints, and L5's base-size variants (`BasisNode`). A result depends
only on its subtree and its constraints, so a batch invalidates a node and all its ancestors when it changes the node's
layout style or its children (insert, remove, move source and destination), and every other result is reused. A color
change runs no layout. Placement then walks down from the root and enters a subtree only when its root's absolute box,
depth or layout record changed. `placed_count` counts the nodes whose layout the pass computed.

Transactions are unchanged: a batch is staged, validated and laid out, then committed only on success. After any error
the nodes the batch invalidated are invalidated again, so nothing the staged pass cached outlives the rollback.

Records are not freed one by one. When a pool grows past three times what the full layout that opened the current era
used (plus 1,024 entries), the workspace is cleared, a new era starts and the next layout computes everything; that
layout then reserves the whole era's growth, which is what keeps the steady state free of allocations.

Evidence:

- `random_flexbox_batches_lay_out_bit_for_bit_like_the_stateless_engine` (Rust): 400 seeded batches of random flexbox
  styles (inserts, patches of random field subsets, moves, removes) on random trees; after each one, every committed box
  is bit-identical to a fresh stateless `compute_layout` of the same tree. It requires more than 250 accepted and 10
  rejected batches, more than 100 selective layouts and at least one era change. The test-only commit verifier also
  compares every commit of every Rust test with the stateless engine.
- `every_shared_fixture_lays_out_in_the_document_whole_or_node_by_node` and
  `every_shared_fixture_lays_out_through_the_abi` (Rust): all 29 `flex.json` fixtures, inserted at once or node by node,
  through the Rust API and through the C ABI.
- `DocumentLayoutOracleTests` (C#): every fixture goes through `UiStyle` and the ABI, and the scene is compared with the
  actual `LayoutEngine` (tolerance 1e-5, as in L5's tests) and with the fixture; then 12 random trees take 25 random
  batches each. Definite flex boxes are compared with `LayoutEngine` after every commit. The same 312 states
  with the full style distribution are checked against fresh documents built in tree order from the model.
  The UI now follows the browser for intrinsic sizing where L5 differs. For a measured item of width 10 and
  basis 50% in a row of indefinite width, the test checks a row of 10 and a child of 5 (L5 gives a row of 100).
- ABI tests, on both sides: version mismatch (0, 1, 3 and `UINT32_MAX` refused at creation, nothing written), malformed
  style records (every enumeration, units, reserved words, auto with a value, masks), values L5 refuses, buffers too
  small. Workspace tests (`flex/tests.rs`): exact invalidation, the computed set of an incremental layout, eras, zero
  allocations once warm, and that only changed containers walk their children for a content size.

### Changed test expectations

No test was removed. These expectations changed with the semantics:

- `untouched_subtrees_are_neither_placed_nor_emitted` is now `..._computed_nor_emitted`: "placed" means "laid out"
  (a changed node, its ancestors, and children whose constraints changed), and a color change runs no layout. The
  emitted sets are unchanged.
- `an_invalid_resize_found_by_the_selective_pass_rolls_back_and_names_the_node` is now
  `a_final_geometry_error_found_by_the_layout_rolls_back_and_names_the_node`: the error is a box beyond the coordinate
  range, since overflowing a parent is legal; rollback and the named node are checked as before.
- `random_batches_place_only_below_dirty_or_changed_parents_and_emit_exact_diffs` is now
  `random_batches_compute_only_invalidated_nodes_or_children_of_computed_ones_and_emit_exact_diffs`.
- A zero width is valid (L5 accepts it); tests that provoked `GEOMETRY_LIMIT` with an oversized box use twice
  `LF_UI_MAX_COORDINATE`.
- C#: `SelectiveLayoutPlacesAndEmitsOnlyWhatABatchCanChange` is now
  `SelectiveLayoutComputesAndEmitsOnlyWhatABatchCanChange`, with the new counts (a leaf resize computes 3 nodes; a
  panel's padding 2 + 99, since its leaves' containing block changed; a leaf's padding 3, with no command); the failure
  test uses a box beyond the coordinate range instead of an overflowing child; `NativeLifetimeTests` expects
  "document ABI 2" in its message (macOS and Linux only).

### Zero allocation

The guarantees are unchanged: `steady_state_batches_and_reads_allocate_nothing_natively` (Rust, counting allocator, now
with flexbox and geometry-error batches) and `SteadyStateBatchesAllocateNoManagedMemory` (C#, 200 rounds, now with a
`justify-content` change) assert 0 native allocations and 0 managed bytes, and so do the pointer tests. The workspace is
what makes it hold: the pass's stacks are reused and each era reserves its storage when it opens. A batch that grows the
tree past what was reserved may allocate; steady batches do not.

### Measured costs

`examples/RustUiRetainedBench`, 7 samples × 1,000 calls, medians in µs per call (a pair counts as one call), on
Windows 11 x64, AMD Ryzen 7 5700X3D, .NET 10.0.2. The `.sh` wrapper is macOS/Linux only, so the release library and the
bench were built directly. The machine was a desktop in use (CPU load 17–39 % around the runs: audio, browser, Docker),
so these are indicative. ABI 1 is the previous commit (abd0ed0), built from `git archive` and run in the same session.
Managed bytes per call are 0 in every kernel, on both.

| Kernel | ABI 1: 100 / 1,001 / 9,901 nodes | ABI 2: 100 / 1,001 / 9,901 nodes | computed (ABI 2) |
|---|---|---|---:|
| 2 empty batch | 0.10 / 0.10 / 0.05 | 0.13 / 0.05 / 0.05 | 0 |
| 3 recolor one leaf | 0.39 / 0.40 / 0.23 | 0.87 / 0.78 / 0.71 | 0 |
| 4 resize first leaf (pair) | 4.0 / 4.1 / 4.3 | 35 / 60 / 117 | 3 |
| 5 resize first panel (pair; every later box moves) | 1.2 / 40 / 404 | 39 / 156 / 1,198 | 2 |
| 6 insert + remove a leaf (pair) | 1.4 / 1.1 / 1.1 | 29 / 49 / 106 | 2 |
| 7 move a leaf to the front and back (pair) | 4.1 / 4.1 / 4.1 | 36 / 58 / 111 | 2 |
| 8 read the full scene | 0.86 / 9.1 / 88 | 0.87 / 11.5 / 110 | — |
| 9 hit-test one point | 0.29 / 0.35 / 0.60 | 0.46 / 0.52 / 0.88 | — |
| 10 two pointer moves | 0.88 / 0.89 / 1.5 | 1.2 / 1.3 / 1.9 | — |
| 12 centre a panel's leaves and back (pair, new) | — | 35 / 56 / 114 | 2 |

What the numbers say:

- Flexbox costs more per box than fixed boxes, and edits now pay for it. Re-laying out a container runs L5's algorithm
  over all its children (base sizes, automatic minimums, flexible lengths, alignment): about 120 ns per child here,
  against about 20 ns for the fixed-box placement. Changing a leaf re-lays out its parent (98 or 99 children) and the
  root (1, 10 or 99 panels): 35 µs per pair at 100 nodes instead of 4.
- A first version was proportional to the whole tree (412 µs per pair at 9,901 nodes for kernel 4): an item's automatic
  minimum size asks for its content size, which was not cached, so each root layout walked every panel's leaves again.
  Content sizes are now cached like contributions (not for measured nodes, so measurer calls are unchanged), and a
  regression test counts those walks. What remains at 9,901 nodes is about 30 µs of steady work per batch plus the eras:
  there an era ends about every 100 batches (each root layout appends about 200 records) and its full layout costs
  8–10 ms, about 25 µs per batch amortized.
- Kernel 5 moves and emits 9,801 boxes, as in ABI 1, but a slot is now 576 bytes instead of about 136 (a node carries
  its 416-byte flexbox style), and commit copies every touched slot: about 5.6 MB per batch instead of 1.3 MB. That is
  the likely main cause of the 3× (not profiled further).
- Reads, hit-tests and pointer events cost about the same; hit-testing pays for a bounds check per subtree.

Next for cost, by expected gain: keep styles out of the slot (an arena journaled only when a style changes), so that
placement and commit copy small nodes again; compact the workspace pools when an era ends instead of laying everything
out again; reuse a container's previous child records when their boxes did not change.

## Document ABI 3: measured leaves and the measure callback (N1)

A node can now be a measured leaf, text or an image, whose content box the host sizes, as L5's `IContentMeasurer`
sizes a `LayoutNode` with a measurer: the same requests (`MeasureRequest`: an `Undefined`, `Exactly`, `AtMost` or
`MinContent` axis each way), measured again after flexing and after a max-width, and the same validation (finite,
nonnegative). `lf_ui_document_abi_version()` returns 3; creation refuses 1, 2 and anything else with
`LF_UI_ABI_MISMATCH` and writes nothing.

### The decision: a callback, measured against pending requests

The brief asked for two designs to be measured before choosing:

- **callback**: the host passes a function to `apply`, and the pass calls it when it needs an answer;
- **pending requests**: `apply` stops with the requests it needs, the host answers them, and the batch is applied again
  until it needs nothing new.

The second one was built in-process, without FFI, with every advantage: each round answers what it knows and gives a
placeholder (0 × 0) for the rest so that it collects every request it can reach, then everything a placeholder may have
touched is forgotten (the nodes the round computed, and each asked leaf with its ancestors, whose cached content sizes a
placeholder can reach without a layout), the round is rolled back, and the host's answers are kept in a map with no
size limit. Both strategies commit the same boxes on every step. `measurement_strategies`
(`cargo test --release --lib measurement_strategies -- --ignored --nocapture`, in `retained/measured_tests.rs`) runs
both on the same documents: a column page of wrapping rows of texts that is built, narrowed six times (every text gets
new widths), then has one text changed five times. Windows 11 x64, Ryzen 7 5700X3D, release, a desktop at 12–18 % CPU.

| Step | 211 nodes: callback | pending requests | 2,051 nodes: callback | pending requests |
|---|---|---|---|---|
| build | 1,000 calls, 689 µs | 4 rounds, 1,800 requests, 2,512 µs | 10,000 calls, 6.1 ms | 4 rounds, 18,000, 19.1 ms |
| narrow the page (median of 6) | 400 calls, 273 µs | 3 rounds, 800, 857 µs | 3,994 calls, 2.3 ms | 3 rounds, 7,775, 9.2 ms |
| change one text (median of 5) | 5 calls, 15.5 µs | 4 rounds, 10, 114 µs | 5 calls, 33.7 µs | 4 rounds, 10, 406 µs |

The callback wins on every step, and the reasons are structural, not tuning:

- **Answers depend on answers.** L5 asks max-content, then min-content (the automatic minimum), then an exact width
  once the line is flexed, then a height for it. Pending requests needs one round per link of that chain: 3 or 4
  rounds, each a full staging and layout of what the batch touched.
- **Placeholders invent work.** A round laid out with placeholders reaches constraints the real answers never produce:
  the build asked the host 80 % more requests than the callback (1,800 against 1,000), all of them text shaping that is
  thrown away.
- **No call per node per layout either way.** The document keeps the answers (below), so a batch asks only what is
  new: 5 requests for a changed text, none for a resize it has seen. The per-call FFI cost is therefore paid only on
  real measurements, where the host's text shaping dominates.

Pending requests would only win for a host that cannot answer synchronously (a measurer on another thread or in
another process); such a host can still drive the callback ABI by measuring ahead of `apply`.

### Contract

- `lf_ui_style` gains `content_kind` (`LF_UI_CONTENT_NONE` or `_MEASURED`), a reserved word and a 64-bit `content`
  key (456 bytes in all; `lf_ui_op` is 536). `LF_UI_FIELD_CONTENT` (bit 28) sets both; `LF_UI_FIELD_ALL` is
  `(1 << 29) - 1`. The key names the content for the host: the document keeps the answers for a leaf until its style or
  its key changes, so changed content gets a new key (a revision counter in some bits, for example).
- `lf_ui_document_apply(..., lf_ui_measure_fn measure, void *measure_context, lf_ui_batch_result *out)`. The callback
  receives `count` 56-byte `lf_ui_measure_request` (node identity, content key, width and height axes: mode, reserved,
  size of the content box) and writes as many 16-byte `lf_ui_size`; it returns how many it wrote. `count` is 1 today;
  the array form lets a later version batch independent requests without changing the signature.
- It is called only during `apply`, synchronously, on the calling thread, and only for requests the document has not
  answered for that content. It must be deterministic for a key and return normally.
- Validation fails closed: an unknown content tag, a nonzero reserved word (checked whatever the mask), a key with
  `CONTENT_NONE`, content bits outside a patch's mask are `LF_UI_MALFORMED_OPERATION`. A measured node with children
  in the final tree is `LF_UI_INVALID_NODE` (L5: a measured node must be a leaf). A batch that has to measure a leaf
  without a callback, or whose callback returns another count than asked, is `LF_UI_MEASUREMENT_FAILED` (29); a
  non-finite or negative size is `LF_UI_INVALID_MEASUREMENT` (30). Both name the leaf in `error_node` and commit
  nothing.
- Re-entrancy: every call on the same document from inside its callback returns `LF_UI_REENTRANT_CALL` (31) with an
  empty result, and a destroy is ignored. The handle keeps a `busy` flag beside its state, which sits in an
  `UnsafeCell`, so the refused call never forms a second reference to the state.

### The document side

- `retained::Style` gains `content: Option<u64>`; `UiDocument::apply_batch_with(revision, operations, measurer)` takes a
  `retained::Measurer` (`measure(node, content, request) -> Option<Size>`), which the pass sees as a
  `flex::ContentMeasurer`. A content or layout-style change invalidates the leaf and its ancestors; a color does not.
- The flex workspace keeps the measurer's answers per leaf, keyed by the request (both modes and sizes as bits), most
  recently used first, eight at most. They outlive eras: an era copies the live ones into a spare pool and swaps, so
  laying everything out again asks the host nothing it answered. A cache hit is what L5 would have computed: a measurer
  is deterministic by contract, and L5's own caches only skip calls the same way.
- The commit verifier lays the committed tree out again with a test measurer (a pure function of the key), so every
  commit and rollback of every test with measured leaves is still checked against the stateless engine.

C#: `UiStyle.ContentKind` and `UiStyle.Content`, `UiStyleFields.Content`, `UiMeasureRequest`, `UiMeasureAxis`,
`UiSize`, and `IUiMeasurer { UiSize Measure(in UiMeasureRequest request); }`. `RustUiDocument.Apply(..., IUiMeasurer?,
out UiBatchResult)` passes an `[UnmanagedCallersOnly]` trampoline (a function pointer, no delegate, no `GCHandle`); the
measurer of the running `Apply` is found through a thread-static field that is saved and restored, so a measurer may
apply another document. An exception thrown by the measurer is caught in the trampoline (it cannot cross into native
code), the batch rolls back with `MeasurementFailed`, and `Apply` rethrows it. While a measurer runs, every member of
that document, `Dispose` included, throws `InvalidOperationException`. Pinning and lifetime are unchanged.

### Tests

- Rust (`retained/measured_tests.rs`): every measurer test of `IntrinsicAndSizingTests.cs` through the document
  (automatic minimums and overflow, zero minimum, specified and max sizes, shrink weights, remeasuring after flexing,
  column stretch, a measured root with a max-width, percentages, the transferred aspect suggestion, nested minimums, the
  host told the node, key and constraint); answers reused until the content changes, and a batch that needs none needs
  no measurer; the leaf rule; a host that fails or answers NaN, infinity or negative sizes; 400 seeded random batches
  with measured leaves (random keys, patches of random field subsets including content, moves, removes), each commit
  checked against the stateless engine, and the host never asked a request it already answered (checked for every
  leaf that never exceeded eight distinct requests).
- Rust (`flex/tests.rs`): a workspace asks each request once, answers outlive eras, a changed leaf alone is asked
  again; a warm workspace with measured leaves allocates nothing.
- Rust FFI (`ffi/document/measure_tests.rs`): a real `extern "C"` callback with a context, one request per call, the
  same boxes as the Rust API; no answer and a wrong count (`MEASUREMENT_FAILED`), NaN and negative sizes
  (`INVALID_MEASUREMENT`), nothing written; every export called from inside the callback refused, the destroy ignored,
  the document intact; malformed content records; versions 1 and 2 refused; zero native allocations in steady state
  with the callback still called for changed text.
- C# (`DocumentMeasurementTests`): each L5 measurer behaviour through the binding, compared box by box with the actual
  `LayoutEngine` on the same `LayoutNode` tree (16 trees), the host asked the same distinct requests as L5's measurer,
  L5's `TextContent` behind a content key; a real text measurer (monospace, greedy word wrapping, through L5's
  `ITextMeasurer`) on a card that is built, narrowed, widened (no host call) and edited (only the edited leaf asked),
  matching `LayoutEngine` each time; NaN, infinite and negative answers, no measurer, a throwing measurer (rethrown,
  nothing committed), every member called from inside the measurer, another document used from it; wrong answer
  counts through the raw ABI; zero managed allocations over 200 rounds of resizes and text changes.
- The header compiles with MSVC (`/std:c11 /W4 /WX`) with all 45 static asserts of `c_abi_smoke.c`, which also sizes
  a measured leaf through a C callback (that program runs on macOS and Linux only).

### Zero allocation

Kept, and extended to measured leaves: the native steady-state test (resizes and text changes, the callback still
called) counts 0 allocations, and the C# one 0 managed bytes. The answers' pool is reserved with the other pools when
an era opens; the spare pool used by the era's copy is reserved to the same capacity.

### Measured costs

The bench (`examples/RustUiRetainedBench`, same machine and settings as above, CPU 12–18 % during the run) gains three
kernels on text pages (a column of wrapping rows of paragraphs that grow), with a managed measurer behind the
callback. Medians per pair; 0 managed bytes per call in every kernel.

| Kernel | 100 nodes | 1,001 nodes | 9,901 nodes | host calls per pair |
|---|---:|---:|---:|---:|
| 13 recolor a paragraph | 0.78 µs | 0.75 µs | 0.78 µs | 0 |
| 14 resize the first row and back (answers kept) | 99 µs | 231 µs | 1,313 µs | 0 |
| 15 change a paragraph's text and back | 75 µs | 119 µs | 190 µs | 10 |

The fixed-box kernels did not move (resize a leaf: 37 / 56 / 111 µs per pair). Kernel 14 makes no host call; at 9,901
nodes it costs what kernel 5 costs, for the same reason: the first row changes height, so the 98 rows below it move,
and every moved slot (576 bytes, the node carries its style) is copied at commit.

### Styles beside the arena (a performance fix)

The first fix listed after document ABI 2: a node no longer carries its style. Styles sit in two arrays beside the
staged and committed arenas, journaled by their own list (`restyled`): commit and rollback copy a style only when a
batch set it, while every node a batch moves or re-places is still copied whole, now 152 bytes instead of 576. A full
scene read walks the smaller slots too. Nothing else changed (the commit verifier checks every commit and rollback of
every test against the stateless engine, styles included), and `a_slot_does_not_carry_its_style` keeps the slot smaller
than a style.

Same bench, same binary, the previous commit's library and this one run back to back, twice in opposite orders
(CPU 16–57 %, so the order matters; both orders agree). Medians per call, µs:

| Kernel | before → after (first run) | before → after (second run) |
|---|---|---|
| 5 resize the first panel, 9,901 nodes (every later box moves) | 1,492 → 1,136 | 1,483 → 1,148 |
| 5 resize the first panel, 1,001 nodes | 150 → 128 | 154 → 128 |
| 14 resize the first text row, 9,901 nodes (answers kept) | 1,535 → 1,229 | 1,513 → 1,078 |
| 8 read the full scene, 9,901 items | 186 → 94 | 137 → 90 |
| 4 resize a leaf, 9,901 nodes | 116 → 112 | 125 → 111 |
| 15 change a text, 9,901 nodes | 197 → 197 | 233 → 226 |

A batch that moves thousands of boxes is 20–30 % cheaper, and a full read 35–50 %; batches that move few boxes do not
change. What remains in kernel 5 is the placement walk and the 9,801 updates themselves. Next for cost: compact the
workspace pools when an era ends instead of laying everything out again, and reuse a container's previous child records
when their boxes did not change.

## Document ABI 4: paint, text leaves and the display list (N1)

Styles gain paint (border color, corner radii, text color) and text leaves the document sets in its own fonts; the
batch's UTF-8 travels with `lf_ui_document_apply`; `lf_ui_document_read_paint` writes the display list a renderer
draws. `lf_ui_style` is 536 bytes and `lf_ui_op` 616; ABIs 1 to 3 are refused. See
[rust-ui-paint.md](rust-ui-paint.md).

## Document ABI 5: input (N1)

Hit-testing follows the display list (clips, rounded corners, `display: none`); pointer events gain `PRESS`,
`RELEASE` and `CLICK`, and the bubbling ones (`DOWN`, `UP`, `MOVE`, `CLICK`) their propagation paths in a second
buffer (`lf_ui_pointer_event` 80 bytes, `lf_ui_pointer_result` 24); `lf_ui_document_node_states` reports hover and
press. The paint structures of ABI 4 are unchanged; ABIs 1 to 4 are refused. See [rust-ui-input.md](rust-ui-input.md).

## Document ABI 6: focus and keyboard (N1)

Styles gain a semantic block under its own mask (`lf_ui_op.semantics`): focus and tab index, role and accessibility
states, a label range reserved for ABI 7 (`lf_ui_style` 560 bytes, `lf_ui_op` 648). The document focuses one node:
Tab order as HTML's, a first button down focuses, key batches (`lf_ui_document_key_events`) route keys to the focus
with bubbling paths. ABIs 1 to 5 are refused. See [rust-ui-focus.md](rust-ui-focus.md).

## Document ABI 7: the accessibility tree (N1)

The label range of the semantic block names a node (`LF_UI_SEMANTIC_LABEL`), and
`lf_ui_document_read_accessibility` writes the accessibility tree (roles, names, states, bounds, parents) a host hands
to the platform. Structures of ABI 6 are unchanged; ABIs 1 to 6 are refused. See
[rust-ui-accessibility.md](rust-ui-accessibility.md).

## Document ABI 8: positioning

`LF_UI_POSITION_STATIC` (2) is CSS's `position: static`: in flow, insets ignored, and not a containing block. An
absolute box is laid out in the padding box of its containing block, the nearest ancestor that is not static, or the
root when there is none (the containing block of last resort; a host that wants the viewport makes the root its
size). Its insets and percentages refer to that box; its bounds stay relative to its parent's border box, as every
box's do. Without insets it keeps its static position, measured in its parent: where it would have been in a block
flow, or from a flex parent's alignment. Relative (0, still the initial value) and absolute (1) boxes are containing
blocks as before, so a document that never says static lays out as with ABI 7. Structures are unchanged; ABIs 1 to 7
are refused (in 7 every box was a containing block).

The pass keeps its invariant that a result depends only on its subtree and constraints: a static box leaves its
absolute children as pending records (with their static block position), marks itself as holding some, and the
containing block, once laid out, replaces the records on the way down with copies in which those boxes are laid out
(the others are shared). Caches, eras, the incremental document and its exact diffs are unchanged; the random
documents of the workspace, retained-document, paint, hit-testing and FFI tests draw static and absolute boxes.

## Document ABI 9: scrollbars

`lf_ui_style` gains `double scrollbar_width` at offset 560 (568 bytes; `lf_ui_op` 656, its semantics mask at 648),
under `LF_UI_FIELD_OVERFLOW` (C#: `UiStyle.ScrollbarWidth`). `overflow: scroll` reserves it on both axes (the vertical
bar from the width, the horizontal bar from the height); `overflow: auto` lays the box out without it, then again
with a bar when its children go past its padding box less its scrollbars (in-flow children with the end padding;
what overflows above or to the left counts for nothing). Given sizes keep their size, automatic sizes grow by it,
and absolute boxes are contained by the padding box less the scrollbars. 0 (the initial value) lays out as ABI 8.
With 15 px given to every box (a local experiment): Taffy fixtures 817 -> 829 of 850, WPT css-flexbox 311 -> 318
of 339, no regression. The C# `LilyFrame.Layout` has no scrollbars.

## Document ABI 10: block alignment and flow roots

The two reserved words of `lf_ui_style` take a meaning; the structures keep their sizes (568 and 656 bytes):
`justify_items` (offset 444, patched with `LF_UI_FIELD_ALIGN_ITEMS`; C# `UiStyle.JustifyItems`) and `justify_self`
(offset 508, with `LF_UI_FIELD_ALIGN_SELF`; `UiStyle.JustifySelf`), each `LF_UI_JUSTIFY_SELF_*` (auto, normal,
stretch, start, end, center) or-ed with `LF_UI_JUSTIFY_SELF_SAFE`. In block layout (CSS Box Alignment 3 §6.1), a
block-level box's `justify-self`, or its container's `justify-items` for `auto`, set to start, end or center gives
an auto width its content's width and places the margin box in the line; without `safe` it may overflow the
line's start (Chromium's default in block layout); auto margins take the free space first. Flex items ignore
them. `LF_UI_DISPLAY_FLOW_ROOT` (3; `UiDisplay.FlowRoot`) is a block container that starts a formatting context
(no margin collapses through it). Document ABIs 1 to 9 are refused. The C# `LilyFrame.Layout` lays a flow root
out but has no justification.

## Document ABI 11: text

`lf_ui_style` gains four words at its end (584 bytes; `lf_ui_op` 672, its semantics mask at 664), all under
`LF_UI_FIELD_CONTENT` with the other text fields and zero unless the node is a text leaf:

| Offset | Field | C# | Values |
|---|---|---|---|
| 568 | `white_space` | `UiStyle.WhiteSpace` | `LF_UI_WHITE_SPACE_NORMAL` (0), `_NOWRAP` (1): spaces collapse in both; `nowrap` never breaks, so min-content, max-content and fit-content are all its one line (`Exactly` keeps its size) |
| 572 | `text_align` | `UiStyle.TextAlign` | `LF_UI_TEXT_ALIGN_START` (0), `_END`, `_CENTER`, `_JUSTIFY` (3): where each line goes in the content box; justified lines but the last fill it, the room shared by the collapsed spaces between their words (a zero-width space is no opportunity); a line wider than the box is at the start |
| 576 | `line_height_unit` | `UiStyle.LineHeightUnit` | `LF_UI_LINE_HEIGHT_NORMAL` (0, `line_height` +0.0), `_NUMBER` (1: `line_height` × `font_size`, so 0 is lines of no height), `_LENGTH` (2: `line_height` itself) |
| 580 | `reserved` | private | zero |

`letter_spacing` may now be negative (at most `LF_UI_MAX_COORDINATE` in magnitude): characters move closer, and a
word or a line that would be narrower than nothing takes no room. `text_align` is paint only: a patch that changes
nothing else of a text leaf advances the scene and the display list but lays nothing out (the layout cache keys on the
text without its alignment). The display list's text lines start at their alignment's offset (`lf_ui_paint_command.rect`
x), a justified line is as wide as the content box, and the glyphs are placed accordingly. Malformed: an unknown
white space, alignment or unit, a `normal` line height with a value, a nonzero reserved word, or any of these on a node
that is not a text leaf. Document ABIs 1 to 10 are refused (in 10 a line height of 0 was `normal`).

The C# `UiStyle.SetText` keeps reading a `UiTextStyle` as the text ABI does (a line height of 0 is `normal`, so it
sets `LineHeightUnit` to `Normal`, else `Number`), so existing hosts lay out as before; lines of no height are
`LineHeightUnit = Number` with `LineHeight = 0`. The text ABI (`lf_ui_text_style`, version 1) is unchanged but for
accepting negative letter spacing; a host measuring `nowrap` text itself measures it as max-content. The header
compiles with MSVC (`/std:c11 /W4 /WX`) with the 71 static asserts of `c_abi_smoke.c`.

No layout changes for a document that sets none of the new fields: the host bench (compiled at `bb8643d8`, Edge 158)
still matches 840 of 850 Taffy fixtures and 324 of 339 WPT pages, the same ones, and the core's six timings are
within noise of `bf29e24`'s. The bench gains from it once its compiler maps `white-space: nowrap`, `text-align`,
negative `letter-spacing` and `line-height: 0` to these fields.

## Document ABI 12: paint order

`lf_ui_style` grows by 8 bytes (592; `lf_ui_op` 680, its semantics mask at 672): its reserved word becomes
`z_index_kind` (offset 580: `LF_UI_Z_INDEX_AUTO` 0, `LF_UI_Z_INDEX_INTEGER` 1), followed by `z_index` (584, int32,
zero for auto) and a reserved word (588), both under `LF_UI_FIELD_POSITION` (C#: `UiStyle.ZIndexKind`,
`UiStyle.ZIndex`, `UiStyle.SetZIndex(int?)`). They are paint and hit-testing only: patching them lays nothing out.

The display list and hit-testing follow CSS 2 Appendix E. A stacking context is the root, or a positioned box or a
flex item (Flexbox §5.4) with an integer `z-index`. It paints its own box; its contexts with a negative `z-index`,
from the lowest (tree order for equal ones); its in-flow boxes that are not positioned, in tree order; its positioned
boxes with `z-index` auto and its contexts at 0, in tree order (a positioned box with the in-flow boxes inside it, the
positioned ones inside it following); its positive contexts, from the lowest. A box painted away from its ancestors
keeps their clips (each clipping ancestor's `PUSH_CLIP` comes again around it, only when something is painted there).
Hit-testing runs the same walks backwards, still pruned by subtree bounds. A document whose boxes are all positioned
(the core's initial `position` is relative) or all static, without `z-index`, paints and hit-tests as with ABI 11;
the scene (`lf_ui_document_read_scene`) stays in tree order. Not yet: opacity's stacking context, floats and inline
content in the order, flex items as atomic inline-blocks.

Malformed: an unknown kind, or an auto z-index with a value. Document ABIs 1 to 11 are refused. The painter and the
hit test allocate nothing; they skip the layer walks when no committed style has a `z-index`. A seeded test compares
360 display lists of random documents (static, relative and absolute boxes, z-indexes from -2 to 2, clips, text) with
an independent painter that builds each context's lists and sorts them, command by command with the clips in force;
the header compiles with MSVC (`/std:c11 /W4 /WX`) with the 72 static asserts of `c_abi_smoke.c`.

## Document ABI 13: inline formatting

Structures are unchanged (`lf_ui_style` 592 bytes, `lf_ui_op` 680); three display tags, a content kind and the text
fields of a container are new. A block container (`BLOCK` or `FLOW_ROOT`) lays each run of its consecutive
inline-level children out in line boxes (`rust-ui-inline.md`):

| Tag | Value | C# | What it is |
|---|---|---|---|
| `LF_UI_DISPLAY_INLINE` | 4 | `UiDisplay.Inline` | `display: inline`: a text leaf's words flow and break in the line; a box with children is an inline box whose own inline-level children flow in its place |
| `LF_UI_DISPLAY_INLINE_BLOCK` | 5 | `UiDisplay.InlineBlock` | a `FLOW_ROOT` that is one unbreakable box in the line, its margin box on the baseline |
| `LF_UI_DISPLAY_INLINE_FLEX` | 6 | `UiDisplay.InlineFlex` | a `FLEX` container that is one unbreakable box in the line |
| `LF_UI_CONTENT_BREAK` | 3 | `UiContentKind.Break` | a forced line break (`<br>`): a leaf, `content` zero and its text range empty; its other text fields, when set, are its font (its line holds that font's line box; its box is that font's content area at the end of its line's text) |

A measured leaf, or an `INLINE` leaf with a size of its own (a width, a height or an aspect ratio: a replaced
element), is one unbreakable box too; an `INLINE` leaf without one is an empty inline box, placed where its line puts
it (on no line, where an empty line would start, with no size: the middle of a centered container). A flex container
blockifies its items: `INLINE`, `INLINE_BLOCK` and `INLINE_FLEX` lay out there as `BLOCK`, `FLOW_ROOT` and `FLEX`.
Absolutely positioned boxes are out of flow, and may sit between inline-level siblings without ending their run.

A container's text fields (content `LF_UI_CONTENT_NONE`, its text range empty) are its strut and the alignment of
its lines: `font` (a document font, or 0 for no strut), `font_size`, `line_height` with `line_height_unit` start every
line it lays out at the height of an empty line in that font, as CSS's line boxes do (C#: `UiStyle.SetStrut`), and
`text_align` places its lines (a text leaf's own `text_align` places the lines of its own box only, when it is not in
a line). `letter_spacing` and `white_space` are kept but change nothing there. All zero, the usual case, is no strut,
as before. Unlike a text leaf's alignment, a container's is layout: it moves the inline boxes of its lines. An inline
box's text fields are its own font the same way: the lines its edges are on hold its line box, and its background and
borders go around its content area.

Validation: a strut's font must be one of the document's (`LF_UI_INVALID_FONT`) and its text style valid as a text
leaf's when its font is not 0; a break has no children (`LF_UI_INVALID_STYLE`). Malformed: a text range on a node that
is not a text leaf, an unknown display, content kind, white space, alignment or line height unit. Document ABIs 1 to
12 are refused (in 12, a container's text fields had to be zero).

The display list keeps one `TEXT` command per text leaf and line, its glyphs where the line put them; the scene and
hit-testing use the boxes the lines gave each node (a text leaf's box is the union of its words' content areas, an
inline box's the union of its fragments, as wide as its content but as tall as its own font's content area with its
padding and borders). An inline box's left and right margins, borders and padding
take room where it starts and ends, and its background and borders are painted per line (`box-decoration-break:
slice`; `rust-ui-inline.md`). Not yet: an inline-block's last-line baseline (`vertical-align` came with ABI 14).
The header compiles with MSVC (`/std:c11 /W4 /WX`) with the 73 static asserts of `c_abi_smoke.c`.

## Document ABI 14: vertical-align

`lf_ui_style` grows by 8 bytes (600; `lf_ui_op` 688, its semantics mask at 680): its reserved word becomes
`vertical_align` (offset 588) and it gains `vertical_align_value` (592, a double), both under
`LF_UI_FIELD_ALIGN_SELF` with `align_self` and `justify_self` (the box's own alignment). C#: `UiStyle.VerticalAlign`
(`UiVerticalAlign`), `UiStyle.VerticalAlignValue`, `UiStyle.SetVerticalAlign(align, value)`.

| Tag | Value | Where an inline-level box goes (CSS 2.1 §10.8.1) |
|---|---|---|
| `LF_UI_VERTICAL_ALIGN_BASELINE` | 0 | its baseline on its parent's (the initial value) |
| `_SUB` / `_SUPER` | 1 / 2 | lowered / raised by a fifth / a third of the parent's font size and a pixel (Blink's) |
| `_TEXT_TOP` / `_TEXT_BOTTOM` | 3 / 4 | its top / bottom at the top / bottom of the parent's content area |
| `_MIDDLE` | 5 | its middle at the parent's baseline plus half the parent's x-height |
| `_TOP` / `_BOTTOM` | 6 / 7 | with what it holds, at the line box's top / bottom, once the rest has set the line's height (a taller one grows the line) |
| `_LENGTH` | 8 | raised by `vertical_align_value` |
| `_PERCENT` | 9 | raised by `vertical_align_value` percent of its own line height |

The parent is the inline box it is in, or its block container; the parent's font is its strut (`text` fields of a
NONE node; an inline box without one aligns its children to its own parent's). Fonts carry no x-height in the text
ABI, so it is half the font size, CSS's fallback (Arial's is 0.519 em, Times's 0.448: at 16 px a middle-aligned box
is 0.15 px (Arial) or 0.42 px (Times) from where a browser using the font's own x-height puts it). A box's own line height (for percentages) is its strut's, zero without
one. An inline box moves its content with it; text runs align on their own (a text leaf's `vertical_align` is its
element's). In a flex container it changes nothing (items are blockified). Keywords take `vertical_align_value`
+0.0 (malformed otherwise); a length or percentage must be finite (`LF_UI_INVALID_STYLE`).

ABI 14 also gives `white_space` four values (C# `UiWhiteSpace`): `LF_UI_WHITE_SPACE_PRE` (2), `_PRE_WRAP` (3),
`_PRE_LINE` (4) and `_BREAK_SPACES` (5), CSS Text 3's (`rust-ui-text.md`): spaces and tabs kept (`PRE`,
`PRE_WRAP`, `BREAK_SPACES`) or collapsed (`PRE_LINE`), every newline a forced break, an empty text one empty line
(a text field's), and lines that wrap except in `PRE`. A text leaf's display list still has one `TEXT` command a
line, empty lines included (no glyph); kept spaces have no glyph. On a container (its strut) the value changes
nothing. Document ABIs 1 to 13 are refused. The header compiles with MSVC (`/std:c11 /W4 /WX`) with the 75 static
asserts of `c_abi_smoke.c`.

## Document ABI 15: tables

`lf_ui_style` grows by 40 bytes (640; `lf_ui_op` 728, its semantics mask at 720) with the table fields at its end, all
under `LF_UI_FIELD_DISPLAY` (a box's table properties go with its display):

| Offset | Field | C# | Values |
|---|---|---|---|
| 600 | `table_layout` | `UiStyle.TableLayout` | a table's `LF_UI_TABLE_LAYOUT_AUTO` (0) or `_FIXED` (1) |
| 604 | `border_collapse` | `UiStyle.BorderCollapse` | a table's `LF_UI_BORDER_SEPARATE` (0) or `_COLLAPSE` (1) |
| 608, 616 | `border_spacing_x`, `_y` | `UiStyle.BorderSpacingX`, `Y` | a table's `border-spacing`, finite, at least 0 |
| 624 | `caption_side` | `UiStyle.CaptionSide` | a caption's `LF_UI_CAPTION_TOP` (0) or `_BOTTOM` (1) |
| 628 | `column_span` | `UiStyle.ColumnSpan` | a cell's `colspan`, a column's or column group's `span`; 0 is 1, at most 1000 |
| 632 | `row_span` | `UiStyle.RowSpan` | a cell's `rowspan`; 0 is 1, at most 65534 |
| 636 | `reserved` | private | zero |

Display tags 7 to 16: `LF_UI_DISPLAY_TABLE`, `_INLINE_TABLE` (an inline-level table), `_TABLE_ROW_GROUP`,
`_TABLE_HEADER_GROUP`, `_TABLE_FOOTER_GROUP`, `_TABLE_ROW`, `_TABLE_CELL`, `_TABLE_CAPTION`, `_TABLE_COLUMN`,
`_TABLE_COLUMN_GROUP` (C# `UiDisplay.Table` … `TableColumnGroup`, `UiTableLayout`, `UiBorderCollapse`,
`UiCaptionSide`). A cell's `vertical_align` (ABI 14) places its content in its row. A cell or a caption is a block
container that starts a formatting context; a row group, a row, a column or a column group outside a table lays out
as a block. Anonymous table boxes are the host's: cells go in rows, rows in a row group or a table. Malformed: an
unknown tag, a span past its limit, a nonzero reserved word, or any of these outside the display mask. Document ABIs
1 to 14 are refused. The header compiles with MSVC (`/std:c11 /W4 /WX`) with the 77 static asserts of
`c_abi_smoke.c`.

The table layout (`rust-ui-tables.md`): the grid from rows, cells and spans, column widths from the cells' min- and
max-content as Chromium's auto layout shares them, rows from the cells laid out at their columns' widths, border
spacing, captions and cells' vertical alignment; `table-layout: fixed` (a table with a width); collapsed borders,
each edge as wide as the widest border on it, a cell laid out with half of it and drawing its own border centred on its
edges (its `BORDER` rect its box grown by half its widths).

## Document ABI 16: grids

`lf_ui_style` grows by 112 bytes (752; `lf_ui_op` 840, its semantics mask at 832) with the grid fields at its end,
all under `LF_UI_FIELD_DISPLAY`. A grid container's track lists and areas are strings of the batch's text, as a text
leaf's string or a label: an offset and a length (0 and 0 for none); the document holds them.

| Offset | Field | C# | Values |
|---|---|---|---|
| 640, 644 | `grid_template_columns_offset`, `_length` | `UiStyle.GridTemplateColumnsOffset`, `Length` | a track list |
| 648, 652 | `grid_template_rows_offset`, `_length` | `UiStyle.GridTemplateRowsOffset`, `Length` | a track list |
| 656, 660 | `grid_template_areas_offset`, `_length` | `UiStyle.GridTemplateAreasOffset`, `Length` | template areas |
| 664, 668 | `grid_auto_columns_offset`, `_length` | `UiStyle.GridAutoColumnsOffset`, `Length` | auto tracks (none: `auto`) |
| 672, 676 | `grid_auto_rows_offset`, `_length` | `UiStyle.GridAutoRowsOffset`, `Length` | auto tracks |
| 680 | `grid_auto_flow` | `UiStyle.GridAutoFlow` | `LF_UI_GRID_FLOW_ROW` (0) or `_COLUMN` (1), `_DENSE` (2) or-ed |
| 684 | `grid_reserved` | private | zero |
| 688, 704 | `grid_row_start`, `_end` | `UiStyle.GridRowStart`, `End` | a grid item's lines (`lf_ui_grid_line`) |
| 720, 736 | `grid_column_start`, `_end` | `UiStyle.GridColumnStart`, `End` | |

`lf_ui_grid_line` (16 bytes, C# `UiGridLine`): `kind` (`LF_UI_GRID_LINE_AUTO` 0, `_LINE` 1, `_SPAN` 2), `integer`
(int32), `name_offset` and `name_length` (a name in the batch's text; 0 and 0 for none). `AUTO` has integer 0 and no
name; `LINE` is the integer-th line (negative from the end), never 0 without a name, and with a name the integer-th
line so named (0 the name alone, CSS's `<custom-ident>`); `SPAN` spans integer tracks (at least 1), and with a name
up to the integer-th line so named (0 meaning 1). The integer's magnitude is at most `LF_UI_MAX_GRID_LINE` (10000).
A host sends `grid-row: 2 / span 3` as a `LINE` 2 and a `SPAN` 3, `grid-area: main` as four `LINE`s named `main`
with integer 0, as CSS expands it.

Display tags 17 and 18: `LF_UI_DISPLAY_GRID` and `_INLINE_GRID` (C# `UiDisplay.Grid`, `InlineGrid`).
`LF_UI_JUSTIFY_STRETCH` (6, `UiJustifyContent.Stretch`): a grid's `justify-content: normal`, its auto tracks
sharing the free room; in a grid, `FLEX_START` is `start` and `FLEX_END` `end`; in a flex container `STRETCH` is
`FLEX_START`, as CSS says. A grid's `align-content: normal` is `LF_UI_ALIGN_CONTENT_STRETCH`, its items'
`align-items` and `justify-items` `normal` `STRETCH` and `LF_UI_JUSTIFY_SELF_NORMAL`, as for flex and block.

The strings, CSS's syntax with lengths resolved to pixels (`crate::grid`):

- a track list: `none` (or nothing), else line names (`[a b]`), track sizes and `repeat()`s, separated by white space;
  a track size is a breadth (`<n>px`, `<n>%`, `<n>fr`, `auto`, `min-content`, `max-content`; a bare `0` is `0px`),
  `minmax(<min>, <max>)` (the minimum not in `fr`) or `fit-content(<n>px | <n>%)`; `repeat(<count>, <names and
  sizes>)` with a positive count (at most 10000), `auto-fill` or `auto-fit`, at most one automatic repeat in a list,
  and then every size of the list fixed (a length or a percentage at least at one end, never `fr` as the minimum):
  `[full-start] minmax(100px, 1fr) repeat(auto-fill, [col] 200px) 25% [full-end]`;
- auto tracks: one or more track sizes, no names, no repeat;
- template areas: `none` (or nothing), else double-quoted rows of the same number of cells, a cell a name or a run of
  dots (no area), each name covering a rectangle: `"head head side" "main main side"` (at most 10000 cells);
- a name: a CSS identifier (a letter, `_`, a non-ASCII character, or `-` followed by one of those or by `-`; then
  letters, digits, `_`, `-`, non-ASCII), not `span` nor `auto`.

Numbers are decimal (`12`, `1.5`, `.5`), never negative, never in exponent form. A string the syntax refuses makes
the batch `LF_UI_INVALID_NODE` with the node; a range outside the batch's text, `LF_UI_INVALID_TEXT`. Malformed: an
unknown flow bit or line kind, an integer out of range, a `LINE` 0 or a `SPAN` below 1 without a name, a range with
an offset but no length, a nonzero reserved word, or any of these outside the display mask. The grid layout is
`rust-ui-grid.md`. Document ABIs 1 to 15 are refused. The
header compiles with MSVC (`/std:c11 /W4 /WX`) with the 78 static asserts of `c_abi_smoke.c`.

## Document ABI 17: cursors

`lf_ui_style` grows by 16 bytes (768; `lf_ui_op` 856, its semantics mask at 848) with four fields under the new
`LF_UI_SEMANTIC_POINTER` (8; `LF_UI_SEMANTIC_ALL` is 15): the cursor is the core's to decide, so that every host
(FrogEngine's C#, FrogLight's Rust) only asks its system for the one it is given.

| Offset | Field | C# | Values |
|---|---|---|---|
| 752 | `cursor` | `UiStyle.Cursor` | `LF_UI_CURSOR_INHERIT` (0, its parent's; the root's is `AUTO`), then CSS UI 4's keywords in its order: `AUTO` (1), `DEFAULT`, `NONE`, `CONTEXT_MENU`, `HELP`, `POINTER` (6), `PROGRESS`, `WAIT`, `CELL`, `CROSSHAIR`, `TEXT` (11), `VERTICAL_TEXT`, `ALIAS`, `COPY`, `MOVE`, `NO_DROP`, `NOT_ALLOWED`, `GRAB`, `GRABBING`, `ALL_SCROLL`, `COL_RESIZE`, `ROW_RESIZE`, `N_RESIZE`, `E_RESIZE`, `S_RESIZE`, `W_RESIZE`, `NE_RESIZE`, `NW_RESIZE`, `SE_RESIZE`, `SW_RESIZE`, `EW_RESIZE`, `NS_RESIZE`, `NESW_RESIZE`, `NWSE_RESIZE`, `ZOOM_IN`, `ZOOM_OUT` (36) |
| 756 | `cursor_image` | `UiStyle.CursorImage` | an image the host registered (its URL, its hot spot), 0 for none; the core keeps it and gives it back; it needs a keyword, which stands in for it |
| 760 | `user_select` | `UiStyle.UserSelect` | `LF_UI_USER_SELECT_AUTO` (0), `_NONE`, `_TEXT`, `_ALL`, `_CONTAIN` (4) |
| 764 | `pointer` | `UiStyle.Pointer` | `LF_UI_POINTER_EDITABLE` (1: editable content with its subtree), `_NONE` (2: `pointer-events: none`) |

A node's computed cursor is its own, else its nearest ancestor's, else `auto`, with that node's image (CSS inherits
`cursor`; the core does it, so the host sends each node's own value or `INHERIT`). `lf_ui_document_cursor_at`
(C# `RustUiDocument.CursorAt`) takes points, as `lf_ui_document_hit_test`, and writes one `lf_ui_cursor` (24
bytes: `node`, all zero for none; `cursor`, never `INHERIT` nor `AUTO`; `image`) per point: the node hit-testing
finds there and its computed cursor, `auto` resolved as Chromium's `EventHandler::SelectCursor`: `TEXT` over
editable content (`EDITABLE` on the node or an ancestor) or over a text leaf whose used `user-select` is not
`none`, else `DEFAULT`; over nothing, `DEFAULT`. The used `user-select` is CSS UI 4's: `auto` is `contain` on
editable content, else its nearest ancestor's `none` or `all`, else `text`. A node with `pointer-events: none` is
never hit (hit-testing, pointer events, cursors), its children still can be. Malformed: a keyword past `ZOOM_OUT`, an
image with `INHERIT`, an unknown `user-select` or pointer bit, or any of these outside the mask. Document ABIs 1 to 16
are refused. The header compiles with MSVC (`/std:c11 /W4 /WX`) with the 79 static asserts of `c_abi_smoke.c`.

Not yet: `visibility: hidden` (the core has no visibility), the cursor over a scrollbar (`default`, as Chromium) and
over a link's text (the host's style gives a link `pointer`).

The host bench, rebuilt against this ABI, is unchanged: Taffy 1404 of 1422 (grid 533 of 539), WPT 571; nothing
broken. Rust tests 293, C# 137 of 153 (the 16 known POSIX failures).

Grids as large as Chromium's (no structure changes): a `repeat()` takes any positive count (a count past `u32::MAX`
is `u32::MAX`), and `lf_ui_grid_line.integer` any int32; the layout clamps the lines an item resolves to within
`LF_UI_MAX_GRID_LINE` of the explicit grid's first line, its spans to as many tracks, and the explicit grid to as many
tracks: Chromium's `kGridMaxTracks`, so `LF_UI_MAX_GRID_LINE` is now 10000000 (with ABI 16, counts and magnitudes
past 10000 were refused). A host that clamped at 10000 sends the values as they are. The core holds no structure per
track (`rust-ui-grid.md`, large grids): `repeat(10000000, 1px)` lays out as fast as `1px`. The header has 80 static
asserts. Bench unchanged (Taffy 1404 of 1422, grid 533 of 539, WPT 571); Rust tests 295.

## Document ABI 18: scrolling

No structure changes; two functions, with `lf_ui_scroll` (48 bytes, C# `UiScroll`): `node` (offset 0), `x`, `y`
(16, 24), `max_x`, `max_y` (32, 40); 64 bytes since ABI 52, with `min_x`, `min_y` (48, 56, below). The scroll position is the core's, so that every host (FrogEngine's C#,
FrogLight's Rust) hit-tests, routes events and draws scrolled boxes the same way.

- `lf_ui_document_set_scroll(document, scrolls, count, states, capacity, result)` (C# `RustUiDocument.SetScroll`):
  each entry scrolls its node to its `x` and `y` (`max_x`, `max_y` ignored), in order, each clamped to how
  far the node scrolls; one state per entry comes back (the node, where it is scrolled, how far it scrolls; all zero for
  an identifier naming no live node, which changes nothing). A non-finite offset is `LF_UI_MALFORMED_INPUT` at its entry
  (`error_input`) and changes nothing; buffers and statuses as for hit-testing (at most `LF_UI_MAX_POINTER_INPUTS`
  entries, `states` at least as many).
- `lf_ui_document_scroll_states(document, nodes, count, states, capacity, result)` (C# `ScrollStates`): each node's
  state.

A scroll container is a box whose `overflow` is hidden, scroll or auto (not `clip`, not `visible`: they stay at 0). How
far it scrolls is what its scrollable overflow reaches past its scrollport, right and down (CSS Overflow 3, as
Chromium and as the layout decides `auto` scrollbars): its children's border boxes, the in-flow ones with its end
padding after them, and what their descendants reach while no box clips them, past its padding box less its
scrollbars; what overflows above or to the left cannot be scrolled to. It draws its descendants moved up and left by
its offset; its own box, border and clip stay where they are. Hit-testing (`hit_test`, `cursor_at`, pointer events'
targets and their `local_x`, `local_y`), the display list and the accessibility tree's bounds see the boxes where they
are drawn; `read_scene` keeps them where they are laid out. An offset holds until the host sets another, a batch leaves
it past how far its node scrolls (it is clamped again), or the node is removed. The host draws the display list again
after scrolling (no revision changes). Document ABIs 1 to 17 are refused; the header compiles with MSVC with the 81
static asserts of `c_abi_smoke.c`.

Not yet: scrolling to what overflows the start of a reversed flex axis, a
text leaf's own text scrolling (its long words, its lines past its height: 0), smooth scrolling, scroll snapping,
`scrollIntoView` and keyboard scrolling (the host's: it knows how far each box scrolls).

## Document ABI 19: fixed position

No structure changes: `LF_UI_POSITION_FIXED` (3; C# `UiPosition.Fixed`) is CSS `position: fixed` with the root as the
viewport, as Chromium lays out and paints it (measured in Edge 158):

- out of flow, laid out in the root's padding box whatever its ancestors (a positioned ancestor is not its containing
  block): its insets and percentages refer to the root's; without insets, at its static position, where the layout
  puts it in its parent, whatever any box is scrolled;
- always a stacking context (its `z-index`, else 0), painted in its parent stacking context's order like any;
- drawn, hit (`hit_test`, `cursor_at`, pointer events) and in the accessibility tree where it is laid out: no scroll
  offset of a box it is in moves it (offsets of scroll containers inside it move what they hold), and no clip of a box
  it is in cuts it off but the root's; the display list closes the clips open around it and opens them again after;
- it adds nothing to the scrollable overflow of the boxes it is in.
- in an absolute box that the root lays out (no positioned box between them), it is laid out right after that box,
  at its static position in it.

That last case: WPT CSS2 positioning 335 -> 338 of 417 compiled (`absolute-non-replaced-height-001`,
`absolute-non-replaced-max-height-001`, `abspos-023`), css-position failures 19 -> 16
(`hypothetical-dynamic-change-001`, `-002`, `position-fixed-scroll-nested-fixed`); css-flexbox and Taffy unchanged.

A fixed box inside a clip with no room (a scroll container of no width or height) is neither painted nor hit, which
Chromium paints. Document ABIs 1 to 18 are refused; 82 static asserts. The managed `LilyFrame.Layout` has no fixed
position.

## Document ABI 20: margin-trim

`lf_ui_style` grows by 8 bytes (776; `lf_ui_op` 864, its semantics mask at 856): `margin_trim`
(`LF_UI_MARGIN_TRIM_BLOCK_START` 1, `_INLINE_END` 2, `_BLOCK_END` 4, `_INLINE_START` 8; C# `UiStyle.MarginTrim`,
`[Flags] UiMarginTrim` with `Block` and `Inline` for both edges of an axis) and a reserved zero word, under
`LF_UI_FIELD_MARGIN`: a patch of the margins carries it. An unknown bit or a nonzero reserved word is malformed.

CSS Box 4 `margin-trim` on a block container, as Edge 158 lays out WPT css-box `margin-trim`:

- block-start trims its first in-flow children's top margins, with every margin collapsing with them: the boxes
  collapsing through before its first box that does not, their bottom margins too;
- block-end trims its last in-flow children's bottom margins with every margin collapsing with them, and the boxes
  collapsing through after its last box that does not sit at the content's end, without their margins;
- past its padding and border too (the margins never adjoin its own); its own margins stay, and the boundaries of
  collapsing hold: a descendant's margin that does not collapse with its trimmed child (a border, padding, a height,
  a minimum height above the content, a formatting context of its own) stays.

The inline bits are kept and do nothing yet (they trim flex and grid items). The compiler of the bench does not send
`margin-trim` yet, so its WPT pages are counted when it does. Document ABIs 1 to 19 are refused; 83 static asserts.

## Document ABI 21: floats

`lf_ui_style` grows by 8 bytes (784; `lf_ui_op` 872, its semantics mask at 864): `float_side` (`LF_UI_FLOAT_NONE`,
`_LEFT`, `_RIGHT`; `float` is a C keyword) and `clear` (`LF_UI_CLEAR_NONE`, `_LEFT`, `_RIGHT`, `_BOTH`), under
`LF_UI_FIELD_POSITION`: a patch of the position carries them. C# `UiStyle.Float` (`UiFloat`) and `UiStyle.Clear`
(`UiClear`). A value past the last is malformed.

CSS 2.1 floats in block containers, as Edge 158 lays them out ([rust-ui-floats.md](rust-ui-floats.md)): out of the
flow at their side, at their shrink-to-fit width, as high as they may; line boxes beside them shortened; formatting
context roots and measured content beside them; `clear` below them; a formatting context's root as tall as its
floats. The host maps `inline-start` and `inline-end` by the direction. Document ABIs 1 to 20 are refused; 84 static
asserts.

## Document ABI 22: display: contents

No structure changes: `LF_UI_DISPLAY_CONTENTS` (19; C# `UiDisplay.Contents`) is CSS `display: contents` (CSS Display 3
§2.5), as Chromium lays it out:

- the node has no box of its own: its children are laid out in its place, as its parent's (a flex parent's items, a
  grid's, its block's lines and blocks), and its own box properties (sizes, padding, borders, margins, background,
  position, `z-index`) do nothing;
- it stays in the tree, for events (a pointer event bubbles through it), focus and the accessibility tree, with an
  empty box at the origin, as Chromium's `getBoundingClientRect` gives it (its subtree's bounds are its children's);
- it is painted as nothing, never hit, never a stacking context; what it holds is painted and hit as its parent's
  children are.

The layout sees the tree as boxes do (`retained::Boxes`: a contents node's children in its place); placement gives a
contents node's children the records of the box it is in. A root that is one is laid out as a block. Document ABIs 1
to 21 are refused; 85 static asserts.

## Document ABI 23: size keywords

No structure changes: four `lf_ui_length` units (C# `UiLengthUnit`, `UiLength.MinContent` and the like;
`flex::Length::MinContent`, `MaxContent`, `FitContent`, `Stretch`), value zero, for `width`, `height`, their `min-` and
`max-` and the flex basis; in a margin, a padding, an inset or a gap they are malformed. As Edge 158 sizes them
(CSS Sizing 3 §3.2, CSS Sizing 4 `stretch`):

- `LF_UI_LENGTH_MIN_CONTENT` and `_MAX_CONTENT` (3, 4): the box's min-content or max-content width, its padding and
  borders added, whatever its `box-sizing`; such a width contributes that size to its container's intrinsic sizes;
- `_FIT_CONTENT` (5): its max-content width within the room its containing block leaves (less its margins), never
  under its min-content width;
- `_STRETCH` (6): that room (`-webkit-fill-available`; an absolute box's is its containing block less its insets, an
  auto one counting 0); as a height, a definite containing block's height less the margins, but in a block a margin at
  an edge with no border or padding collapses through it and takes nothing (Taffy `block_height_stretch_margins_*`);
- a box with a ratio and a definite height has the width the ratio gives as its min-content, max-content and
  fit-content widths (`flex-basis: content`, a host's `MaxContent`, WPT `aspect-ratio/flex-aspect-ratio-021`);
- in the block axis the others behave as `auto`, as in Chromium;
- as `min-width` or `max-width` they limit the width (a box sized by its content is laid out again at the limit); as a
  flex basis they give the base size as that width would.

A box whose size reads the room (`fit-content`, `stretch`) is cached by its containing block's size. Document ABIs 1
to 22 are refused; 86 static asserts.

## Document ABI 24: align normal

No structure changes: `LF_UI_ALIGN_NORMAL` (6; C# `UiAlign.Normal`, `flex::Align::Normal`) for `align_items` and
`align_self`, CSS `normal`, as Edge 158 aligns it:

- in a flex line, as `stretch`;
- in a grid area, as `stretch` for a box without a ratio, else at the start; an explicit `stretch` stretches a box with
  a ratio too, its other size then from the ratio (WPT css-sizing `aspect-ratio/grid-aspect-ratio-014`, `-028`,
  `-034`); `justify-self` already had `normal` apart from `stretch`.

A host maps `normal` to `NORMAL` and `stretch` to `STRETCH`: a host that sends `STRETCH` for `normal` stretches a grid
item with a ratio. Document ABIs 1 to 23 are refused; 87 static asserts.

## Document ABI 25: writing modes

No structure changes: the style's word at offset 772, reserved and zero since ABI 20, is `writing_mode`
(`LF_UI_WRITING_MODE_HORIZONTAL_TB` 0, `_VERTICAL_RL` 1, `_VERTICAL_LR` 2, `_SIDEWAYS_RL` 3, `_SIDEWAYS_LR` 4; C#
`UiStyle.WritingMode`, `UiWritingMode`), under `LF_UI_FIELD_DISPLAY`. A box lays its content out in its writing
mode; one whose writing mode is not its parent's is a formatting context of its own, sized and placed in its parent's
axes (docs/rust-ui-writing-modes.md). The host sends every node's computed value (it is inherited) and makes an
inline box whose writing mode is not its parent's an inline-block (CSS Writing Modes 3 §3.1). Text is still painted
horizontally. Document ABIs 1 to 24 are refused; 88 static asserts.

## Document ABI 26: layout reads for an emulated DOM

No structure changes; two calls with the pointer calls' buffer and status rules, against the committed scene (the
result's `scene_revision` changes whenever a box moves: a layout version for `ResizeObserver` and
`IntersectionObserver`):

- `lf_ui_document_read_boxes(doc, nodes, count, lf_ui_box *boxes, capacity, &result)` (C# `ReadBoxes`, `UiBox`,
  `UiBoxFlags`): a node's boxes as the CSSOM View reads them, in scene coordinates. The border box as laid out, moved
  by its scroll containers' offsets up to the fixed box it is in (where it is drawn through the transformations is
  document ABI 46's `drawn_*`); its used
  margins (auto ones as distributed), border widths and used padding, physical, from the layout's record of the box;
  its client size (the padding box less its scrollbars, `clientWidth`; zero for an inline box); its scroll size (the
  client size plus how far it scrolls, `scrollWidth`) and where it is scrolled (`scrollLeft`); its offset parent (its
  nearest positioned ancestor, else for a box that is not positioned its nearest table cell or table, else the root;
  none for the root and a fixed box: a host maps the root to `body` as it needs) and its border box from that parent's
  padding edge as laid out (`offsetLeft`). Flags: `LF_UI_BOX_LAID_OUT`, `_SCROLLS`, `_FIXED`, `_INLINE`. All zero for
  an identifier naming no live node, and but for the node for a node without a box (`display: none` on it or an
  ancestor, `display: contents`).
- `lf_ui_document_read_styles(doc, nodes, count, lf_ui_style *styles, capacity, &result)` (C# `ReadStyles`): each
  node's committed style as the host sent it (`getComputedStyle`'s declared values: display, position, sizes, colors,
  the text's font size), its string offsets zero (they named the batch's text; lengths are kept).

`elementFromPoint` is `lf_ui_document_hit_test`, and scrolling is `lf_ui_document_set_scroll` and
`lf_ui_document_scroll_states` (ABI 18). Document ABIs 1 to 25 are refused; 89 static asserts.

## Document ABI 27: direction

No structure changes: the style's word at offset 636, reserved and zero since ABI 15, is `text_direction` (CSS
`direction`: `LF_UI_TEXT_DIRECTION_LTR` 0, `_RTL` 1; C# `UiStyle.TextDirection`, `UiTextDirection`), under
`LF_UI_FIELD_DISPLAY`. A box lays its content out in its frame, its writing mode and its direction
(docs/rust-ui-writing-modes.md): `rtl` reverses the inline axis, from the right (from the bottom in a vertical
writing mode) for blocks, auto margins, flex lines, grid columns, static positions and inline-level boxes in their
lines; `float` and `clear` stay line-relative and insets physical; a box in another direction than its parent's is
placed in its parent's and its margins still collapse with its parent's. Text runs are not reordered (no bidi yet):
a line's content goes from the inline start. The host sends every node's computed value (it is inherited; body's goes
to html) and maps `text-align: left`/`right` by it. Document ABIs 1 to 26 are refused; 90 static asserts.

## Document ABI 28: last baseline

No structure changes: `LF_UI_ALIGN_LAST_BASELINE` (7; C# `UiAlign.LastBaseline`, `flex::Align::LastBaseline`) for
`align_items` and `align_self`, CSS `last baseline`, as Edge 158 aligns it: in a flex row or a grid row the items'
last baselines meet (a box without lines synthesizes its own at its border box's bottom), the group at the end, the line
or the row as tall as the largest distance above that baseline plus the largest below (in a grid, a shim below the item
as `baseline` has one above); in a flex column or a wrap-reverse line, at the end
(`last_baseline_alignment_lays_out_as_edge_does`). Document ABIs 1 to 27 are refused; 91 static asserts.

## Document ABI 29: size containment

`lf_ui_style` grows by 40 bytes (824; `lf_ui_op` 912, its semantics mask at 904) with `contain` (`LF_UI_CONTAIN_*`
bits: CSS `contain: size` and `strict` are `LF_UI_CONTAIN_SIZE`, `inline-size` is `LF_UI_CONTAIN_INLINE_SIZE`), a
reserved zero word, and `contain_intrinsic_width` and `_height` (CSS `contain-intrinsic-size`: `POINTS`, or `AUTO` for
none; `auto <length>` as the length), all under `LF_UI_FIELD_DISPLAY`; C# `UiStyle.Contain` (`UiContain`),
`ContainIntrinsicWidth`, `ContainIntrinsicHeight`. A box contained in an axis sizes as if it had no content there (its
`contain-intrinsic-size`, else nothing, plus its padding, border and scrollbar), then lays its children out in it: its
intrinsic sizes in that axis, and its automatic block size, come from that; a block's width still fills its line; a
measured leaf is measured as having that content size (`size_containment_lays_out_as_edge_does`: a block, inline-blocks,
a float with `contain-intrinsic-size`, a flex container and item, `inline-size` on a block). Document ABIs 1 to 28 are
refused; 92 static asserts.

## Document ABI 30: sticky position

No structure changes: `LF_UI_POSITION_STICKY` (4; C# `UiPosition.Sticky`, `flex::Position::Sticky`), CSS `position:
sticky`: in flow and a containing block for absolute boxes, as `RELATIVE`, but its insets are not offsets. Each set one
keeps its border box that far inside its nearest scrollport less its scroll container's padding (the root's box without
one), its margin box within its containing block (its parent's content box), as Edge 158 lays it out at a scroll of 0
(`sticky_boxes_lay_out_as_edge_does`); the document places it so, and the commits' stateless check agrees. Scroll
offsets do not move it yet. Document ABIs 1 to 29 are refused; 93 static asserts.

## Document ABI 31: subgrids

No structure changes. A grid container's track list may be a subgrid's (CSS Grid 2 §9): `subgrid`, then line names
for its lines in order, one `[...]` a line (`[]` names none), and `repeat()`s of them (a positive count or
`auto-fill`, at most one `auto-fill`): `subgrid [a] repeat(2, [b] [c])`. A grid item whose list is a subgrid's lays out
in its parent's tracks in that axis, its items sized with its parent's other items, its margin, border and padding (and
half the difference of its gap from its parent's) extra margins of the items at its edges (gutters), an empty item
carrying an edge no item touches; its lines take its parent's names and area edges beside its own. A subgrid outside a
grid, across writing modes or directions, or spanning more than 1,000 tracks is `none` (a grid of its own). A gap of
`LF_UI_LENGTH_AUTO` (C# `UiLength.Auto`, as an unset one) is `normal`: none, but in a subgridded axis the parent
grid's gap; hosts send `auto` for `normal` (C#'s `UiStyle.Initial` keeps zero gaps). How it is laid out:
`rust-ui-grid.md`. Document ABIs 1 to 30 are refused.

## Document ABI 32: line clamp

No size change: the word at offset 788 of `lf_ui_style` (zero since ABI 29) is `line_clamp` (C# `UiStyle.LineClamp`),
under `LF_UI_FIELD_DISPLAY`: for `display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: N`, sent as a
block container (`LF_UI_DISPLAY_FLOW_ROOT`) with `N`; 0 for none. A clamping box with an automatic height counts the
line boxes of its formatting context in order (into its in-flow block children of the same context, not into an
independent formatting context, a float or an inline-block): it ends after the Nth, its bottom padding and border after
it, and so does each block holding that line; the content after keeps its place and overflows, as Edge 158 lays it out
(`line_clamp_lays_out_as_edge_does`). A definite height, or fewer lines than N, changes nothing. Boxes laid out while
lines are counted are not cached. Edge 158 does nothing with the standard `line-clamp`: hosts drop it. Document ABIs 1 to
31 are refused.

## Document ABI 33: balanced flex lines

No structure changes: `LF_UI_WRAP_BALANCE` (3; C# `UiFlexWrap.Balance`, `flex::FlexWrap::Balance`), CSS
`flex-wrap: balance` (CSS Flexbox 2): as many lines as `WRAP` makes in the container's main size, the items shared
among them (in order) so that the squares of what each line leaves add up to the least, the last line's too, a tie to
the earlier lines' holding more, as Edge 158 breaks them (ten 20 wide items in 90: 4, 3 and 3, not 4, 4 and 2). Past
4,096 items the lines stay as `WRAP` makes them. Document ABIs 1 to 32 are refused.
## Document ABI 34: fonts removed and replaced

No structure changes. A document gives back the fonts a host no longer sets text in:
`lf_ui_document_remove_font(document, font)` stops holding the font numbered `font` (the document drops its share of
it), and `lf_ui_document_add_font` gives that number out again before a new one;
`lf_ui_document_replace_font(document, font, replacement)` holds `replacement` under that number instead (C#
`RustUiDocument.RemoveFont`, `ReplaceFont`). Both refuse a font that a committed node's text or strut names
(`LF_UI_FONT_IN_USE`, 37; C# `UiDocumentStatus.FontInUse`): the nodes laid out in it would be stale. A host recycles the
numbers of fonts no text leaf uses any more, as the C# host does for sizes a resize left behind (each viewport-sized
heading size is a font). No font with that number: `LF_UI_INVALID_FONT`; a batch naming a removed font is refused with
it. Between batches, as `add_font`; neither allocates (the free list is reserved when a number is made). At most 1,024
fonts are held at once. The recorder writes them (`R`, `P`); a recording with them is not replayed (the replay adds
every font first). Document ABIs 1 to 33 are refused.

## Document ABI 35: replaced elements

No structure changes: `LF_UI_CONTENT_REPLACED` (4; C# `UiContentKind.Replaced`, `flex::Style::replaced`) is a measured
leaf that is a replaced element (an image, a canvas, an iframe, an inline svg), measured as `MEASURED` and sized as CSS
sizes replaced boxes, as Edge 158: a block-level one with an automatic width takes its natural width, not its line (CSS
2.1 §10.3.4, `block-replaced-width-001`: 15 × 15 centred by its automatic margins in 192); in a grid, `normal`
alignment leaves it at its natural size. Any measured leaf with a ratio and an automatic height takes its height from
its used width through the ratio, the width's limits included (CSS 2.1 §10.4: 200 × 200 under max-width 100 is 100 ×
100), whatever the measurer answered. Host-measured text stays `MEASURED` and fills its line. Document ABIs 1 to 34 are
refused.

## Document ABI 36: justified baselines

No structure changes: `LF_UI_JUSTIFY_SELF_BASELINE` (6) and `LF_UI_JUSTIFY_SELF_LAST_BASELINE` (7) (C#
`UiJustify.Baseline`, `LastBaseline`), CSS `justify-self` / `justify-items: baseline` and `last baseline`. In a grid, a
box parallel to it has no baseline in its columns' axis but its border box's left edge (as Edge 158): the items of a
column (by their first line) so justified share it, as far right as the largest left margin among them puts it, their
column contributions widened by that shim; `last baseline`'s group goes to the column's end (the widest of its border
boxes and right margins after the shared edge). In block layout both are `START`. Orthogonal items' own baselines wait
for writing modes in the hosts. Document ABIs 1 to 35 are refused.

## Document ABI 37: transforms

`lf_ui_style` grows by 80 bytes (904; `lf_ui_op` 992, its semantics mask at 984) with `transform`, ten doubles under
`LF_UI_FIELD_POSITION` (C# `UiStyle.Transform`, a `UiTransform`; Rust `Style::transform`, a `retained::Transform`):
`a b c d e f ew fw eh fh`, the map of the points of the box's border box, relative to its top left corner,
`x' = a x + c y + e + ew w + eh h` and `y' = b x + d y + f + fw w + fh h` for a border box `w` by `h`. The host folds CSS
`transform`, `transform-origin`, `translate`, `rotate` and `scale` into it (Transforms 2 §6: translate(origin), the
three properties, the list, translate(−origin)); percentages of `translate` and of the origin are the `w` and `h`
terms, so the ten numbers hold for any size the box is laid out at. 3D functions come flattened (z dropped, as a box
without `perspective` is drawn). All zero, or the identity, is none; a value that is not finite is refused
(`LF_UI_INVALID_STYLE`).

A transformed box is a stacking context (CSS Transforms 1 §3; z-index auto counts as 0). The display list and
hit-testing draw it and everything inside it through its transformation when it only moves and scales along the axes
(`b = c = 0`, `a` and `d` positive): rectangles, corner radii (by the geometric mean of the two scales), border widths
(each by its axis), glyph positions and the `Text` command's font size (by the vertical scale) come transformed, so a
host draws `translate(-50%, -50%)`, `translateX(100%)` or a hover's `scale(1.05)` without knowing of it. Other
transformations (rotations, skews, flips) come as `LF_UI_PAINT_PUSH_TRANSFORM` (7) before the box's commands and
`LF_UI_PAINT_POP_TRANSFORM` (8) after what is inside it: the matrix `a b c d` in the command's `radii` (top left, top
right, bottom right, bottom left) and `e f` in its `rect.x`, `rect.y`, `x' = a x + c y + e`, `y' = b x + d y + f`,
the ancestors' scroll offsets and axis-aligned transformations composed in, the commands inside as laid out (nested ones
relative); hit-testing maps the point back through any invertible transformation. Layout does not change:
the transformed box is not yet the containing block of its fixed and absolute descendants, and its transformed bounds
do not add to its scroll container's scrollable overflow. Document ABIs 1 to 36 are refused.

## Document ABI 38: text-indent and word-spacing

`lf_ui_style` grows by 24 bytes (928; `lf_ui_op` 1016, its semantics mask at 1008), both under
`LF_UI_FIELD_CONTENT` (C# `UiStyle.TextIndent`, `WordSpacing`; `text::TextStyle::indent`, `word_spacing`):

- `text_indent` (904, an `lf_ui_length`: auto for none, points or a percentage of the container's width, any sign), a
  block container's beside its strut fields: the first line of the run its content starts with (its first child that
  is shown, in flow and not a float is in it) starts that far in, the others at the start (CSS Text 3 §8.1); text-align
  places the rest of the line. The first line's indent counts in the run's max-content width, and a length's in its
  min-content width (with the first piece).
- `word_spacing` (920, TEXT, any sign): added after each space and no-break space, kept or collapsed (CSS Text 3
  §7.2), as the letter spacing is after every character.

Document ABIs 1 to 37 are refused.

## Document ABI 39: font-kerning

`lf_ui_style` grows by 8 bytes (936; `lf_ui_op` 1024, its semantics mask at 1016), under `LF_UI_FIELD_CONTENT` (C#
`UiStyle.FontKerning`, `UiFontKerning`; `text::TextStyle::kerning`, `text::FontKerning`):

- `font_kerning` (928, TEXT): `LF_UI_FONT_KERNING_AUTO` (0, the initial value), `_NORMAL` (1) or `_NONE` (2). With
  none the text is set without the font's kerning pairs: within its words, across its collapsed spaces, and with the
  next text across inline box edges that take no room (CSS Fonts 4 §6.5; Edge 158 kerns with auto). A text kerns
  with the next one only when both have the same value, as Chromium shapes them apart otherwise.
- A reserved zero word (932).

Document ABIs 1 to 38 are refused.

## Document ABI 40: a font size of 0

A text's or strut's `font_size` may be 0 (CSS `font-size: 0`, which pages use to close the gaps between
inline-blocks): its characters advance by their letter and word spacing only, and a `normal` or numeric line height
is 0, so its lines are as tall as their other content (Edge 158: two 50 wide inline-blocks in a `font-size: 0` block
side by side at 0 and 50, on the block's top). No structure changes; the text ABI still refuses it
(`LF_UI_INVALID_TEXT_STYLE`). Document ABIs 1 to 39 are refused.

## Document ABI 41: calc() lengths, overflow-wrap, word-break and unicode-bidi

A length may be `calc()` of a length and a percentage, `LF_UI_LENGTH_CALC` (7): the px part in `value`, the
percentage part (0–100) as an IEEE single's bits in `reserved`, both taken as floats as Chromium keeps them
(`PixelsAndPercent`). It resolves to `px + percent / 100 * reference` in floats, then to the 1/64 px layout unit,
and never below 0 for a size, a size limit, the flex basis, a gap or padding (`CalculationValue::Evaluate` clamps a
non-negative property: `width: calc(50% - 600px)` in 1000 is 0); a margin or an inset keeps its sign. Without its
reference it is indefinite as a percentage is (unless its percentage is 0). Taken wherever a length is but
`text_indent`, the vertical-align value and `contain-intrinsic-size`; a table column or cell takes a calculated width as
auto for now (not checked against Edge).

The style's reserved word at 932 is `text_flags` (`LF_UI_TEXT_FLAGS_*`, `UiTextFlags` in C#), with a text's other
fields: `overflow-wrap` in its bits 0 and 1, `word-break` in bits 2 and 3, the others zero (CSS Text 3 §5).
`overflow-wrap: break-word` breaks a word that does not fit a line of its own where it overflows (its longest start
that fits, at least one character, never before a combining mark or around a joiner), in a run of lines and in a
measured text alike; `anywhere` does too, and a text's or a run's min-content size is then its widest letter;
`word-break: break-all` breaks lines between any two letters, as at a zero-width space; `break-word` is `anywhere`'s;
`keep-all` is `normal` (the core does not break between CJK letters). Bits 4 to 6 are an inline box's `unicode-bidi`,
sent with its strut: in the box's direction it opens for the bidi algorithm, from its start edge to its end edge, what
RLE or LRE (`embed`), RLI or LRI (`isolate`; `plaintext` here), RLO or LRO (`bidi-override`) or both an isolate and
an override (`isolate-override`) would (CSS Writing Modes 3 §2.4.2): `<bdo dir=rtl>abc</bdo> 123` in an `rtl` block
puts 123 left of the box, as Edge 158. No structure changes. Document ABIs 1 to 40 are refused.

Bits 24 to 31, `tab-size` since: 0 is 8 spaces, 1 to 127 one more than their number, 128 and more 128 and whole pixels. All
eight set on a text whose own `text_indent` is not zero say that the size is there: points, or a percentage of a space (250%
is 2.5 spaces). A text's `text_indent` said nothing before; a box's keeps its meaning.

Document ABI 42 is MathML Core (`lily/mathml`: `LF_UI_DISPLAY_MATH` and `_INLINE_MATH`, the operation's `extras` and
its `lf_ui_math`); see `include/lilyframe_ui.h`.

## Document ABI 43: the identity transformation, outlines

**The identity is a transformation.** Until 42, a `transform` equal to the identity was none, as all zero is. CSS
makes any `transform` but `none` a stacking context and the containing block of absolute and fixed descendants,
`scale(1)` and `translate(0)` included (CSS Transforms 1 §2, §3; Edge 158 places a `position: fixed; top: 0; left: 0`
child of a `transform: scale(1)` block at that block's padding box, WPT css-overflow
`line-clamp/line-clamp-with-fixed-pos-005` to `-017`). Since 43 only all zero is none: a host sends all zero for
`none` and the matrix it computed, the identity included, for any other value. The compilers (C# and compiler-rs)
still fold an identity into none today, so nothing changes until they stop. C#: `UiTransform.IsNone` is the default
only.

**Outlines.** The style's word at 684 (reserved since ABI 16) is `paint_flags` (`LF_UI_PAINT_FLAG_*`, C#
`UiPaintFlags`), under `LF_UI_FIELD_RGBA` with the background: paint only, a patch lays nothing out. A node with
`LF_UI_PAINT_FLAG_OUTLINE` (CSS `outline-style` other than `none` with a width, or `auto`) gets an
`LF_UI_PAINT_OUTLINE` command (9, C# `UiPaintKind.Outline`): `node`, and `rect` its border box where it is drawn; the
host draws the ring around it with the outline's width, style, colour and offset, which stay the host's. The command
comes where Chromium paints the outline (`PaintLayerPainter::PaintLayerContents`), not after everything as the hosts
drew outlines until now:

- a box painted atomically (a float, an atomic inline: inline-block, inline-flex, inline-grid, inline-table, a
  measured leaf; a flex or grid item: CSS 2 Appendix E, Flexbox §5.4) gives the outlines of the in-flow boxes inside
  it, then its own, right after what is painted inside it;
- the other in-flow boxes' outlines come after all of their stacking context's (or positioned box's) in-flow boxes,
  in tree order (`kDescendantOutlinesOnly`); then the context's own outline (`PaintSelfOutlineOnly`), or a positioned
  box's after the in-flow boxes inside it; then the positioned boxes and the contexts of `z-index` 0 and above, which
  therefore paint over them;
- an outline is clipped by its ancestors' clips and drawn through their transformations, never clipped by its own
  box's overflow: a context or a positioned box that clips has its `POP_CLIP` before its outline and its `PUSH_CLIP`
  again after.

A document holds a count of its outlined styles: without any, the painter makes no outline walk. An inline box's
outline is its whole border box (the union of its fragments) for now, not one ring per line. Checked in core tests
(`outlines_are_painted_where_chromium_paints_them`: an atomic flex item, an in-flow box and its child clipped by it,
the context's own outline, a positioned box; patched without layout) and in C# (`OutlinesComeWhereChromiumPaintsThem`).
Not yet compared with Edge's pixels: the hosts do not send the flag yet. No structure changes. Document ABIs 1 to 42
are refused.

## Document ABI 44: multi-column layout, first step

`lf_ui_op` ends with an `lf_ui_multicol` (32 bytes at 1088; `lf_ui_op` 1120), set by an INSERT or a PATCH with
`LF_UI_EXTRA_MULTICOL` (2) and all zero otherwise (C# `UiMulticol`, `UiOperation.Insert(parent, style, multicol)`,
`PatchMulticol`): a container's `column_count` (0 auto, at most 65 535), `column_width` (points, 0 auto),
`LF_UI_MULTICOL_FILL_AUTO` and its rule (`rule_width`, `rule_rgba`, `rule_style` an `LF_UI_RULE_*` value in CSS's
order); a child's `_SPAN_ALL`, `_AVOID_BREAK_INSIDE`, `_BREAK_BEFORE`, `_BREAK_AFTER`. Strict: a count past the limit,
a width that is not finite, negative or past the core's coordinate limit (1e9), an unknown flag or rule style, a record without its extra, an unknown extra, a
record in a MOVE or a REMOVE make the operation malformed. `column-gap` is the style's `column_gap` (the host resolves
`normal` to 1em; a percentage is of the content width).

Layout (`flex/pass/multicol.rs`, after Blink's `column_layout_algorithm.cc` and `length_utils.cc` @158.0.8127.100):

- a block container with a count or a width is the root of a formatting context; its used count and width are
  Blink's (`ResolveUsedColumnCount`, `ResolveUsedColumnInlineSize`: as many columns of at least `column-width` as
  fit, at most `column-count`, all `(room + gap) / count - gap` wide in 1/64 px);
- its in-flow children are laid out at a column's width, in one strip, then shared out between the columns. The
  strip runs from the content box's top to the last child's bottom margin, split at forced breaks (`break-before`,
  `break-after`); a run's columns start at its tallest run's share (`ceil(content / count)` to 1/64 px, never below
  the tallest child), then grow by the smallest shortage until every child fits in `count` columns. With
  `column-fill: auto` in a definite height the columns fill one after the other and more of them overflow in the
  inline direction; a definite or maximum height caps balanced columns. A child that starts a column after a break
  loses its top margin there;
- intrinsic widths are Blink's `ComputeMinMaxSizes`: the content's as one column times the count (auto 1) plus the
  gaps; `column-width` caps the min-content width and, with an automatic count, is the max-content width.

Probed in Edge 158 (headless, `getBoundingClientRect`): three columns of six 20 high blocks with 10 below each (300
wide, 12 apart) at 0, 104 and 208, two in each, the container 60 high; floats with `column-count: 2` (176 wide for
80 wide content and the 16 px `normal` gap), `column-width: 100px` alone (100), `3` and `60px` with 8 apart (286);
`column-fill: auto` overflowing to a third column at 320. All as the core lays them out (core tests).

**Step 2a: blocks split between columns** (CSS Fragmentation 3, no change to the ABI;
`flex/pass/multicol.rs`, `collect_pieces`, `fragmentation`, `place_pieces`). As Edge 158 splits them (probed on
2026-11-25 with `getClientRects`):
- an empty block with a height is cut anywhere: one 100 high in two columns is 50 and 50;
- a block whose in-flow children are all block-level is split between them, and they are split in turn: three blocks
  30 high in one, then one 30 high, in three columns 40 high, give the second cut 10 + 20, the third 20 + 10, the last
  at 10 in the third column;
- a box over several columns is one rectangle, the union of its fragments (Edge's `getBoundingClientRect`): from its
  first column to its last, as high as the columns. Its children are placed again from it.

The pieces are balanced as before. The columns are at least as tall as the tallest piece kept whole, and as a first
piece kept whole reaches below their top (Chromium 152: a block 20 high below a top margin of 20, in two columns, makes
them 40 high); a piece that may
be cut runs on into the next columns, at most 131 070 of them, and the rest overflows the last. A forced break before
or after a box goes before its first piece or after its last. The work is the document's, not the columns': cuts are counted, a
cut piece's columns are one segment of tops, the balancing estimate searches the 1/64 px lattice (about 36 × 17 steps
per run whatever the count; past 16 passes stretching the columns by the smallest shortage, the least height that
fits is searched for on that lattice, since stretching may take one pass for every two pieces), and the whole display list draws at most the live nodes plus 65 535 column rules (the
first containers'): 2 000 containers each filling 65 535 columns with one cut block would otherwise ask 1.3e8.

**Spanners (`column-span: all`, CSS Multi-column 1 §6).** A container's own in-flow block children with
`LF_UI_MULTICOL_SPAN_ALL` are laid out across its content box and split its columns into rows, as Edge 158 (probed on
2026-11-25): each row balanced on its own, a spanner below the row before it with its margins its own, the next row
below it; `column-fill: auto` fills only the last row, in the height left. Each row draws its own rules, as tall as
the row. Six blocks 20 high, a spanner 30 high with margins of 10, three blocks, in three columns: rows 40 and 20 high,
the spanner at 50, the container 110 high. Margins meet as Chromium 152's (probed on 2026-12-23): two spanners in turn,
children of the container with nothing between them, have their margins meet as siblings' do (10 and 30 are 30 apart),
not through an empty block between them; the first content of the row after a spanner keeps its own top margin below
the spanner's bottom one (20 and 20: 40 below it), in a block too.

A spanner deeper in the container, in blocks the columns split, spans too: it is laid out across the content box, as
wide whatever the padding of the blocks it is in, and each of them is split around it, in the row before and the row
after (its fragments in both, its block-start border and padding in the first, its block-end ones in the last). Its
margins collapse with no other. A box with `overflow: hidden`, a `flow-root` or any other box that is not such a block
lets no spanner through, as Edge 158 (probed on 2026-11-25, three columns 92 wide 12 apart, empty blocks 20 high):
- a block of three blocks, a spanner and three blocks, then a block: rows 20 and 26.67 high, the spanner at 20;
- the same block with a border of 2 and padding of 3: six fragments, 21.67 high, its last before the spanner ending with
  its content (21.66), not at the row's end;
- two levels deep, the spanner's margins of 10 its own: rows 13.34 high, the spanner at 23.34;
- a spanner first in a block 5 down, its own top margin 4: at 9;
- a block with a top border of 4 and a bottom padding of 6, a spanner last in it: the padding alone in the second row,
  6 high, before what follows.
A box that holds fixed boxes lets none through either (`transform`, a translation too, `will-change: transform`, `perspective`,
`filter`, `contain: paint`): it is broken there as another block. `position: relative`, `overflow: clip` and `opacity` let it
through (Chromium 152, probed on 2026-12-24; WPT css-multicol `multicol-span-all-017`).

The layout keeps every piece of a container in one list, cut into rows at its spanners (`share_columns`): each row is
balanced on its own, then every box is placed once (`place_pieces`), as the union of its fragments over all the rows it
is in. A box's fragments are a run for each row (`Workspace::fragment_runs`), at most 64: a box in more rows is
drawn once over the union of its fragments (120 nested blocks across 19 600 spanners would otherwise keep 2.35 million
runs). The width spanners take is part of the layout cache's key.

**Step 2b: lines split between columns.** A block whose content is one run of text and inline boxes is split between
its lines, `orphans` and `widows` at their initial 2, as Edge 158 (probed with 20 px line boxes):
- seven lines in three columns are 3 + 2 + 2, 60 high (not 3 + 3 + 1: the last column would keep one line);
- four blocks of three lines in three columns are 100 high: the second block's last line alone at the top of the
  second column (three lines cannot give two to each side; the break then goes where they overflow);
- a block 20 high, then four lines, in two columns: 60 high, two lines in each (50 would leave one in the first).

Each line is a piece kept whole. When a block's line does not fit, the column starts before the block's first line in
that column, if fewer than two of its lines would stay and something comes before it. Otherwise it starts one line
earlier, if two lines would follow the break and two still stay. Failing both, it starts at the line itself. The layout
keeps such a block's line boxes while inside columns (era-scoped, as the records). The block is the union of its
fragments, and its text records are where its first fragment puts them. The painter breaks its lines again in its
first fragment's frame and moves each later group of lines to its column (`Workspace::column_lines`): the glyphs of
the display list, its `Text` lines (one command per line) and its inline boxes' fragments. Nothing changes for a host.
An atomic inline and an absolute box on the lines, in the block or in its inline boxes, move with the line their top is
on, as Chromium 152 breaks them (probed 2026-12-23: in three columns 50 high, below a block 90 high, a block of two
inline-blocks 10 high in an inline box, `orphans` and `widows` 1, leaves its first line at the end of the second column,
an absolute box after them at the third's top with the second line). The place of a text or an inline box on such lines
(`UiDocument::placed`, so `lf_ui_document_read_boxes`, the accessibility tree, what a box scrolls to and what a paint window
leaves out) is what surrounds its lines in their columns (`UiDocument::set_at`), read from the painter's own walk of the lines
the first time it is asked for: a layout pays nothing for it, and an inline box of a run that no column moved asks no line.

**Step 2c: decorated boxes split between columns.** A box with a background, a border or padding is split as any other
(`box-decoration-break: slice`, the initial value): its block-start border and padding in its first fragment, its
block-end ones in its last, as Edge 158 (probed on 2026-11-25 with `getClientRects`, 300 wide, 12 apart):
- six 20 px lines in a box with a border of 2 and padding of 3, three columns: 45 high, two lines in each, at 5 in the
  first column and at the top of the others; every fragment 45 high (the first and the ones between run to the
  columns' end, the last ends where the box ends);
- four blocks 30 high in such a box: 43.34 high (130 / 3), the second and third blocks cut, the last fragment 43.31;
- two blocks 40 high then padding of 30, two columns: 55, the padding at the end of the second;
- a box's block-end border and padding go with its last piece: a break before them is a last resort (Blink's
  `FinishFragmentation`), so two blocks 30 high in a box with a bottom border of 10, `column-fill: auto` 60 high, put
  the second block in the second column with the border, not the border alone;
- nested boxes each have their fragments (a box with a border of 4 around one with a border of 2 and padding of 3);
- a box's fragments consume its block size, as Blink's (`FinishFragmentation`; Chromium 152, probed on 2026-12-23): one
  of a definite or minimum height ends as far below its start as it is high, the columns it crosses counted whole,
  whatever breaks took from its content (a margin or a flex row gap truncated at a break: a block 180 high in columns
  50 high ends 30 into the fourth) or added to it (a forced break: what follows goes on at the next column's top); one
  at its `max-height` grows no more when breaks push its content on; one its content overflows ends at its own end,
  its block-end border and padding there and what follows after them (WPT css-break `block-max-height-001b`).

The box is still one rectangle, the union of its fragments as Blink's (`gfx::RectF::Union`): an empty fragment adds
nothing to it, and the union of empty ones is the last (Chromium 152, probed on 2026-12-23: a block around a spanner
alone is its empty fragment below it, one with a block before the spanner that block's fragment). The display list
draws its background
(`LF_UI_PAINT_FILL`) and its border (`LF_UI_PAINT_BORDER`) once in each fragment, several commands with the same
`node`: a fragment's border has no top width but in the first fragment and no bottom width but in the last, and its
corners are rounded only there (`Workspace::box_fragments`, `paint_fragments`). Within a budget for the whole list:
four fragments for each live node and 256 (`FRAGMENTS_PER_NODE`, `FRAGMENTS_PAST_NODES`); past it a box is drawn
once, over the union of its fragments (5 000 empty blocks cut into 131 070 columns would otherwise draw 6.6e8 fills and
as many borders). Nothing changes for a host but more commands per node.

Kept whole for now, though Edge splits them:
- a run with a float, or with an absolute box laid out by the block itself;
- a box in depth (`LF_UI_EXTRA_DEPTH`) that is turned, scaled or drawn in perspective: it is one plane, drawn once.
  Columns lay out again when a box becomes one or is one no more, while the document has multi-column containers. Any other
  transformed box is split (step 2f);
- `break-inside: avoid` (Blink breaks inside when nothing better fits), scroll containers, inline-level flex and grid
  containers and tables, MathML boxes, replaced or measured content, nested multi-column containers but those of step 2d.
  Block-level flex containers, tables and grids are broken (step 2e).

A press is on a split line where it is drawn, and on a split box in its fragments alone, not between them; the client rects of
such a box are its fragments (4,096 of them at most, then the union alone).

Not yet either: `orphans` and `widows` other than 2, a box below its `max-height` that breaks push past it (Chromium clamps it there), a
spanner in a block the columns keep whole
for other reasons than its style (one with both inline and block children, or a float among them: laid out across the
content box all the same, inside that block), floats and absolute boxes inside the columns (left where
the strip puts them), a container whose content is inline-level (one column), vertical writing modes.

**Step 2d: nested multi-column containers** (no change to the ABI; `flex/pass/multicol.rs`, `Band`). As Chromium 152
(probed on 2026-12-23, WPT css-multicol `multicol-nested-*`), a multi-column container in the flow of another's columns,
of a definite height and filled in turn, that the end of an outer column cuts goes on in rows of its own columns in
the next outer columns: in outer columns 100 high, one 50 down has a first row 50 high, then one 100 high in the next
outer column, its last row what is left (filled in turn), balanced, or what its own definite height leaves; what
follows it goes after its last row. One whose first piece does not fit the room left goes to the next outer column
whole (its first row, a column high but for its block-start border and padding, breaks for want of room as any other
piece does); one of a definite height within the room is one row that high. The outer container lays its content out twice: the first
time the nested one is cut where it reaches a column's end, which gives its first row's room; the second time it is
laid out in those rows, which the outer columns move each as a piece. Inside another container's first layout, a
nested one leaves its second to that container's second: a container k levels down is laid out k + 1 times, not 2^k.

A nested one of automatic height with spanners (`column-span: all`, children of it) goes on in the outer columns in
segments, as Chromium 152 (probed on 2026-12-23, WPT css-multicol `spanner-fragmentation-000` to `-011`): its content
between spanners in rows of its own columns, in the room left in each outer column; each spanner across one outer
column, broken between the outer columns as a block (its margins meeting or kept as in the container's own rows, cut at
an outer column's end). A forced break before its first spanner or after its last breaks the outer columns before or
after it; one before a spanner between others, or after one that another spanner follows, there too: the first layout
cuts it there (not after one that its own columns follow, whose row starts columns anyway: WPT
`spanner-fragmentation-012`). What overflows a
spanner past the outer column's end goes on in the next one: the first layout cuts it as if that overflow were its
content. Not yet: rules of such a container (none drawn), spanners deeper than its children, one with absolute boxes
or column sets inside (laid out as before, in one row).

A nested one of automatic height filled in turn is as high as its own content, its absolute boxes broken in columns as
high as the room of the outer columns but making it no higher, as Chromium 152 (probed on 2026-12-23: in columns 100
high, nested ones around a relative block 30 high whose absolute box is 150 high are 30 high, the absolute box in their
two columns 100 high; WPT css-break `out-of-flow-in-multicolumn-021`); not nested, its absolute boxes make it as high
as they reach. Below what comes before it in the outer column, they are broken in columns as high as the room left
there (after a block 10 high in columns 100 high, 90): the outer columns' first layout asks for it (`Band`) when they
reach past that column's end, and the second lays the container out in rows that go on in the outer columns, its
absolute boxes broken in their columns, the first row's as high as that room, the next ones' as the outer columns
(probed on 2026-12-24: an absolute box 170 high 160 down a relative block 350 high, in
nested columns 50 down outer ones 100 high, is 40, 100 and 30 high; WPT css-multicol `getclientrects-003`); in its
last row as high as that row when it is balanced or of a definite height (probed: 75), else as the outer columns.
A balanced first row is balanced over them too, as when not nested; not yet a balanced last row after it, balanced
over its content alone. Two or more containers down, through
containers of an automatic height filled in turn, they are broken in the innermost container's columns as high as
the outer column's room, as Chromium 152 (probed on 2026-12-24: in columns 100 high, an
absolute box 150 high two and three containers down is 100 and 50 high in their columns; WPT css-break
`out-of-flow-in-multicolumn-081`). Not yet there: the room left below what comes before them (probed:
Chromium's columns 70 high after a block 30 high), and a balanced container between, which balances them with its own
content (probed: four pieces 37.5 high; here they stay whole).

A box of a definite height broken between such rows' columns goes on in them too, from where the fills moved its
pieces (`OWN_HEIGHT`; one whose first piece is in an earlier row ends at its place; probed on 2026-12-24:
a block 400 high in nested columns of outer ones 100 high is in four columns 100 high, in two
rows; WPT css-break `out-of-flow-in-multicolumn-053`, css-multicol `multicol-fill-balance-003`). Nested columns whose
pieces those rows cannot take yet (pieces broken in parallel, spanners `share_banded_spans` does not take) are as
high as the room left in the outer column once the second layout gives it, the content past it in columns beside
them: Chromium 152's first row (probed: a flex row of items 400 high; WPT css-break
`flexbox/multi-line-column-flex-fragmentation-035`). Its next rows start at the next outer columns' tops in Chromium,
and what follows after its last; here beside it, from its top, and what follows below its first (probed).

Two bounds keep that from growing with depth. Each layout of a container that nests others is a pass of its own for
the boxes in it that hold columns: the layout cache keeps theirs for that layout only, once for each key
(`LayoutEntry::band`, `Pass::band_stamp`), and everything else as before. And only containers under fewer than three
others (`MAX_BAND_LEVELS`) lay out those nested in them in rows: under each of them, a box holding columns that is
asked for two sizes (`min-height: min-content`, a flex row's measure) is laid out twice as often, so 2^k grows up to
the third level and no further (16 times at most). A fourth level, under three, still goes on in rows in the third's
columns, but what it holds is laid out once, in its own columns as if alone, and broken between the fourth's columns
as a block's children are (WPT's css-multicol and css-break pages nest four levels at most). Not yet: nested
containers in flex or grid items, floats and inline blocks, which Chromium lays out in rows too (WPT css-break
`flexbox/single-line-column-flex-fragmentation-012`); the rules of rows of columns (drawn over their union); a second
container cut in the same outer column; `column-height`.

The display list gives `LF_UI_PAINT_COLUMN_RULE` (10, C# `UiPaintKind.ColumnRule`) after the container's background
and border (where Blink paints gap decorations, `paint/box_fragment_painter.cc`), with what scrolls inside it: one in
the middle of each gap between two columns that hold content (the columns its layout filled, never more: a child
moved by a margin or an inset stays in its column), `rule_width` wide and as tall as the content box;
`node` the container, `rgba` its colour, `content` its `LF_UI_RULE_*` style, which the host draws as one side of a
border. Security tests (`abi44_*` in `ffi/document/paint_tests.rs`): hostile records refused whole, the extreme counts
and widths a record may give laid out in bounded time with finite boxes (columns past the coordinate limit refuse the
batch with `LF_UI_GEOMETRY_LIMIT`), and a seeded fuzz of random containers through the C ABI without a panic.
After the audit of 2026-11-25 (`audit-abi44-multicol`): children moved by margins and insets of 1e6 to 1e9 give fewer
rules than children (A1), 19 999 children with a forced break on every other one in 65 535 columns lay out within a
second (A2: the balancing estimate's implicit breaks through a heap), and the Rust API (`Style::multicol`,
`FlexTree::set_multicol`) refuses what the C ABI refuses (A3, A4: `Multicol::is_valid`).
Document ABIs 1 to 43 are refused.

**Step 2e: tables, grids, heights and decorations in columns** (no change to the ABI). As Chromium 152 breaks them
(probed on 2026-12-23 with `getBoundingClientRect`, columns 100 high; `native/lilyframe-host/tests/tables_in_columns.rs`
holds the rows):
- **A height told is where a box ends**: a block 50 high whose child starts the next column is still 50 high, and what
  follows it goes on in the first column, that child beside it. A least height (`min-height`, a height a box is stretched
  to, every part of a table) grows with what breaks take further: with 110 in it that ends 30 into the second column, a
  box `min-height: 120px` ends there too, one `height: 120px` ends 20 into it. So does one its content goes past: a block
  120 high of three blocks 60 high kept whole ends 20 into the second column, its third block in the third, and one 50
  high of seven lines ends in the first, what follows it at 50 there. Not one that floats alone go past (what clears
  them is below them), nor yet one in a table cell, a flex item or a grid item.
- **Block-start edges**: no column ends between a box's block-start border and padding, or the top margin its first child has
  in a flow root, and the first line or child: 70 down a column, a box of 20 of padding around a line 20 high, or a block 50
  high kept whole, starts the next column with them, whether it is a block, a flow root, a flex container in rows or a
  table's cell. When both are higher than a column, a child kept whole is alone in the column after its box's edges. The
  edges of a grid container and of a flex container in columns are apart from what follows them: a column may end after them,
  the first row or item in the next one, and a grid's are cut there (30 of it 80 down end 10 into the next column).
- **What is at the column's top stays there**: a break before it would leave it no more room, and none is made for lack of it,
  whether it is right at the top, under what takes no height, or under the edges each column repeats (`clone` ones, a table's
  header). A forced break before it still counts, and a break to avoid after it may still go back before it.
- **Flex items and grid rows**: each item of a flex line is broken by itself from where it starts. One at the line's start that
  does not fit, or only its bottom margin does not, takes the whole line along, the others as far below its start as before; one
  that its alignment or its margin puts lower goes on alone, at the next column's top, and only its bottom margin takes the line.
  So does one that holds columns, by its first row (90 cases probed on 2026-12-24: 79 right, 64 while that row asked for a break).
  In a grid such an item takes its row along, unless it may be cut and starts right at the column's end. The room that
  `align-content` leaves above a container's first line goes on with the container when that line does not fit under it; it is
  cut only at a column's top, where each item of the line goes on by itself. The items of a flex container in columns are one
  under another, in each of its lines: past a break one keeps its top margin, and between the only two of a line the room
  `space-between` gives them, but neither `row-gap` nor any other free room. When the first fits but for its bottom margin, the
  container goes on with it; when it does not fit itself, it goes on alone and the container stays.
- **Empty boxes**: the borders and padding of a box with no content are never cut. With no height between them those at its two
  ends are one piece (70 down columns 100 high, `padding: 30px 0` is whole in the second), unless no column holds both: the first
  then start a column and the last the next. Under a height of its own the last go on without it, and the box, with the blocks it
  is the end of, ends above them: 20 high over 60 of padding, 70 down, it is 20 high in the first column and 60 in the second.
  A table cell's borders and padding come before what its row makes it higher by.
- **Fieldsets**: the breaks one asks for or avoids, the columns it spans and the edges its fragments repeat are its own; its
  columns are those of the box around its content.
- **Forced breaks**: one before an empty box that only empty ones precede in its parent is none, unless that parent has a
  border or padding above it; one after a last child comes after its parent's own height and block-end edges.
- **`box-decoration-break: clone`**: every fragment ends with the block-end border and padding, the last too; a border
  box's height counts them once in each fragment (130 high goes 30 into the second column), a content box's does not.
- **Outlines** do not keep a box whole; each fragment has a whole ring around it.
- **Vertical columns** break a box by its edges, heights and `position: relative` offsets along the columns.
- **Tables** are broken between their rows and in their cells. A cell that spans rows is beside them, a flow of its own: it
  makes the row it starts in higher by what breaks added to it only when both end in the same column. A cell the columns
  cut has its content at its top, whatever its `vertical-align`. The border spacing under the last row follows that row and
  is cut at the column's end (30 of it under a row that ends at 90 is 10 high). Columns and column groups run along the
  rows, a fragment in each column of the container. A row that breaks before starts the group's next fragment, the
  one before ends with its last row. Overflow does nothing to rows and row groups.
- **Grids** are broken before a row as a whole. A row is below those above it by what breaks made these higher: a row of
  auto or `fr` height grows with an item broken in it, a fixed one does not, nor do those of an item that spans several.
  What overflows its rows goes on beside what follows the grid. The first fragment of a grid starts at its top though its
  first rows are empty.

Known differences from Chromium 152:
- lines under block-start edges higher than the column start in the column of these, over what is left of them;
- a table's caption, the border spacing under it and a first row that do not fit together: the table goes on whole, we leave
  the caption;
- a `clone` box repeats its block-start edges above a child cut under them;
- the block-end border and padding of an empty box that are higher than a column by themselves are whole there, over its end;
  we cut them;
- under a content shorter than the box's own height, that height is what the box ends with before a column's end, its block-end
  padding in the next (at 90, we say 100); under a higher content, that padding is over what goes on there (`height: 20px;
  padding-bottom: 60px` around 120: what follows is at 50, we say 60);
- a float's block-end padding that does not fit takes the float to the next column, we leave it over the end of its own;
- a grid row at the column's top one of whose items starts past the column's end: Chromium 152 leaves an item kept whole there,
  over the end, and starts the next column with one that may be cut, we put both where their offsets take them (34 of 105 cases
  probed);
- what stays at the column's top and does not fit there with its bottom margin, or with the room its row leaves below it: the
  column is as high as both in Chromium 152 (105 of 100), what follows 5 higher than ours in the next one;
- a forced break before a flex container's first line, under the room `align-content` leaves above it, when only an empty box is
  before the container: Chromium 152 starts the container in the next column, we leave it;
- a box whose fragment holds something kept whole that is higher than the column is as high as that there (a fieldset
  whose legend is 120 high in columns 100 high: 120, we say 100; WPT css-break `table/monolithic-overflow-005`, `-006`);
- a row group with a height of its own ends in the column where that height does, its rows going on without it
  (`<tbody style="height: 50px">` around a row 150 high ends at 100);
- a margin that reaches past the column's end is cut there, and the box around it ends where its content did (a second
  caption 200 lower: WPT css-break `table/caption-margin-002`, `-005`);
- a single-line row flex container of a definite height keeps its items as high as itself;
- a forced break after a last child is none when the box around it goes on in the next column after that child
  (`height: 170px` around a line with `break-after: column`, in columns 100 high: what follows is at 70 in the second,
  we say the third);
- whole pieces that a box clips (`overflow: clip`) past its end are where its last column was, we say in the next ones;
- the header repeated under a clipped or a very tall row (`table/repeated-section-in-clipped-overflow-*`,
  `tall-monolithic-after-repeated-header`).

Counted on 2026-12-24 with `lilyframe-wpt`, box by box against Chromium 152, on 4,355 of the 30,822 pages (css-break's tables,
grids, transforms, clones and fieldsets, every other page with columns, and those with both `overflow` and a table): 57 more
pass, none less. Time of long pages, before and after, in seconds of processor time of the whole run (one run each on a
machine at work, so within a tenth or so), for 10,000 and for 40,000 siblings:

| page, in columns 100 px high | 10,000 | 40,000 |
|---|---|---|
| table rows | 2.40, 2.33 | 9.50, 9.58 |
| cells of one row | 1.70, 1.71 | 6.61, 6.39 |
| header groups | 2.40, 2.37 | 9.72, 9.34 |
| rows under a repeated header | 2.18, 2.47 | 9.61, 9.18 |
| cells that span two rows, laced | 7.31, 8.10 | 30.17, 31.76 |
| grid items | 1.72, 1.78 | 6.79, 7.09 |
| items of one grid row | 1.76, 1.81 | 7.20, 6.99 |
| grids | 4.25, 4.31 | 16.92, 17.55 |
| boxes with a height | 1.55, 1.66 | 6.12, 6.59 |

Block-start edges and fieldsets, counted the same day on the same pages and on css-gaps' grids in columns: 4 more pass than on
the version before (`d291107e`: css-gaps `grid-gap-decorations-fragmentation-039` to `-041`, css-multicol
`multicol-percent-height-in-flex-item-001`), none less. In columns 100 high, 0, 30 or 90 down the first, a block, a flow root, a
flex container (in a row, wrapping, in a column) and a grid with 20 of padding, of border or of both paddings around a child 90
high, two 60 high kept whole, or one with a forced break before it: 162 cases, all as in Chromium 152. Time as above, of
version `062d452c` and with this change:

| page, in columns 100 px high | 10,000 | 40,000 |
|---|---|---|
| boxes with a padding | 2.32, 2.04 | 8.42, 8.57 |
| the same with `clone` edges | 2.12, 1.91 | 8.28, 8.01 |
| boxes whose child is too high under their padding | 2.21, 2.08 | 8.49, 7.90 |
| flex rows, the same | 2.50, 2.35 | 9.49, 9.90 |
| one flex row of such items | 1.64, 1.70 | 6.71, 6.39 |
| flex containers in columns, the same | 2.03, 2.25 | 8.33, 8.62 |
| grids, the same | 2.51, 2.69 | 10.11, 10.35 |

Empty boxes, probed on 2026-12-24 in columns 100 high, 0, 60, 70, 90 or 100 down the first: 151 cases (paddings, borders, heights of
their own, `clone`, in blocks, flex containers, grids and cells), 84 not as in Chromium 152 before (`04cdaecd`), 28 with this
change: those named above. Time as above, before and after, for 10,000 and 40,000 of them in columns: with a height and a border
0.76, 0.75 and 2.89, 2.89; with block-end padding 0.76, 0.79 and 3.02, 2.95; in one block 0.77, 0.78 and 3.07, 3.13; beside one
another 0.79, 0.92 and 3.23, 3.31.

Flex items and grid rows, probed on 2026-12-24 in columns 100 high, 0 to 90 down the first: 613 cases (items aligned in their line,
in their row or by their margins, `align-content` and `justify-content`, `order`, wrapped and reversed lines, column containers,
forced breaks), 229 not as in Chromium 152 before (`ca776c54`), 46 with this change: those named above. Counted with
`lilyframe-wpt` on 2,602 of the 30,822 pages (those of css-break and css-multicol that failed or could change, and 2,043 that
passed): css-break `flexbox/multi-line-column-flex-fragmentation-038` passes, none less. Time as above, before (`ca776c54`) and
after:

| page, in columns 100 px high | 10,000 | 40,000 |
|---|---|---|
| lines of a wrapping flex container, one of two items lower | 1.60, 1.68 | 6.33, 6.23 |
| items of one flex line, some lower | 1.52, 1.55 | 5.85, 6.41 |
| the lines of a `wrap-reverse` one | 1.61, 1.40 | 5.94, 5.98 |
| flex containers, one of two items lower | 2.12, 2.50 | 9.25, 9.75 |
| lines of one flex container in columns | 1.55, 1.65 | 6.59, 6.56 |
| the same, `column-reverse` | 1.61, 1.61 | 6.37, 6.38 |
| flex containers with room above their first line | 2.25, 2.44 | 9.68, 9.50 |
| rows of a grid, one of two items lower | 1.68, 1.73 | 6.85, 6.84 |
| lines that hold another flex container | 3.11, 3.32 | 13.09, 13.63 |

**Step 2f: transformed boxes in columns** (no change to the document ABI; `retained/parts.rs`). The columns break a transformed
box as any other, and Chromium 152 draws each fragment, with what is in it, through the transformation about that fragment's own
box (`transform-origin`, percentages and all): `scale(1.5)` from its corner makes a box 90 high, cut at 60, two boxes 90 and 45
high, each from its own top left corner. So here (`UiDocument::parts_of`): the painter goes through such a box once for each
fragment, its *part*, and draws what is laid out in it (a box in it that is broken too gives the fragment it has there, any other
is in the part its middle is in; `overflow: clip` clips to the fragment). A translation alone moves all of it at once, as before.
- **Presses**: a point goes back through each part, the last drawn first, to a place in its fragment, or beside it where no other
  fragment is (`UiDocument::part_at`; the host's own search, by z-index, reads `lf_ui_document_read_parts`). A box in parts takes
  a point back once a search, for 64 places at most, however many such boxes are one in the other: 20 searches of 120 of them look
  at 146,620 fragments, not 6,330,155, of 40 at 16,212, not 267,295. The core is asked which fragment holds a point
  (`lf_ui_document_is_at`) of boxes in columns alone, none on a page without columns.
- **What is bounded**: 64 parts a box, and 4,194,304 nodes and bytes of text gone through again a paint; past either a box is drawn
  once, all its fragments through the transformation about the whole of it.
- **What scripts are told** (`drawn_x` and the rest): what is around the fragments as they are drawn, and each of them in the
  client rects. Chromium 152 tells what is around the fragments as laid out, through the transformation of the box as if it was in
  one piece: for a box 150 high scaled by 1.5 about its last corner, 50 down the first of columns 100 high, that is from 100 above
  their top to 50 below it, when its picture goes from 50 above to 100 below, and `elementFromPoint` finds it in the picture. We say
  where the picture is: a difference kept.
- **Pages that fail for it**: ten of WPT css-break, seven for that alone. The box Chromium 152 tells, then the one it draws (from
  the body's corner: x, y, width, height; the picture read pixel by pixel, 2026-12-23). Ours was compared with the second on
  2026-12-24: to 1 px, and to 2.7 px for the boxes turned by 25 and 45 degrees, whose thin tips fill no pixel:
  - `transform-006`, `-007` (`rotate(25deg)`): 62.2, 24.1, 459.2, 149.1, drawn 10, -39, 340, 138; the box in it 107.5, 45.3, 413.8,
    173.3, drawn 55, -20, 405, 119;
  - `transform-008` (`rotate(45deg)`): 92.7, 145.6, 247.5, 176.8, drawn 40, 75, 270, 118;
  - `transform-018` (`scaleY(2)`): two boxes told 0, -86, 100, 100, drawn 0, 34, 100, 100;
  - `transform-019`: 0, -116, 100, 200, drawn 0, -16, 100, 150; and 50, -16, 50, 50, drawn 50, 84, 50, 50;
  - `transform-020`, `-021`: 25, -16, 50, 100, drawn 25, 34, 50, 100, and those in it the same 50 higher than drawn;
  - `transform-009` (turned in turned): the outer one 272.1, 145.4, 162.6, 127.3, drawn 237, 89, 174, 97, as ours; the inner one
    130.7, 3.9, 445.5, 374.8, drawn -66, 89, 591, 97, not as ours (the next item);
  - `transform-013` (`rotate(180deg)`): of four boxes, the first -100, 274, 100, 100, drawn -50, 154, 100, 180, as ours, and one
    more; the two others not (the next item);
  - `transform-017` fails for another cause: an absolute box 150 above the top of another, itself 150 down the columns, is told in
    that one's first column, not in the column before.
  Told as Chromium does, the first seven would pass, and be told where nothing is drawn.
- **Known difference: what goes past the last fragment.** An absolute box, or what overflows, in the columns after a transformed
  box's last fragment is drawn by Chromium in each of those columns, through the transformation about an empty fragment at its top
  (`transform-012`: at 0, 34); we draw it with the last fragment, through the transformation about that one (at -150, 188).
  Chromium tells scripts our place, so `transform-012`, `-015`, `-016` and `-025` pass here though what they draw past that
  fragment is elsewhere; in `transform-009` and `-013` it is one more reason to fail.
- **Known difference**: fragments that a turn puts over one another are drawn part after part here; Chromium draws the backgrounds
  of all of them, then all that is in them.

Counted on 2026-12-24, box by box against Chromium 152, on 4,355 of the 30,822 pages (css-break's of transforms, clones, fieldsets,
tables and grids, and the other pages with columns), before (`04cdaecd`) and with this step, empty boxes and spanners in it: 9 more
pass (css-break `transform-012`, `-014`, `-015`, `-016`, `-025`, `grid/grid-lanes/box-decoration-break-clone-005`; css-multicol
`multicol-fill-balance-010`, `-011`, `multicol-span-all-017`), none less.

Time of long pages, of version `994d56c0` and with this step, in seconds of the clock, one run each of an unoptimized build on a
machine at work with other builds, so only good to tell that nothing grows faster than the page: opening it, drawing it first,
then finding what is under a hundred points.

| in columns | opening | drawing | a hundred points |
|---|---|---|---|
| turned boxes, 10,000 | 0.96, 1.85 | 0.076, 0.282 | 0.70, 2.77 |
| the same, 40,000 | 4.01, 7.12 | 0.281, 1.012 | 2.07, 9.85 |
| moved boxes (`translate`), 10,000 | 1.18, 1.77 | 0.091, 0.333 | 0.80, 0.90 |
| the same, 40,000 | 5.21, 6.34 | 0.661, 0.676 | 3.10, 5.73 |
| boxes in one turned box, 10,000 | 1.92, 1.64 | 0.174, 0.106 | 0.247, 0.248 |
| the same, 40,000 | 3.73, 4.79 | 0.435, 0.261 | 0.661, 0.458 |
| boxes in four turned columns, 10,000 | 1.50, 0.64 | 0.175, 0.091 | 0.305, 0.149 |
| the same, 40,000 | 5.95, 2.54 | 0.356, 0.363 | 0.895, 0.758 |
| links of one turned box, 10,000 | 4.69, 3.64 | 0.800, 4.233 | 1.00, 8.71 |
| the same, 40,000 | 12.85, 17.53 | 2.779, 12.147 | 2.56, 12.15 |

What a box is drawn in takes its nodes again for each part: about four times for four columns, never more than the bounds above.

What an ordinary page pays, in millions of instructions of the whole process (`cards_measured` in `lilyframe-host`'s
`transforms_in_columns`, an optimized build, one test at a time, the second of its two runs, 2026-12-24), of version `935cb9db`
and with this step: 200 cards of a heading, a line or two and a link, in three columns but for the first page, whose ends are in
cards 66 and 133.

| 200 cards | first frame | a hundred points | a hundred moves |
|---|---|---|---|
| no columns | 52.7, 55.2 | 15.3, 15.2 | 29.8, 29.7 |
| in columns | 62.2, 63.7 | 16.0, 16.4 | 30.9, 31.8 |
| one moved (`translateY`) | 62.0, 62.8 | 19.0, 18.7 | 35.8, 36.5 |
| one turned (2 degrees), in one column | 62.0, 62.7 | 19.0, 18.7 | 36.0, 36.7 |
| one turned, cut between two | 62.1, 63.0 | 17.0, 19.9 | 36.7, 38.2 |
| all moved | 61.2, 62.1 | 60.2, 69.0 | 122.4, 140.3 |
| all turned | 61.4, 62.7 | 58.4, 71.6 | 123.9, 144.5 |

So one turned card in columns costs such a page nothing it can count when it is whole, and about 29,000 instructions a point when
it is cut. Opening it takes the same (169 without columns, 187 to 190 with), but with all the cards turned (180, 190), and so does
the next frame (2.8; 5.6 to 6.2). The first frame counts 1 to 5 % more on all of them, the one without columns too, where nothing
of this step is asked. Counted without columns after each of the step's three commits, two runs each: 52.7 and 52.8 before; 53.3
and 53.8 with the parts (`1f6ad73b9`); 53.8 and 54.1 with the empty boxes' edges (`4513bf35c`), which change the columns' code
alone but for a test when a transformation comes or goes; 54.7 to 55.2 with the presses that ask once (`91e39a11`), which a first
frame does not run. More than half of it comes with code that this page never runs: the compiler's choices around it, left as they
are. A point among 40,000 absolute boxes over one another: 52.4, 52.1 without columns; 52.4, 52.6 with columns elsewhere in the
page; 52.6, 63.3 in columns, the core asked once for each of them.

## Document ABI 46: the box where it is drawn

`lf_ui_box` ends with `drawn_x`, `drawn_y`, `drawn_width` and `drawn_height` (offset 232; `lf_ui_box` 264 bytes; C#
`UiBox.DrawnX`..): the border box where it is drawn, as Edge 158's `getBoundingClientRect` and `IntersectionObserver`
read it. Its four corners go through its own transformation (document ABI 37), then, for each ancestor up to the fixed
box it is in, less that ancestor's scroll offset and through its transformation, about the ancestor's box as laid out:
the way back of the hit test. The drawn box is the bounds of the corners (a turned box's is larger than it). When
nothing on the way transforms it, it is `x`, `y`, `width` and `height`, which stay the border box as laid out with the
scroll offsets (its size untransformed: `offsetWidth`, `ResizeObserver`). No other structure or behaviour changes.

Probed in Edge 158 (headless) on translated, scaled, turned and nested boxes, a scroller inside a scaled box and a
flex track moved by `translate3d`: the core's drawn boxes are Edge's to the hundredth
(`transformed_boxes_read_where_they_are_drawn`). Each step is kept within ±1e18, NaN as 0, as the display list's values
(audit F5): 120 nested boxes
each scaled by 1e300, then one scaled by 0 and one by `f64::MAX`, give finite drawn boxes
(`hostile_transformations_keep_the_drawn_box_finite`). What is bounded is the drawn box's edges (`drawn_x`, `drawn_y`,
`drawn_x + drawn_width`, `drawn_y + drawn_height` within ±1e18): its width and height reach 2e18 at most, for a box drawn
from one limit to the other (audit of 2026-11-25, F4; `every_step_of_the_drawn_box_stays_within_the_limit`, which also
holds each step's bound and NaN as 0). A fixed box is read through its own transformation and nothing above it, where
the core paints and hit-tests it (`a_fixed_box_is_read_through_its_own_transformation_and_nothing_above_it`; inside a
transformed box Edge draws it through that box: not done). Document ABIs 1 to 45 are refused (45: orphans, widows, baselines, the stacking-context marker and elliptical corners). The C# interop stays at 44 until the hosts' side of 45 and 46 (it refuses both cores).

## Document ABI 51: min(), max() and clamp()

A length may be a math function of a percentage and lengths, taken wherever `LF_UI_LENGTH_CALC` is: `LF_UI_LENGTH_MIN`
(8), `min(a + P%, b)`; `LF_UI_LENGTH_MAX` (9), `max(a + P%, b)`; `LF_UI_LENGTH_CLAMP` (10), `clamp(a, P%, b)`, the least
winning over the most. P is in `reserved` as `LF_UI_LENGTH_CALC`'s; `value`'s 64 bits are two IEEE singles of px, a in the
low half and b in the high one (finite, else malformed). They resolve as `calc()` does: in floats against the reference
when the box is laid out, then to the 1/64 px layout unit, never below 0 where the property is not; without the
reference they are indefinite, and a table column or cell takes one as auto. `text_indent`, the vertical-align value and
`contain-intrinsic-size` take none.

A grid's track lists and auto tracks take the four functions as breadths (`rust-ui-grid.md`), a percentage part making
the track depend on the container's size as a percentage does.

The compiler reports what the three units do not hold: `clamp()` with both bounds around a sum of px and a percentage,
and a comparison of two percentages which the container's size decides (`min(90%, 100% - 20px)`). No structure changes.
Document ABIs 1 to 50 are refused.

## Document ABI 52: calc-size(), depth and baseline-source

Additive: `LF_UI_WRAP_BALANCE_REVERSE` (4; C# `UiFlexWrap.BalanceReverse`, `flex::FlexWrap::BalanceReverse`), CSS
`flex-wrap: wrap-reverse balance`: the lines of `BALANCE` stacked as `WRAP_REVERSE` stacks them. 5 and above are refused.

`LF_UI_LENGTH_SIZE` (11), for `width`, `height` and their limits only, is a `calc-size()` of a size keyword. The unit's
bits 8 to 11 name the keyword (0 `auto`, 1 `min-content`, 2 `max-content`, 3 `fit-content`, 4 `stretch`), its bits 12 to
15 a bound (0 none, 1 `min()`, 2 `max()`); an unknown one of either, or a bit past them, is malformed. `value`'s 64 bits
are two IEEE singles, `times` in the low half and `px` in the high one, `reserved` is a third, `p`. Of the size the
keyword gives the box (its content box's, or its border box's under `box-sizing: border-box`), it makes
`size * times + px + p%`, `min(size * times + px, p)` or `max(size * times + px, p)`, never below 0; a percentage of an
indefinite reference is 0. The compiler sends a `calc-size()` of a length as the `calc()` it is, and reports the
calculations this does not hold.

`lf_ui_op` ends with `depth_offset` and `depth_length` (1176 and 1180, 1184 bytes in all), a string of the batch's text
under `LF_UI_EXTRA_DEPTH` (8), zero otherwise: what an inserted or patched node is to depth (CSS Transforms 2), empty for a
flat box. It is numbers apart by one space: flags (1 `transform-style: preserve-3d` as used, 2 `backface-visibility:
hidden`, 4 a perspective, 8 a box no element made), with 4 the perspective's length and its origin (points and a fraction
of the border box's width, then of its height), then 22 numbers for each map its transformation is a product of, when it
leaves the box's plane: a 4 by 4 map about the border box's corner, row by row, and what each unit of the box's width, then
of its height, adds to its translation. `drawn_*` of `lf_ui_box` and hit tests go through them: the depth of a box adds up
through the boxes that keep it, a perspective reaches the boxes of its element's children, the nearest box of a 3D
rendering context takes the pointer, and one whose back is hidden takes none seen from behind. A document no box of which
leaves its plane is laid out, drawn and asked as before.

`baseline_flags` takes `LF_UI_BASELINE_SOURCE_FIRST` (8) or `LF_UI_BASELINE_SOURCE_LAST` (16): the line of an
inline-level box its baseline is read from, whatever its overflow; neither, its display's own.

## Document ABI 52: boxes painted from a whole device pixel (no member changes)

`LF_UI_CONTAIN_SETTLES` (bit 10 of the style's `contain` word) marks a box that Chromium paints apart: paint containment
(`contain: paint`, `content`, `strict`), `content-visibility` other than `visible`, `will-change` naming `transform`, `rotate`,
`scale`, `perspective` or `transform-style` (not `translate`, nor `offset-path`). Its border box's corner is rounded to a
device pixel, a half down and right, and the box with all that is in it is painted, clipped and hit from there; one in
another rounds again, from where the first put it. The layout and the boxes read (`lf_ui_box`, `drawn_*` too) keep their
fractions, as `getBoundingClientRect` does. `lf_ui_document_set_paint_scale(document, scale)` says how many device pixels a
point covers (1 in a new document); the next paint and hit tests follow it. A document without such a box looks for none.

## Document ABI 52: scrolling to the left and up

`lf_ui_scroll` (C# `UiScroll`) gains `min_x` and `min_y` at its end (offsets 48 and 56; 64 bytes), 0 or less: how far
the node scrolls left and up, on an axis whose content goes that way (`direction: rtl`, `vertical-rl`, a reversed flex
container). An axis scrolls to one side only, so one of its two limits is 0. `lf_ui_document_set_scroll` clamps to them
and ignores the ones it is given; a node's scroll size is its client size and the whole range.

## Document ABI 52: anchor positioning in layout (no member changes)

`lf_ui_document_set_anchors(document, node, record, length)` (C# `RustUiDocument.SetAnchors`) gives a node its anchor
record (CSS Anchor Positioning 1): the names it is an anchor by (`anchor-name`, interned by the host as numbers), its
default anchor (`position-anchor`), its rules (an inset or a size read from an anchor's box: the compiler's
`AnchorSpec`) and its fallbacks (`position-try-fallbacks`: flips, and `@position-try` rules, each with the lengths,
alignment, default anchor and rules it gives). The record format is in `lilyframe_ui.h`; at most 8 names, 8 rules (one per
property), 16 fallbacks of both kinds and 8192 bytes. It is read whole before anything is kept: one cut short, with an
unknown tag or a value out of range is `LF_UI_MALFORMED_OPERATION`, one past the bounds `LF_UI_INVALID_COUNT`, and the node
keeps the record it had; a stale identifier is `LF_UI_STALE_ID`. An empty record takes it away; a removed node's record
goes with it at the commit that removes it. The next batch, even of no operation, lays the document out again.

The layout reads the records where a containing block lays out its absolute boxes (`flex/pass/anchor.rs`): the anchors
are the boxes laid out in that containing block (CSS Anchor Positioning 1 §2.4: an acceptable anchor is a descendant of
the box's containing block), found by one walk the first time one of its absolute boxes reads them, sorted by name; of
two by one name, the last in tree order. An inset is from the containing block's padding box (a grid area's in a grid),
a size the anchor's border box's, taken as the `width` or `height` property would be; what no rule says (several anchors, `min()`, a percentage, a margin, a
minimum or a maximum size) is a formula (entry 8, terms in postfix order), which the host's own resolution does not read; a rule whose anchor is not found
keeps the style's value (the declaration's fallback). With fallbacks, the box is laid out in its own rules, then in
each flip of them, until its margin box stays in its inset-modified containing block; with none that fits, in its own.
Absolute boxes placed earlier in the same containing block are anchors for the later ones (chains in one layout); they are
placed in tree order, whichever box they are right in (Chromium 152, probed), but in a table, a row group or a row, whose
own children go first.
A box whose default anchor is found in a scroll container's padding box, or in the root's, has all the in-flow content as
its containing block (`Pass::scrollable_block`). With a `position-area` (entry 6), its containing block is that area: its
percentages, margins and insets are of it, `normal` aligns it toward its anchor, and a box larger than its area is moved
back inside the block the area is in.
A box is laid out as if nothing had scrolled, then moved, in the axes its default anchor places it in, by the scroll
containers around that anchor, below the containing block (which option fits is read from where it is seen); without a
default anchor it stays. On the side a scroll container scrolls to, no box is moved back inside it. `set_scroll` on one that
holds an anchor forgets the cached layouts as a changed record does, and the next `apply` places the boxes. The window's own
scroll is the host's: a fixed box's record holds it (entry 7), and is sent again when it changes.

`position-visibility` (entry 9; without it, the initial `anchors-visible`): the layout tells a box that does not show
(`BoxRecord::unseen`), which keeps its place but is, with all it holds, neither drawn, hit nor in the accessibility tree;
`lf_ui_document_read_scene` flags them `LF_UI_SCENE_UNSEEN`. As Chromium 152 (probed): a box shows wherever its anchor is
when it only reads that anchor's size; the window, the containing block's own clip, `overflow: clip` and `clip-path` hide no
anchor. `contain: paint` does in Chromium and does not here, and scroll bars are not taken off what a scroll container
shows. `anchors-valid`, which Chromium does not have, is invalid. Whether a box overflows, for `no-overflow` as for its
fallbacks, is read where the scroll left it: the edges its insets set went with its anchor, those of its `auto` insets
stay the containing block's. Chromium keeps the last fallback that fitted, and here the first that fits is taken at each layout.

**C# not compiled.** This change renamed one member of the C# interop: `UiSceneItem.Reserved` is `UiSceneItem.Flags`, in
`src/LilyFrame.UI.Interop/UiSceneCommand.cs` (same offset 52, same type, 56 bytes in all; `UiSceneCommand.Reserved` is
unchanged). It was written on a Mac without the NuGet packages: whoever builds the C# side checks it first. A C# host that
hit-tests from the scene has to skip the items with this flag; none of it does yet.

A try (entry 5) ends with a count of formulas, 0 for none: a record written before formulas, without that byte, is refused
whole. The core reads no anchor for a box whose containing block is an inline box: the host places it itself, with its rules
alone, not its formulas, and it always shows.

`lf_ui_document_inline_containing_block(document, node, out)` gives that host the block: x, y, width and height, in
`lf_ui_document_read_boxes`' coordinates, of the containing block an inline box is for the absolute boxes in it (CSS 2.1
§10.1). A new call alone (absent from older libraries of ABI 52); the C# interop does not have it. It is the block the layout
itself used (`Pass::inline_box_bounds`), kept when the inline box's record is made, in an era-scoped table beside
`column_rows`, for a positioned box (or one a filter makes hold such boxes) that has an absolute box in it; from the second layout on nothing is
kept for another. `out` is written for `LF_UI_OK` alone: a null or overlapping pointer is `LF_UI_INVALID_ARGUMENT`; a node that is no
such block, on no line, or without such a box in it `LF_UI_INVALID_REFERENCE`; `LF_UI_WRONG_DOCUMENT` or `LF_UI_STALE_ID` as
elsewhere; and `LF_UI_STALE_REVISION` while committed changes wait for their layout. In Chromium 152 (probed through an
absolute child with all its insets 0, 40 cases, all equal here: over one, two and three lines; left to right, right to left,
`vertical-rl` and both; with borders and padding and without), it goes from the first fragment's start padding edge to the
last one's end; when the last one ends before the first one starts, it is 0 wide at the first one's start, never negative.

### Boxes on several lines

The rectangle of an inline box or of a text over several lines (`lf_ui_document_read_boxes`) is what surrounds them all, as
`getBoundingClientRect`'s. It also holds what is beside the box on its first and last lines, and what is between its lines:
a press there is not on it. `UiDocument::hit_test`, and all that searches as it does, asks the lines for a point in such a
rectangle (`retained/lines.rs`). Nothing is kept at a layout for it: the painter's own walk of a container's lines
(`FragmentPainter`, `RunPainter`) says instead of drawing where each box is, once for the container a point falls in, and the
last eight containers asked for are kept (16,384 boxes in all, the last one's however many) until the scene changes. A box no
higher than one line of its font and edges is on one line and asks nothing. A search asks for the lines of so many paragraphs
at most: once it left 256 boxes whose rectangle holds the point and whose lines do not, the next box is where its rectangle is,
and has the press (paragraphs laid over one another alone get there: 128 of them, each with a link and its text). The host's own
searches ask of 256 boxes, and go by the rectangles past them too.

`lf_ui_document_is_at(document, node, x, y, out)` says so of one node: 1 when its box is at the point as laid out (its
rounded corners aside), 0 otherwise; for a host that looks for the point itself, as `lilyframe-host` does in a page scrolled
under a fixed box. A new call alone (absent from older libraries of ABI 52); the C# interop does not have it. `out` is
written for `LF_UI_OK` alone; its errors are those of `lf_ui_document_inline_containing_block`, a coordinate that is not
finite being `LF_UI_INVALID_ARGUMENT`.

Measured on 2026-12-24 against Chromium 152: 37 pages, `elementFromPoint` at 3,870 points of each (450 by 129 px, every 5 by
3), and the same pages scrolled under a fixed box. On the 34 of them without columns (131,580 points) the element told
was another one than Chromium's at 6,563 points before, at 49 now; scrolled, at 6,606 before and at 101 now, 52 of these on two
pages whose box starts above the page, which the scrolled page draws and the other cuts.
The first press in a paragraph costs what a paint of it does, and the next ones a walk of its children. Counted on 2026-12-24 in
one paragraph of so many links, each on two lines: millions of instructions of a press through the host, not optimised (200 px
wide, Arial; `ri_instructions`, which other work on the machine does not change):

| links | first press | next press |
|---|---|---|
| 1,000 | 540 | 5.9 |
| 10,000 | 5,455 | 58 |
| 20,000 | 10,984 | 117 |
| 40,000 | 22,051 | 233 |

Optimised, in the core alone (40 px wide, its tests' measurer), the first press took 4.5 ms among 1,000 links and 178 ms among
40,000, the next 0.02 and 0.78 ms, a paint 4.8 and 199 ms: one run, on a machine whose other work held up the two sizes between
(197 ms and 523 ms for the first press among 10,000 and 20,000).

Known differences: Chromium's point is a rectangle of 1 px by 1, so that a box that starts at 87.906 is hit at 87, and here
its edges are exact; a text under `display: contents` ends before its trailing space.

`lf_ui_document_read_parts(document, node, parts, capacity, out_count)` gives the fragments a transformed box broken by columns
is drawn from (step 2f), x, y, width and height each, as laid out; none for a box drawn at once. For a host that looks for a
point itself. It writes as the next one does, with the same errors, and is a new call alone too.

`lf_ui_document_read_client_rects(document, node, rects, capacity, out_count)` gives a node's boxes where they are drawn, as
`getClientRects` (CSSOM View 1 §6): x, y, width and height each, one for each line of an inline box or a text, from the first,
else the box alone; none for a node without a box. `out_count` is their number, written for `LF_UI_OK` and for
`LF_UI_BUFFER_TOO_SMALL`, which writes no rectangle (a null `rects` with a capacity of 0 asks for the count). A new call alone,
as the one above.

Known difference, kept: Chromium makes no box for an inline element that draws nothing itself, and its `getClientRects` then
gives a rectangle for each of its children on a line: two for `<a>one <b>two</b></a>`, one for each run of a bidirectional
text, one 0 wide for a `<br>`. The specification asks for one for each of the element's boxes, one a line: that is what is
given here, and what Chromium gives as soon as the element has a border or a background.

The layout cache: a changed record forgets the cached layouts of its node and of every ancestor (`UiDocument::set_anchors`,
`stage_anchors`), as a changed style does, and a changed anchor box changes its ancestors' layouts too; an anchored box is
placed by its containing block, an ancestor of every anchor it may read, so a containing block answered from the cache is
one below which nothing an anchor reads changed (`an_anchored_box_follows_its_anchor_through_the_layout_cache`).

The compiler, which does not know the containing block, takes its flow from the parent for the logical keywords (`start`,
`block-end`, `inline`): they are wrong where the containing block is further up and has another writing mode or direction.
A record is in physical terms, whatever the writing modes, but for its alignments and its centers (rules 6 and 7), which are
`justify-self`'s and `align-self`'s: the pass turns it into those of the containing block (`Anchoring::framed`). The page's own
block goes the root element's way (`Pass::principal`). A document without records reads none: one
test per absolute box. Document ABIs 1 to 51 are refused.
