# Ordered web stylesheet planning

`LillyFrame.Style.WebStylesheetManifest.Plan` is a programmer-facing API that snapshots stylesheet references into an
`ImmutableArray<WebStylesheetReference>`. An empty plan is valid. Every entry remains in the caller's order, even when
an identical link appears more than once. There is no default stylesheet or theme. The planner does not choose where
to place these entries among other styles.

| Kind | What the reference carries |
| --- | --- |
| `Local` | Logical project-relative source path, original or explicitly intended browser URL, output asset path, and planned link URL. No file is read. |
| `Remote` | An explicit HTTPS URL, both the link target and the source provenance. The manifest rejects it unless the caller sets `allowRemote: true`. |
| `Generated` | A `MossCssWebDocument`, its planned output path, and its source and link URLs. The document is preserved as supplied; `Generated` does not mean this API compiled CSS. |

```csharp
using LillyFrame.Style;
using LillyFrame.Style.Moss;

const string outputBase = "https://site.test/preview/";
const string appPath = "css/app.css";

var local = WebStylesheetReference.Local(
    "authoring/site.css", "https://site.test/preview/css/site.css", outputBase, "css/site.css");
var document = MossCssWebCompiler.Preserve("@import './tokens.css';\n@layer app;", appPath);
var generated = WebStylesheetReference.Generated(
    document, "https://site.test/preview/css/app.css", outputBase, appPath);
var plan = WebStylesheetManifest.Plan([local, generated, local]);
// Hrefs, in order: https://site.test/preview/css/site.css,
// https://site.test/preview/css/app.css, https://site.test/preview/css/site.css
```

## Paths, URLs and relocation

The browser resolves relative CSS `@import` and asset URLs against the final URL of the stylesheet that contains them,
not the project source path, the page URL, or the HTML `<base>` element. The API does not infer a browser URL from a filesystem
path. For unchanged local and generated output, give the URL the CSS was authored for and an explicit HTTPS output
directory URL from trusted deployment configuration. That directory must be where the caller publishes its assets, not
an arbitrary user-supplied link. The directory URL plus the relative output asset path must equal the source URL
**exactly**. For a generated document, the output path must also equal `MossCssWebDocument.AssetPath` exactly,
interpreted relative to that output directory. A future backend can obtain the unchanged text by passing the planned
output path to `MossCssWebDocument.GetCssForEmission`.

Changing the host, port, path or query is not accepted. The host must actually serve the CSS at that URL; redirects,
server rewrites, and dependency availability are not checked. If deployment is not yet known, defer planning. If it
requires relocation, keep the original URL or explicitly rebase using CSS-aware tooling before planning. Do not copy
unchanged CSS to a new base or try to rebase it by text replacement.

The URL and path policy is intentionally narrow. It rejects input rather than normalizing or guessing:

- Source and output paths are logical, slash-separated relative paths. Each segment uses ASCII letters, digits,
  `-`, `_`, `.`, `~`, `@`, or `+`. Empty segments, trailing dots (including `.` and `..`), leading or trailing slashes,
  backslashes, whitespace, and controls are not allowed. These are not verified filesystem paths. A future host must
  enforce its own project-root, symlink, platform filename, and output ownership policies before doing file I/O.
- URLs require literal `https://`, a lowercase ASCII DNS host (no IP literals, IDNs, or trailing dot), and an explicit
  slash-prefixed path. A non-default port may be specified without leading zeroes; port zero and explicit `:443` are
  rejected. Credentials and fragments, even empty ones, are rejected. Stylesheet URLs use the path segment rules
  above. Output directory URLs end in `/` and have no query. A direct remote link can have a non-empty query using
  the path characters plus `&`, `=`, `:`, `,`, `;`, or `/`.
- No URL or path percent escapes are accepted, including encoded separators, dots, and controls. Unicode filenames
  and URLs that require encoding are outside this first version. This restriction does **not** apply to CSS text:
  the document retains its characters, line endings, CSS escapes, and even unsupported syntax unchanged.

Invalid programmer arguments throw `ArgumentException` or `ArgumentNullException`. This is not a project configuration
parser. A future CLI or Studio adapter must report invalid user input and policy decisions through source-located
`LfDiagnostic` errors rather than exposing programmer exceptions.

## What the planner does not guarantee

- It plans external links only. It emits no HTML and does not inline, parse, validate, bundle, scope, or rewrite CSS.
  A future emitter must HTML-escape the URL as an attribute value and independently apply its URL and CSP policies.
  The plan neither verifies that a link returns CSS nor checks asset mappings for conflicts. Absolute link URLs avoid
  dependence on the HTML document base, not on server configuration.
- It makes no network requests and works offline. A deployed page may still make requests: a remote stylesheet can
  redirect, import other stylesheets, or load fonts, images, and other URLs across origins. That can disclose visitor
  information or enable tracking. Opt into direct remote links only with explicit user consent, and prefer local,
  vetted assets for offline use. The default remote opt-out applies only to declared remote links, not dependencies
  inside local or generated CSS. URL syntax checks are not a host allowlist or a trust decision.
- It preserves `@import` placement, `@layer` ordering, custom properties, and any Tailwind Preflight rules in supplied
  text. It never adds, disables, or changes Preflight. Bare `@import "tailwindcss";` normally needs the project's own
  Tailwind build; it is not browser package resolution. Bring already-built CSS as a local asset or pass-through
  document. There is no Node dependency, installation, or framework build invocation. External CSS can change browser
  results through specificity, layers, and source order, including for elements styled using typed MOSS output. Typed
  MOSS semantics themselves are unchanged; there is no implicit MOSS stylesheet, fallback, or conversion.

## Future integration

A web backend still needs explicit project configuration, secure asset publication, `<link>` emission in manifest
order, deployment and browser tests, and CLI and Studio integration. Any build tooling must be explicitly selected by the
project. Standard CSS and Tailwind on FrogLight native remain future goals: exposing the same references to a native
engine would not implement selectors, cascade, layout, or other CSS behavior. Native support needs implementation and
comparison against browser behavior, with explicit diagnostics for unsupported rules instead of silently dropping or
converting them. This planner does not add a native renderer or WebView fallback.
