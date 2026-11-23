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
| `HtmlCssCompiler.States.cs` (restyling for states and the viewport) | `compiler/states.rs` (`CompiledPage::apply_states`, `resize`, `media_breaks`) | ported |
| `StaticSite.cs`, `PlatformFonts`, `TrueTypeMetrics` | `site.rs`, `truetype.rs` (FrogLight's) | ported |
| `LilyNode.cs` and the node's parts | `node.rs` | ported |
| `LilyBundle.cs` (records, NODE section) | `record.rs` | ported |
| `LilyBundle.cs` (STAT and MDIA sections) | `states.rs`, `zlib.rs` (MDIA in stored blocks; the C# packs with .NET's zlib) | ported |

## Checked (at 42725793)

- Sites: `cargo run --release --example compile_site -- <site> --oracle <bundle.lfb>`: the NODE section of states,
  borders, forms, tables, html5-test-page, agency and bootstrap-cheatsheet at 1000x1000 identical, byte for byte; their
  STAT sections identical too (every node hovered, pressed, focused from the keyboard and otherwise: 30, 79 and 520
  deltas on states, agency and bootstrap-cheatsheet), and their MDIA sections once unpacked (262 width ranges on agency
  and bootstrap-cheatsheet, sampled for their viewport units). The states of bootstrap-cheatsheet take 18-19 s here
  (the C# bundle writer 38 s in all), nearly all of it the 262 ranges' resizes.
- WPT: `examples/compile_wpt <wpt> css/<suite> <records>` against `LilyFrameConformance --wpt … --records <folder>`:
  CSS2 7,835, css-flexbox 899, css-grid 1,454, css-tables 173, css-overflow 531, css-sizing 534, css-display 290 tests
  identical (11,716), none differs; the rest is compiled on neither side.
- What it took beyond the port: .NET's invariant casing (`casing.rs`, dumped from the runtime: simple mappings, no
  Turkish i), a negative zero kept (`-0pt` is -0px), File.ReadAllText's byte order marks.

## Not ported yet

- An iframe's own page (`LilyIframe`): its box is sized and filled as the C# does, its page is not compiled.
