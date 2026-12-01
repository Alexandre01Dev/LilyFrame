# MOSS — Modular Object Style Sheet

MOSS uses the **`.moss`** extension and has two deliberately separate modes. Typed MOSS is LilyFrame's historical
named-value style language. Standard CSS web mode preserves ordinary CSS as an external browser stylesheet. The host
must choose the mode explicitly; LilyFrame never guesses from the source text or mixes the syntaxes. A valid CSS custom
function named `style()` or `tokens()` is still CSS when the host selects standard CSS mode.

A page or component pairs Froglet structure and logic in `app.flet` with a selected style source. The L1 implementation
here is deliberately independent of Froglet and has no FrogEngine project reference.

## Typed MOSS design rules

- In typed mode, a `style` is a named value, not a selector. There is no cascade, specificity, or arbitrary CSS.
- `extends` is flattened during resolution. Declarations in the child override the parent's declarations for the same
  condition; duplicate declarations within one block are errors.
- States and breakpoints are explicit values attached to a style. MOSS never inspects runtime state or executes logic.
- The property registry is the single source for accepted properties, value kinds, inheritance, support tier, CSS
  mapping, native support, and conformance metadata.
- A property is inherited exactly when its CSS property inherits in browsers: `fontFamily`, `fontSize`,
  `fontWeight`, `lineHeight`, `letterSpacing`, `textAlign`, `color` and `cursor` (`PropertyRegistry.InheritedNames`).
  `ellipsis` is not inherited as a whole, but its `white-space` part is, as in CSS. Children inherit computed values
  (an `em` letter spacing as its length, a unitless line height as a factor).

## Syntax

```moss
// Optional; omitted files use compact 0px, medium 768px and wide 1200px.
breakpoints {
    compact: 0px
    medium: 768px
    wide: 1200px
}

tokens {
    color.text: #EDEDF2
    space.md: 16px
    ease: 140ms ease-out
}

style page {
    padding: space.md
    color: color.text
    font-family: Inter
    :hover { color: #FFFFFF }
    @medium {
        padding: 24px
        :focus { outline: 2px #4CC2FF }
    }
}

style card extends page {
    background: #16161B
    radius: 10px
}

@keyframes fade {
    from { opacity: 0 }
    to { opacity: 1 }
}
```

Top-level forms are `tokens {}`, `breakpoints {}`, `style name [extends parent] {}` and
`@keyframes name { from|to|percentage { ... } }`. Declarations are `property: value`, one per line or separated by
semicolons. `:hover`, `:focus`, `:active`, and `:disabled` may be nested directly in a style or breakpoint. Breakpoint
blocks may contain states; states may not contain breakpoints. Comments use `//` or `/* ... */`.

### Platforms

A style can single out platforms as it singles out widths, with a block of its own: `@windows`, `@macos`, `@linux`,
`@windows10`, `@windows11`, `@web`, `@native`. One stylesheet then serves every platform, and an element shown on
some only takes `display: none` elsewhere: no markup or style is written twice.

```moss
style toolbar {
    height: 40px
    @macos { height: 52px }
    @windows11 {
        height: 48px
        :hover { background: #F3F3F3 }
    }
}

// Shown on the web only.
style install { @native { display: none } }
```

A platform block holds declarations and states. Natively the host names its platform (`NativeViewport.Platform`, such
as `"windows windows11 native"`); on the web the page's root carries it in `data-lily-platform` and
`data-lily-target`, set by one inline script the page emitter adds only when a stylesheet has platform blocks
(`MossPlatforms.WebScript`), and the blocks become attribute selectors (`[data-lily-platform~=macos] .c`). Their
precedence is the web's on both targets: a platform's base after the breakpoints and before the states it ties with
(a `:hover` wins over `@macos`), a platform's states over both. The platform names are reserved: no breakpoint may
take one (LF1113).

Identifiers can contain dots for token names (`color.text`), inner hyphens, and camelCase property names. Both the
registry's camelCase name and its CSS-style kebab-case name are accepted for properties. Newlines and semicolons end
declarations. Parentheses, commas and arithmetic are parsed structurally, not passed through as arbitrary CSS.

## Values and resolution

The lexer recognizes unitless numbers, lengths (`px`, `%`, `em`, `rem`, `vw`, `vh`, `ch`, `fr`), times (`ms`, `s`),
angles (`deg`, `rad`, `turn`), hex colours, quoted strings, identifiers and the punctuation needed by MOSS. Length
properties accept unitless `0` only. Arithmetic is evaluated at build time: addition/subtraction require equal units;
multiplication/division require a unitless operand (division by zero is an error). Token references are expanded lazily,
so forward references work; unknown tokens and cycles are diagnosed.

Supported typed values include CSS edge/radius shorthands, one/two-value gaps, lengths and `auto`/`none` where the
registry allows them, colours and `linear-gradient`, borders/outlines, shadow lists, transitions, font families and
weights, line-height, opacity, transforms/filters, animation shorthands, and grid-column track lists. Colour functions
`rgb`, `rgba`, `hsl`, and `hsla` are evaluated to canonical colours. Value functions are limited to the registry-backed
forms: `linear-gradient`, `cubic-bezier`, `steps`, transform/filter functions, `repeat`, and `minmax`.

`breakpoints {}` widths must be non-negative, strictly increasing pixel widths; each named breakpoint covers its width
up to the next declaration. `extends` and token references are cycle-checked. Animations must refer to a declared
`@keyframes`; transition and animation properties are rejected inside keyframe blocks.

A value a browser would drop is a build error (`LF1102`), because a dropped declaration silently lets a lower one
apply on the web, which no native target can reproduce: `fr` outside grid tracks; negative paddings, gaps, sizes,
bases, radii, font sizes, stroke widths and shadow blurs (margins, letter spacing, shadow offsets and spreads, outline
offsets and gradient stops may be negative); percentages in stroke widths, outline offsets, shadows and letter
spacing. The registry records the per-property part of this (`PropertyDefinition.NegativeLengths`,
`PercentLengths`).

## Resolution and CSS output

`MossCompiler.Compile(text, filePath)` runs lexer, parser, and resolver and returns a `MossCompilation` with recovered
syntax, a typed `ResolvedStyleSheet`, and structured diagnostics. Errors are values, not exceptions. Tier 2 declarations
produce informational `LF1118` diagnostics because the native 0.1 renderer does not guarantee their behaviour.

`AtomicCssEmitter.Emit(sheet)` returns deterministic CSS and a sorted style-name-to-class map. Each class represents a
content-addressed property atom under one condition; identical atoms under the same condition are shared. Selected token
exports become `--lf-*` custom properties under the export contract below; states become pseudo-class selectors,
breakpoints become media queries, and keyframes are
emitted in stable order. Call `CssEmission.ClassesFor(styleName)` to get the legacy class tokens for **one** named
style. Unknown names still return an empty array for compatibility. `max-width`/`max-height: auto` is emitted as
`none` (CSS has no `auto` maximum). One CSS declaration can come from two registry properties (`overflow: hidden` from
`overflow` and from `ellipsis: true`); within a condition the shared atom is ordered by the later registry property, so
`ellipsis` wins over `overflow` in the same block whichever style registered the atom first. The existing preview uses
one named style per node. Successful simple emission keeps its historical class names, CSS ordering and two-argument `CssEmission`
constructor/deconstruction. Serialization defects and invalid assets are not compatibility guarantees:

- Check **both** `MossCompilation.IsSuccess` and `CssEmission.IsSuccess`. The latter reports emission checks through
  `CssEmission.Diagnostics`; it does not reconstruct all parse/resolution errors from a recovered sheet. Emission
  errors leave both CSS and the style-to-class map empty. Do not ignore them or render a recovered partial result.
- Token CSS names keep the legacy dot-to-hyphen mapping (`color.accent` → `--lf-color-accent`). Resolution now reports
  **`LF1124`** if two declared names collide after normalization (for example `color.accent` and `color-accent`), even
  across token blocks or when tokens are unused. Rename one token and its references. Distinct noncolliding names,
  including case-distinct CSS custom properties, remain valid. The emitter repeats this check on resolved token
  arrays, so passing a recovered or hand-built sheet cannot emit two colliding custom properties.
- Keyframe write sets are checked **per emitted normalized offset**, across all blocks and all selectors of a
  multi-selector block (`LF1122` / `LF1123`). `from` and `0%` select the same offset, as do `to` and `100%`; numeric
  offsets that become equal after the existing four-decimal CSS formatting also share a write set. Two different
  MOSS properties with overlapping effects (for example `overflow` and `ellipsis: true`) at that offset are rejected,
  even across blocks, with equal CSS values, or in unused/conditional assets. Distinct offsets are independent.
- Repetition of the **same canonical MOSS property** at one offset is allowed, whether values agree or differ. Its
  emitted declarations retain normal CSS keyframe-block cascade; omitted compound fragments are not reset or
  reconstructed. The emitter retains its historical stable ascending-first-offset order (ties retain input order),
  including multi-selector blocks. Audit does not split, merge, deduplicate or reorder those emitted blocks. It
  invokes each approved mapping only once, reusing that output for every selected offset and final serialization.
  This is not a complete animation/native conformance audit or a change to the historical frame ordering policy.
- Keyframe names use one injective **CSS identifier** serializer in both declarations and animation references,
  not CSS string quoting or dot-to-hyphen replacement. Simple published names stay identical (`fade-in` →
  `lf-kf-fade-in`, `fade_in` → `lf-kf-fade_in`); `fade.in` becomes `lf-kf-fade\2e in`, a single identifier whose
  decoded CSSOM name is `lf-kf-fade.in`. It cannot collide with the hyphen/underscore names. The existing lexer only
  allows ASCII identifier letters/digits/underscore plus inner dots/hyphens; Unicode syntax is not added here.
  Valid Unicode scalar names supplied through the trusted public model can be serialized. Empty names, NUL or
  unpaired surrogates in public keyframe names and missing/nonfinite/out-of-range offsets fail with `LF1116`.
- Declared tokens retain their existing name-lookup priority. Otherwise a declared keyframe name is recognized as
  a keyword even when dotted, including in an animation shorthand stored in a token. Unknown dotted references
  still report `LF1103`. If a token shadows a keyframe name, rename the token to reference that keyframe directly.

### Untyped tokens and explicit CSS export views

A MOSS token is an **untyped atom sequence**, not a CSS property value with a known target. It can be a fragment or be
reused in different typed properties. MOSS expands it first, then the receiving property's grammar/mapping supplies
its meaning. The emitter cannot infer the meaning of arbitrary external `var(--lf-name)` uses, including uses in
another stylesheet. It must not globally replace every matching word with a namespaced animation name.

The existing `Emit(sheet)` and `Compose(compilation, names)` signatures remain. Their default is historical **literal**
token-sequence export, not a promise that an exported value is equivalent to every property-specific MOSS conversion.
Lengths, colours and ordinary literal fragments keep their previous serialization. For property-equivalent CSS
interop, choose a complete property view explicitly. Known namespace-dependent ambiguities now **fail with `LF1125`**:
any exported literal keyword or string exactly matching a declared keyframe name, including in nested function
arguments, requires a view or explicit omission. Substrings and function names themselves are not rewritten or treated
as animation references. This conservative rule applies even to unused tokens and simple names such as `fade`, not
only dotted names. Compilation and typed MOSS expansion remain valid; default emission no longer exports a silently
wrong namespaced animation value.

For example, with `tokens { motion: fade.in 1s }` and declared `@keyframes fade.in`, export one animation view:

```csharp
CssTokenExports exports = CssTokenExports.None.WithProperty("motion", "animation");
CssEmission atomic = AtomicCssEmitter.Emit(compilation.Styles, exports);
MossComposition composed = MossStyleComposer.Compose(compilation, node.Styles, exports);
// Check compilation.IsSuccess and the selected emission result's IsSuccess/Diagnostics before rendering.
```

This produces `--lf-motion:lf-kf-fade\2e in 1000ms ease 0ms 1 normal none`, referencing the **same** keyframe identifier
as the generated class. An external stylesheet can then use `animation:var(--lf-motion)`. The unmodified two-argument
composition and one-argument emission APIs would instead return `LF1125` and empty output for this untyped export.

`CssTokenExports` is immutable. `None` omits all unspecified custom properties; `Default` includes unspecified literal
exports. `WithProperty(tokenName, propertyName)` adds/replaces one CSS export view using an exact token name and a
registry property name (canonical or MOSS alias). Use `Default.WithProperty(...)` if other literal exports are desired.
Unknown token names are `LF1103`; unknown property contexts or unsupported views are `LF1125`. The policy is host
configuration, not new MOSS syntax; errors without a token source span point to the source start.

Limits and compatibility are deliberate:

- A view parses the **whole resolved token** with the existing property grammar, then uses that registry mapping.
  The value must emit exactly one CSS declaration. Compound mappings such as `ellipsis`, offset-bearing `outline`
  and vendor-paired `backdropFilter` are rejected (`LF1125`), not flattened by dropping effects. Invalid property
  values retain their normal grammar diagnostics. Fragment tokens such as a keyframe name without its duration are
  not complete animation views; omit their export and export a complete shorthand token instead.
- One custom property has one view. It is not safe to reuse an animation view as a font-family value. The host chooses
  which external CSS meaning to expose; the emitter does not parse or type-check external CSS consumers. A font-family
  view of a token containing `fade.in` exports the literal family `"fade.in"`, **not** `lf-kf-fade.in`. If a value needs
  multiple incompatible CSS views, provide separately named tokens or omit the shared token's CSS export. Choose one
  consistent export policy for shared root variables on a page; different policies for the same custom property still
  participate in the ordinary CSS cascade, not per-node scoping.
- Export views never alter token expansion or class contents in typed MOSS. The same token can still be reused by an
  animation style and a font-family style. `CssTokenExports.None` preserves that typed-only path with no custom
  properties; callers must not expect omitted variables to exist. Internal/alias tokens may also be ambiguous when
  exported, so `None.WithProperty(...)` is the narrowest policy for exporting only complete intended values.
- Raw literal export remains literal data, not a universal typed-to-CSS converter or a guarantee about implicit CSS
  defaults in every consumer. Choose an explicit whole-property view when property-level fidelity is required.
  No arbitrary identifier occurrence is guessed to be an animation, and no global token typing is inferred.
- Every export error leaves CSS/classes empty, including in composition. Normalized token-name collisions (`LF1124`)
  remain errors even if exports are omitted. Stable simple-token output and class identities are otherwise preserved.
  Empty composition requests retain their empty-output contract; use `AtomicCssEmitter.Emit` for an assets/variables-only
  stylesheet rather than relying on a composition with no declarations.

The real `var(...)` probe is `tests/LilyFrame.Tests/Fixtures/token-export.html`, alongside its source, generated CSS,
and `token-export-consumer.css`. Its CSS is snapshot-tested with explicit animation/font-family views. The consumer
has **no generated MOSS class** and uses external `animation:var(--lf-motion)`; browser checks verify the computed name,
actual `CSSAnimation` creation against the emitted keyframes, and the unchanged literal font/length values. Serve it
like the keyframe probe below. It is a manual browser test, not a claimed headless result.

### Public-model and host integration boundaries

Both emission paths check the **reference identity** of each `PropertyDefinition` against `PropertyRegistry` before
invoking its emission delegate. An unapproved definition, including a cloned record with a replacement delegate,
produces `LF1123`; that delegate is never called, and no partial CSS/class map is returned. Public-model clients must
use the actual instances returned by `PropertyRegistry`, not copies. The legacy emitter still treats standard style
declarations as independent atoms: this guard does not turn it into an ordered composition engine or reject its
historically valid overlapping style atoms. Keyframe and composer write-set checks remain stricter as described above.
Every emitted `AnimationValue`, including an explicit token export view, must also name keyframes present in that
resolved sheet (`LF1115`). This checks the actual resolved model directly and uses its existing source spans; it does
not recompile synthetic MOSS text to infer missing references. Other model data remains trusted as described below.

Default immutable arrays for sheet collections and nested blocks/declarations/frames are treated as empty at emission.
Required frame lists/selectors still fail with `LF1116` when empty; an unknown breakpoint in a public style fails with
`LF1112`. `IsSuccess` treats default diagnostic arrays as empty for `CssEmission`, `MossComposition` and
`MossCompilation`. These are targeted boundary checks, **not full validation or sandboxing of arbitrary public
models**. Other model data and `StyleValue` implementations remain trusted application code; reference checks do not
make deserialized/malicious models or untrusted MOSS generally safe.

**Emission failures fail closed in both callers.** A sheet can compile and still fail CSS emission (LF1122
overlapping keyframe effects, LF1123 an unreviewed mapping, LF1125 an ambiguous token export); its CSS and classes are
then empty. `examples/MossPreview/Program.cs` renders every `emission.Diagnostics` entry and stops on
`!emission.IsSuccess` before `RenderHtml` and before creating any file (it only ever writes into an empty directory).
`StaticHtmlEmitter.EmitPage` returns the emission diagnostics with no HTML and no CSS instead of a page whose nodes
have no classes. Checking compilation alone is insufficient; `MossPreviewTests` and `StaticHtmlPageTests` cover both
callers with an LF1122 and an LF1125 sheet.

A manual CSSOM regression probe is supplied at `tests/LilyFrame.Tests/Fixtures/keyframe-contract.html`, with its
external `.css` and source `.moss` next to it. An xUnit test compares that CSS byte-for-byte with actual compiler/emitter
output. Serve this directory on localhost and open the HTML in an explicitly authorized browser; it reports `ok` and
individual assertions for decoded keyframe names, parsed animation references, and retained multi-selector blocks.
For example, from the worktree run `python3 -m http.server 8765 --bind 127.0.0.1 --directory tests/LilyFrame.Tests/Fixtures`
and visit `http://127.0.0.1:8765/keyframe-contract.html`. This fixture is not an automatically executed browser test;
when headless Chromium cannot start, browser verification remains pending rather than counted as a passing test.

### CSS string serialization and delivery boundaries

Decoded font-family strings and token string atoms share one **CSS Syntax string serializer**, used by both emitters
and by keyframe emission. It quotes the value, escapes backslash and double quote, and uses terminated hexadecimal
escapes for controls (including CR, LF and FF). Every hexadecimal escape has a whitespace terminator, so a following
hexadecimal digit or a real space cannot change the decoded value. Unicode scalars, emoji, combining marks and trailing
backslashes round-trip. As required by CSS Syntax, NUL and lone UTF-16 surrogates become U+FFFD: CSS cannot represent
those original code units. Empty and numeric font names are quoted rather than emitted as invalid bare identifiers.
Simple names such as `Inter` and generic families such as `sans-serif` retain their existing output.

This is **CSS escaping, not HTML or JSON escaping**, and is not a claim that arbitrary untrusted MOSS is safe.
Deliver emitted CSS as an external stylesheet; never insert it into an HTML `<style>` element or a style attribute
without a separate, context-correct embedding strategy. In particular a literal `</style>` inside a valid CSS string
still terminates an HTML raw-text element. The MOSS formatter serializes MOSS source, not CSS strings, and deliberately
uses the MOSS escape grammar instead. Standard CSS pass-through below remains unchanged and is not a sanitizer.

### Checked ordered composition (base-only)

**Do not concatenate `ClassesFor(a)` and `ClassesFor(b)` to implement `Node.Styles`.** HTML class order does not
participate in the CSS cascade. The legacy emitter sorts shared atoms by property and value, so `a` with red text and
`b` with blue text can render red for *both* application orders. States add specificity as well: a global `:hover`
atom can beat a later breakpoint's base atom. Sorting the class attribute or merely reordering emitted atoms cannot
provide a general composition contract. Legacy conditional emission is retained, not certified as model precedence.

Hosts that apply ordered named styles must use the explicit checked API:

```csharp
MossCompilation compilation = MossCompiler.Compile(source, "page.moss");
MossComposition composed = MossStyleComposer.Compose(compilation, node.Styles);
if (!composed.IsSuccess)
{
    // Report composed.Diagnostics and stop this emission; never fall back to ClassesFor concatenation.
    return;
}
// Add composed.Css to the page's external stylesheet.
// Attach only composed.Classes to this node (HTML-escape attribute values as usual).
```

Its contract is deliberately restricted and fail-closed:

- Inputs are an **ordered list from one compilation**, not a list of independently emitted classes. Names are
  case-sensitive; an unknown name is `LF1120`, not a silently empty style. Compilation errors also prevent emission.
  Unknown-name locations point to the source start because this API has names, not node-reference source spans.
- `extends` is already flattened by the resolver. Base declarations are merged by canonical registry property name,
  with later styles winning. CamelCase/kebab-case aliases identify the same property. Repeating a style is allowed.
- Replacement is whole-property, before CSS emission. For example, later `padding` replaces the whole earlier edge
  shorthand; `ellipsis: false` removes the earlier `ellipsis: true` group's `overflow: hidden`; an `outline` without
  an offset does not retain an earlier group's `outline-offset`. Other properties survive unchanged.
- The remaining CSS write sets are checked, including shorthand longhands and compound mappings. Two **different**
  MOSS properties with overlapping effects (currently `overflow` and `ellipsis: true`) produce `LF1122`, even within
  one style, through `extends`, or when values happen to agree. No between-property precedence is invented. Border
  and corner radius are independent, as are outline and its separately emitted offset within the same property group.
  Unreviewed/custom registry mappings or unknown CSS output names produce `LF1123` instead of assuming independence.
  The audit also covers **all emitted keyframe blocks**, not just declarations of selected styles. Invalid assets
  fail even for empty style lists; tokens are checked for CSS-name collisions and export ambiguity (`LF1124`/`LF1125`).
  These asset
  diagnostics propagate from the historical emitter. This is a closed typed-registry audit, not a general CSS
  shorthand parser or a CSS-native conformance claim.
- **Any nonempty conditional block is unsupported (`LF1121`)**, including inherited blocks, a single requested style,
  unrelated conditional properties, and mutually exclusive breakpoints. This API does not silently drop them or
  evaluate a guessed runtime context. A future conditional contract must settle cross-style base/state/breakpoint
  precedence, simultaneous states, and shallow replacement of nested values (`spec.md` §4.5); simply merging
  condition dictionaries or relying on browser specificity is not a solution. Existing syntax remains valid for
  compilation and legacy single-style emission. This API does not implement Froglet `merge` or runtime style updates.
- On **any error**, both `Css` and `Classes` are empty. Empty valid style lists/styles succeed with empty output.
  Successful nonempty output has **one content-addressed class** for the complete winning declaration group. Only
  that class is attached: losing atoms and compound fragments cannot leak through the cascade.
- Output is deterministic. Compositions from the **same compilation and CSS token export policy** can coexist in
  either stylesheet order; hosts may deduplicate identical results. Root custom properties are global assets: do not
  combine contradictory export views for the same token name and expect stylesheet-order independence. When a node's style list changes, replace its old composition class rather than
  accumulating classes. Do not mix composition classes and legacy atoms on the same node. Tokens and simple keyframe
  names retain legacy spelling; cross-compilation namespace isolation is not supplied. Arbitrary external CSS, inline
  styles, animations and browser defaults retain normal CSS behavior; this is not CSS encapsulation from them.

`MossComposition.Diagnostics` includes the original compilation diagnostics as well as composition diagnostics.
No automatic host/HTML integration is supplied here; future renderers must check `IsSuccess` and use this contract
(or implement and test a fuller one), not treat the legacy class map as an ordered composition engine.

## Native target and styled pages

The same typed source also has a native meaning. `LilyFrame.Style.Native` resolves each node's style, at a viewport
width and a set of states, to the `LayoutStyle` that `LayoutEngine` and the Rust core lay out and to the paint a host
draws, applying declarations in the order the browser applies the atomic CSS and inheriting exactly what CSS
inherits, as computed values. Lengths resolve as CSS computes them: `em` against the node's font size (the
parent's in `font-size`), `rem` against `PageDefaults.FontSize`, `vw`/`vh` against the viewport, `%` against the
containing block in layout and against the font in `font-size` and `line-height`, `ch` through host font metrics.
On the web,
`StaticHtmlEmitter.EmitPage` writes the node tree with each node's classes and links one external stylesheet whose
base rules (`PageBaseStylesheet`) give every element the defaults the native resolver starts from. Declarations
without an equal native meaning are `LF12xx` errors, never dropped. The mapping, its rules, its diagnostics and the
browser evidence are in [moss-native.md](moss-native.md).

## Standard CSS web mode — first slice

Choose `MossCssWebCompiler.Preserve(sourceText, assetPath)` explicitly for standard CSS intended for browser delivery.
It returns a `MossCssWebDocument` whose `Css` is the exact input text and whose `Processing` provenance is
`PassThrough`. `GetCssForEmission(assetPath)` returns that text only for the same asset path; a changed output path
throws rather than pretending relative URLs still work. If the path must change, the host must explicitly use an
asset-aware rebasing/build step.

This mode does not parse or validate CSS, and does not normalize whitespace, reorder, inline, scope, escape, remove, or
rewrite anything. It preserves comments, Unicode, unknown/future directives, `@import` placement and order, `@layer`,
selectors, cascade, custom properties, media/container/supports rules, keyframes, URLs and Tailwind-generated CSS. It
adds no bytes before the source (in particular, nothing before an `@import`). Browser support and behavior can still
differ across browser versions. Do not treat successful preservation as proof that the CSS is valid or supported.

The stylesheet is an external asset. Treat the output exclusively as an external CSS file, referenced with a
`<link rel="stylesheet" href="...">`; do not inject it into a `<style>` element or inline style attribute. An unescaped
`</style>` can terminate an HTML style element, and CSP must allow the stylesheet source. Keep its output path stable:
CSS `url(...)` and `@import` references are resolved relative to the stylesheet, and moving it can break or change those
references. Do not rebase URLs by naive text replacement. Selectors are not scoped and can affect any matching page
element, so the host must account for stylesheet isolation and security.

For frameworks, already-generated Tailwind CSS can be passed through unchanged. An entry such as
`@import "tailwindcss";` is not automatically usable by a browser: it normally needs the project's Tailwind build step
(e.g. Vite/PostCSS) to resolve the package and generate CSS. LilyFrame does not run that build, add imports, inline
assets, provide a CLI, or connect this mode to LilyFrame Studio or `.flet` components yet. End-to-end external CSS and
framework integration in projects and Studio remains future work; this API is only the preservation primitive. Any
future build plugin or script execution must be explicitly consented to by the project owner; it must not be silently run
as part of pass-through.

This first slice supplies browser pass-through only; it is not a product decision to make standard CSS permanently
web-only. Standard external CSS and Tailwind support in FrogLight native is a requested future goal. It is not
implemented or guaranteed here: without a WebView, native support will require CSS parsing and per-property/rule work
for selectors, cascade, variables, media, layout and composition, compared with browser behavior. Future native rendering
must give an explicit diagnostic for rules the selected target cannot render rather than silently dropping them. An
optional WebView fallback may be evaluated; it is not required or delivered by this slice. No arbitrary-CSS/native parity
is claimed.

`MossFormatter.Format(source)` formats valid typed MOSS input canonically while preserving comments and blank lines. If
parsing finds errors it returns the original source unchanged rather than dropping malformed text. Formatting is
idempotent.

## Public API

- `LilyFrame.Style.Moss.Syntax.MossLexer`, `MossToken`, and `MossTokenKind`
- `LilyFrame.Style.Moss.Syntax.MossParser` and the immutable `MossFile` syntax tree
- `LilyFrame.Style.Moss.MossCompiler`, `MossCompilation`, and `MossFormatter` for typed MOSS
- `LilyFrame.Style.Moss.MossCssWebCompiler`, `MossCssWebDocument`, and `MossCssWebProcessing` for explicit CSS
  pass-through
- `LilyFrame.Style.Moss.Semantics.MossResolver`, `ResolvedStyleSheet`, `ResolvedStyle`, and typed values
- `LilyFrame.Style.Moss.AtomicCssEmitter` and `CssEmission` for legacy typed MOSS emission
- `LilyFrame.Style.Moss.MossStyleComposer` and `MossComposition` for checked base-only ordered composition
- `LilyFrame.Style.Moss.CssTokenExports` for explicit whole-property CSS token views or omission of exports
- `LilyFrame.Style.Page.PageDefaults`, `NodeRoles`, and `PageBaseStylesheet`, shared by both targets
- `LilyFrame.Style.Native.NativeStyleResolver`, `NativeStyleTree`, `NativeNode`, `NativeStyle`, `NativeLayoutTree`,
  and `NativePropertyMap` (project `LilyFrame.Style.Native`, see [moss-native.md](moss-native.md))

A10's source-module mechanism remains extension-generic. The later Froglet hook must register `.moss`; L1 does not add
that Froglet integration or editor syntax highlighting.

## Diagnostics

Every diagnostic is an `LfDiagnostic` with a stable code, source span, explanation, optional help, and fixes where
mechanical. The catalogue lives in `MossDiagnostics.All` and each code has a unit test.

| Code | Meaning |
|---|---|
| `LF1001`–`LF1006` | Unexpected character, unterminated string/comment, invalid hex colour/unit, number out of range |
| `LF1010`–`LF1014` | Expected token, unexpected top-level form, missing value, invalid nesting, unknown state |
| `LF1101`–`LF1119` | Unknown property, wrong value type, unknown/cyclic token, unit/arithmetic errors, unknown/duplicate style or token, invalid extends/breakpoints/keyframes, duplicate property, unknown function/breakpoint, non-animatable property |
| `LF1120` | Unknown applied style in checked composition |
| `LF1121` | Conditional input in base-only composition |
| `LF1122` | Different MOSS properties have overlapping CSS write sets in a composition or emitted keyframe block |
| `LF1123` | Custom/unreviewed registry mapping or unknown CSS output in styles, composition or keyframes |
| `LF1124` | Token names collide after normalization to CSS custom property names |
| `LF1125` | Ambiguous keyframe-name token export, unknown property context or unsupported multi-declaration export |
| `LF1201`–`LF1205` | Native mapping (`NativeStyleDiagnostics.All`): web-only property, property on an inline run, flex text node, value without a native equivalent, `ch` without font metrics (`LF1206`, block margins that would collapse, is retired: both native engines now collapse them as CSS does) |

## Current scope

L1 supplies the model, registry, typed MOSS syntax/semantics, formatter, typed atomic CSS output, and this explicit CSS
web pass-through API. The native mapping and styled static pages (see [moss-native.md](moss-native.md)) give typed
MOSS one meaning on both targets, checked against Chromium layout and an independent CSS cascade model; they do not
emit JS, connect styles to Froglet A10 or `.flet` components, or provide CLI or Studio integration, and text shaping
and painting remain the host's. Tier 2 typed properties are represented in the shared registry but remain web-first. The supported typed `grid` value is currently a grid column track list (`grid-template-columns`), not
the full CSS Grid specification. Standard CSS support in FrogLight native remains a future goal and must be assessed
property/rule by property/rule. Unsupported rules must produce an explicit diagnostic in that future implementation,
not be silently discarded. The intended native integration reuses FrogEngine's custom renderer; FrogLight and that
integration are not implemented by this slice, which adds no SkiaSharp dependency.
