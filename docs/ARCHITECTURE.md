# LilyFrame — architecture rules

> Moved out of `AGENTS.md` (decision of 2026-12-09 in `SPEC.md`). Checked against main at `13c57e60` on
> 2026-12-17. Read only the section the task touches. The map of the repository, folder by folder, is in
> [repository.md](repository.md); the other documents are listed by subject in [docs/README.md](README.md).

## Inventory (counted on 2026-12-17 at `13c57e60`)

- `src/`: seven C# projects. `tests/`: five C# test projects, plus `tests/browser` and `tests/fidelity`
  (JavaScript). `examples/`: 16 folders, seven of them C# projects.
- `LilyFrame.sln`: the seven `src/` projects, the five test projects and four examples (`MossPreview`,
  `StaticHtmlPreview`, `RustUiProbe`, `NativePaintScene`).
- `native/`: 17 Rust crates, one `Cargo.toml` each, no Cargo workspace: a crate builds on its own. Edition
  2024, except `unbound-cef`, `unbound-tauri` and `unbound-webview2` on 2021. `native/unbound` and
  `native/unbound-electron` are JavaScript. `native/vendor/taffy` is a vendored copy, not ours to edit.
- `studio/` (LilyFrame Studio) and `packages/` (`lily.app`, `lily.router`, `lily.workspace`) are Froglet:
  `.flet` sources and a `project.pad` each.

Project references under `src/`, read from the `.csproj` files — this table is the whole graph:

| Assembly | References |
|---|---|
| `LilyFrame.Model` | none |
| `LilyFrame.Style` | `LilyFrame.Model` |
| `LilyFrame.Layout` | none |
| `LilyFrame.Web` | `LilyFrame.Model`, `LilyFrame.Style` |
| `LilyFrame.Style.Native` | `LilyFrame.Style`, `LilyFrame.Layout` |
| `LilyFrame.Style.Core` | `LilyFrame.Style.Native`, `LilyFrame.UI.Interop` |
| `LilyFrame.UI.Interop` | none |

## Dependency rules (enforced by `tests/LilyFrame.ArchitectureTests`)

The rules are data: `tests/LilyFrame.ArchitectureTests/DependencyRules.cs`. Every project under `src/` must
be referenced by that test project so the rules cover it (a test fails otherwise).

| Rule id | Forbids |
|---|---|
| `no-frogengine` | any LilyFrame assembly referencing `Core`, `FrogUI`, `FrogEditor`, `FrogStudio`, `FrogEngine`, `FrogNative`, `FrogCollab` (transitive) |
| `client-not-server` | a non-server assembly referencing `LilyFrame.Server*`, `.Data*`, `.Cli*`, `.Studio.Daemon*`, `.Registry*` (transitive) |
| `plugins-abstractions-only` | a `LilyFrame.Plugins.*` assembly referencing a LilyFrame assembly other than `LilyFrame.Plugins.Abstractions` |
| `layout-standalone` | `LilyFrame.Layout` referencing any LilyFrame assembly |
| `style-without-layout` | `LilyFrame.Model` or `LilyFrame.Style` referencing `Layout`, `Style.Native`, `Style.Core` or `UI.Interop` (transitive) |
| `web-without-native` | `LilyFrame.Web` referencing `Layout`, `Style.Native`, `Style.Core` or `UI.Interop` (transitive) |
| `native-style-without-core` | `LilyFrame.Style.Native` referencing `UI.Interop` or `Style.Core` (transitive) |
| `interop-without-moss` | `LilyFrame.UI.Interop` referencing any LilyFrame assembly |

`RepositoryLayoutTests` also fails when `AGENTS.md`, `README.md`, `LICENSE`, `LilyFrame.sln`,
`Directory.Build.props`, `Directory.Packages.props`, `nuget.config`, `.gitignore`, `docs/spec.md`,
`docs/studio-spec.md` or `docs/moss.md` is missing, when the build policy drifts (`net10.0`, nullable,
warnings as errors, central package versions), and when a `ProjectReference` under `src/` names
FrogEngine, FrogUI or Froglet.

LilyFrame never references a FrogEngine project: no `Core`, no `FrogUI`, no `FrogEngine.*`, no
`FrogStudio.*`, no C++/native engine code. Under `src/`, Froglet is consumed **only** as `Froglet.*` NuGet
packages; `nuget.config` declares their local feed at the absolute macOS path
`/Users/alexandre/RiderProjects/.nuget-local`, absent from the Windows PC, so no such package resolves
there. `studio/tools/froglet-eval` sits outside `src/` and the solution: it references the DLLs of a
published `frog` through its `FrogletBin` property.

## Locked decisions that shape code here

The plan of record is `docs/lilyframe/LILYFRAME_PROMPT.md` in the FrogEngine-Csharp repository; when it
disagrees with `docs/spec.md` or `docs/studio-spec.md` (the original design specifications), its locked
decisions win. The text below is carried unchanged from `AGENTS.md` (last edited 2026-12-03): the
decisions hold, the remarks on what does not exist yet predate FrogLight and the Studio.

- **D2** — Typed MOSS keeps its historical named-value model: a `style` is not a selector and has no cascade or
  specificity; `extends` flattens at compile time. Standard CSS is a separate explicit mode, preserved for web delivery
  in the first slice. Standard CSS support in FrogLight native is a future goal to verify property/rule by property/rule.
- **D3** — On the web the browser does the layout. `LilyFrame.Layout` is the native layout and the test oracle;
  it is never shipped to the browser.
- **D9** — The intended native integration reuses FrogEngine's existing custom renderer; do not add SkiaSharp.
  LilyFrame does not yet have a native renderer or a FrogEngine bridge. Native standard CSS support is a future goal
  and must be compared with browser behavior, with explicit diagnostics for unsupported rules.
- **UI core priority** — Prototype LilyFrame's web-design UI core in Rust and call it from C# using batched,
  reusable buffers; do not build a parallel web UI runtime in C#. Existing C# layout remains a partial test oracle,
  and compilers/editor tooling may stay in C#. FrogUI remains the game engine's UI, not LilyFrame's design core.
  ABI, host choices and performance require tests and measurements; the Rust core is not yet a complete product.
- **D16** — Architecture, UX, accessibility and routing rules are **errors**. The only waiver is a local
  `@allow(CODE, reason: "…")`, reason mandatory; `lily check` lists them.
- **D17** — Diagnostics are written for an AI as much as for a human: *what* (message), *why*, `help:`, the exact
  fix when it is mechanical, and a versioned JSON form. Use `LilyFrame.Model.Diagnostics.LfDiagnostic` and
  `LfDiagnosticJson`; never throw for user errors.
- **Strict by default** — LilyFrame projects use the Froglet `strict` edition by default (D15). In this repository
  that also means: unknown input is an error, not a fallback; no silent coercion; no "best effort" rendering.

## Diagnostic code ranges

| Range | Owner |
|---|---|
| LF1xxx | `.moss` language (lexer 10xx, parser 10xx–11xx, semantics 11xx; see `docs/moss.md`) |
| LF2xxx | model / architecture |
| LF3xxx | web emission |
| LF4xxx | native rendering |
| LF5xxx | server |
| LF6xxx | data |
| LF7xxx | UX / accessibility |
| LF8xxx | routing |
| LF9xxx | plugins / registry |
| LS1xxx | LilyFrame Studio |

Before taking a code, search the repository to check it is free. Every diagnostic has a test that triggers it, a
catalogue entry, and a tested fix when the fix is mechanical.

## Native layer (`native/`)

- A C ABI change moves three things together: the header, the Rust export and the C# binding. The C# host
  and FrogLight call these ABIs.

  | Prefix | Header |
  |---|---|
  | `lf_ui_*` | `native/lilyframe-ui/include/lilyframe_ui.h` |
  | `lfc_*` | `native/lilyframe-compiler/include/lilyframe_compiler.h` |
  | `lfh_*` | `native/lilyframe-host/include/lilyframe_host.h` |
  | `lfjs_*` | `native/lilyframe-jsbridge/include/lilyframe_jsbridge.h` |
  | `lfwv_*` | `native/lilyframe-webview/include/lilyframe_webview.h` |

- Dependencies in the default build, read from the `Cargo.toml` files. `lilyframe-ui`, `-compiler`, `-svg`,
  `-truetype`, `-css-color`, `-webview`, `-cronet` and `-wpt` depend on nothing outside this repository.
  `froglight`, `froglight-core`, `froglight/android`, `lilyframe-host` and `lilyframe-jsbridge` take `libc`;
  `lilyframe-host` also takes `frog-memory` from the forge at a fixed revision; `lilyframe-fuzz` takes
  `libfuzzer-sys`. V8 (`lilyframe-jsbridge`) and Taffy (`lilyframe-ui`) are optional features, off by
  default. The three `unbound-*` crates take crates.io dependencies (`serde_json`, `url`, `windows`;
  `unbound-tauri` also the Tauri runtime crates); `SPEC.md` records those of `unbound-cef` on 2026-12-12.
- A new dependency needs a dated line in `SPEC.md` first.
- `scripts/check.sh` builds nothing under `native/`. `scripts/test-rust-ui.sh` runs the Rust core, its C
  ABI and the C# binding together; it is not part of the bounded check.
