# Experimental markup ingress: XML-compatible subset

`XmlCompatibleMarkupImporter.Import` is an experimental, deliberately narrow ingress into LillyFrame's existing
`Node` model. Its name is intentional: it uses the .NET `System.Xml.XmlReader` in fragment mode and accepts only a
strictly well-formed **XML-compatible markup subset**. It is not an HTML5 parser, is not named `HtmlParser`, and does
not promise browser parsing or error-recovery parity.

The returned `MarkupImportResult.Source` is the exact original string, on both success and failure. Importing does not
rewrite that string, create a migrated file, or replace the original web source. A `Node` is returned only if parsing is
complete, every construct maps, and `StaticHtmlEmitter.Emit` accepts the result. Any error returns diagnostics and
`Node == null`; there is no best-effort tree.

## Supported fragment grammar

The fragment contains exactly one root element, with no text (including whitespace), comment, or processing
instruction outside it. Every non-void element has an explicit matching end tag. Tag and attribute names are
case-sensitive and must be lowercase. Namespace declarations and namespaced names are not represented.

| Markup element | LillyFrame node | Mapped attributes |
|---|---|---|
| `div` | `Box` | `id`, `aria-hidden="true"` |
| `span` | `Text` | `id`, `aria-hidden="true"` |
| `h1`–`h6` | `Heading` with the matching level | `id`, `aria-hidden="true"` |
| `p` | `Paragraph` | `id`, `aria-hidden="true"` |
| `a` | `Link` | `id`, `aria-hidden="true"`, `href`, `aria-label`, `target`, `rel` |
| `img` | `Image` | `id`, `aria-hidden="true"`, `src`, `alt` |
| `ul`, `ol` | `List` | `id`, `aria-hidden="true"`; `ol` maps to ordered |
| `li` | `ListItem` | `id`, `aria-hidden="true"` |
| `hr` | `Divider` | `id`, `aria-hidden="true"` |

The common and per-element attribute list above is exhaustive. For links, `target` and `rel` are accepted only as the
exact pair `target="_blank" rel="noopener noreferrer"`. For example, `class`, `style`, `role`, `title`, `data-*`, event
attributes, and every unknown attribute fail closed. `aria-hidden` accepts only the emitted value `true`. Empty image
alt text maps to a decorative image; nonempty alt text remains an alternative. The static emitter then checks
required attributes, its conservative ID and URL policies, accessibility rules, and HTML child constraints. An unsafe
URL (including a scheme hidden behind a character reference), missing accessible name, duplicate ID, focusable link in
an `aria-hidden` subtree, nested link, or invalid list child therefore yields no node.

Text is preserved in order and without trimming. Since `Node` has ordered children but no general mixed-content slot,
text runs become `Text` children. The static emitter serializes those as neutral `span` elements; HTML text content and
accessible naming are retained, but exact source DOM shape is not promised. No source CSS or scripts are in scope.
Whitespace between `ul`/`ol` children is rejected rather than discarded because the node's list child policy cannot
represent it.

Only the five XML predefined entities (`&amp;`, `&lt;`, `&gt;`, `&quot;`, `&apos;`) and valid numeric character
references are available. Undefined HTML named references such as `&nbsp;` are not accepted. The importer rejects
attribute values containing literal tabs or line breaks because XML attribute normalization can differ from HTML;
character references are decoded by both parsers, subject to the emitter's value policy. To avoid HTML's special
numeric-reference handling, decoded U+0080–U+009F values are conservatively rejected in text and attributes. Unicode
text such as emoji is supported when valid in XML.

For non-void tags, XML empty-element syntax such as `<div/>` is rejected: HTML does not interpret that slash as an end
tag. The only accepted empty-element forms are `<img .../>` and `<hr/>`, whose serialized HTML void elements have the
same supported meaning. A start/end pair around a void element is rejected rather than relying on browser error
recovery.

## Explicitly out of scope / rejected

This slice does not implement full HTML5 tokenization, optional end tags, implicit element closure, malformed-markup
recovery, HTML-only named entities, a full DOM, CSS/class/style import, JavaScript, scripts, forms, custom elements,
SVG/MathML, namespaces, templates, browser event behavior, or any native renderer/binding. Comments, CDATA, processing
instructions, XML declarations, DTDs, source outside the single root, and unrepresentable whitespace are errors, never
silently removed. Do not feed ordinary browser HTML to this API unless it meets the grammar above.

Examples rejected intentionally:

```html
<div><p>first<p>second</div>   <!-- implied p end tags / browser recovery -->
<div/>                           <!-- slash does not close an HTML div -->
<p class="notice">Hello</p>    <!-- CSS/class data has no Node mapping -->
<p>&nbsp;</p>                    <!-- HTML named entity is not predefined XML -->
<div><!-- source comment --></div> <!-- comments cannot be represented -->
```

Examples in the supported grammar:

```xml
<div id="content"><h1>Welcome &amp; hello</h1><p>Read <a href="/guide">the guide</a>.</p></div>
<img src="/images/frog.png" alt="A frog"/>
<hr/>
```

The first fragment emits spans around text runs; the exact input remains separately available as `result.Source`.

## Security, bounds, and diagnostics

The importer uses `XmlReader` with `DtdProcessing.Prohibit`, a null `XmlResolver`, checked XML characters, and bounded
character accounting. It performs no network or external-entity access and does not expand user-defined entities.
Inputs are capped at 1,000,000 UTF-16 code units, 128 generated node levels, and 10,000 imported element/text-node
occurrences. The source length check happens before constructing the importer or its per-line source map; an over-limit
diagnostic locates the cutoff with a bounded scan while retaining the original source reference. The exact node-count
limit is accepted; the next occurrence returns no node. An element candidate can be mapped before that occurrence is
counted, but it is never attached to a returned partial tree. Bounds are checked before recursive emission.

Diagnostics use the `LF3010`–`LF3013` catalogue in `MarkupImportDiagnostics`. Locations are zero-length source
points: XML reader element and attribute errors point to the containing start-tag name (the reader does not expose a
reliable full attribute span), and XML parser errors point to its reported line and
column. They are not fabricated full-token ranges. When semantic emitter validation fails, the diagnostic is associated
with the source start point of the corresponding imported element.

## Verification

The tests cover XML versus HTML self-closing behavior, predefined and numeric entities, whitespace and mixed-content
order, unsupported tags/attributes/namespaces/comments/CDATA/processing instructions, DTD/XXE payloads, malicious URLs,
accessibility and emitter validation, invalid XML characters, source retention, diagnostics/locations, and input/depth/
node-count limits. They require no network and contain no skipped tests.

A browser comparison was run separately on the supported mixed-content fixture in the connected Brave browser. Source
and emitted markup had the same `innerText`, `textContent`, heading/paragraph/link/list-item semantics, link label and
`href`; the emitter's expected extra `span` wrappers changed DOM shape only. This is a focused fixture check, not a
claim of general browser parity or an automated browser test suite.
