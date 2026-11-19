# Experimental Rust rectangle paint scene

This opt-in, offline proof constructs a fixed 640×480 tree of row/column boxes
with padding, gaps, nested colors and straight alpha. C# passes the whole tree
through **one** `RustUiLayout.Layout` batch and serializes the returned absolute
`UiRect` geometry and colors in painter order. There is no C# layout, per-rect
Rust call, fallback, or FrogUI dependency here. The binding also checks the ABI
version once when the library is loaded; that check is separate from the one
layout call. The current stateless Rust core allocates one scratch `Vec` per
batch; this is not a reusable-scratch performance claim.

This produces rectangles only: no CSS, DOM, text, canvas, clip, events, UI
state, native window or full app builder. The v1 JSON file is a temporary
experiment, **not** a proposed final ABI, runtime IPC architecture, or proof of
native rendering. Rust is the intended design/layout core. A separately built
FrogEngine host can temporarily paint the result using its existing FrogUI
renderer; FrogUI remains the game UI, not the web UI core. No Skia is involved.

## Produce and inspect

Use a trusted local Rust toolchain, .NET 10 SDK and a pre-populated NuGet cache.
This example has been verified only on 64-bit macOS (Apple Silicon). The script
also supports Linux host builds, but that path is unverified. From this checkout:

```sh
cd /Users/alexandre/RiderProjects/lf-wt/lilly-rust-paint-demo
temp_base=${TMPDIR:-/tmp}
temp_base=${temp_base%/}
scene_dir=$(mktemp -d "$temp_base/lilly-paint.XXXXXXXX")
scripts/run-rust-paint-scene.sh --offline-nuget "$scene_dir/scene.json"
cat "$scene_dir/scene.json"
```

Keep the same shell for the host commands below so `$scene_dir` remains set.
`--offline-nuget` uses only the existing NuGet cache (no network); Rust is always
built locked and offline. Without that option, .NET restore may use configured
NuGet sources. The script compiles for the `rustc` host triple, uses the exact
freshly built debug library and never falls back to another artifact. By default
Cargo outputs under `native/lillyframe-ui/target`; set the absolute
`LILLYFRAME_RUST_UI_TARGET_DIR` if another build output directory is needed.
The script does not launch a viewer.

The console project can also be called directly after building the trusted
library. Both arguments must be explicit absolute paths; no extra arguments or
options are accepted. For example, on this Apple Silicon checkout (create a
**new** empty directory first):

```sh
cd /Users/alexandre/RiderProjects/lf-wt/lilly-rust-paint-demo
temp_base=${TMPDIR:-/tmp}
temp_base=${temp_base%/}
scene_dir=$(mktemp -d "$temp_base/lilly-paint.XXXXXXXX")
dotnet run --project examples/RustPaintScene/RustPaintScene.csproj -p:UseAppHost=false -p:NuGetAudit=false -p:RestoreSources="$PWD/native/lillyframe-ui" -- "$PWD/native/lillyframe-ui/target/aarch64-apple-darwin/debug/liblillyframe_ui.dylib" "$scene_dir/scene.json"
```

A native library is executable code: only supply a trusted build. The destination
must be a normalized absolute new filename in an existing **empty**, effective-
user-owned directory with mode `0700`. The final directory component must not be
a symlink; an existing file or symlink is never overwritten (`CreateNew`). The
program does not remove anything. Validation and serialization occur before
opening the file; a write/flush failure may leave a partial file and is reported.
This is not atomic or sandboxed: ancestor or parent path replacement between
checks and open is still possible. Use a private, trusted directory and trusted
ancestors; do not treat it as safe against an adversary who can swap paths. Only
64-bit macOS and Linux x64/arm64 stat ABIs are recognized, and others fail closed.
Remove your own scene directory only when you no longer need it.

The producer additionally rejects empty/transparent, invalid, non-finite,
out-of-range, non-exact-float, unordered or out-of-viewport rectangles before
writing. The host contract accepts at most 1 MiB and 10,000 rectangles, finite
coordinates in `[-16384,16384]`, positive dimensions up to 16384, and uppercase
`#RRGGBBAA`. This example is stricter than that general contract.

## Optional separate viewer

In the same shell, with the separate experimental host checkout at the path below
and its existing compatible FrogEngine native library and desktop OpenGL setup:

```sh
cd /Users/alexandre/RiderProjects/lf-wt/native-paint-host
dotnet build Tools/LillyFramePaintDemo/LillyFramePaintDemo.csproj -p:SkipNativeEngineBuild=true -p:UseAppHost=false
dotnet Tools/LillyFramePaintDemo/bin/Debug/net10.0/LillyFramePaintDemo.dll "$scene_dir/scene.json"
```

The host reads the file only, validates it and opens a desktop window on its main
thread; close it normally. It does not recompute the layout. `SkipNativeEngineBuild`
requires an already-built, ABI-compatible `Core/runtimes/<rid>/native` engine and
its dependencies; see the host's own README for prerequisites. This producer was
not visually verified in that window. No cross-project reference is needed.

## Tests

```sh
cd /Users/alexandre/RiderProjects/lf-wt/lilly-rust-paint-demo
scripts/test-rust-ui.sh --offline-nuget
dotnet test LillyFrame.sln -p:UseAppHost=false -p:NuGetAudit=false -p:RestoreSources="$PWD/native/lillyframe-ui"
```

The opt-in test script builds and loads the actual Rust library (missing library
is a failure, never a skip), runs the example producer, checks exact schema,
geometry, alpha and order, and exercises destination/error handling. The normal
solution test is independent of the opt-in interop tests.
