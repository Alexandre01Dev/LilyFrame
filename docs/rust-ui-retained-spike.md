# Experimental retained fixed-box model in safe Rust

> **Update:** a versioned C ABI, a C# binding and measurements now exist for this model; see
> [rust-ui-retained-abi.md](rust-ui-retained-abi.md). The text below describes the original pure-Rust step.

This is a bounded next step after the stateless fixed-box layout and reusable `Workspace` scratch. It adds a
pure-Rust retained tree and transactional mutation API in `native/lillyframe-ui/src/retained.rs`. It does **not**
add a C ABI export, C# wrapper, renderer, or a complete LillyFrame UI runtime. The Rust API is safe Rust only and
uses the existing fixed-box layout algorithm for final geometry validation and rectangle computation.

FrogUI remains FrogEngine's game UI; it is not the LillyFrame web-design core. This work adds no FrogUI UI logic.
It does not implement CSS, DOM, browser behavior, HTML, focus, events, input, fonts, text, images, WebView, or
rendering. Standard browser HTML/CSS remains a separate path. There is no performance claim or benchmark here.

## Rust API and transaction shape

`retained::UiDocument::new()` creates an empty document. A caller reads `snapshot()` for a borrowed safe Rust
view and submits ordered operations with `apply_batch(expected_document_revision, &[Mutation])`. `Mutation` has
exactly four safe Rust variants:

- `Insert` creates a root in an empty document, or a child under an existing parent. It provides the complete
  fixed-box `Style` (width, height, padding, gap, row/column direction, packed RGBA). A child is appended or
  inserted immediately before a named **direct child**.
- `Patch` replaces only fields whose `StylePatch` option is `Some`; omitted fields are unchanged. An empty patch
  is allowed and is a no-op. The typed Rust shape cannot express duplicate fields or unknown operation tags;
  any future ABI must validate raw tags/fields separately.
- `Move` reparents a node and its whole subtree without changing its IDs, with the same direct-child anchor rule.
  The root cannot move, and moving a node below itself is rejected as a cycle.
- `RemoveSubtree` removes the target and all descendants. Removing the root leaves a valid empty document; there
  is no implicit adoption of its children.

The batch is staged in a bounded arena, operations are applied in order, and the final candidate tree is flattened
in painter preorder. Geometry is validated only after all operations, allowing coordinated parent/child size
changes within one transaction. If the final candidate is nonempty, it is computed once with the existing layout
`Workspace`; a model no-op skips layout entirely. Any invalid operation/reference, stale expected revision,
invalid final geometry, work/capacity limit, revision exhaustion, or reported fallible allocation error returns
without changing the committed tree, IDs/free list, revisions, or cached rectangles. Staging and scratch capacity
may grow or their contents may change on a failed attempt; they are private and are rebuilt from committed state
before the next batch.

The bounded representation uses linked parent/first-child/last-child/sibling indices in an arena, avoiding
linear sibling edits. Arena slots are capped at 10,000, including retired slots. Free slots are reused and their
generation increments; a slot at `u32::MAX` generation is retired rather than wrapped. Existing IDs include a
process-unique document epoch, slot, and generation. An ID from another document yields `WrongDocument`; a
removed or reused ID yields `StaleId`. A temporary `NodeRef::Inserted(operation_index)` can name only a preceding
`Insert` operation in the same batch. A reference to an inserted node removed earlier in that batch is stale.
`BatchResult.inserted_ids` is in insert-operation order and contains `None` for inserted nodes removed before
commit. Epochs are unique within one loaded module process; persistence across module unload/reload is not promised.

## Bounds and numeric semantics

- At most 10,000 live nodes and 10,000 operations per batch.
- Maximum tree depth is 128 including the root, using iterative traversals.
- Cumulative subtree visits during removals and ancestor steps during moves are limited to 1,280,000 per batch.
- Width/height are finite, positive, and at most `1e9`; padding/gap are finite, nonnegative, and at most `1e9`.
  The reused layout algorithm also rejects impossible padding, child overflow, out-of-range/collapsed geometry,
  invalid tree structure, and depth overflow.
- Layout retains the existing exact IEEE 754 binary64 arithmetic and bound checks; there is no epsilon or pixel
  snapping. Padding and gap signed zero are canonicalized to positive zero. Width/height must be positive.
  Model and scene equality compare each defined float field by `to_bits()` after canonicalization, and compare
  defined IDs, indices, and color fields explicitly; they do not hash raw struct padding.
- A zero alpha byte does not remove a node: transparent nodes remain in layout and snapshots.

`document_revision` advances only when final model identity, preorder/order, hierarchy, or style values differ.
`scene_revision` advances only when ordered IDs, absolute rectangle coordinates/sizes, or RGBA differ. Thus a
padding-only change to a leaf can advance the document revision without advancing the scene revision. Empty reads,
empty batches, and final model no-ops do not advance either revision. A model change conservatively recomputes the
whole candidate; there is no selective invalidation or dirty-notification system.

The document retains committed model/preorder data, staging arena/free-list data, reusable traversal/mapping and
layout scratch, a candidate model, and committed/staged rectangle vectors. Persistent vector growth uses
`try_reserve` where feasible. This is not a guarantee that arbitrary allocator failure is recoverable: allocator
abort/OOM and process aborts remain outside the API guarantee. A test-only checkpoint injects a transaction
failure after staged mutations to verify rollback; it is not an allocator-failure simulation.

## Ownership and intentionally absent work

A snapshot is a borrowed Rust slice tied to the document borrow. It returns no raw/native pointers, and this work
makes no cross-thread buffer-publication contract. No per-element FFI exists because there is no new FFI at all.
The existing stateless and scratch-context exports/header and current C# binding are unchanged.

This spike does not implement a renderer, CSS or DOM, browser/WebView integration, focus, events, input, fonts,
text, resource ownership, animation, scheduling, automatic invalidation, cross-thread snapshots, or a C# batch
binding for retained mutations. It makes no complete-CSS, browser-equivalence, or performance promise. Any future
binding needs a separate safety review, raw-tag and buffer validation, ownership/threading decisions, and batched
rather than per-element calls.

## Validation

On the tested macOS arm64 host (`aarch64-apple-darwin`):

```sh
cargo test --manifest-path native/lillyframe-ui/Cargo.toml --offline --locked --target aarch64-apple-darwin
cargo fmt --manifest-path native/lillyframe-ui/Cargo.toml -- --check
cargo clippy --manifest-path native/lillyframe-ui/Cargo.toml --offline --locked --target aarch64-apple-darwin --all-targets -- -D warnings
./scripts/test-rust-ui.sh --offline-nuget
```

Measured on that host: 42 Rust unit tests pass (18 pre-existing for layout and the existing FFI, 24 new for this
retained module), the C11 header/runtime smoke passes, and the 31 pre-existing .NET interop tests pass. `cargo fmt
--check` and `cargo clippy --all-targets -- -D warnings` are clean. The built library still exports exactly
`lf_ui_abi_version`, `lf_ui_layout_batch`, `lf_ui_context_create`, `lf_ui_context_layout_batch` and
`lf_ui_context_destroy`; this work adds no exported symbol, no header entry, and no C# binding.

The retained tests cover temporary references (including forward, self, and non-`Insert` operation indices),
insert/move anchors that must be direct children, single-root rules, preorder painter order with non-preorder
sibling edits, reparenting, cycles, root removal to an empty snapshot, document epochs and slot generations
(including retirement at `u32::MAX` without wrapping), repeated and reused identifiers within one batch,
atomic rollback on a late invalid reference and on an injected post-staging failure, final-only geometry
validation for coordinated parent/child resizes, invalid numeric patches, depth/node/operation/cumulative-work
boundaries, revision semantics for no-ops versus non-visual versus color changes, skipped layout proven by a
test-only invocation counter, zero-alpha entries, a differential fixture against the stateless layout in
equivalent preorder, deterministic seeded patch sequences against a simple reference model, and a deterministic
seeded insert/move/remove sequence (600 steps, 555 accepted and 45 rejected on the recorded run) compared against
a naive reference tree, asserting committed order, identifier uniqueness and rectangle equality after every
accepted step and byte-identical committed state after every rejected one.

Not covered by tests: any C ABI or C# path for retained mutations (none exists), real allocator failure (the
injected checkpoint is not an allocator simulation), concurrency, and performance. The existing script also runs
the pre-existing Rust/C11/.NET host interop tests for the unchanged native ABI. These checks do not prove a
future retained C ABI or renderer.
