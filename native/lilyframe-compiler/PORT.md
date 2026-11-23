# The C# compiler, file by file

Reference: FrogEngine-Csharp `lf-lily-desktop-host` 42725793 (merged into `lily/froglight-bundle` 4f6aad7c), the core
at document ABI 23 (`lily/moss-on-core` 590dec7 merged here). Oracle: `LilyFrameDesktop --site <dir> --size 1000x1000
--bundle x.lfb` (bundle format 4: the core's 784-byte style, a text's font size a double).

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

## Checked (at 42725793)

- Sites: `cargo run --release --example compile_site -- <site> --oracle <bundle.lfb>`: the NODE section of states,
  borders, forms, tables, html5-test-page, agency and bootstrap-cheatsheet at 1000x1000 identical, byte for byte.
- WPT: `examples/compile_wpt <wpt> css/<suite> <records>` against `LilyFrameConformance --wpt … --records <folder>`:
  CSS2 7,835, css-flexbox 899, css-grid 1,454, css-tables 173, css-overflow 531, css-sizing 534, css-display 290 tests
  identical (11,716), none differs; the rest is compiled on neither side.
- What it took beyond the port: .NET's invariant casing (`casing.rs`, dumped from the runtime: simple mappings, no
  Turkish i), a negative zero kept (`-0pt` is -0px), File.ReadAllText's byte order marks.

## Not ported yet

- `HtmlCssCompiler.States.cs`: restyling for the pointer's and the focus's states and the viewport (the bundle's STAT
  and MDIA sections); `kept` and `recomputed` are stubs (a page is compiled at rest).
- An iframe's own page (`LilyIframe`): its box is sized and filled as the C# does, its page is not compiled.
