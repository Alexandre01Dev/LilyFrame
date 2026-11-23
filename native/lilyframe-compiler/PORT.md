# The C# compiler, file by file

Reference: FrogEngine-Csharp `lf-lily-desktop-host` 53643fb5 (merged into `lily/froglight-bundle` dc765746),
`LilyFrame.FrogEngine/`. Oracle: `LilyFrameDesktop --site <dir> --size 1000x1000 --bundle x.lfb` (bundle format 3,
the core's 784-byte style at document ABI 21); the Rust compiler writes the same `NODE` records.

| C# | Rust | State |
|---|---|---|
| `Html/HtmlDocument.cs` | `html.rs`, `entities.rs` (.NET's HtmlDecode table, dumped from the runtime) | ported |
| `Css/CssParser.cs` | `css_parser.rs` | ported |
| `Css/CssSelector.cs` | `selector.rs` (thread-local match state for the C# `[ThreadStatic]` fields) | ported |
| `Css/CssCascade.cs`, `Css/CssCascade.States.cs` | `cascade.rs` (regexes written by hand) | ported |
| `CssValidity.cs` | `validity.rs` | ported |
| `Css/UserAgentStylesheet.cs` | `ua.rs` (copied by the port's script) | ported |
| `UiStyle.cs` (interop) | `ui.rs`, `ui_gen.rs` (generated) | ported |
| `HtmlCssCompiler.cs` | `compiler/{mod,build,compute,apply,finish}.rs`, `values.rs`, `computed.rs` | ported |
| `HtmlCssCompiler.Paint.cs`, `.Grid.cs`, `.Hints.cs`, `.PseudoElements.cs` | `compiler/{paint,grid,hints,pseudo}.rs` | ported |
| `HtmlCssCompiler.States.cs` (restyling for states and the viewport) | `compiler/stubs.rs` | to do |
| `StaticSite.cs`, `PlatformFonts`, `TrueTypeMetrics` | `site.rs`, `truetype.rs` (FrogLight's) | ported |
| `LilyNode.cs` and the node's parts | `node.rs` | ported |
| `LilyBundle.cs` (records, NODE section) | `record.rs` | ported |

## Checked

`cargo run --release --example compile_site -- <site> --oracle <bundle.lfb>`: the NODE section of the 7 sites (states,
borders, forms, tables, html5-test-page, agency, bootstrap-cheatsheet) at 1000x1000 is identical, byte for byte, to
the C# bundle's (75 KB to 2 MB). 70-220 ms a page in release, the platform's fonts read once.

WPT (`examples/compile_wpt` against `LilyFrameConformance --wpt … --records <folder>`, lily/froglight-bundle c8511e65):
css/CSS2 7,739, css/css-flexbox 825, css/css-grid 1,221, css/css-tables 165 tests identical, none differs (the
rest compiled on neither side). What it took beyond the port: .NET's invariant casing (`casing.rs`, dumped from the
runtime: simple mappings, no Turkish i), a negative zero kept (`-0pt` is -0), and File.ReadAllText's byte order marks.
