# MOSS — Modular Object Style Sheet

MOSS is LillyFrame's named-value style language. Its source file extension is **`.moss`**. A page or component pairs
Froglet structure and logic in `app.flet` with MOSS values in `app.moss`; an app can also keep reusable sheets under
`styles/` and include them from Froglet when the generic A10 source-module hook is integrated. The L1 implementation
here is deliberately independent of Froglet and has no FrogEngine project reference.

## Design rules

- A `style` is a named value, not a selector. There is no cascade, specificity, or arbitrary CSS.
- `extends` is flattened during resolution. Declarations in the child override the parent's declarations for the same
  condition; duplicate declarations within one block are errors.
- States and breakpoints are explicit values attached to a style. MOSS never inspects runtime state or executes logic.
- The property registry is the single source for accepted properties, value kinds, inheritance, support tier, CSS
  mapping, native support, and conformance metadata.
- Exactly five properties are inherited: `fontFamily`, `fontSize`, `fontWeight`, `lineHeight`, and `color`.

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

## Resolution and CSS output

`MossCompiler.Compile(text, filePath)` runs lexer, parser, and resolver and returns a `MossCompilation` with recovered
syntax, a typed `ResolvedStyleSheet`, and structured diagnostics. Errors are values, not exceptions. Tier 2 declarations
produce informational `LF1118` diagnostics because the native 0.1 renderer does not guarantee their behaviour.

`AtomicCssEmitter.Emit(sheet)` returns deterministic CSS and a sorted style-name-to-class map. Each class represents a
content-addressed property atom under one condition; identical atoms under the same condition are shared. Tokens become
`--lf-*` custom properties, states become pseudo-class selectors, breakpoints become media queries, and keyframes are
emitted in stable order. Call `CssEmission.ClassesFor(styleName)` to get the class tokens for a named style.

`MossFormatter.Format(source)` formats valid input canonically while preserving comments and blank lines. If parsing
finds errors it returns the original source unchanged rather than dropping malformed text. Formatting is idempotent.

## Public API

- `LillyFrame.Style.Moss.Syntax.MossLexer`, `MossToken`, and `MossTokenKind`
- `LillyFrame.Style.Moss.Syntax.MossParser` and the immutable `MossFile` syntax tree
- `LillyFrame.Style.Moss.MossCompiler`, `MossCompilation`, and `MossFormatter`
- `LillyFrame.Style.Moss.Semantics.MossResolver`, `ResolvedStyleSheet`, `ResolvedStyle`, and typed values
- `LillyFrame.Style.Moss.AtomicCssEmitter` and `CssEmission`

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

## Current scope

L1 supplies the model, registry, MOSS syntax/semantics, formatter, and atomic CSS output only. It does not emit HTML or
JS, connect to Froglet A10, provide editor colouring, implement native rendering, or claim browser/native parity. Tier 2
properties are represented in the shared registry but remain web-first. The supported `grid` value is currently a grid
column track list (`grid-template-columns`), not the full CSS Grid specification.
