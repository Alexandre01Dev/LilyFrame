# LilyFrame — coding style

> Moved out of `AGENTS.md` (decision of 2026-12-09 in `SPEC.md`). Checked against main at `13c57e60` on
> 2026-12-17. Read the section that covers the files you touch.

## C#

### Naming

- **PascalCase**: classes, structs, records, enums, properties, methods, public fields
- **camelCase**: local variables, parameters
- **_camelCase**: private fields
- **ALL_CAPS**: constants and static readonly fields
- **IPascalCase**: interfaces

### Formatting

- 4 spaces, no tabs; maximum line length 120 characters
- Braces on their own line for namespaces, types and methods; always use braces for control flow
- File-scoped namespaces are allowed (`namespace LilyFrame.Style;`) and preferred in new files

### Usings

- Outside the namespace; System → third-party → project; alphabetical within groups; no unused usings
  (`ImplicitUsings` is enabled)

### Types

- Prefer explicit types when the type is not obvious from the right-hand side
- Nullable reference types are on; no `!` suppression without a comment explaining why it is safe
- Prefer immutable records and `ImmutableArray`/`IReadOnlyList` for model data
- Registries are **data** (tables of records), not switch statements spread through the code

### Error handling

- Never use empty catch blocks; never swallow an exception without logging or rethrowing with context
- User input errors become diagnostics; `ArgumentException` & co. are for programmer errors only

### Documentation

- XML `/// <summary>` on public APIs
- Explain non-obvious algorithms inline; note platform-specific behaviour and resource ownership

### Tests

- xunit; one behaviour per test; deterministic (no clock, no randomness, invariant culture)
- Never weaken, delete or skip an existing test
- Golden files (`tests/LilyFrame.Tests/Fixtures/`) are regenerated only on purpose, with
  `LILYFRAME_UPDATE_GOLDENS=1`, and the diff is reviewed before committing

## Build policy the compiler enforces

`Directory.Build.props` sets `net10.0`, `Nullable=enable`, `ImplicitUsings=enable`, `LangVersion=latest`,
`TreatWarningsAsErrors=true` and `Deterministic=true`: a nullable warning or an unused variable fails the
build. Package versions are central (`Directory.Packages.props`): never put a `Version` on a
`PackageReference`.

## Rust (`native/`)

No shared style document exists for the Rust crates. `rustfmt.toml` is present in `native/froglight`,
`native/lilyframe-host` and `native/lilyframe-wpt` only: follow the formatting already in the crate you
touch.

## Markdown

- English for the brief (`CLAUDE.md`, `AGENTS.md`, `SPEC.md`, `TASK.md`, `CONVENTIONS.md`) and for `docs/`.
- Numbers, not adjectives: a bound is minutes, a count is a number, a condition is written out.
- One decision per dated line in `SPEC.md`; the narrative belongs in `docs/`.
- Every relative link resolves: `py scripts/check_doc_links.py` exits with code 0 (`python3` on Linux and
  macOS).
