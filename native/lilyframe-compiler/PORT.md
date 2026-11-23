# The C# compiler, file by file

Reference: FrogEngine-Csharp `lf-lily-desktop-host` 850d1a4b (merged into `lily/froglight-bundle` 996be0e2),
`LilyFrame.FrogEngine/`. Oracle: `LilyFrameDesktop --site <dir> --size 1000x1000 --bundle x.lfb` (bundle format 3,
the core's 784-byte style at document ABI 21); the Rust compiler writes the same `NODE` records.

| C# | Rust | State |
|---|---|---|
| `Html/HtmlDocument.cs` | `html.rs`, `entities.rs` (.NET's HtmlDecode table, dumped from the runtime) | ported |
| `Css/CssParser.cs` | `css_parser.rs` | ported |
| `Css/CssSelector.cs` | `selector.rs` (thread-local match state for the C# `[ThreadStatic]` fields) | ported |
| `Css/CssCascade.cs`, `Css/CssCascade.States.cs` | `cascade.rs` (regexes written by hand) | ported |
| `CssValidity.cs` | `validity.rs` | ported |
| `Css/UserAgentStylesheet.cs` | `ua.rs` | to do |
| `UiStyle.cs` (interop) | `ui.rs`, `ui_gen.rs` (generated) | ported |
| `HtmlCssCompiler.cs` and its partials | `compiler/` | to do |
| `LilyNode.cs` and the node's parts | `node.rs` | ported |
| `LilyBundle.cs` (records, NODE section) | `record.rs` | ported |
