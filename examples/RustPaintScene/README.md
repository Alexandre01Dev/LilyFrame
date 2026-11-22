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
C# FrogEngine host is an experimental receiver and painter only. It can temporarily
use FrogUI for drawing; FrogUI remains the game UI and carries no web-design
logic. No Skia is involved.

## Produce and inspect

Use a trusted local Rust toolchain, .NET 10 SDK and a pre-populated NuGet cache.
This example has been verified only on 64-bit macOS (Apple Silicon). The script
also supports Linux host builds, but that path is unverified. From this checkout:

```sh
cd /Users/alexandre/RiderProjects/lf-wt/lilly-rust-paint-demo &&
temp_base=${TMPDIR:-/tmp} &&
temp_base=${temp_base%/} &&
scene_dir=$(mktemp -d "$temp_base/lily-paint.XXXXXXXX") &&
scripts/run-rust-paint-scene.sh --offline-nuget "$scene_dir/scene.json" &&
cat "$scene_dir/scene.json"
```

Keep the same shell for the host commands below so `$scene_dir` remains set.
`--offline-nuget` uses only the existing NuGet cache (no network); Rust is always
built locked and offline. Without that option, .NET restore may use configured
NuGet sources. The script compiles for the `rustc` host triple, uses the exact
freshly built debug library and never falls back to another artifact. By default
Cargo outputs under `native/lilyframe-ui/target`; set the absolute
`LILYFRAME_RUST_UI_TARGET_DIR` if another build output directory is needed.
The script does not launch a viewer, and aborts if the Rust build fails rather
than using a stale library. The launcher rejects checkout paths containing `;`,
`,` or `%` before invoking Rust or .NET, because MSBuild can interpret these
characters in `RestoreSources`; spaces and Unicode are allowed. Move the checkout
to a safe path if it is rejected.

A native library is executable code: only use a trusted checkout and toolchain.
The destination must be a normalized absolute new filename in an existing **empty**, effective-
user-owned directory with mode `0700`. The final directory component must not be
a symlink; an existing file or symlink is never overwritten (`CreateNew`). The
program does not remove anything. Validation and serialization occur before
opening the file; a write/flush failure may leave a partial file and is reported.
This is not atomic or sandboxed: ancestor or parent path replacement between
checks and open is still possible. Use a private, trusted directory and trusted
ancestors; do not treat it as safe against an adversary who can swap paths. Only
64-bit macOS and Linux x64/arm64 stat ABIs are recognized, and others fail closed.
Remove your own scene directory only when you no longer need it.

The launcher repeats the destination checks it can perform **before** it invokes
Cargo or .NET, so a rejected destination never triggers a build: absolute and
normalized path, no existing file or symlink at that path, an existing, non-symlink
and empty parent directory. It also resolves the parent physically (`pwd -P`) and
refuses any destination equal to, inside, or containing the checkout or the Cargo
output directory, `LILYFRAME_RUST_UI_TARGET_DIR` included. Without that order a
destination naming an existing library under `target` could be rebuilt by Cargo
before the `CreateNew` refusal. The launcher never deletes anything. Trust model:
the checkout, the environment variables and the ancestors of the destination are
trusted, and these checks are not atomic, so they are no defence against an
adversary able to swap a symlink concurrently.

The producer additionally rejects empty/transparent, invalid, non-finite,
out-of-range, non-exact-float, unordered or out-of-viewport rectangles before
writing. The host contract accepts at most 1 MiB and 10,000 rectangles, finite
coordinates in `[-16384,16384]`, positive dimensions up to 16384, and uppercase
`#RRGGBBAA`. This example is stricter than that general contract.

## Optional separate viewer

In the same shell, with the separate experimental host checkout at the path below
and its existing compatible FrogEngine native library and desktop OpenGL setup:

```sh
cd /Users/alexandre/RiderProjects/lf-wt/native-paint-host &&
dotnet build Tools/LillyFramePaintDemo/LillyFramePaintDemo.csproj -p:SkipNativeEngineBuild=true -p:UseAppHost=false &&
dotnet Tools/LillyFramePaintDemo/bin/Debug/net10.0/LillyFramePaintDemo.dll "$scene_dir/scene.json"
```

The host reads the file only, validates it and opens a desktop window on its main
thread; close it normally. It does not recompute the layout. `SkipNativeEngineBuild`
requires an already-built, ABI-compatible `Core/runtimes/<rid>/native` engine and
its dependencies; see the host's own README for prerequisites. This producer was
not visually verified in that window. No cross-project reference is needed.

The host keeps its pre-rename names (FrogEngine branch `lf/native-paint-host`, project
`Tools/LillyFramePaintDemo`, on the Mac only, not pushed). Since the LilyFrame rename
the producer writes the format id `lily-paint-rects`; that host was written for the
old id `lilly-paint-rects` and needs the new one if it validates the id.
The renderer-facing successor of this file is the display list
([docs/rust-ui-paint.md](../../docs/rust-ui-paint.md)).

The 12 ordered rectangles of a produced scene were compared by hand with the host's
paint path (`PaintScene.Load` and `SceneWidget.CustomPaint`) — same order, same
colors — without a window or a GPU. That reading is a manual inspection only:
it is neither an automated test nor a graphical validation.

## Tests

```sh
cd /Users/alexandre/RiderProjects/lf-wt/lilly-rust-paint-demo &&
scripts/test-rust-paint-scene-launcher.sh &&
scripts/test-rust-ui.sh --offline-nuget &&
dotnet test LilyFrame.sln -p:UseAppHost=false -p:NuGetAudit=false -p:RestoreSources="$PWD/native/lilyframe-ui"
```

The launcher regression script uses fake tools in isolated checkout copies and
leaves its fixtures in its own external temporary directory, whose path it prints;
it cannot use `native/lilyframe-ui/target`, since the launcher now refuses
destinations there. It checks that every rejected destination (existing file,
existing library under the Cargo output directory, checkout or build-tree overlap,
symlinked parent or ancestor, non-empty parent, missing parent, `..` component,
trailing slash, relative or missing arguments) exits before `cargo`, `rustc` or
`dotnet` runs, that the sentinels stay byte-identical and that no directory is
removed. `dotnet test` and `scripts/test-rust-ui.sh` pass `RestoreSources`, so they
need a checkout path free of `;`, `,` and `%`. The opt-in Rust UI
test script builds and loads the actual library (missing library is a failure,
never a skip), runs the example producer, checks exact schema, geometry, alpha
and order, and exercises destination/error handling. The normal solution test
is independent of the opt-in interop tests.
