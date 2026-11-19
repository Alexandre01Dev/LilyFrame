# LillyFrame.UI: Rust-first fixed-box layout spike

LillyFrame owns the experimental Rust design core. A C# host is a consumer; FrogLight could be another
consumer. FrogUI is game UI, **not** the LillyFrame web-design core. The existing C# L5 `LayoutEngine` is
unchanged and is referenced only by the interop tests as an oracle. No second renderer, SkiaSharp, or
FrogEngine dependency was added. Feeding the existing FrogEngine renderer a scene batch is future work,
after the core is validated.

This is a prototype of the preferred Rust-first design, not a final ABI or evidence of a performance advantage.
Standard browser HTML/CSS remains a separate path. There is no browser integration or CSS implementation here:
no parsing, selectors, cascade, auto/percentage sizes, flex grow/shrink/wrap, alignment options, margins,
borders, transforms, text, images, clipping, focus, events, or DOM. Invalidation and change-only recalculation,
and batching events/deltas, are **not implemented**. Every layout call recomputes the full submitted list.

## Exact subset

- One immutable flat list, 1–10,000 nodes, maximum depth 128 including the root. The root is at index 0 with
  parent `UINT32_MAX`; every other node names an earlier index. This rules out cycles and multiple roots.
- Root origin is `(0,0)`; X goes right and Y down. Width and height are fixed positive border-box dimensions,
  including uniform padding (no border). Each node declares the direction for its direct children (`row` or
  `column`), four-sided padding, and main-axis gap. Padding and gap are nonnegative. Values above `1e9` or
  nonfinite values are invalid, as are unknown direction tags and nonzero reserved fields, even on leaves.
- Children advance in sibling input order, from the parent's top-left plus padding. Each additional sibling
  starts at the preceding sibling's far edge plus the parent's gap, along the main axis only. There is no
  trailing gap. Branches may be interleaved as long as every parent precedes its children. The output preserves
  the flat input order for painting, with the original index and unchanged straight packed `0xRRGGBBAA`.
- Padding must fit on both axes. Children must fit the parent's padded content box. A valid scene has no
  sibling/subtree overflow or intentional sibling overlap controls; ancestor boxes enclose their descendants
  and can be drawn underneath them. Invalid geometry is rejected, not clipped, resized or partially emitted.
- All geometry is IEEE 754 binary64, added in input order without pixel snapping or epsilon slack for bounds.
  Far edges are checked in `[0, 1e9]` from the returned rounded origins plus sizes. Nonnegative operations keep
  origins nonnegative. A positive width/height that rounds to a zero extent at its scene origin is rejected.
  Very small padding/gaps can round away; stay away from exact fit thresholds if that rounding matters.
  The L5 comparison uses absolute tolerance `1e-5` in logical units, which is **not** a production epsilon.

The Rust algorithm is safe code, iterative, linear in node count for both time and scratch space. Each
nonempty batch that reaches the layout core allocates a fresh `Vec::with_capacity(node_count)` of placement
records. The requested storage is `node_count * size_of::<Placement>()`, excluding allocator overhead; the
internal `Placement` size is not part of the ABI. After validation and a capacity check, Rust copies each
verified rectangle from scratch into caller storage. This protects the no-partial-writes contract but costs a
native allocation and a write pass on every successful calculation. There are no callbacks, caches, or
global mutable UI state.

## ABI and ownership

[`lillyframe_ui.h`](../native/lillyframe-ui/include/lillyframe_ui.h) is the native contract. Experimental ABI 1
is native-endian, 64-bit, C calling convention, natural 8-byte alignment: `lf_ui_node` is 48 bytes and
`lf_ui_rect` is 40 bytes. It exports:

```c
uint32_t lf_ui_abi_version(void);
uint32_t lf_ui_layout_batch(const lf_ui_node *nodes, uint32_t node_count,
                           lf_ui_rect *rects, uint32_t rect_capacity, uint32_t *out_count);
```

| Status | Value | Meaning |
| --- | ---: | --- |
| `OK` | 0 | All `node_count` rects written; the unused tail is untouched. |
| `INVALID_ARGUMENT` | 1 | Missing or misaligned pointer, byte-range overflow, or overlapping ranges. |
| `INVALID_COUNT` | 2 | Node count outside `1..=10000`. |
| `INVALID_TREE` | 3 | Invalid root or parent index. |
| `INVALID_NODE` | 4 | Unsupported field or invalid numeric value. |
| `DEPTH_LIMIT` | 5 | Tree exceeds 128 levels. |
| `GEOMETRY_LIMIT` | 6 | Impossible padding, child overflow, coordinate bounds exceeded, or collapsed extent. |
| `BUFFER_TOO_SMALL` | 7 | Valid scene; `out_count` reports the required capacity. |
| `PANIC` | 8 | Unexpected Rust unwind in layout. This does not catch aborts or OOM. |

No non-OK result writes any rect. `INVALID_ARGUMENT` and `INVALID_COUNT` leave even the C count slot untouched;
other errors set it to zero except `BUFFER_TOO_SMALL`. For a fully validated input batch, required count is
exactly the input count. Zero output capacity may use a null pointer. Invalid trees/numerics are not masked by
insufficient capacity.

**C ABI (unsafe for callers):** The caller owns initialized input, writable output for the full advertised
capacity, and a writable count slot. The native boundary rejects numeric range overlap, including overlap with
the count slot, before writing or forming a Rust slice. This is not a pointer validator: the caller guarantees
alignment, allocation extent and provenance, and lifetime through the synchronous call. It may share immutable
input across threads, but concurrent output/count ranges must be exclusive. Rust retains no pointers and no
allocation ownership crosses the ABI. A caller that violates the memory contract can cause process failure.

**.NET binding (no public pointers):** `LillyFrame.UI.Interop` targets .NET 10 and loads a trusted absolute
path with `NativeLibrary.Load`. It checks `lf_ui_abi_version` once per open and resolves the Cdecl layout
export once. A `SafeHandle` releases the module, including failed export/version resolution. A lifetime lock
covers each synchronous call and serializes that instance with `Dispose`; disposal is idempotent and later
calls throw `ObjectDisposedException`. Do not load arbitrary native modules; this is not a sandbox.

```csharp
using var layout = new RustUiLayout(trustedAbsoluteLibraryPath);
UiLayoutStatus status = layout.Layout(nodes, rects, out uint rectCount);
```

`Layout(ReadOnlySpan<UiNode>, Span<UiRect>, out uint)` uses blittable sequential structs and pins the supplied
storage only for constant-time byte-range overlap checks and one layout invocation. Overlapping spans
(including views of the same memory with different types), or a result count aliased into either span, throw
`ArgumentException` before calling Rust or modifying either buffer. There is no input copy, output allocation,
array marshaling, or per-node native call in the binding. Error results describe the native status and the
managed count is zero unless successful or undersized; it is assigned from a separate local native count slot.
The caller may reuse the arrays immediately after return, but must not mutate input or access output/count
while a call is in progress. The lifetime lock is not a lock on caller buffers; synchronization of shared
storage is still the caller's responsibility. The binding assumes spans were constructed over valid storage.

## Validation and platforms

```sh
./scripts/test-rust-ui.sh
```

The script requires preinstalled matching 64-bit Cargo, rustc (edition 2024), the .NET 10 SDK, and a host `cc`
(Clang or GCC with POSIX `dlopen`). It runs `cargo test` and `cargo build` with `--locked --offline` and the
explicit host triple reported by `rustc -vV`; the loader fixtures also use that triple. Cargo output is
pinned to `native/lillyframe-ui/target` unless the script-specific absolute `LILLYFRAME_RUST_UI_TARGET_DIR`
is set. The test script and [probe launcher](../examples/RustUiProbe/README.md) ignore inherited Cargo target
and output-directory settings; neither falls back to `target/debug` or `target/release`.

The C11 smoke compiles the actual header with `cc -std=c11 -Wall -Wextra -Werror`: it checks sizes,
alignments, and offsets, then loads the **same absolute library path** as .NET to check the ABI version,
layout results, and insufficient capacity without partial writes. It removes only its own temporary
executable and directory. A missing compiler, build artifact, or loader fixture fails rather than skips.
If NuGet packages are already cached, use `./scripts/test-rust-ui.sh --offline-nuget` for local-only restore.

The shared script preflight checks the physical repository path and optional target override before invoking
Rust/.NET tools or creating build artifacts, in **both** normal and offline modes. It conservatively refuses
control characters and `; , % $ @ ( ) ' " ? * = \ : # & | < >` plus backtick, `^` and `[ ]` because shell
quoting alone does not neutralize MSBuild property parsing or every path ambiguity. Spaces and Unicode remain
allowed. Project paths are separately
quoted arguments in normal mode; offline mode additionally passes the source directory in `-p:RestoreSources`.
The regression tests check argument boundaries with fake tools and verify early rejection, not the behavior of
every possible MSBuild version or character. The scripts do not sandbox trusted build tools, environment,
NuGet configuration, or project code. Direct `dotnet`/Cargo invocations bypass this script preflight.

To reproduce the stale-library regression, run `./scripts/test-rust-ui-host-target.sh --offline-nuget`.
It creates a separate ignored Cargo target directory, puts a real host library reporting ABI 99 in its
flat `debug/` path, sets a non-host `CARGO_BUILD_TARGET`, and runs the full host suite. xUnit asserts the
independently computed host path before loading. A control run points xUnit at the stale library and
requires the expected ABI mismatch. The script keeps its logs without overwriting existing artifacts.

**`dotnet test LillyFrame.sln` alone does not validate the FFI.** It runs the existing suites, including the
architecture tests, but not the Rust, C11, or opt-in .NET interop tests. There is no tracked CI workflow wiring
in this worktree; run the two commands separately. Direct opt-in .NET test runs require two absolute paths:
`LILLYFRAME_RUST_UI_LIBRARY` (the trusted library under `native/lillyframe-ui/target/<host>/debug/`) and
`LILLYFRAME_RUST_UI_FIXTURE_DIR` (the `interop-loader-fixtures` directory under `target/<host>/`).

The loader tests check that failed opens produce diagnostic errors, and observe reference release with
unloadable fixtures for missing exports, version mismatch, explicit `Dispose`, and SafeHandle finalization.
They use `RTLD_NOLOAD` with a positive control; library residency is not generally evidence of an outstanding
reference. On the tested macOS build, the real Rust library remained resident even after successful,
balanced `dlopen`/`dlclose` in a standalone native probe. A separate test uses the real layout before/after
GC collections (with the binding live), not the fixture. The numeric range tests use integers near
`usize::MAX`, not fabricated or dereferenced addresses.

The shared L5 fixture `fixed padded row and nested column` uses fixed border boxes and absolute offsets
normalized from L5's parent-relative bounds. A separate comparison adapts L5's `zero shrink overflows`
fixture to fixed positive child heights and confirms the deliberate overflow rejection in Rust, where L5
allows overflow. This does not establish CSS or general L5 parity.

The probe and tests ran on macOS arm64 (`aarch64-apple-darwin`, .NET 10, Apple Clang 21 for the C11 smoke).
The benchmark also ran on macOS arm64. The scripts select `.dylib` on macOS and `.so` on Linux
(not verified on Linux). The scripts do not support Windows; there is no verified Windows DLL build,
loader test or distribution workflow. There are no binary distributions in this spike.

## Observed microbenchmark

One run of the [probe benchmark](../examples/RustUiProbe/README.md): macOS 27.0 (`26A428`), Arm64, .NET runtime
10.0.3 (SDK 10.0.103), Homebrew `rustc 1.98.1 (48a229cea 2026-09-01)` and Cargo 1.98.1, Release on both sides.
Each input is a wide row (a root plus direct leaves). One thread, 2,000 warm-up and 5,000 measured
repetitions per size. Buffers and library load were outside timing. One layout ABI call per calculation by
design; version negotiation at open is separate. The table shows totals and means, not a distribution.

| Nodes | Total time | Mean per layout | Managed GC bytes (calling thread, total) |
| ---: | ---: | ---: | ---: |
| 1 | 0.732 ms | 0.146 µs | 0 |
| 100 | 7.008 ms | 1.401 µs | 0 |
| 1,000 | 32.916 ms | 6.583 µs | 0 |
| 5,000 | 159.318 ms | 31.864 µs | 0 |

These wall times include validation, layout, the native scratch allocation and rectangle copy, interop and
result checks. The GC counter does not measure native allocation volume or cost, nor does it cover startup,
error paths, or other threads. This is a synthetic run on a shared machine, not a baseline, a tail-latency
estimate, a guarantee, or a framework comparison.

## Next experiment: reusable Rust scratch (not implemented)

Evaluate an opt-in context-owned placement vector before changing the experimental API. Rust would own the
vector and expose an opaque context via a separate create/destroy pair. C# would own the context via
`SafeHandle`, with a module lease (`DangerousAddRef`/`DangerousRelease`) held until native destruction, even
if either handle is finalized. The per-context lock would serialize layout and dispose. Native C callers
would need to serialize a context's use/destruction; independent contexts may run in parallel. No input or
output pointer would outlive its call.

Keep the stateless ABI as a reference. A context call would validate pointer ranges and clear/reuse scratch,
reserve up to the node limit as needed, and publish rectangles only after full validation and the capacity
check. Errors (including growth failure) must leave output untouched and the context safe to reuse. This design
would still copy verified rectangles to the caller; no universal allocation claim follows from reuse.
Compare cold, growing and warmed calls, account for Rust allocations separately, and test fresh-vs-reused
parity, valid/invalid interleaving, capacity and alias sentinels, independent concurrent contexts, and
finalization/dispose order before adopting the change.
