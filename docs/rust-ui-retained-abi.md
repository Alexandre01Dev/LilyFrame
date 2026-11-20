# Retained Rust UI document: C ABI, C# binding and measured costs

This step gives C# (and any C caller) a way to drive the retained Rust tree described in
[rust-ui-retained-spike.md](rust-ui-retained-spike.md). It is experimental: the ABI is versioned and checked, but it is
not frozen. FrogUI remains FrogEngine's game UI and is not involved. The C# layout (`LillyFrame.Layout`) stays an
oracle only; no UI rule is computed in C#.

## Shape of the ABI

The exports are declared in `native/lillyframe-ui/include/lillyframe_ui.h` and implemented in
`native/lillyframe-ui/src/ffi/document.rs`:

| Export | Role |
|---|---|
| `lf_ui_document_abi_version()` | Version of the document structures and exports (currently 1), separate from the stateless ABI 1. |
| `lf_ui_document_create(abi_version, reserve, &doc)` | Refuses any `abi_version` but its own (`LF_UI_ABI_MISMATCH`); reserves up to 10,000 nodes. |
| `lf_ui_document_apply(doc, expected_revision, ops, n, ids, ids_cap, commands, commands_cap, &result)` | One whole batch, one call. |
| `lf_ui_document_read_scene(doc, items, cap, &info)` | Full committed scene in painter order, for a first frame or a resynchronization. |
| `lf_ui_document_destroy(doc)` | Exactly once, before unloading the module. |

**Version check at open.** The C# binding checks the base ABI (`lf_ui_abi_version`) and the document ABI
(`lf_ui_document_abi_version`) after loading, then passes its own expected version to `create`, so a C caller that
skipped the check is refused too. A test fixture library reporting document ABI 98 is rejected and unloaded.

**Operations** are fixed-size 120-byte `lf_ui_op` records (`INSERT`, `PATCH`, `MOVE`, `REMOVE_SUBTREE`). A node is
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
  (nodes whose box the batch computed).

**All or nothing.** The core now stages a batch, reports the sizes of its outputs, and only then commits
(`UiDocument::stage_batch` / `commit_staged` / `discard_staged`). On any status other than `LF_UI_OK` nothing is
committed and no identity or command is written. `LF_UI_BUFFER_TOO_SMALL` reports both required capacities; retrying
the same batch with them succeeds.

**Memory and threads.** Native retains no caller pointer and never calls back. Every used range is checked for null,
alignment, size overflow and pairwise overlap (operations, identities, commands, result, and the document object)
before anything is read or written; these checks cannot prove a pointer valid. Zero-capacity buffers may be null.
A document is not thread-safe: calls on one document are serialized (the C# binding holds a lock); separate documents
may run concurrently. An unexpected panic returns `LF_UI_PANIC` and *poisons* the document (`LF_UI_DOCUMENT_POISONED`
for every later call except destroy); the committed state is kept but no longer trusted. This is stricter than the
scratch context, which stays usable after a panic, because a retained document has state a panic may have left
half-staged.

## C# binding

`LillyFrame.UI.Interop.RustUiDocument` loads a trusted library from an absolute path, checks both versions, creates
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
are built with `UiOperation.Insert/Patch/Move/RemoveSubtree`; user-input errors are statuses, never exceptions.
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

Two more document-ABI-1 exports, implemented in `src/retained/pointer.rs` (core) and `src/ffi/document/pointer.rs`:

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
