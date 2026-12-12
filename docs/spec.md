> **Historical specification, not an implementation status report.** This document originated as FrogWeb; its
> architecture and examples include superseded proposals. For the current plan see `LILYFRAME_PROMPT.md` and
> `LILYFRAME_WEB_MIGRATION.md` in the FrogEngine integration worktree, and check code/tests for delivered features.
> In particular:
> - **No SkiaSharp renderer is planned for FrogLight.** The intended native direction is integration with FrogEngine's
>   existing custom renderer; its host and bridge are not yet implemented. Rust/native profiles remain to be prototyped.
> - Froglet and LilyFrame live in separate repositories. Native integration will need an explicit public interface;
>   LilyFrame does not directly reference Core or FrogUI projects.
> - MOSS includes its original typed style syntax and a separate CSS-preservation API for web assets. General CSS/native
>   parity, HTML/CSS + Froglet compilation, and the shared UI IR are goals, not delivered features.

# LilyFrame Specification

LilyFrame is the FrogEngine module for building interfaces in Froglet that run as a real web page on the web and as
native FrogUI on desktop and mobile, from a single source.

This document specifies version 0.1. It is written against the code that exists today: Froglet's compilation
pipeline (`Froglet/`), the retained widget tree of FrogUI (`FrogUI/`), and the WebAssembly target already in the
repository (`Web/`). Every claim about current behaviour in section 6 and section 7 is a reading of that code, and
each one names the file it comes from.

All LilyFrame code, public APIs, diagnostics, comments, and documentation are written in English. Strings shown to
the user of a LilyFrame application are the application's own concern.

---

## 1. Vision

> One declarative tree. Two renderers. Identical boxes, proven by test.

LilyFrame is not a browser engine, and it is not a wrapper around one. It is a **chosen subset of the web platform
with one semantics and two implementations**: on the web the subset is emitted as HTML and CSS and the browser
renders it; on desktop and mobile the same subset is rendered by FrogUI. A property belongs to LilyFrame only once
both implementations agree on it under test.

That inversion is the whole design. The usual approach — reproduce CSS, then hope the native side matches — is the
work of Blink or Servo and never finishes. LilyFrame instead starts from what FrogUI can already do, which is a
surprising amount (section 6), defines each property so that it maps onto real CSS without a translation layer,
and refuses to ship a property that fails a parity test.

### 1.1 Non-Goals

These are excluded permanently, not postponed:

- the CSS cascade, selectors, and specificity — LilyFrame styles are resolved values, not rules to be matched;
- a CSS parser, a CSS-in-text format, or a preprocessor;
- executing third-party JavaScript on the native backend, which would require embedding a JavaScript engine;
- rendering arbitrary third-party HTML on the native backend;
- `float`, table layout, bidirectional text, vertical writing modes;
- pixel-identical rendering of text glyph rasterisation between a browser and FrogUI (section 13.3).

### 1.2 Relationship to the Existing WebAssembly Target

`Web/FrogStudioWeb` compiles the engine to `browser-wasm` and renders to a canvas with WebGL2. That target is kept
and is **not** a LilyFrame page backend: a canvas is not a document, it has no accessibility tree, and it is not
indexable. LilyFrame instead treats it as an embeddable surface — a `Canvas` node in a LilyFrame document hands a
rectangle to the engine, so a page can hold a game, a shader, or a 3D view inside ordinary document layout.

---

## 2. Architecture

### 2.1 Projects

```text
FrogEngine.sln
|-- Froglet/                        (unchanged, except section 8.1)
|   `-- Backend/Js/                 JavaScript emitter, sibling of Compilation/Il
|-- LilyFrame/
|   |-- LilyFrame.Model/              the declarative tree and resolved styles
|   |-- LilyFrame.Layout/             the flex layout engine, shared by both backends
|   |-- LilyFrame.Style/              the style value model, tokens, transitions
|   |-- LilyFrame.Dom/                web backend: emits HTML, CSS, JS
|   |-- LilyFrame.Native/             native backend: drives FrogUI widgets
|   `-- LilyFrame.Froglet/            the IFletModule exposing the above to Froglet
|-- FrogUI/                         extended per section 6.3
|-- Tools/LilyFrameCli/               build and serve
`-- Tests/LilyFrame.Conformance/      native-vs-browser parity gate
```

### 2.2 Dependency Direction

The existing rule is mandatory and unchanged:

```text
Core ----------> Froglet
Froglet --X----> Core
```

LilyFrame extends it:

```text
LilyFrame.Model  --X--> FrogUI        the model knows nothing about any renderer
LilyFrame.Layout --X--> FrogUI
LilyFrame.Native ----->  FrogUI, LilyFrame.Model, LilyFrame.Layout
LilyFrame.Dom    ----->  LilyFrame.Model, LilyFrame.Layout   (layout for tests only)
LilyFrame.*      --X--> Core          a document is not a game
LilyFrame.Froglet ----> Froglet       as an IFletModule, like Core.Scripting.FrogletBindings
```

`LilyFrame.Model` and `LilyFrame.Layout` must compile with no reference to FrogUI, to the browser, or to Core. That is
what makes the shared layout engine testable in isolation and keeps it honest.

### 2.3 Pipeline

```text
                                        .flet source
                                             |
                       Froglet lexer -> parser -> AST -> semantics
                                             |
                              Compilation/Il/TypedBytecodeLowerer
                                     (typed IR, exists today)
                                     /                    \
                   Bytecode + VM / IL                   Backend/Js
                   (desktop, mobile)                    (web)
                            |                                |
                   LilyFrame.Froglet module            emitted JavaScript
                            |                                |
                     LilyFrame.Model tree  <-------------------+
                       (same structure on both sides)
                       /                              \
              LilyFrame.Native                    LilyFrame.Dom
            FrogUI Widget tree                HTML + CSS + event wiring
                    |                                   |
            FrogUI.Rendering / GL                  the browser
```

The typed IR is the single branch point. `Froglet/Compilation/Il/FletIlCompiler.cs` already consumes it to produce
CLR methods through `DynamicMethodEmitter`; the JavaScript emitter is a second consumer of the same `TypedFunction`
input and changes nothing upstream of it.

---

## 3. The Document Model

A LilyFrame document is a tree of **nodes**. A node is a kind, a resolved style, a set of typed props, an optional
key, and children. Nodes are immutable values; a new tree is produced on each state change and reconciled against
the previous one (section 10).

### 3.1 Node Kinds

Node kinds are closed in 0.1. A kind fixes both the semantic element on the web and the widget on native, so the
author never chooses a tag and never chooses a widget.

| Kind | Web element | Native widget | Notes |
|---|---|---|---|
| `Box` | `div` | `Widget` subclass `LilyFrame.Native.BoxWidget` | the layout and paint primitive |
| `Row`, `Column` | `div` with `display:flex` | `FrogUI.Layout.LinearLayout` | sugar over `Box` with a fixed axis |
| `Text` | `span` | `FrogUI.Widgets.Label` | inline text run |
| `Heading(level)` | `h1`..`h6` | `Label` | `level` is 1..6, checked at compile time |
| `Paragraph` | `p` | `Label` | block text, wrapping on by default |
| `Link(href)` | `a` | `Label` + activation | native activation opens the system browser |
| `Button` | `button` | `FrogUI.Widgets.Button` | |
| `TextField` | `input`/`textarea` | `FrogUI.Widgets.TextBox` | |
| `Checkbox`, `Switch` | `input[type=checkbox]` | `Checkbox`, `ToggleSwitch` | |
| `Slider` | `input[type=range]` | `FrogUI.Widgets.Slider` | |
| `Image(source, alt)` | `img` | `FrogUI.Widgets.ImageBox` | `alt` is required, not optional |
| `Icon(name)` | inline `svg` | `FrogUI.Widgets.IconBox` | from the existing `FrogUI/Icons` set |
| `Scroll` | `div` with `overflow` | `ScrollView`, `ScrollView2D` | |
| `List(items, key)` | `ul`/`ol` | `Column` | keyed children, see section 10.2 |
| `Canvas(surface)` | `canvas` | engine render target | the embedding hole of section 1.2 |
| `Fragment` | nothing | nothing | groups children without a box |

A kind the specification does not list cannot be expressed. Adding one is a specification change and requires its
conformance cases, which is the point.

### 3.2 Semantics and Accessibility

Semantics come from the kind, never from the style. `Heading(level: 2)` is an `h2` because it is a heading, not
because it is large. Every node additionally accepts `role`, `label`, and `describedBy` props; the web backend emits
them as ARIA attributes, and the native backend stores them on the widget for the platform accessibility bridge,
which 0.1 does not implement but must not preclude.

`Image` without `alt` is a compile error. `Button` without either text content or a `label` is a compile error.
These are the two accessibility failures that are both the most common and the cheapest to prevent.

---

## 4. The Style Model

### 4.1 A Style Is a Value

A style is a resolved set of properties — not a rule, not a selector, not text. It is produced in Froglet and
consumed by a backend:

```flet
const card = {
    padding: 16,
    gap: 12,
    background: rgb(0x1E1E22),
    radius: 10,
    border: {width: 1, color: rgba(255, 255, 255, 0.08)},
    shadow: {x: 0, y: 2, blur: 8, color: rgba(0, 0, 0, 0.35)}
}

Box({style: card}, [ Text("Hello") ])
```

The grammar this uses already exists: map literals with identifier keys, nested maps, and function calls
(`FROGLET_SPEC.md` section 16, `mapLiteral` and `mapEntry`). No language change is needed to write styles.

Consequences of styles being values rather than text:

- **there is no `calc()`**, because arithmetic is Froglet arithmetic;
- **there is no `var()`**, because a token is a Froglet constant;
- **there is no preprocessor**, because composition is `merge(base, {radius: 4})` — see section 4.5;
- **there is no cascade and no specificity**, because nothing is matched against anything.

### 4.2 Inheritance

A property inherits from a node to its children exactly when its CSS property inherits in browsers:

```text
fontFamily, fontSize, fontWeight, lineHeight, letterSpacing, textAlign, color, cursor
```

`ellipsis` is not inherited as a whole, but its `white-space` part is (a descendant of a non-wrapping node does not
wrap either), while its `overflow` and `text-overflow` parts are not. Children inherit computed values, as in CSS: a
letter spacing in `em` is inherited as the length it computed to, a unitless line height as a factor, a length or
percentage line height as its computed size. Nothing else inherits. On the web these are the CSS properties that
inherit natively, so emission is a no-op. On native, `LilyFrame.Style.Native` resolves them down the tree before the
model-to-widget pass. A registry property inherits if and only if its CSS property does; any property found to differ
between a browser's inheritance and LilyFrame's is a bug in the registry, not in a backend. (Decision of 2026-11-22,
replacing an earlier list of exactly five properties.)

### 4.3 Lengths and Units

The Froglet lexer has no unit literals today — `Froglet/Lexing/Lexer.cs` produces no unit token, and `UNIT_NUMBER`
in the grammar is reserved for a later version. LilyFrame therefore does not depend on them:

| LilyFrame value | Meaning | CSS |
|---|---|---|
| `12` (a plain number) | logical pixels | `12px` |
| `percent(50)` | percentage of the containing block | `50%` |
| `auto` | content-driven | `auto` |
| `fr(1)` | grid fraction (0.2) | `1fr` |
| `vw(100)`, `vh(100)` | viewport-relative | `100vw`, `100vh` |

When unit literals land in the lexer, `16px` becomes sugar for `16` and `50%` for `percent(50)` with no change to
this model. Logical pixels are device-independent on both sides: the web backend relies on the CSS pixel, the
native backend on the existing FrogUI logical-pixel coordinate space.

### 4.4 Fonts

This is the one place where web and native diverge structurally and the specification must be explicit.

On the web, `fontWeight: 700` selects a face from a family. On native, `FrogUI.Widgets.Label` takes a `FontPath` —
a file — and has no weight property at all. A LilyFrame font family is therefore a mapping declared in the project manifest, whose line format already exists
(section 11):

```text
web font Inter 400 normal Assets/Fonts/Inter-Regular.ttf
web font Inter 400 italic Assets/Fonts/Inter-Italic.ttf
web font Inter 700 normal Assets/Fonts/Inter-Bold.ttf
```

In a style, the family is named and the weight is a number — `fontFamily: "Inter"`, `fontWeight: 700`.

The native backend resolves `(family, weight, style)` to a path. The web backend emits `@font-face` rules over the
same files. Synthetic bold and synthetic italic are forbidden on both sides: a weight that is not declared is a
compile error, not a fallback, because a fallback is exactly the kind of silent divergence this design exists to
prevent.

### 4.5 Composition and Themes

A theme is a map of tokens — a Froglet value like any other. Style composition is a function, `merge`, because
Froglet has no spread operator and LilyFrame adds no syntax (section 9):

```flet
const dark = {surface: rgb(0x1E1E22), text: rgb(0xE8E8EA), accent: rgb(0x4CC2FF)}

fun cardStyle(theme) {
    return merge(base.card, {background: theme.surface, color: theme.text})
}
```

`merge(a, b, ...)` returns a new style with later entries winning, one level deep, and nested maps such as `border`
or `hover` replaced whole rather than merged. The LilyFrame module also supplies `str(value)`, because the standard
library of `Froglet/StandardLibrary/StandardFletModule.cs` registers only `print` today and string interpolation is
listed as planned work in `FROGLET_SPEC.md` section 8. Both are library functions, not language changes.

Where every input is a compile-time constant, the web backend hoists the result into a CSS class in the emitted
stylesheet (section 7.3). Where it is not, it becomes an inline style. The author does not choose; the compiler
decides, and the choice is visible in the build report.

### 4.6 Interaction States

Four states, no more, expressed as a nested map:

```flet
const button = {
    background: theme.surface,
    hover: {background: theme.surfaceHover},
    active: {background: theme.surfacePressed},
    focus: {outline: {width: 2, color: theme.accent}},
    disabled: {opacity: 0.5}
}
```

The web backend emits `:hover`, `:active`, `:focus-visible`, and `[disabled]` on the generated class. The native
backend reads the hover, focus, and capture state that `FrogUI/Core/Widget.cs` already tracks. `focus` maps to
`:focus-visible` rather than `:focus` deliberately: it is the behaviour native pointers already have.

### 4.7 Responsiveness

There are no media queries in the style model. There are **declared breakpoints**, named in the manifest and
resolved at build time:

```text
web breakpoint compact 0
web breakpoint medium 768
web breakpoint wide 1200
```

```flet
Box({style: {padding: at({compact: 12, medium: 24, wide: 32})}}, children)
```

The web backend emits one `@media` block per breakpoint, so the first paint is correct before any JavaScript runs.
The native backend selects on the measured window width. Breakpoints must be declared, and the set must be finite,
precisely so that server-rendered output is correct without hydration. A layout that needs to react to its own
container rather than the viewport uses `Scroll`/`Box` container queries, which are 0.2.

---

## 5. The Property Subset

A property is in a tier only when it has conformance cases (section 13). The "today" column records what the
repository already provides, and is the estimate basis.

### 5.1 Tier 1 — Required for 0.1

| Property | CSS | Native mechanism | Today |
|---|---|---|---|
| `display` (`flex`, `none`) | same | `Widget.Visible`, `LinearLayout` | exists |
| `direction` (`row`, `column`) | `flex-direction` | `LayoutAxis` | exists |
| `gap` | `gap` | `LinearLayout.Spacing` | exists |
| `padding` | `padding` | `EdgeInsets`, `RectF.Deflate` | exists |
| `margin` | `margin` | — | **new** |
| `width`, `height`, `minWidth`, `maxWidth`, `minHeight`, `maxHeight` | same | `UIConstraints` | partial |
| `grow`, `shrink`, `basis` | `flex-grow`, `flex-shrink`, `flex-basis` | flex factors | grow only |
| `justify` | `justify-content` | — | **new** |
| `align`, `alignSelf` | `align-items`, `align-self` | — | **new** |
| `wrap` | `flex-wrap` | `WrapLayout` | separate widget |
| `background` (solid) | `background-color` | `Styling.Brush`, `DrawList.AddRect` | exists |
| `radius` (uniform) | `border-radius` | `cornerRadius` argument | exists |
| `border` | `border` | `DrawList.AddRectBorder` | exists |
| `opacity` | `opacity` | `DrawList.PushTransform` | exists |
| `overflow` (`visible`, `hidden`, `scroll`) | same | `DrawList.PushClip`, `ScrollView` | exists |
| `shadow` | `box-shadow` | — | **new** |
| `color`, `fontSize`, `fontFamily`, `fontWeight` | same | `Label.Color`, `FontSize`, `FontPath` | partial |
| `lineHeight`, `letterSpacing`, `textAlign` | same | — | **new** |
| `wrapText`, `ellipsis` | `white-space`, `text-overflow` | `Label.Wrap`, `Label.Ellipsis` | exists |
| `outline` | `outline` | `DrawList.AddRectBorder` | **new** |
| `cursor` | `cursor` | `Widget.Cursor`, `UICursor` | exists |
| `transition` | `transition` | `Animation/ValueTransition`, `Easing` | exists |
| states | `:hover`, `:active`, `:focus-visible` | widget state in `Widget.cs` | exists |

### 5.2 Tier 2 — 0.2

`linear-gradient` at an arbitrary angle (`DrawList.AddRectGradient` is a four-corner bilinear fill today, not an
angled gradient); `transform` with rotation and skew plus `transformOrigin` (`PushTransform` carries pivot, offset,
uniform scale, and opacity — no rotation); per-corner radii; `position` absolute, relative, and fixed (`FreeLayer`
covers part of this); CSS grid; `@keyframes`; `filter` (blur, brightness, saturate); `backdropFilter`, which exists
natively as `Styling/MaterialStyle.cs` over `Rendering/BackdropTarget.cs` and needs per-node exposure;
`mixBlendMode`; container queries; `aspectRatio`.

### 5.3 Permanently Out

Everything in section 1.1, plus: `float`, tables, `writing-mode`, `direction: rtl` (0.3 at the earliest, and only
with a bidi implementation), `content`, counters, `::before` and `::after`, `clip-path` with arbitrary paths,
`filter: url()`, and anything whose definition is "whatever the browser does".

---

## 6. The Native Backend

### 6.1 Why This Is Not a Rewrite

`FrogUI/Core/Widget.cs` documents its own contract at line 72: a retained tree, two-phase layout
(`Measure(constraints) -> DesiredSize` bottom-up, then `Arrange(rect)` top-down), paint into a `DrawList` in
painter's order, with hit testing, clipping, child-space transforms, and pointer and keyboard event entry points.
`Styling/BoxStyle.cs` already carries background, border colour, border thickness, corner radius, text colour,
font, and padding. `Animation/` already contains `ValueTransition` and `Easing`.

That is a box model, a layout protocol, a display list, an event model, and a transition system. The native
backend of LilyFrame is a mapping onto an architecture that already matches, not a new renderer.

### 6.2 Mapping

`LilyFrame.Native` walks a `LilyFrame.Model` tree and maintains a parallel FrogUI widget tree, reconciled by key and
kind (section 10). One node kind maps to one widget type per the table in section 3.1. A `Box` becomes a
`BoxWidget` whose `MeasureContent` and `ArrangeContent` delegate to `LilyFrame.Layout` rather than reimplementing
layout, which is what keeps the two backends honest.

### 6.3 Required FrogUI Work

These are additions to FrogUI, each independently useful to the Studio:

1. **`DrawList.AddRectShadow`** — there is no shadow primitive anywhere in FrogUI today (no file in the project
   mentions one). A Gaussian-approximated rounded-rect shadow, outer and inset, in the existing shader pipeline.
2. **Full flex in one widget** — `LinearLayout` implements grow factors, spacing, and padding; it has no
   `justify-content`, no cross-axis alignment other than stretch, no shrink, and no basis, and wrapping lives in a
   separate `WrapLayout`. `LilyFrame.Layout` supersedes both for LilyFrame nodes; `LinearLayout` stays for the Studio.
3. **Per-corner radii** — the `cornerRadius` argument threaded through `DrawList` is a single float.
4. **Rotation and skew in the transform stack** — `PushTransform(pivot, offset, scale, opacity)` is translation,
   uniform scale, and opacity only.
5. **Angled gradients** — `AddRectGradient` takes four corner colours.
6. **Text metrics on `Label`** — line height, letter spacing, and horizontal alignment; `Label` exposes none of
   the three.

Items 1, 2, and 6 are Tier 1 and therefore block 0.1. Items 3 to 5 are Tier 2.

### 6.4 Mobile

Desktop native works today. Mobile does not, and LilyFrame does not change that: the native layer is built on GLFW,
which has no iOS or Android backend. A mobile LilyFrame target needs a window and surface backend for those
platforms — the Vulkan work already under way in `VULKAN_BACKEND_HANDOFF.md` is the relevant path. **This is a
prerequisite in the C++ repository, tracked separately, and it is not in scope for LilyFrame 0.1.** LilyFrame 0.1
targets the web and desktop. The model and the layout engine are platform-agnostic, so mobile is a backend host
question, not a LilyFrame question.

---

## 7. The Web Backend

### 7.1 The Governing Decision

**The browser does the layout.** `LilyFrame.Dom` emits CSS that the browser computes; it does not ship the layout
engine to the client and position elements absolutely. The reasons are decisive: a JavaScript layout engine costs
page weight, defeats the accessibility tree, breaks text selection and find-in-page, and makes server-rendered
output useless.

`LilyFrame.Layout` therefore has two jobs, and rendering a web page is neither of them: it is the native
implementation, and it is the test oracle of section 13.2.

### 7.2 Output Modes

| Mode | JavaScript emitted | Use |
|---|---|---|
| `static` | none | a document with no event handlers and no state |
| `hydrate` | handlers and state only | a page that is correct before JavaScript, interactive after |
| `app` | the full emitted program | an application behind a login, where indexing is irrelevant |

`static` and `hydrate` emit the real content as HTML — which is what makes a LilyFrame page a web page rather than a
canvas. Mode is per route, declared in the manifest.

### 7.3 Emission

- **HTML** — one element per node, the tag taken from the kind, text as text nodes, `role`/`label` as ARIA.
- **CSS** — one stylesheet. Every distinct constant style becomes one class, hashed by content so identical styles
  share a class; non-constant styles become `style` attributes. States become pseudo-class rules on the same class;
  breakpoints become `@media` blocks.
- **JavaScript** — the emitted Froglet program (section 8), plus the handler table and the reconciler
  (section 10.3). No framework, no runtime dependency.

The build report lists, per route, the HTML size, the class count, the inline-style count, and the JavaScript size.
A route in `static` mode that emits any JavaScript fails the build.

---

## 8. The Froglet-to-JavaScript Backend

### 8.1 Where It Attaches

`Froglet/Backend/Js/` consumes `TypedFunction` from `Compilation/Il/TypedBytecodeLowerer.cs` — the same input
`FletIlCompiler` passes to `DynamicMethodEmitter`. It is a sibling backend, so lexing, parsing, semantics, and
lowering are untouched and all three targets share one front end and one set of diagnostics.

### 8.2 Value Mapping

Froglet and JavaScript are both dynamically typed, which makes this the easy direction.

| Froglet | JavaScript | Note |
|---|---|---|
| `Int`, `Int64` | `number` | see below |
| `Float`, `Float64` | `number` | exact |
| `Int8`..`UInt32` | `number` with masking on write | exact-width contracts preserved |
| `Bool`, `String`, `Null` | `boolean`, `string`, `null` | exact |
| `List`, `Map` | `Array`, `Map` | `Map` preserves insertion order on both sides |
| `Optional<T>`, `T?` | `undefined` for absent | `null` stays distinct from absent |
| class instance | a class instance | fields in declaration order |
| `struct` | a frozen object, copied on assignment | value semantics must be preserved explicitly |
| closure | closure | exact |
| `Result`, `Error` | tagged object `{ok, value}` / `{ok, error}` | `match` compiles to a branch |

**`Int64` is the one real divergence.** Froglet integers are 64-bit; `number` is exact only to 2^53. The emitter
must either use `BigInt` for `Int64` and `UInt64` or diagnose overflow at the boundary. The decision for 0.1:
values declared `Int`/`Int64` whose static range analysis cannot prove they stay within 2^53 are emitted as
`BigInt`; everything else uses `number`. The diagnostic `FW0101` reports each promotion so the cost is visible.

The falsiness rule of `FROGLET_SPEC.md` section 5.2 — `false`, `null`, `0`, `0.0`, `""`, `[]`, `{}` are false —
does **not** match JavaScript, where `[]` and `{}` are truthy. Every condition is therefore emitted through a
`$truthy()` helper. This is not optional and it is the single most likely source of silent divergence in the
backend.

### 8.3 Not Emittable

Native bindings exist only where their host provides them. `std` is reimplemented in JavaScript and is available
everywhere. `core` (the engine bindings of `Core/Scripting/FrogletBindings/CoreFletModule.cs`) is available on the
web only through the WebAssembly target, so a LilyFrame document that calls it is restricted to a `Canvas` node.
Calling an unavailable native symbol is a **compile-time** error per target, not a runtime failure — the module
system already carries the information needed to decide this, since every module declares its symbols.

### 8.4 Asynchrony

`async`, `await`, and `task` are reserved words and out of scope for Froglet 0.1 (`FROGLET_SPEC.md` section 17).
The web is asynchronous, so LilyFrame cannot wait for the language.

Decision: every LilyFrame asynchronous API takes a continuation and delivers a `Result`.

```flet
http.get("/api/items", fun(result) {
    match result {
        Ok(body) => setItems(parse(body))
        Err(e)   => setError(e.message)
    }
})
```

This works today in the VM, in IL, and in emitted JavaScript, where it compiles to a promise callback. When
`async`/`await` arrives in Froglet 0.2, these APIs gain an awaitable form and the callback form stays valid. No
LilyFrame API may be designed in a way that would make the awaitable form impossible — in particular, a continuation
is called exactly once and never synchronously.

---

## 9. Surface Syntax

LilyFrame needs no new syntax. The grammar of `FROGLET_SPEC.md` section 16 already provides calls, map literals with
identifier keys, list literals, and anonymous functions, which is exactly a declarative tree:

```flet
include lilyframe

fun counter(count, onIncrement) {
    return Column({style: {gap: 12, padding: 24, align: "center"}}, [
        Heading(2, "Clicks: " + count),
        Button({
            style: theme.primaryButton,
            label: "Increment",
            onClick: onIncrement
        })
    ])
}

var count = 0

on web.render() {
    return counter(count, fun() { count = count + 1; web.invalidate() })
}
```

`on web.render()` is a native event declared by the LilyFrame module, in the same shape as `on game.update(dt)` in
`Examples/Froglet/events.flet`. Two reasons not to invent syntax: the three editor integrations that already exist
(`Editors/JetBrains`, `Editors/Neovim`, and the LSP in `Tools/FrogletLanguageServer`) keep working unchanged, and a
JSX-like syntax would have to be designed, parsed, highlighted, and completed in all of them.

The full API surface is declared once in `lilyframe.fleti`. `Froglet.Generators` (`FrogletNativeSourceGenerator.cs`,
`FletBindingWriter.cs`) then produces the C# bindings, and the interface file drives LSP completion and the editor
plugins. The API is written once and is documented, completed, and bound everywhere.

---

## 10. State and Reconciliation

### 10.1 Model

`on web.render()` returns a tree. A handler mutates state and calls `web.invalidate()`. The host calls `render`
again and reconciles the new tree against the previous one. There is no observable-object system and no dependency
tracking in 0.1 — explicit invalidation is enough, and it is the same on both backends.

### 10.2 Keys

Children of `List`, and any child set that changes order, require a `key` prop that is stable and unique among its
siblings. Reordering without keys is a diagnostic (`FW0210`), not a silent re-creation: on the web it would destroy
focus, scroll position, text selection, and in-flight transitions, and on native it would destroy widget state.

### 10.3 Patching

Both backends implement the same reconciliation: same kind and same key means patch in place; otherwise replace.
`LilyFrame.Dom` patches attributes, classes, and text nodes on the live DOM. `LilyFrame.Native` patches widget
properties and children. The reconciler lives in `LilyFrame.Model` as a backend-agnostic diff producing a list of
edits, so the algorithm is shared and tested once.

---

## 11. Project Manifest

`froglet.fletproj` is extended; its loader already accepts `include`, `startup`, `feature`, and `package` lines
(`Froglet/ProjectSystem/FletProjectManifestLoader.cs`). LilyFrame adds:

```text
include std
include lilyframe

feature lilyframe.net runtime
feature lilyframe.storage runtime

web target web desktop
web route / app.flet static
web route /dashboard dashboard.flet hydrate
web out dist/

web breakpoint compact 0
web breakpoint medium 768
web breakpoint wide 1200

web font Inter 400 normal Assets/Fonts/Inter-Regular.ttf
web font Inter 700 normal Assets/Fonts/Inter-Bold.ttf
```

Fonts and breakpoints live here rather than in source because both are needed at build time — breakpoints to emit
`@media` blocks, fonts to emit `@font-face` — and because this keeps the promise of section 9 that LilyFrame adds no
syntax to Froglet.

Network and storage are declared features going through the existing `FletFeaturePermission` authorisation, so a
document cannot reach the network unless its project says it may. That mechanism exists; LilyFrame uses it rather
than inventing an allowance of its own.

---

## 12. Tooling

`Tools/LilyFrameCli` — a new tool, because the existing `Tools/FrogletCli` takes a flat argument list rather than
subcommands and that contract is not worth breaking:

```bash
lilyframe build   --target web      # emits dist/
lilyframe build   --target desktop  # a FrogUI application
lilyframe serve                     # dev server, rebuild on change
lilyframe check                     # diagnostics only
lilyframe conform                   # the parity suite of section 13
```

`lilyframe serve` reuses `Web/serve.mjs`, which already serves static files and has a dev-only file API.

---

## 13. Conformance

This is the section that makes the promise of section 1 something other than an intention. A property is not
"supported" because it was implemented. It is supported when its cases pass.

### 13.1 Fixtures

`Tests/LilyFrame.Conformance/Cases/<property>/<case>.flet` — one small document per case, with a declared tolerance.
A property with no case cannot be referenced from a style; `LilyFrame.Style` validates property names against the
case registry at build time, so an unproven property is a compile error rather than a surprise at runtime.

### 13.2 Layout Parity — the Decisive Test

For each case: run `LilyFrame.Layout` to produce every node's box, then load the emitted page in headless Chromium
and read every element's `getBoundingClientRect()`. Compare numerically, tolerance 0.5 logical pixels.

This is cheap, exact, and it catches the failures that matter. The CDP harnesses in
`Web/FrogStudioWeb/run_*_proof.mjs` already drive headless Chromium over the DevTools protocol with no npm
dependency; this reuses that approach.

### 13.3 Pixel Parity

For each case: capture the native render offscreen, screenshot the page in Chromium, compare with a per-case
tolerance. `Tools/RenderGolden` already provides the native golden-image discipline.

Pixel parity is **bounded by construction**: a browser and FrogUI do not rasterise glyphs identically, do not
antialias curves identically, and do not implement shadow blur identically. Text cases therefore compare layout
boxes and ink coverage per line, not pixels. Shadow and gradient cases carry a declared tolerance. Pretending
otherwise would make the suite either useless or permanently red, and either outcome ends with the suite being
ignored.

### 13.4 Gate

`lilyframe conform` is required to pass before a property moves from Tier 2 to Tier 1, and in CI on every change to
`LilyFrame.Layout`, `LilyFrame.Style`, or the FrogUI paint path. `dotnet run --project Tools/RenderGolden -- --check`
stays the engine's own net, unchanged.

---

## 14. MVP Acceptance Criteria

LilyFrame 0.1 is functional when it can:

1. compile a `.flet` document and report diagnostics for an unknown node kind, an unknown style property, an
   undeclared font weight, an `Image` with no `alt`, and an unkeyed reordered list;
2. render `Box`, `Row`, `Column`, `Text`, `Heading`, `Paragraph`, `Button`, and `Image` on both backends;
3. implement every Tier 1 property of section 5.1 on both backends;
4. pass layout parity (section 13.2) on every Tier 1 case at 0.5 px tolerance;
5. emit a `static` route that is a complete HTML document with no JavaScript, whose text is present in the source;
6. emit a `hydrate` route whose first paint is correct before JavaScript runs, and whose buttons work after;
7. run the same document as a desktop FrogUI window with no source change;
8. emit JavaScript from the typed IR for functions, closures, classes, structs with value semantics, `List`,
   `Map`, `Result`, `match`, and `defer`, with Froglet's falsiness rule preserved;
9. diagnose at compile time a call to a native symbol unavailable on the selected target;
10. reconcile a state change by patching, preserving focus, scroll position, and text selection on the web;
11. run a transition on `background` and `opacity` with matching duration and easing on both backends;
12. respond to the three declared breakpoints, with the web respecting them before hydration;
13. perform an HTTP GET through a declared `lilyframe.net` feature and refuse it when undeclared;
14. embed a `Canvas` node running the existing WebGL2 engine inside document layout;
15. report per route the HTML size, the class count, the inline-style count, and the JavaScript size;
16. build, serve, and conform through `Tools/LilyFrameCli`.

---

## 15. Out of Scope for LilyFrame 0.1

- every Tier 2 property of section 5.2;
- mobile targets, which wait on the native window backend of section 6.4;
- routing beyond a static route table, and any form of data loading convention;
- server-side rendering at request time; `static` and `hydrate` are build-time emission;
- a component library — LilyFrame 0.1 ships node kinds, not a design system;
- hot reload of a running document in a shipped app; development has FrogLight's `--watch` since 2026-12-12
  (docs/froglight.md, "Hot reload");
- `async`/`await` surface syntax, per section 8.4;
- unit literals, per section 4.3;
- the platform accessibility bridge on native, which section 3.2 must not preclude.

---

## 16. Open Questions for 0.2

1. **Grid.** CSS grid is a large algorithm. Is a subset (explicit tracks, no auto-placement, no subgrid) enough,
   and does it pass layout parity?
2. **Container queries** instead of declared breakpoints — they are better, but they are not server-renderable.
   Can both coexist without two mental models?
3. **The `Int64` boundary.** Is the `BigInt` promotion of section 8.2 acceptable, or should `Int` on the web target
   simply be specified as 53-bit with an explicit `Int64` opt-in?
4. **Scroll.** Native scrolling is `ScrollView`'s own offset; browser scrolling is the browser's. Momentum,
   overscroll, and scroll anchoring will not match. How much is specified and how much is conceded?
5. **Native accessibility.** Which platform API first, and does the node model already carry what it needs?
6. **Text.** Is a shared line-breaking implementation worth it, or is per-line ink comparison (section 13.3) the
   permanent answer?
7. **Froglet-in-JavaScript size.** What does the emitted `std` plus reconciler cost, gzipped, and what is the
   budget that fails a build?
