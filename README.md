# LillyFrame

Full-stack framework for the Froglet language: one source compiles to HTML/CSS/JS for the web, a .NET server, and a
native SkiaSharp renderer for desktop and mobile.

- Plan of record: `LILLYFRAME_PROMPT.md` in the FrogEngine-Csharp repository (its locked decisions prevail).
- Style language: [MOSS — Modular Object Style Sheet](docs/moss.md), source files use `.moss` beside Froglet `.flet` files.
- Design specifications: [`docs/spec.md`](docs/spec.md), [`docs/studio-spec.md`](docs/studio-spec.md).
- Contributor and agent rules: [`AGENTS.md`](AGENTS.md).

## Layout

```text
src/LillyFrame.Model        closed node kinds, accessibility metadata, diagnostics
src/LillyFrame.Style        property registry, typed values, the .moss language, CSS emission
tests/LillyFrame.Tests      unit tests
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

