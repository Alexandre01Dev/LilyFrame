# LillyFrame

LillyFrame is a framework in development for building web and native interfaces with Froglet.
The current repository contains an interface model, MOSS styling and layout foundations, and a constrained static HTML
emitter. It cannot yet build a complete web or native application. The intended native integration reuses FrogEngine's
custom renderer, not SkiaSharp.

- Plan of record: `LILLYFRAME_PROMPT.md` in the FrogEngine-Csharp repository (its locked decisions prevail).
- Style language: [MOSS — Modular Object Style Sheet](docs/moss.md), source files use `.moss` beside Froglet `.flet` files.
- Historical design specifications: [`docs/spec.md`](docs/spec.md), [`docs/studio-spec.md`](docs/studio-spec.md).
  They predate the current native-rendering direction and may describe superseded approaches.
- Contributor and agent rules: [`AGENTS.md`](AGENTS.md).

## Layout

```text
src/LillyFrame.Model        closed node kinds, accessibility metadata, diagnostics
src/LillyFrame.Style        typed MOSS, CSS emission and stylesheet planning
src/LillyFrame.Layout       independent Flexbox layout implementation and test oracle
src/LillyFrame.Web          constrained, fail-closed static HTML emission for typed nodes
tests/LillyFrame.Tests      unit tests
tests/LillyFrame.Layout.Tests  layout fixtures and browser comparison
tests/LillyFrame.ArchitectureTests  dependency rules (no FrogEngine, client never references server)
```

## Build

```bash
dotnet build LillyFrame.sln
dotnet test LillyFrame.sln
```

The planned Froglet integration uses `Froglet.*` NuGet packages rather than cross-repository project references.
It is not connected yet. LillyFrame never references a FrogEngine project.

The [static HTML emitter](docs/web-emitter.md) supports a documented subset of typed nodes, not arbitrary HTML or
Froglet source. The [stylesheet planner](docs/css-assets.md) records ordered references without fetching, parsing, or
publishing CSS. Neither is a complete web build or native CSS renderer.

## Try the MOSS browser preview

From the repository root, on macOS or Linux, create a fresh output directory and run the example:

```bash
OUT="$(mktemp -d)"
dotnet run --project examples/MossPreview/MossPreview.csproj -p:UseAppHost=false -- "$OUT"
```

Open the resulting file on macOS:

```bash
open "$OUT/index.html"
```

On Linux, use `xdg-open "$OUT/index.html"`, or open that file in your browser. The generated page needs no Node, web
server, JavaScript or external resources, and the generator makes no network requests (the .NET build may restore packages).

Use a trusted, dedicated directory that already exists and is empty; any entry found at the initial check causes refusal.
Each output file is created without replacing an existing entry, but the two-file operation is not atomic. If it fails,
partial output may remain; no files are removed. Paths are not sandboxed: symlink ancestors may redirect the output, so this
local example is not suitable for untrusted inputs.

This is **handcrafted semantic HTML** paired with external CSS produced by the actual typed MOSS compiler and atomic CSS
emitter from [`showcase.moss`](examples/MossPreview/showcase.moss). The example attaches the emitter's named-style class
mapping, including responsive and hover/keyboard-focus styles. Its visual design is opt-in example code, not a framework
theme. It is not a LillyFrame-generated website: the static HTML emitter is not used by this demo. LillyFrame does not
yet generate JavaScript, integrate Froglet, provide a native renderer or bridge, or have a LillyFrame CLI or Studio
integration. Standard CSS preservation is a separate API and is not used by this typed MOSS demo.

## Try the static HTML emitter

The [static HTML preview](examples/StaticHtmlPreview/README.md) provides commands to emit a page from an example C#
node tree and open it in a browser. It is separate from the MOSS preview and does not compile `.flet` or MOSS.

## License

See [the licensing options](LICENSE) for AGPL-3.0-only, Community and Enterprise. Review [the exceptions](LICENSES/EXCLUSIONS.md) and [the history notice](PUBLIC-HISTORY.md).

