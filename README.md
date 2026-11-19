# LillyFrame

LillyFrame is a framework in development for building web and native interfaces with Froglet.
The current repository contains the interface model, MOSS style compiler and layout foundations; it cannot yet build a
complete web or native application. The intended native integration reuses FrogEngine's custom renderer, not SkiaSharp.

- Plan of record: `LILLYFRAME_PROMPT.md` in the FrogEngine-Csharp repository (its locked decisions prevail).
- Style language: [MOSS — Modular Object Style Sheet](docs/moss.md), source files use `.moss` beside Froglet `.flet` files.
- Historical design specifications: [`docs/spec.md`](docs/spec.md), [`docs/studio-spec.md`](docs/studio-spec.md).
  They predate the current native-rendering direction and may describe superseded approaches.
- Contributor and agent rules: [`AGENTS.md`](AGENTS.md).

## Layout

```text
src/LillyFrame.Model        closed node kinds, accessibility metadata, diagnostics
src/LillyFrame.Style        property registry, typed MOSS, CSS emission and web CSS preservation
src/LillyFrame.Layout       independent Flexbox layout implementation and test oracle
tests/LillyFrame.Tests      unit tests
tests/LillyFrame.Layout.Tests  layout fixtures and browser comparison
tests/LillyFrame.ArchitectureTests  dependency rules (no FrogEngine, client never references server)
```

## Build

```bash
dotnet build LillyFrame.sln
dotnet test LillyFrame.sln
```

Froglet is consumed as `Froglet.*` NuGet packages from the local feed `/Users/alexandre/RiderProjects/.nuget-local`
(see `nuget.config`); LillyFrame never references a FrogEngine project.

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
theme. It is not a LillyFrame-generated website: LillyFrame does not yet emit HTML or JavaScript, integrate Froglet,
provide a native renderer or bridge, or have a LillyFrame CLI or Studio integration. Standard CSS preservation is a
separate API and is not used by this typed MOSS demo.

## License

See [the licensing options](LICENSE) for AGPL-3.0-only, Community and Enterprise. Review [the exceptions](LICENSES/EXCLUSIONS.md) and [the history notice](PUBLIC-HISTORY.md).

