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
recoverable. The capacity can exceed the requested size because of allocation strategy. Scratch contents are
not securely erased and no native allocation activity has been measured.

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
for the synchronous call and checks all span/count overlap first. It makes one native call per batch, no
managed input copy, output allocation or per-node FFI. Dispose is idempotent and subsequent calls throw.
Only trusted native code can honor this contract; library loading is not sandboxing.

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

With matching Rust/.NET 10 tools and a trusted local build:

```sh
env -u CARGO_BUILD_TARGET cargo build --manifest-path native/lillyframe-ui/Cargo.toml --release --offline --locked
dotnet build examples/RustUiReuseBench/RustUiReuseBench.csproj -c Release -p:UseAppHost=false -p:NuGetAudit=false
dotnet examples/RustUiReuseBench/bin/Release/net10.0/RustUiReuseBench.dll \
  "$(pwd)/native/lillyframe-ui/target/release/liblillyframe_ui.dylib" 5000
```

One run: macOS 27.0.0 arm64, .NET 10.0.3, Homebrew Rust 1.98.1, release builds, single thread. For each
case: 2,000 warmups then 5,000 measured calls, timestamped individually; reused C# input/output arrays and
preallocated samples; no startup, array allocation, sorting or console I/O in measurement. Row is a root and
1,000 leaves; nested is a root, 100 column parents and 1,000 leaves. One native batch call per calculation.

| Workload | Mode | Mean µs | Median µs | Managed calling-thread bytes total |
| --- | --- | ---: | ---: | ---: |
| row (1,001) | stateless | 7.342 | 7.167 | 0 |
| row (1,001) | context | 6.371 | 6.334 | 0 |
| nested (1,101) | stateless | 6.667 | 6.667 | 0 |
| nested (1,101) | context | 6.520 | 6.500 | 0 |

Timing includes interop, validation, layout, scratch handling and output copy. The thread GC counter excludes
Rust allocations and all other threads. Clock sampling adds overhead. This single shared-machine run is not
an allocator measurement, a tail-latency guarantee, a general framework comparison or evidence of a stable
performance gain; repeat independently before drawing conclusions.
