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
content-addressed property atom under one condition; identical atoms under the same condition are shared. Tokens become
`--lf-*` custom properties, states become pseudo-class selectors, breakpoints become media queries, and keyframes are
emitted in stable order. Call `CssEmission.ClassesFor(styleName)` to get the class tokens for a named style.
`max-width`/`max-height: auto` is emitted as `none` (CSS has no `auto` maximum). One CSS declaration can come from two
registry properties (`overflow: hidden` from `overflow` and from `ellipsis: true`); within a condition the shared atom
is ordered by the later registry property, so `ellipsis` wins over `overflow` in the same block whichever style
registered the atom first.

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
- `LilyFrame.Style.Moss.AtomicCssEmitter` and `CssEmission` for typed MOSS only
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
