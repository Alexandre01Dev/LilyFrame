# LilyFrame

LilyFrame is a framework for web and native interfaces. Its core is an HTML, CSS and JavaScript page engine written in
Rust, with no third-party dependency in its default build. Hosts reach it through C ABIs:
- FrogLight, a Rust application that shows a page in a FrogEngine window without .NET;
- the C# host of FrogEngine.

The repository also holds the C# side: the interface model, the MOSS style language (`.moss` files, [docs/moss.md](docs/moss.md)) and the static HTML emitter.

The flow of a page: `lilyframe-compiler` turns HTML and CSS into nodes; `lilyframe-ui` lays them out and paints them
(the core); `lilyframe-host` does what a host needs around them; an application shows the result.

## Map of the repository

| Folder | What it does | C ABI |
|---|---|---|
| `native/lilyframe-ui` | The core: flex, block, grid, table and inline layout, the retained document, the display list | `lf_ui_*` ([`lilyframe_ui.h`](native/lilyframe-ui/include/lilyframe_ui.h)); also exports `lf_svg_*` |
| `native/lilyframe-compiler` | HTML and CSS to the core's nodes (a port of the former C# compiler; see its [PORT.md](native/lilyframe-compiler/PORT.md)) | `lfc_*` ([`lilyframe_compiler.h`](native/lilyframe-compiler/include/lilyframe_compiler.h)) |
| `native/lilyframe-host` | The package, scrolling, selection, fields, cursors, the draw list, the inspector | `lfh_*` ([`lilyframe_host.h`](native/lilyframe-host/include/lilyframe_host.h)) |
| `native/lilyframe-jsbridge` | JavaScript: quickjs-ng by default, V8 as an option; the emulated DOM, Node, network, crypto, IndexedDB | `lfjs_*` ([`lilyframe_jsbridge.h`](native/lilyframe-jsbridge/include/lilyframe_jsbridge.h)) |
| `native/lilyframe-svg` | SVG to RGBA | through `lilyframe-ui`; linked by the hosts and the JS bridge |
| `native/lilyframe-truetype` | The TrueType reader (advances, line metrics, kerning) the compiler, the host and the SVG engine share | none (a library) |
| `native/lilyframe-html` | The HTML parser (tokenizer and tree construction, as Chromium's) the compiler and the scripts' DOM share, each making its own nodes | none (a library) |
| `native/lilyframe-css-color` | The CSS colour reader (CSS Color 4 and 5, named and system colours) the compiler and the SVG engine share | none (a library) |
| `native/lilyframe-webview` | The platform's web view, off screen | `lfwv_*` ([`lilyframe_webview.h`](native/lilyframe-webview/include/lilyframe_webview.h)) |
| `native/lilyframe-embed` | A page in any application: pictures out, input and messages in, with [adapters](bindings/README.md) for languages, toolkits and engines | `lfe_*` ([`lilyframe_embed.h`](native/lilyframe-embed/include/lilyframe_embed.h)); see [docs/embedding.md](docs/embedding.md) |
| `native/lilyframe-cronet` | Chromium's network stack, loaded at run time | see [docs/cronet.md](docs/cronet.md) |
| `native/froglight` | The Rust application: a page in a FrogEngine window | none (an executable) |
| `native/unbound-electron` | Electron compatibility, in JavaScript | none |
| `native/lilyframe-wpt` | The web-platform-tests bench | none (a tool) |
| `native/vendor` | Third-party code kept for comparisons: not built by default, not ours | none |
| `src/LilyFrame.Model`, `.Style`, `.Web` | C#: the closed node kinds, MOSS, the static HTML emitter | |
| `src/LilyFrame.UI.Interop` | C#: the batched binding to the Rust core | |
| `src/LilyFrame.Layout`, `.Style.Native`, `.Style.Core` | C#: the Flexbox oracle, MOSS to native styles, MOSS pages on the Rust core | |
| `tests/` | C# tests, including the architecture rules | |
| `examples/`, `scripts/` | Runnable examples, and the scripts that build, test and measure | |
| `docs/` | The documentation: start at [docs/README.md](docs/README.md) | |

The Rust crates are not a Cargo workspace: each one builds on its own, with its own `Cargo.lock`.

## Build and test

```bash
dotnet build LilyFrame.sln && dotnet test LilyFrame.sln      # the C# side
(cd native/lilyframe-ui && cargo test --release)              # one Rust crate (the same in each crate)
(cd native/froglight && cargo build --release)                # FrogLight
./scripts/test-rust-ui.sh --offline-nuget                     # Rust, the C ABI and the C# binding together
```

`dotnet test` alone does not run the interop tests. [docs/froglight.md](docs/froglight.md) explains how to run a page in
FrogLight.

## Examples

Each example has its own README:
- [RustUiProbe](examples/RustUiProbe/README.md) calls the Rust core from C# once and prints the rectangles.
- [MossPreview](examples/MossPreview/README.md) builds a page styled by typed MOSS for a browser.
- [StaticHtmlPreview](examples/StaticHtmlPreview/README.md) emits a page from a C# node tree.
- More are in [examples/](examples/).

## Rules and decisions

[AGENTS.md](AGENTS.md) has the rules for contributors and agents. The plan of record is `docs/lilyframe/LILYFRAME_PROMPT.md` in the
FrogEngine-Csharp repository; its locked decisions prevail.

## License

See [the licensing options](LICENSE) for AGPL-3.0-only, Community and Enterprise. Review [the exceptions](LICENSES/EXCLUSIONS.md) and [the history notice](PUBLIC-HISTORY.md).

