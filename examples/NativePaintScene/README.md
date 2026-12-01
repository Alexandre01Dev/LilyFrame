# Native paint scene — managed producer prototype

An **opt-in C# console example**, not a native runtime or renderer. Its only project reference is
`LillyFrame.Layout`; it has no GUI, SkiaSharp, FrogEngine, native code or extra packages.

It constructs a real fixed `LayoutNode` tree, calls `LayoutEngine.Calculate`, accumulates parent-relative
border-box bounds, and writes an ordered rectangle paint-list. **All layout/calculation happens in LillyFrame.**
An external host must only validate the wire data and draw those rectangles using FrogEngine's existing renderer;
it must not reconstruct the tree, choose panel sizes, run flex layout or introduce a second renderer.
No host code is included here, and an end-to-end FrogEngine run has not been verified from this repository.

## Run and inspect (macOS, .NET 10)

From a checkout containing this example (replace the `cd` path if yours differs):

```sh
cd /Users/alexandre/RiderProjects/LillyFrame
OUT="$(mktemp -d)"
dotnet run --project examples/NativePaintScene/NativePaintScene.csproj -p:UseAppHost=false -- "$OUT/scene.json"
cat "$OUT/scene.json"
```

For this isolated implementation branch, the corresponding working-directory command is:

```sh
cd /Users/alexandre/RiderProjects/lf-wt/lilly-native-paint-producer
OUT="$(mktemp -d)"
dotnet run --project examples/NativePaintScene/NativePaintScene.csproj -p:UseAppHost=false -- "$OUT/scene.json"
cat "$OUT/scene.json"
```

The producer accepts exactly one **explicit absolute new `.json` output path**, with no `.`/`..` segments.
Its parent must already be an empty, non-symlink directory directly beneath `Path.GetTempPath()` (the normal
`mktemp -d` location). It refuses the temp root itself, other locations, missing directories, existing entries,
symlink targets including dangling links, and symlink/reparse-point output directories. It never creates a directory,
overwrites a file, deletes output, or accepts `--force`. Exit codes: `0` success, `2` argument count/options, `1` failure.

Serialization and validation finish before the output is opened with `FileMode.CreateNew`, exclusive sharing.
A competing final target is not overwritten or followed. On a write error, a partial file may remain and is **not
removed**; inspect it yourself and use another fresh `mktemp -d` directory for a retry. The private directory must
remain under your control: these managed path checks are not a security sandbox against malicious concurrent parent
renames/replacements. OS-managed ancestors of the system temp root are trusted (including macOS `/var` aliases).
No host file path is selected automatically.

## Fixed fixture, not a generic UI exporter

The four stable ids below belong to this example only; ids are **not** serialized. The colors are explicit demo
paint data, not inferred styles. Pre-order traversal paints the background first, then the header, body, and inset.

| Id | Parent | Parent-relative bounds `(x, y, width, height)` | Absolute output | Straight RGBA |
|---|---|---|---|---|
| `background` | — | `(0, 0, 640, 480)` | `(0, 0, 640, 480)` | `#F5F5F5FF` |
| `header` | `background` | `(24, 24, 592, 72)` | `(24, 24, 592, 72)` | `#2457A7FF` |
| `body` | `background` | `(24, 112, 592, 344)` | `(24, 112, 592, 344)` | `#2E7D3280` |
| `inset` | `body` | `(16, 16, 160.5, 96.25)` | `(40, 128, 160.5, 96.25)` | `#EF6C00FF` |

The root has 24 units of padding and a column gap of 16; the header is 72 high; the body flexes into the remaining
space and has 16 units of padding; the inset is 160.5 × 96.25 (deliberately fractional to test invariant JSON).
These are inputs to real layout, not host-computed geometry.
`LayoutBox.Bounds` already includes the parent's padding and is relative to the parent's **border-box** origin;
the producer adds each ancestor's origin once, without reapplying padding. `Length.Points` numeric values are chosen
as **logical pixels** for this demo. There is no implicit CSS-pixel/point conversion, physical DPI or device scaling.

The internal producer accepts **only this exact tree, ids, child order and resolved styles**. Missing/unknown/duplicate
nodes, measured content, changed styles, clipping, hidden nodes, borders or order changes fail rather than being
silently dropped or approximated. Layout results must match the input nodes by identity and shape. This restriction
is intentional, not a claim that arbitrary `LayoutNode` trees are paintable.

There is no MOSS, HTML, CSS parsing or native standard CSS support, text, images, clips, transforms, events,
interaction, accessibility implementation, hit testing, window, GPU upload or rendering. Rust UI and dual web/native
hosts remain hypotheses: this managed fixture does not choose an architecture or publish a runtime API.

## Demo wire contract v1 — shared with the external host

**Versioned example data, NOT a stable/published ABI.** UTF-8 JSON, no BOM, at most **1 MiB** (1,048,576 bytes).
Root keys are exactly `format`, `version`, `width`, `height`, `rectangles`; each array item has exactly
`x`, `y`, `width`, `height`, `rgba`. No extra/unknown fields or operation types are allowed. A host must **reject**
unsupported/malformed input rather than silently dropping anything.

- `format` is the case-sensitive literal `"lilly-paint-rects"`; `version` is the integer `1`.
- Viewport `width`/`height` and rectangle `width`/`height` are finite numbers, **> 0 and <= 16384**.
- Rectangle `x`/`y` are finite numbers in **[-16384, 16384]**. Coordinates are absolute logical pixels,
  origin at the top-left, positive y downward. No clipping is implied by the viewport or a parent.
- `rgba` is uppercase `#RRGGBBAA`: four byte values, **straight (not premultiplied) alpha**. `00` alpha is legal
  and must not be interpreted as missing/unsupported paint. `80` in this fixture is preserved without changing RGB.
- `rectangles` has at most **10000** entries, in painter order. There are no text/image/clip/transform/event operations.
- Serialization uses explicit fields and invariant JSON numbers; nonfinite/out-of-range/unpaintable data fails.
  The wire's wider numeric/color bounds do not make this producer a configurable scene serializer.

Exact compact output (one line, no trailing newline):

```json
{"format":"lilly-paint-rects","version":1,"width":640,"height":480,"rectangles":[{"x":0,"y":0,"width":640,"height":480,"rgba":"#F5F5F5FF"},{"x":24,"y":24,"width":592,"height":72,"rgba":"#2457A7FF"},{"x":24,"y":112,"width":592,"height":344,"rgba":"#2E7D3280"},{"x":40,"y":128,"width":160.5,"height":96.25,"rgba":"#EF6C00FF"}]}
```

The external FrogEngine host is **future/branch integration** from this producer's perspective. No cross-repository
host command is asserted here. Once that host's actual invocation is verified, pass the explicit `$OUT/scene.json`
path to it; the host handles draw only. The copy-paste commands above generate and inspect JSON, not a native window.

## Build and tests

```sh
cd /Users/alexandre/RiderProjects/LillyFrame
dotnet build LillyFrame.sln -c Release -p:UseAppHost=false -p:NuGetAudit=false
dotnet test LillyFrame.sln -c Release -p:UseAppHost=false -p:NuGetAudit=false
```

`tests/LillyFrame.Tests/NativePaintSceneTests.cs` covers actual layout and nested offsets, deterministic bytes under
a non-English culture, exact v1 fields/order/colors, alpha and numeric limits, unsupported tree/style/layout rejection,
output path restrictions, pre-existing/concurrent files and symlinks, and preservation of partial output on failure.
The tests reference the example with the same pattern as the existing preview examples; no dependency was added.
