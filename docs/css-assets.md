# Ordered web stylesheet planning

`LillyFrame.Style.WebStylesheetManifest.Plan` is a programmer-facing API that snapshots stylesheet references into an
`ImmutableArray<WebStylesheetReference>`. An empty plan is valid. Every entry remains in the caller's order, even when
an identical link appears more than once. There is no default stylesheet or theme. The planner does not choose where
to place these entries among other styles.

| Kind | What the reference carries |
| --- | --- |
| `Local` | Logical project-relative source path, original or explicitly intended browser location, output asset path, and planned link. No file is read. |
| `Remote` | An explicit HTTPS URL, both the link target and the source provenance. The manifest rejects it unless the caller sets `allowRemote: true`. |
| `Generated` | A `MossCssWebDocument`, its planned output path, and its source and link locations. The document is preserved as supplied; `Generated` does not mean this API compiled CSS. |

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
not the project source path or the page URL. The planner never infers a browser URL from a filesystem path. For
`Local` and `Generated`, provide the original or explicitly intended browser location and the output directory from
trusted deployment configuration. The directory plus the relative output asset path must equal that browser location
**exactly**. For `Generated`, the output asset path must also equal `MossCssWebDocument.AssetPath` exactly. A future
backend can obtain the unchanged text by passing the planned output asset path to `GetCssForEmission`.

### Addressing modes

- **`AbsoluteHttps` (default):** supply full HTTPS URLs. This checks exact equality of the declared browser URLs,
  including scheme, host, port, and path. The backend still needs to serve the asset at that URL without relocating it.
- **`RootRelative` (opt-in):** supply paths with a single leading `/`, without a scheme or host. The manifest checks
  the stylesheet's exact path but does not check its origin. This makes the same output portable across origins at
  the same mount path. The directory part used to resolve stylesheet-relative references stays the same when served at
  that path; it does not follow that those references reach the same origin or content. The backend must verify the
  effective publication origin (including any HTML `<base>` used to resolve the link), mount path, and hosting. It
  must also review redirects and CSS references with absolute URLs or root-relative paths for the intended deployment.
  The planner cannot promise equivalent behavior across origins, or authorize an unknown origin or scheme. The
  backend must enforce its HTTP policy after choosing the publication origin; a root-relative link is not an HTTP opt-in.
- **`LoopbackHttp` (development opt-in):** use an absolute URL on exactly `http://localhost:<port>/`,
  `http://127.0.0.1:<port>/`, or `http://[::1]:<port>/`, then set `allowLoopbackHttp: true` when building the plan.
  The port must be explicit, decimal, in `1`–`65535`, non-default (not `80`), and without leading zeroes. This is a
  literal spelling check, not a DNS lookup or a general loopback IP range check. Aliases, other DNS names and IPs,
  credentials, and all `@` characters in these URLs are rejected. `Remote` remains HTTPS-only even in this mode.

```csharp
// Portable across origins, provided the backend serves /preview/css/app.css on the intended origin.
var portable = WebStylesheetReference.Generated(
    document, "/preview/css/app.css", "/preview/", appPath, addressing: WebStylesheetAddressing.RootRelative);
var portablePlan = WebStylesheetManifest.Plan([portable]);

// A future local server would publish the asset at this exact host, port, and path.
var preview = WebStylesheetReference.Generated(
    document, "http://127.0.0.1:8000/preview/css/app.css", "http://127.0.0.1:8000/preview/", appPath,
    addressing: WebStylesheetAddressing.LoopbackHttp);
var previewPlan = WebStylesheetManifest.Plan([preview], allowLoopbackHttp: true);
```

The returned `Addressing` tells the backend which contract applies. A future local server should bind to loopback
and publish at the exact planned URL, using the same port when serving the assets. The planner starts no server,
checks no origin reachability, and inspects no CSS. Server rewrites, redirects, and dependency availability are not
checked. If the required location changes, keep the original location or explicitly rebase using CSS-aware tooling
before planning. Do not copy unchanged CSS to a different path or try to rebase it by text replacement.

### Accepted syntax

The URL and path policy is intentionally narrow. It rejects input rather than normalizing or guessing:

- Source and output paths are logical, slash-separated relative paths. Each segment uses ASCII letters, digits,
  `-`, `_`, `.`, `~`, `@`, or `+`. Empty segments, trailing dots (including `.` and `..`), leading or trailing slashes,
  backslashes, whitespace, and controls are not allowed. These are not verified filesystem paths. A future host must
  enforce its own project-root, symlink, platform filename, and output ownership policies before doing file I/O.
- Web paths use those segment rules with one leading `/`; `//` is not accepted. The output directory must end in
  `/`, and may be the site root `/`. Stylesheet paths may not end in `/`. No query is supported for local or generated
  stylesheets or their output directories. Credentials and fragments, even empty ones, are rejected.
- HTTPS URLs require literal `https://` and a lowercase ASCII DNS host (no IP literals, IDNs, or trailing dot).
  A non-default port may be specified without leading zeroes; port zero and explicit `:443` are rejected. A direct
  remote link can have a non-empty query using the path characters plus `&`, `=`, `:`, `,`, `;`, or `/`.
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
