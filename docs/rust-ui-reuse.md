# Experimental reusable Rust UI scratch

This opt-in experiment extends, rather than replaces, the ABI 1 stateless function described in
[rust-ui-spike.md](rust-ui-spike.md). The earlier document's “next experiment” section is historical;
this document describes its current prototype. There is no retained UI tree, dirty checking, invalidation,
events, interaction, effects, rendering or incremental calculation. Every call validates and computes the
entire fixed-box input. Both paths use the same Rust algorithm and copy verified rectangles after validation.

## API and ownership

`lf_ui_context_create(reserve, &context)`, `lf_ui_context_layout_batch(context, ...)` and
`lf_ui_context_destroy(context)` are additive exports; ABI 1 alone does not imply they exist. They require a
64-bit C ABI, and are experimental. A reserve is optional, in `0..=10000`; on failed creation the output slot
is untouched. Batch accepts 1–10000 nodes. It retains a Rust `Vec` of scratch placements between calls and
clears it before reuse; no caller pointer or callback is retained. The implementation uses fallible
`try_reserve` for scratch growth and adds `LF_UI_ALLOCATION_FAILED` (9); other batch status values and
no-partial-output semantics are unchanged. Allocator failure can precede tree validation. Rust's context
object allocation and other aborts may still abort the process; allocation failure is not guaranteed to be
recoverable. `BUFFER_TOO_SMALL` is reported only after tree validation and scratch reservation, so an
undersized output can still grow the context. The capacity can exceed the requested size because of allocation
strategy. Scratch contents are not securely erased and no native allocation activity has been measured.

Adding `LayoutError::AllocationFailed` is a **Rust source compatibility change**: consumers with exhaustive
matches on the public enum must handle the new variant. The existing stateless C ABI is unchanged.

C callers must serialize all use of a given context, including destruction. Destroy exactly once and never
race destruction with layout; unload the module only after destruction. Independent contexts can be used in
parallel. Numeric shape/alignment/overflow/overlap checks precede any slice or reference, including checks
against the context object's address range. Callers must also ensure buffers do not overlap *any*
context-owned storage. The checks cannot establish whether a pointer is valid, live, correctly allocated or
accessible: violating the C contract is undefined behavior. Zero output capacity ignores the output pointer.
The status/count and full buffer constraints are specified in the header.

.NET's `RustUiContext` takes an explicit absolute path to a **trusted** library. It checks version and resolves
all three context exports before creating the context. A single SafeHandle owns both module and context: its
release destroys the context before freeing the module, including finalization and constructor failure.
Calls and `Dispose` are serialized per context; caller-owned input/output/count still require synchronization.
Independent contexts can run simultaneously. `Layout(ReadOnlySpan<UiNode>, Span<UiRect>, out uint)` pins only
for the synchronous call and checks all span/count overlap first. The caller's count is pinned only for
that check; Rust writes a separate stack count. A managed count byref remains GC-tracked until assignment,
and any aliased input/output remains pinned for the whole call. Overlap rejection happens before writes.
It makes one native call per batch, no managed input copy, output allocation or per-node FFI. Dispose is
idempotent and subsequent calls throw. Only trusted native code can honor this contract; library loading is
not sandboxing.

```csharp
using var context = new RustUiContext(trustedAbsoluteLibraryPath, reserve: 1000);
UiLayoutStatus status = context.Layout(nodes, rects, out uint count);
```

Rust tests check scratch pointer/capacity stability over repeated warm layouts and invalid interleaving;
this is evidence of vector reuse, not a measurement of total native allocations. Fallible allocation failure
has not been injected in the real Rust allocator. The managed tests use both the real library and an unloadable
test fixture with a destructor marker, including constructor failure, dispose, GC/finalization, and races.
Only macOS arm64 was tested; Linux and Windows remain unverified.

## Optional synthetic microbenchmark

From the repository root, with matching Rust/.NET 10 tools and a trusted local build:

```sh
./scripts/run-rust-ui-reuse-bench.sh --offline-nuget 200 8
```

Omit `--offline-nuget` to use the normal NuGet configuration. The standalone script selects the `rustc -vV`
host explicitly with `--target`, regardless of Cargo's configured default, and resolves the platform extension
and target-triple output path. It stops before running the benchmark if either Rust or .NET build fails, even
when older artifacts exist. The script runs in its own shell; it does not change or exit the caller's shell.
It ignores inherited `CARGO_TARGET_DIR`; set `LILLYFRAME_RUST_UI_TARGET_DIR` to an absolute, dedicated build
directory to override its default. As in the test and probe scripts, a shared preflight rejects control
characters and MSBuild-special or ambiguous characters in repository/target paths in both normal and offline
modes; see [path policy](rust-ui-spike.md#validation-and-platforms). Spaces and Unicode remain allowed. This
is not a sandbox for build tools, environment or NuGet configuration. The host-target regression script
includes isolated stale-library, build-failure and path-rejection checks.

One run: macOS 27.0.0 arm64, .NET 10.0.3, Homebrew Rust 1.98.1, release builds, single thread. The helper
selected `aarch64-apple-darwin` despite deliberately setting `CARGO_BUILD_TARGET` to an invalid target and
`CARGO_TARGET_DIR` to another path. Each row workload has the indicated total node count; the nested workload
is a chain of depth 120 (the limit is 128). Each case reuses the **same** C# input and output buffers for both
modes. After 200 paired warmups, there are eight timed samples per mode of 200 calls each; first mode alternates
between samples and warmups. Each sample is total time divided by calls. Tables show mean, median and range
of those eight per-sample means, **not** per-call or tail-latency distributions. Startup, input/output arrays,
sample allocation, sorting and console output are outside those timed samples. One FFI batch call is made per
layout.

| Workload | Mode | Mean µs | Median µs | Sample range µs | Managed thread bytes total |
| --- | --- | ---: | ---: | ---: | ---: |
| row 1 | stateless | 0.178 | 0.177 | 0.175–0.186 | 0 |
| row 1 | context | 0.117 | 0.117 | 0.115–0.119 | 0 |
| row 100 | stateless | 1.222 | 1.218 | 1.211–1.238 | 0 |
| row 100 | context | 1.164 | 1.161 | 1.157–1.179 | 0 |
| row 1,000 | stateless | 8.286 | 8.130 | 7.446–9.552 | 0 |
| row 1,000 | context | 8.013 | 7.919 | 7.239–8.852 | 0 |
| row 5,000 | stateless | 31.861 | 31.098 | 31.070–33.693 | 0 |
| row 5,000 | context | 31.457 | 30.917 | 30.887–33.232 | 0 |
| row 10,000 | stateless | 63.475 | 63.321 | 61.730–65.835 | 0 |
| row 10,000 | context | 63.770 | 63.023 | 61.580–67.668 | 0 |
| nested depth 120 | stateless | 0.756 | 0.752 | 0.702–0.845 | 0 |
| nested depth 120 | context | 0.712 | 0.710 | 0.693–0.728 | 0 |

Before each case's warmup, a separately timed **single** context call in sequence took: row 1, 1283.875 µs;
row 100, 16.375 µs; row 1,000, 27.375 µs; row 5,000, 74.500 µs; row 10,000, 172.333 µs; nested, 2.209 µs.
The context starts with no reserve and is reused across cases. These first calls may include scratch growth,
JIT or other startup effects; the nested case follows the 10,000-node case and is not cold. Growth was not
instrumented, and these single observations are not representative statistics.

Timing includes interop, validation, layout, scratch handling and output copy. The thread GC counter excludes
Rust allocations and all other threads; each reported warm total and first call measured 0 managed thread bytes.
Clock sampling adds overhead. Stable scratch pointer/capacity in tests does not establish zero total allocation.
This single shared-machine run is not an allocator measurement, a tail-latency guarantee, a general framework
comparison or evidence of a stable performance gain; repeat independently before drawing conclusions.
