# LilyFrame

LilyFrame is a framework in development for building web and native interfaces with Froglet.
The current repository contains an interface model, MOSS styling, a constrained static HTML emitter and an experimental
Rust UI layout core callable from C#. It cannot yet build a complete web or native application. The intended native
integration reuses FrogEngine's custom renderer, not SkiaSharp.

- Plan of record: `LILYFRAME_PROMPT.md` in the FrogEngine-Csharp repository (its locked decisions prevail).
- Style language: [MOSS — Modular Object Style Sheet](docs/moss.md), source files use `.moss` beside Froglet `.flet` files.
- Historical design specifications: [`docs/spec.md`](docs/spec.md), [`docs/studio-spec.md`](docs/studio-spec.md).
  They predate the current native-rendering direction and may describe superseded approaches.
- Contributor and agent rules: [`AGENTS.md`](AGENTS.md).

## Layout

```text
src/LilyFrame.Model        closed node kinds, accessibility metadata, diagnostics
src/LilyFrame.Style        typed MOSS, CSS emission and stylesheet planning
src/LilyFrame.Layout       independent Flexbox layout implementation and test oracle
src/LilyFrame.Web          constrained, fail-closed static HTML: fragments, and pages styled by typed MOSS
src/LilyFrame.Style.Native MOSS to native: per-node LayoutStyle and paint at a viewport, same meaning as the CSS
src/LilyFrame.Style.Core   resolved MOSS page to one insert batch of the Rust core's document (styles, text, roles)
native/lilyframe-ui        experimental Rust UI core: fixed-box retained document behind the C ABI, flexbox engine
src/LilyFrame.UI.Interop   batched C# binding to the Rust UI library
tests/LilyFrame.Tests      unit tests
tests/LilyFrame.Layout.Tests  layout fixtures and browser comparison
tests/LilyFrame.ArchitectureTests  dependency rules (no FrogEngine, client never references server)
tests/LilyFrame.Style.Core.Tests   MOSS pages on the Rust core (outside the sln; needs LILYFRAME_RUST_UI_LIBRARY)
```

## Build

```bash
dotnet build LilyFrame.sln
dotnet test LilyFrame.sln
```

The planned Froglet integration uses `Froglet.*` NuGet packages rather than cross-repository project references.
It is not connected yet. LilyFrame never references a FrogEngine project.

The [static HTML emitter](docs/web-emitter.md) supports a documented subset of typed nodes, not arbitrary HTML or
Froglet source. The [stylesheet planner](docs/css-assets.md) records ordered references without fetching, parsing, or
publishing CSS. Neither is a complete web build or native CSS renderer. [MOSS on both targets](docs/moss-native.md)
describes how one typed `.moss` source becomes a styled page and the native layout and paint, with the same meaning.

## Try the Rust UI binding

From the repository root, with the .NET 10 SDK and Rust installed:

```bash
./scripts/run-rust-ui-probe.sh --offline-nuget
```

This console probe calls the Rust layout core once for a batch and prints five rectangles; it does not open a window.
`--offline-nuget` requires cached packages and disables the NuGet vulnerability audit for this run. The subset, buffer
ownership and platform limits are in [the Rust UI notes](docs/rust-ui-spike.md). To test Rust, the C ABI and the real
C# binding together, run `./scripts/test-rust-ui.sh --offline-nuget`; `dotnet test LilyFrame.sln` alone does not run
these interop tests. The retained document (one call per batch of mutations, display-list edits back) and its measured
C#→Rust costs are described in [the retained ABI notes](docs/rust-ui-retained-abi.md). It is laid out by a flexbox
engine ported from `LilyFrame.Layout`, checked against the same Chromium fixtures ([the Rust flexbox
notes](docs/rust-ui-flex.md)) and box by box against Chromium on Taffy's fixtures ([the layout conformance
notes](docs/rust-ui-layout-conformance.md)), sets text with [its own rules](docs/rust-ui-text.md) and gives renderers a [display
list](docs/rust-ui-paint.md) of fills, borders, clips and placed glyphs.

## Try the MOSS browser preview

From the repository root, on macOS or Linux, create a fresh output directory and run the example:

```bash
OUT="$(mktemp -d)" &&
  dotnet run --project examples/MossPreview/MossPreview.csproj -p:UseAppHost=false -- "$OUT" &&
  open "$OUT/index.html"
```

On Linux, replace `open` with `xdg-open`. The browser opener runs only if generation succeeds. The generated page needs no Node, web
server, JavaScript or external resources, and the generator makes no network requests (the .NET build may restore packages).

Use a trusted, dedicated directory that already exists and is empty; any entry found at the initial check causes refusal.
Each output file is created without replacing an existing entry, but the two-file operation is not atomic. If it fails,
partial output may remain; no files are removed. Paths are not sandboxed: symlink ancestors may redirect the output, so this
local example is not suitable for untrusted inputs.

This is **handcrafted semantic HTML** paired with external CSS produced by the actual typed MOSS compiler and atomic CSS
emitter from [`showcase.moss`](examples/MossPreview/showcase.moss). The example attaches the emitter's named-style class
mapping, including responsive and hover/keyboard-focus styles. Its visual design is opt-in example code, not a framework
theme. It is not a LilyFrame-generated website: the static HTML emitter is not used by this demo. LilyFrame does not
yet generate JavaScript, integrate Froglet, provide a native renderer or bridge, or have a LilyFrame CLI or Studio
integration. Standard CSS preservation is a separate API and is not used by this typed MOSS demo.

## Try the static HTML emitter

The [static HTML preview](examples/StaticHtmlPreview/README.md) provides commands to emit a page from an example C#
node tree and open it in a browser. It is separate from the MOSS preview and does not compile `.flet` or MOSS.

## License

See [the licensing options](LICENSE) for AGPL-3.0-only, Community and Enterprise. Review [the exceptions](LICENSES/EXCLUSIONS.md) and [the history notice](PUBLIC-HISTORY.md).

