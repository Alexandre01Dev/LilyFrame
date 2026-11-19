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

## License

See [the licensing options](LICENSE) for AGPL-3.0-only, Community and Enterprise. Review [the exceptions](LICENSES/EXCLUSIONS.md) and [the history notice](PUBLIC-HISTORY.md).

