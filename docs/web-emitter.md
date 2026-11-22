# Static HTML emitter first slice

`LilyFrame.Web` contains a deliberately constrained serializer for a subset of the existing
`LilyFrame.Model.Nodes.Node` tree. `Emit` writes an HTML **fragment** without styles; `EmitPage` writes a complete
page styled by typed MOSS, with one external stylesheet ([Styled pages](#styled-pages)). The subset is intentionally
small: when a kind, property, tree shape, or value does not have a directly tested HTML mapping, emission returns
errors and no HTML.

This is not a shared UI IR, general HTML or CSS import, `.flet` compiler, Froglet integration, application CLI,
DOM reconciler, event system, or native renderer. `Node` is LilyFrame's existing typed model; it is not claimed to be
a complete common IR or a raw HTML parser. This project references `LilyFrame.Model` and `LilyFrame.Style` (for MOSS
classes and the base stylesheet); the architecture tests forbid it to reference `LilyFrame.Layout`, the native style
mapping or the Rust interop, because the browser does the web layout.

## API and error contract

```csharp
HtmlEmissionResult result = StaticHtmlEmitter.Emit(rootNode);
if (result.IsSuccess)
{
    string htmlFragment = result.Html!;
}
else
{
    // result.Html is null; diagnostics are stable LF3xxx LfDiagnostic errors.
    foreach (LfDiagnostic diagnostic in result.Diagnostics)
    {
        Console.Error.WriteLine(diagnostic);
    }
}
```

`StaticHtmlEmitter.Emit(Node)` returns `HtmlEmissionResult`. Success has a complete `Html` fragment and an empty
`Diagnostics` array. Failure has one or more `LilyFrame.Model.Diagnostics.LfDiagnostic` errors and `Html == null`;
partial markup is never returned. User/model errors are diagnostics, not exceptions. Passing a null `Node` is programmer
error and throws `ArgumentNullException`. Diagnostics use a placeholder source location because the current node model
does not retain source spans; each message includes the path to the offending node within the tree.

Example:

```csharp
using LilyFrame.Model.Nodes;
using LilyFrame.Web;

Node page = new Node(NodeKind.Box).WithChildren(
    new Node(NodeKind.Heading)
        .WithProp("level", PropValue.From(1.0))
        .WithProp("text", PropValue.From("Hello, web")),
    new Node(NodeKind.Paragraph).WithProp("text", PropValue.From("A static fragment.")));

HtmlEmissionResult result = StaticHtmlEmitter.Emit(page);
// Success: <div><h1>Hello, web</h1><p>A static fragment.</p></div>
```

## Supported kinds and props

| LilyFrame kind | HTML | Supported kind-specific props |
|---|---|---|
| `Box` | `div` | — |
| `Text` | `span` | `text` |
| `Heading` | `h1`–`h6` | required `level` (1–6), optional `text` |
| `Paragraph` | `p` | `text` |
| `Link` | `a` | required `href`, optional `text`, optional `external` |
| `Image` | void `img` | required `src`; nonempty `alt`, or `decorative: true` |
| `List` | `ul` / `ol` | optional `ordered` (true selects `ol`) |
| `ListItem` | `li` | — |
| `Divider` | void `hr` | — |

Every supported kind also accepts `id` and `hidden`. `id` is emitted only for unique identifiers matching
`[A-Za-z][A-Za-z0-9_-]*`. `hidden: true` becomes `aria-hidden="true"`; `false` emits no attribute. This does not
hide content visually or remove focusable descendants from keyboard tab order. By contrast, HTML's `hidden` attribute
suppresses rendered content and focus, but this emitter does not substitute it because that would change the model's
meaning. Any supported focusable node (`Link`) that is itself hidden or is under a hidden ancestor fails with `LF3009`,
even if it has a label. The emitter does not invent focus-suppression attributes or silently drop the Link. Only `Link`
accepts the common `label` prop, emitted as an encoded `aria-label`; other
kinds reject it because this slice does not claim that every corresponding HTML role can be author-named. The model's
`role` and `describedBy` props are not handled in this slice and therefore fail explicitly, as do unknown props.

`Link` needs a visible non-whitespace `text` value, a Text child with content, or a nonempty `label`. `Heading` also
needs non-whitespace text. Text under any `hidden: true` node is excluded from both checks because that subtree is
emitted with `aria-hidden="true"`; nested hidden subtrees are excluded as a whole. A non-hidden visible text sibling
still counts, and a Link's explicit nonempty `label` satisfies its name check. An `Image` with `decorative: true`
emits `alt=""`; supplying nonempty alt text at the same time is an error. Empty/missing alt text without
`decorative: true` is an accessibility error. External links emit `target="_blank"` with
`rel="noopener noreferrer"`.

This is a conservative static text check, **not** the complete Accessible Name and Description Computation algorithm.
It does not resolve `aria-labelledby`/`describedBy`, compute names from browser/platform mappings, inspect CSS
visibility, consider generated content, or evaluate other ARIA relationships. The supported subset avoids most of
those cases. Future mappings must add explicit rules and tests rather than treating this check as a browser
accessibility oracle.

The emitter checks both the model child policy and relevant HTML content constraints. In particular, list items must
be direct children of lists, lists may contain only list items, inline kinds do not accept flow-content children, links
cannot be nested even through an intermediate inline node, and `img`/`hr` cannot have children. Child order is
preserved.

## Tree resource limits

Before accessibility checks or HTML generation, an iterative bounds preflight checks for cycles, null/default child
lists, depth beyond **128 node levels** (root depth is one), and more than **100,000 node occurrences**. Depth/count
overflows produce `LF3008`; invalid tree structure produces `LF3004`; either returns no HTML. The limits are exposed as
`StaticHtmlEmitter.MaximumNodeDepth` and `MaximumNodeCount`. The preflight prevents unbounded recursive walks and caps
node-driven traversal and markup work; it is **not an output-byte budget**. Text and attribute string lengths are not
bounded by these limits. Accepted trees can still use bounded recursive emission and the limited text-name heuristic
described above. Repeated references count once per occurrence.

## URI policy

HTML escaping prevents attribute breakout but does not make an unsafe URL safe. Both `href` and `src` are therefore
restricted separately to either:

- an absolute `https://` URL with a host and no user information; or
- a same-origin root-relative path beginning with exactly one `/` (for example `/docs/page?mode=read`).

The emitter rejects `javascript:`, `data:`, `http:`, other schemes, protocol-relative URLs (`//host/path`), ordinary
relative paths, user-info URLs, whitespace/control characters, backslashes, quotes, angle brackets, and malformed
percent escapes. Accepted source text is preserved and then HTML-attribute-encoded; it is not silently rewritten.

## Deliberate exclusions

All other node kinds—including `Row`, `Column`, `Stack`, controls and form nodes—are rejected. Layout kinds such as
`Row` and `Column` need styling to preserve their layout behavior; this slice does not invent styles to make them
look equivalent. Fragment emission rejects nonempty MOSS styles (a fragment has no stylesheet); `EmitPage` accepts
one style per node. In both, `Node.Styles` order does not establish CSS precedence, so concatenating
`AtomicCssEmitter.ClassesFor` results of several styles is not a valid mapping and is rejected. Stable node keys are
also rejected because this serializer has no reconciliation consumer.

Any nonempty event-handler map is rejected. No inline script, event attribute, runtime, or DOM handler is ever emitted.
Text and attribute values are encoded with the standard .NET `HtmlEncoder`; tag and attribute names are emitter-owned
constants. Styles, `role`, `describedBy`, unsupported kinds/props, invalid values, accessibility failures, invalid tree
shapes, unsafe URLs, and unsafe/duplicate IDs produce stable diagnostics in `StaticHtmlDiagnostics.All` (`LF3001`–
`LF3009`) and no HTML.

## Styled pages

`StaticHtmlEmitter.EmitPage(Node root, MossCompilation styles, HtmlPageOptions options)` writes a complete static page
styled by typed MOSS, and returns its stylesheet separately:

```csharp
MossCompilation styles = MossCompiler.Compile(File.ReadAllText("site.moss"), "site.moss");
Node page = new Node(NodeKind.Box).WithStyles("page").WithChildren(
    new Node(NodeKind.Heading).WithStyles("title")
        .WithProp("level", PropValue.From(1.0))
        .WithProp("text", PropValue.From("Hello")));

HtmlPageResult result = StaticHtmlEmitter.EmitPage(page, styles,
    new HtmlPageOptions("Hello") { Language = "en", StylesheetHref = "styles.css" });
if (result.IsSuccess)
{
    File.WriteAllText("index.html", result.Html!);
    File.WriteAllText("styles.css", result.Css!);   // at result.StylesheetHref
}
```

```html
<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Hello</title>
<link rel="stylesheet" href="styles.css">
</head>
<body><div class="lf-…"><h1 class="lf-… lf-…">Hello</h1></div></body>
</html>
```

- **Styles are names.** A node references at most one MOSS style through `Node.Styles` (`node.WithStyles("card")`);
  its element gets that style's atomic classes, `CssEmission.ClassesFor(name)`, in a `class` attribute (none for a
  node without style or with an empty style). Compose several styles in `.moss` with `extends`.
- **The stylesheet is external.** `Css` is `PageBaseStylesheet` (the defaults both targets share: page defaults and
  the initial values of the inherited properties on `html`, `body` as a margin-free block, user-agent margins,
  paddings, borders, heading sizes, list markers and link colours removed, each element's display from its role;
  inherited properties then inherit as CSS defines) followed by the atomic CSS of the whole sheet. The page links it
  once; no `style` element, `style` attribute, script or event attribute is
  ever written, as [moss.md](moss.md#standard-css-web-mode--first-slice) requires. Static pages never need a script,
  and nodes with handlers are rejected.
- **Options.** `Title` is required and non-blank; `Language` is a BCP 47 tag (`en`, `fr-CA`); `StylesheetHref` is a
  relative asset path of plain segments (`styles.css`, `assets/site.css`, no `.`/`..`, query or fragment), a
  single-slash root-relative path, or an HTTPS URL; `Defaults` must be the `PageDefaults` the native resolver uses.
- **Fail closed.** A failed MOSS compilation returns its diagnostics; every fragment rule still applies; in addition
  `LF3010` (unknown style), `LF3011` (more than one style on a node) and `LF3012` (invalid page option), catalogued in
  `StaticHtmlPageDiagnostics.All`. Any error means no HTML and no CSS. A successful page carries the compilation's
  information diagnostics (for example `LF1118` for a web-only Tier 2 property, which renders on the web).

What the page means natively, and the Chromium evidence that the browser lays it out as `LayoutEngine` does, are in
[moss-native.md](moss-native.md).
