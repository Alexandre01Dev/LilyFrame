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

The Rust algorithm is safe code, iterative, linear in node count for both time and scratch space. It uses
one bounded temporary vector for placement scratch and verified rectangles; the buffer is published only on
success. There are no callbacks, caches, or global mutable UI state.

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
cargo test --manifest-path native/lillyframe-ui/Cargo.toml --offline --locked
cargo fmt --manifest-path native/lillyframe-ui/Cargo.toml --check
cargo clippy --manifest-path native/lillyframe-ui/Cargo.toml --offline --locked --all-targets -- -D warnings
./scripts/test-rust-ui.sh
```

The script builds Rust offline and runs the opt-in .NET tests against the actual library. Use
`./scripts/test-rust-ui.sh --offline-nuget` with the NuGet test packages already in the global cache; this opts
out of NuGet audit and configures a local-only restore source. The interop tests are not included in the
baseline solution test run: direct runs need `LILLYFRAME_RUST_UI_LIBRARY` set to the absolute path of a trusted
compiled library and fail rather than skip without it. The library itself is included in the solution and in
the architecture dependency tests. The shared L5 fixture `fixed padded row and nested column` uses fixed
border boxes and absolute offsets normalized from L5's parent-relative bounds. A separate comparison adapts
L5's `zero shrink overflows` fixture to fixed positive child heights and confirms the deliberate overflow
rejection in Rust, where L5 allows overflow. This does not establish CSS or general L5 parity.

The probe, tests and benchmark were run on macOS arm64. The shell script selects `.dylib` on macOS and `.so`
on Linux (not verified on Linux). The script does not support Windows; there is no verified Windows DLL
build, loader test or distribution workflow. There are no binary distributions in this spike.

## Observed microbenchmark

One run of the [probe benchmark](../examples/RustUiProbe/README.md): macOS 27.0 (`26A428`), Arm64, .NET runtime
10.0.3 (SDK 10.0.103), Homebrew `rustc 1.98.1 (48a229cea 2026-09-01)` and Cargo 1.98.1, Release on both sides.
Single thread, 2,000 warm-up and 5,000 measured iterations per size. Buffers and library load were outside
timing. One layout ABI call per calculation by design; version negotiation at open is separate.

| Nodes | Total time | Mean per layout | Managed GC bytes (calling thread, total) |
| ---: | ---: | ---: | ---: |
| 1 | 0.648 ms | 0.130 µs | 0 |
| 100 | 6.439 ms | 1.288 µs | 0 |
| 1,000 | 31.889 ms | 6.378 µs | 0 |
| 5,000 | 156.901 ms | 31.380 µs | 0 |

These wall times include validation, layout, interop and result checks; they do not isolate FFI overhead.
The GC counter excludes Rust allocations, startup, error paths, and other threads. This is one synthetic run,
not a baseline, a latency guarantee, or a framework comparison.
