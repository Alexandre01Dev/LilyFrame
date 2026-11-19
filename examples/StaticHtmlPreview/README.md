# Static HTML emitter browser preview

This opt-in console example constructs a typed C# `Node` tree using the documented
[`StaticHtmlEmitter` subset](../../docs/web-emitter.md), calls `StaticHtmlEmitter.Emit`, and puts the resulting
fragment in a minimal HTML document. It includes headings, paragraphs, a list and a link. The browser uses its default
presentation; there is no CSS, JavaScript, framework theme, external resource, or server. The generator makes no network
requests, although `dotnet run` may restore packages from configured feeds.

## Run

With the .NET 10 SDK installed, run from anywhere inside this repository checkout. On macOS:

```bash
cd "$(git rev-parse --show-toplevel)" &&
OUT="$(mktemp -d)" &&
dotnet run --project examples/StaticHtmlPreview/StaticHtmlPreview.csproj -p:UseAppHost=false -- "$OUT" &&
open "$OUT/index.html"
```

On Linux:

```bash
cd "$(git rev-parse --show-toplevel)" &&
OUT="$(mktemp -d)" &&
dotnet run --project examples/StaticHtmlPreview/StaticHtmlPreview.csproj -p:UseAppHost=false -- "$OUT" &&
xdg-open "$OUT/index.html"
```

The example link uses `/example`: the emitter currently accepts root-relative or HTTPS destinations, not fragment-only
links. No linked page is provided. When opening the preview as a local file, the link points to a path at the filesystem
root, not a page alongside the preview; it is only a demonstration of link markup.

The directory argument must be explicit, trusted, already existing and empty. The generator refuses an initially non-empty
directory and exclusively creates `index.html` (`FileMode.CreateNew`); it never overwrites or removes files. If creation
or writing fails, it reports that partial output may remain. A concurrent change can occur after the emptiness check, and
symlinked parent directories can redirect the path: this is not a filesystem sandbox or a guarantee against hostile
concurrent changes. Use a fresh private `mktemp` directory. There is no `--force` option.

This is **not** `.flet` or MOSS compilation. Froglet hookup, standard HTML import, MOSS styling/handlers for this emitter,
and a LillyFrame application CLI or Studio are not delivered by this example. The node tree has no styles, events or
keys because this emitter rejects them. Emission failures print the full versioned diagnostics and write no HTML.
