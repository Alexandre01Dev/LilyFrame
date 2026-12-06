# What typed MOSS cannot yet express: the Scalpel inspector's style sheet

This is a gap report, not a design. It reads one real, hand-written style sheet,
`native/unbound-electron/tools/scalpel-window/v3/scalpel.css` (763 lines), and lists exactly what typed MOSS, **after
the variants, layers and platform blocks of step J3**, still cannot say. The counts were taken before the theme blocks
(`@dark`, `@light`) that this report led to; the section on themes says what those change.

## Status after the selector forms (2026-12-03)

The gaps this report lists were then closed in the language, generically (see [moss.md](moss.md#conditions-beyond-the-four-states)).
The sheet itself has grown since the counts below were taken; recounted on its current text (837 lines,
**564 rules, 1 843 declarations**, 43 custom properties) with the same script:

| What the sheet does | Rules today | MOSS form now | Same meaning? |
|---|---|---|---|
| One class, optionally a state | 126 | a style | yes |
| One element with modifier classes (`.a.b`) | 46 | `variant`, `when` | yes |
| An ancestor's modifier class decides (`.pane.focused .shade`, `body.slim …`, `.zone.compact …`) | 127 | `when in pane(focused) { … }` | yes |
| An ancestor's state or attribute decides (`tr:hover td`, `[data-theme="auto"] .disc`) | 4 + 2 | `when in row:hover`, `when in button[data-theme=auto]` (or a variant of the ancestor) | yes, once the ancestor has a style |
| The root's theme decides, and the 43 custom properties | 13 rules, 377 declarations in 265 rules read a variable | `tokens @dark { … }`: a declaration that reads a themed token says a value per theme; `@dark` / `@light` blocks for the rest | yes; the CSS is larger (each themed declaration is emitted per theme) |
| `prefers-color-scheme`, `prefers-reduced-motion` | 4 + 2 | part of the themes; `@reduced-motion { … }` | yes |
| A value a script sets (`--tint`, 4 declarations) | 3 | `var(tint)` | yes |
| `:not(.modifier)` | 8 | `when not modifier` | yes |
| `:first-child`, `:last-child` | 3 + 2 | `:first-child { … }`, `:last-child { … }` | yes |
| `x + x` (every one but the first) | 6 | `:not-first { … }` | yes where the siblings are all alike, which is the case of the six; "preceded by an element of the same style among others" has no form |
| The real `:focus` | 7 | `:focused { … }` | yes |
| Attribute on the element (`[hidden]`, `[readonly]`, `[disabled]`, `[aria-expanded]`, `[data-value]`) | 9 | `[hidden] { … }` | yes |
| `::after`, `::placeholder`, the scrollbar's parts | 12 | `::after { … }`, `::scrollbar-thumb { :hover { … } }` | yes |
| Type selectors without a class, `*`, the page's scrollbar (`body`, `button`, `table`, `th`, `td`, …) | 13 + 8 + 6 | a `page { … }` section | yes |
| `body.dragging *` and the like | 5 of the 8 `*` rules | `page { * { when in app(dragging) { … } } }` | yes |
| The 42 missing properties, the 56 rejected values | 230 rules, 56 declarations | registry properties and values; run-time values (`calc()`, `env()`, `var()`, `inherit`) | yes: every one of the sheet's declarations compiles (`MossPropertyScalpelSheetTests`) |
| `@keyframes` | 3 | as before | yes |

What typed MOSS still does not say, by design or for now:

- **Scoping by a selector** (`.pane .tintbar`, `.legend b`: 133 rules that only scope, 57 more that reach an element
  by its tag under a class). MOSS has no selectors: each such element takes a style of its own
  (`pane-tintbar`), and the scoping is the component's. Same meaning for the element; the markup names it.
- **The direct-child relation** (`>`, 18 rules). `when in` is "some ancestor". For 15 of the 18 the difference
  cannot be observed (the classes do not nest in themselves). The three that mean "every direct child, whatever it
  is" (`body.slim .top > *`, `.keys .hint > *`, `.keys .hint > :last-child`) need the children to carry a style.
- **Selector lists** (46 rules): the block is written once per style, or shared with `extends`.
- **An ancestor that is only a tag** (`tbody tr:hover td`): an `in` term names a style, so the row takes one.
- **A keyframe name inside a run-time value** (`animation: var(x)`): refused, because keyframes are renamed.
- **A themed token inside a breakpoint or platform block**: refused (`LF1142`), written in a theme block instead.
  The sheet has no such case.
- **Exported `--lf-*` custom properties do not follow the theme**: the classes do, an outside sheet reading the
  variable does not.

The equivalence is checked in a browser, not only read: `tests/LilyFrame.Tests/Fixtures/moss-forms` holds a
hand-written sheet with each of these forms taken from the Scalpel sheet (`forms.hand.css`), its typed replacement
(`forms.moss`) and one page; `tests/browser/moss-forms.mjs` loads the page with each sheet in a headless Chromium
and compares every computed property of every element and pseudo-element, under each theme, each system colour
scheme, reduced motion, with the pointer over the marked elements and the focus in the marked fields.

The rest of this document is the report as first written, before those forms: it remains the reference for *why*
each form exists.

## How it was measured

- The sheet was parsed into rules by a script (comments removed, `@media` and `@keyframes` opened). Every count below
  is a count of **style rules** (a selector list and its block) unless it says declarations. A rule is counted in
  every row it concerns, so rows do not add up to the total.
- Each selector was split into compounds and combinators and classified mechanically; the example of each row is the
  first rule of the sheet that falls in it.
- Each declaration whose property has a registry equivalent was **compiled** by the real MOSS compiler, as
  `style t { <moss property>: <value> }`, with every `var(--x)` replaced by the light theme's value so that the
  value grammar is what is tested, not the variable. The rejected ones are in [Values](#values-the-registrys-properties-reject).
- "Expressible" means: one MOSS `style` (with variants) can carry the rule's declarations with the same meaning for
  the element that takes the style. It does not mean the page's markup can stay as it is: MOSS has no selectors, so
  every element that a rule reaches through a selector needs its own style name.

## The sheet in numbers

| | |
|---|---|
| Style rules | 494 (6 of them inside `@media`) |
| Declarations | 1 609 (127 of them custom property definitions) |
| `@keyframes` | 3 |
| `@media` blocks | 5: `prefers-color-scheme: dark` ×4, `prefers-reduced-motion: reduce` ×1 |
| Distinct CSS properties used | 79 (plus 43 distinct custom properties) |

Of the 494 rules:

| | Rules |
|---|---|
| Selector expressible as one style (`.a`, `.a:state`) | 96 |
| Selector expressible as one style **with variants** (`.a.b`), new with J3 | 38 |
| Selector not expressible as written (combinators, type selectors, pseudo-elements, attributes, the root's theme …) | 360 |
| Every declaration expressible (registry property, accepted value, `var()` replaced by one theme's value) | 222 |
| At least one property missing from the registry | 230 |
| **Selector and every declaration expressible**, for one theme | **57** (17 of them need variants) |
| … and no `var()` at all, so nothing is lost with the theme | 20 |

So typed MOSS can today carry **57 rules of 494 (12 %)** of this sheet unchanged in meaning, for one theme, and 20
(4 %) with both themes. The three causes, by weight: selectors that reach an element from another one (305 rules
with a combinator), run-time themes through custom properties (224 rules), and missing per-side and positioning
properties (230 rules).

## Selectors

MOSS has one form: a named style, with states (`:hover`, `:focus`, `:active`, `:disabled`), breakpoints, platforms
and, now, variants. Against that:

| Feature | Rules | Example | Status |
|---|---|---|---|
| One class, optionally one of the four states (`.a`, `.a:hover`) | 96 | `.glow { … }` | Expressible as a style. |
| One element with modifier classes (`.a.b`, `.a.b:hover`) | 38 | `.glow.on { opacity: 0.2 }` | **Expressible since J3**: `variant on { … }` on `glow`; two modifiers (`.zone.lifted.lifting`) are a `when`. |
| Descendant or child selector whose ancestors are plain (`.a .b`, `.a > .b`), nothing else | 115 | `.pane .tintbar { … }` | Not a selector MOSS has. Expressible only by giving the inner element a style of its own (`pane-tintbar`); the scoping itself is lost. |
| … of which reach an element by its **type**, not a class (`.legend b`, `header button`) | 56 more | `.pane-head .big small { … }` | Same, and every such element must first receive a class: MOSS has no type selectors. |
| An ancestor's **modifier class** decides (`.pane.focused .shade`, `body.slim …`, `.zone.compact …`) | 114 | `.pane.focused .tintbar { opacity: 1 }` | **Gap.** A style cannot read a variant of an ancestor's style. Today the only way is to give the descendant the same variant and pass it down by hand. 36 rules hang on a class of `body` (`slim` 16, `multi` 13, `dragging` 2, `thin` 2, four others), 52 on a size class of `.zone` (`compact` 26, `narrow` 16, `tiny` 9, `short` 1): these are container/page states, not element states. |
| An ancestor's **state** decides (`tr:hover td`) | 4 | `tbody tr:hover td { background: var(--panel-2) }` | **Gap.** Cannot be passed down: the state is the browser's. Needs a "when an ancestor style is hovered" form. |
| An ancestor's **attribute** decides (`[data-theme="auto"] .disc`) | 2 | `.seg.theme [data-theme="auto"] .disc { … }` | Gap; with a variant on the ancestor it becomes the row above. |
| The **theme on the root** decides (`:root[data-theme="dark"] .x`, and the custom properties' own rules) | 13 | `:root[data-theme="dark"] .badge { color: #10131a }` | **Gap.** See [Themes](#themes-and-custom-properties). |
| Child combinator `>` (all 18 also in a row above) | 18 | `header > .top, header > .tools { … }` | No selector; 3 of them need "direct child, any element" (`.top > *`, `.keys .hint > *`, `> :last-child`). |
| Adjacent sibling `+` | 6 | `.splits button + button { border-left: … }` | **Gap.** "Every item but the first" has no MOSS form (no `:first-child` either). |
| Type selector as the subject, without any ancestor (`body`, `button`, `table`, `th`, `td`, `header`, `main`, `footer`) | 13 | `button { font: inherit; color: inherit }` | Page-level defaults: outside typed MOSS (`PageBaseStylesheet` owns them); a class per element otherwise. 98 rules in all have a type selector as their subject. |
| Universal selector `*` | 8 | `* { box-sizing: border-box }` | Gap (page-level reset, and "everything under a dragging body": `body.dragging * { user-select: none }`). |
| Id selector | 9 | `#tiling { … }` | Expressible as a style; `#drop.on` is a variant. |
| Attribute on the subject: `[disabled]` 3, `[readonly]` 2, `[data-value]` 2, `[hidden]` 1, `[aria-expanded]` 1 | 9 | `.langmenu[hidden] { display: none }` | `[disabled]` is close to the `:disabled` state. The others are **gaps** unless the logic turns the attribute into a variant (`variant expanded`); `[hidden]` and `[readonly]` are DOM state the page sets without the style's function knowing. |
| `:not(…)` | 12 | `.srow .seg button:hover:not(.on) { … }` | **Gap** as such. `:not(.modifier)` on the subject (8 rules) is "when this variant is off": MOSS has no negative term in `when`. 4 are the theme's `:root:not([data-theme])`. |
| `:first-child` / `:last-child` | 3 | `.spark i:last-child { opacity: 1 }` | **Gap**: no structural state. |
| `:focus` (the real one) | 7 | `.pidrow input:focus { border-color: var(--accent) }` | **Different meaning**: MOSS `:focus` emits `:focus-visible`. Five of the seven are text fields, where the two agree in browsers; `.log:focus` and `.langmenu button:focus` would stop matching a mouse focus. |
| `::after` | 5 | `.gutter::after { content: ""; position: absolute; … }` | **Gap**: no pseudo-elements, no `content`. |
| `::placeholder` | 1 | `.stext::placeholder { color: var(--faint) }` | Gap. |
| `::-webkit-scrollbar` and its parts | 6 | `::-webkit-scrollbar-thumb { background: var(--sb-thumb); … }` | Gap: global, unclassed pseudo-elements, two with a state. |
| Selector lists (`a, b { … }`) | 40 | `.tree-head, .row { … }` | No such form; `extends` or a repeated block. Not a gap in meaning. |

Read as a whole: **305 of the 494 rules use a combinator**, which typed MOSS does not have by design (rule D2). 171 of
those only scope (the first two combinator rows) and become styles once every element is named; the rest make an
element depend on **something that is not itself**: an ancestor's variant (114), the page's theme (13), an
ancestor's state (4), a sibling (6), its position among its siblings (3).

## At-rules

| At-rule | Rules | Example | Status |
|---|---|---|---|
| `@media (prefers-color-scheme: dark)` | 4 | `:root:not([data-theme]) { --bg: #14161b; … }` | **Gap**: MOSS conditions are widths and platforms only. |
| `@media (prefers-reduced-motion: reduce)` | 2 | `.zone.entering, .zone.leaving { animation: none }` | **Gap**. |
| `@keyframes` | 3 | `@keyframes pulse { 50% { opacity: 0.25 } }` | Expressible: selectors and the two properties (`opacity`, `transform: scale()`) are accepted. `animation` is a Tier 2 (web-only) property. |
| Width media queries | 0 | | The sheet has none: it adapts by classes the script sets on `body` and on each `.zone` (`slim`, `thin`, `compact`, `narrow`, `tiny`, `short`), which is a per-container size, not a viewport width. MOSS breakpoints are viewport widths only. |

## Themes and custom properties

This is the largest single gap, by declarations.

- The sheet declares **43 custom properties** on `:root` (127 declarations in 12 rules): the light values once, the
  dark values twice (`:root[data-theme="dark"]`, and `:root:not([data-theme])` under `prefers-color-scheme: dark`).
- **321 declarations in 224 rules** read them with `var(--x)`: `color` 141, `background` 81, `border` 26,
  `border-color` 19, `font` 17, `border-bottom` 12, `box-shadow` 8, `border-left` 7, `border-top` 7,
  `font-family` 3.
- A MOSS token is a build-time value. `tokens { color.text: #1b2130 }` gives the atoms `color:#1b2130`; the
  `--lf-color-text` custom property the sheet exports is not what its own classes read. So a MOSS sheet has **one
  theme**: the 224 rules are expressible in the light theme or in the dark one, not in both, and not switched at run
  time.
- What is missing is a token whose value depends on a condition of the root (a chosen theme, the system's colour
  scheme), with classes that follow it. Neither `@web`-like platform blocks nor variants do it: a platform block
  holds declarations, not token values, and a variant belongs to one element (the theme would have to be passed to
  every style, and each of the 224 rules written twice).
- One custom property, `--tint` (4 declarations: `.pane.focused`, `.pane-head .side` ×2, `.pane.focused .row.sel`),
  is **not defined in the sheet**: the script sets it per element (a tree's own colour). MOSS has no value that
  comes from the element at run time; a choice variant would need one option per possible colour.
- Five more rules restyle single elements for the dark theme without a variable
  (`:root[data-theme="dark"] .badge`, `.glow.on`, `.pane.focused .shade`, `.langmenu`, and `color-scheme` itself).

**Since this report was first read**, theme blocks were added to the language (`@dark { … }` and `@light { … }`,
[moss.md, Themes](moss.md#themes)), selected by `data-theme` on the root or, without it, by
`prefers-color-scheme`, exactly the two conditions this sheet uses. They close the selector half of the gap: the
five rules that restyle one element for the dark theme are expressible, and a themed declaration can be written
(`color: #1b2130` with `@dark { color: #e6e9ef }`). They do **not** make a token theme-dependent: each of the 321
declarations that reads a themed variable has to be restated in a `@dark` block of its style, where the CSS states
each of the 43 values once per theme. `--tint` (a value set at run time) and `prefers-reduced-motion` stay open.

## Properties missing from the registry

The sheet uses 79 distinct CSS properties (custom properties aside). 37 have a registry property; **42 do not**, in 333 declarations; 230 of the 494 rules use at least one of them.

| CSS property | Declarations | Rules | First use | Note |
|---|---|---|---|---|
| `flex` | 72 | 72 | `header { flex: none }` | Shorthand. Its three longhands exist (`grow`, `shrink`, `basis`): `flex: none` is `grow: 0; shrink: 0; basis: auto`, `flex: 1` is `grow: 1; shrink: 1; basis: 0`. Missing as a shorthand only. |
| `white-space` | 30 | 30 | `.pane-head .big { white-space: nowrap }` | Only through `ellipsis: true` (which also sets `overflow` and `text-overflow`). `nowrap` alone has no form. |
| `border-color` | 20 | 20 | `.pane.focused { border-color: var(--tint) }` | No longhand of `border`: a variant that changes only the colour must restate width and style. |
| `font` | 20 | 20 | `body { font: 13px/1.4 -apple-system, BlinkMacSystemFont, "Segoe UI", system-ui, sans-serif }` | Shorthand; its longhands exist, except that 17 of the 20 read `var(--mono)`. |
| `margin-left` | 19 | 19 | `.pane-head .big small { margin-left: 3px }` | No per-side margin: only the `margin` shorthand, which sets the four sides. |
| `margin-right` | 15 | 15 | `.crumbs .back { margin-right: -6px }` | Same. |
| `border-bottom` | 13 | 13 | `header { border-bottom: 1px solid var(--line) }` | No per-side border: `border` sets the four sides. |
| `margin-top` | 13 | 13 | `.pane-head .what { margin-top: 2px }` | Same. |
| `text-overflow` | 13 | 13 | `.pane-head .name { text-overflow: ellipsis }` | Only through `ellipsis: true`. |
| `z-index` | 11 | 11 | `header { z-index: 10 }` | Missing; `position` exists (Tier 2) without it. |
| `border-left` | 8 | 8 | `.splits button + button { border-left: 1px solid var(--line) }` | Same. |
| `top` | 8 | 8 | `.glow { top: 0 }` | Missing: `position: absolute` exists (Tier 2) but no offset can be given. |
| `border-top` | 7 | 7 | `.langmenu .foot { border-top: 1px solid var(--line-2) }` | Same. |
| `right` | 7 | 7 | `.glow { right: 0 }` | Same. |
| `padding-top` | 6 | 6 | `.tile .spark { padding-top: 4px }` | No per-side padding. |
| `left` | 5 | 5 | `.glow { left: 0 }` | Same. |
| `margin-bottom` | 5 | 5 | `.card { margin-bottom: 12px }` | Same. |
| `pointer-events` | 5 | 5 | `.glow { pointer-events: none }` | Missing. |
| `-webkit-app-region` | 4 | 4 | `header { -webkit-app-region: drag }` | Prefixed twin of `app-region`. |
| `app-region` | 4 | 4 | `header { app-region: drag }` | Missing (window dragging; Electron and FrogLight). |
| `bottom` | 4 | 4 | `.glow { bottom: 0 }` | Same. |
| `font-style` | 4 | 4 | `.legend i { font-style: normal }` | Missing. |
| `padding-left` | 4 | 4 | `.trendcol { padding-left: 18px }` | Same. |
| `text-transform` | 4 | 4 | `.tag.exp { text-transform: uppercase }` | Missing. |
| `background-clip` | 3 | 3 | `::-webkit-scrollbar-thumb { background-clip: padding-box }` | Missing. |
| `box-sizing` | 3 | 3 | `* { box-sizing: border-box }` | Missing; the page base stylesheet fixes `content-box`, this sheet wants `border-box` everywhere. |
| `user-select` | 3 | 3 | `.log { user-select: none }` | Missing. |
| `vertical-align` | 3 | 3 | `.dot { vertical-align: 1px }` | Missing (inline layout). |
| `border-bottom-width` | 2 | 2 | `.langmenu .foot kbd { border-bottom-width: 2px }` | Same, one longhand further. |
| `color-scheme` | 2 | 2 | `:root { color-scheme: light }` | Missing (root only). |
| `content` | 2 | 2 | `.srow.changed .slabel::after { content: "" }` | Missing, with the pseudo-elements it serves. |
| `padding-bottom` | 2 | 2 | `.srow.text { padding-bottom: 7px }` | Same. |
| `padding-right` | 2 | 2 | `.log .ln .tx { padding-right: 10px }` | Same. |
| `word-break` | 2 | 2 | `.log .ln .tx { word-break: break-all }` | Missing. |
| `-webkit-user-select` | 1 | 1 | `.log { -webkit-user-select: none }` | Prefixed twin. |
| `border-collapse` | 1 | 1 | `table { border-collapse: collapse }` | Missing (tables). |
| `border-style` | 1 | 1 | `.stext[readonly] { border-style: dashed }` | No longhand of `border`. |
| `font-variant-numeric` | 1 | 1 | `.tile .tv { font-variant-numeric: tabular-nums }` | Missing. |
| `overflow-wrap` | 1 | 1 | `.passes code { overflow-wrap: anywhere }` | Missing. |
| `overflow-x` | 1 | 1 | `.zone.compact .card .body { overflow-x: auto }` | No per-axis overflow. |
| `row-gap` | 1 | 1 | `.zone.compact .card > .title { row-gap: 2px }` | `gap` takes both; no longhand. |
| `transform-origin` | 1 | 1 | `.zone.landing-from, .zone.landing { transform-origin: 0 0 }` | Missing; `transform` exists (Tier 2). |

By family:

- **Per-side and longhand forms of `margin`, `padding`, `border` (the registry has the four-side shorthands only)**: 16 properties, 119 declarations, 107 rules.
- **Shorthands whose longhands exist**: 2 properties, 92 declarations, 90 rules.
- **Text**: 8 properties, 58 declarations, 47 rules.
- **Positioning**: 6 properties, 36 declarations, 19 rules.
- **Interaction and window**: 5 properties, 17 declarations, 12 rules.
- **Other**: 5 properties, 11 declarations, 11 rules.

## Values the registry's properties reject

1 149 declarations use one of the 37 registry properties the sheet needs. Compiled one by one (with `var()`
replaced by the light theme's value), **56 are rejected**, in these forms:

| Property | Rejected / used | Values rejected (count) | Example | Note |
|---|---|---|---|---|
| `border` | 11 / 36 | `0` (8); a named colour: `2px solid transparent`, `1.5px solid currentColor` (2); `1px solid var(--tint)` (1) | `.crumbs .back { border: 0 }` | "No border" must be written `none`; named colours are refused in a border (`LF1102`, "not supported for borders yet") though `color` and `background` take them. |
| `background` | 10 / 98 | `none` (9); `linear-gradient(90deg, currentColor 50%, transparent 50%)` (1) | `.crumbs .crumb.last:hover { background: none }` | No way to remove a background (`transparent` is accepted and is what 9 rules would use); named colours refused as gradient stops. |
| `display` | 10 / 101 | `inline-block` (4), `grid` (4), `inline-flex` (2) | `.dot { display: inline-block }` | The registry has `flex`, `block`, `none`. `grid` is refused although `grid-template-columns` (`grid`) is a registry property. |
| `transition` | 9 / 13 | `none` (6); lists that animate `left`, `top`, `width`, `height` (3) | `.glow.instant { transition: none }` | No `none`; `left` and `top` are not transition targets (they are not properties). |
| `font-weight` | 5 / 47 | `650` (4), `550` (1) | `.pane-head .big { font-weight: 650 }` | Only multiples of 100 (variable-font weights are refused). |
| `cursor` | 4 / 26 | `col-resize` (2), `row-resize` (2) | `.gutter.split-row { cursor: col-resize }` | Keyword list has `ew-resize`, `ns-resize` only. |
| `color` | 2 / 150 | `inherit` (1), `var(--tint)` (1) | `button { color: inherit }` | No `inherit` keyword on any property. |
| `box-shadow` | 1 / 12 | `inset 3px 0 0 var(--tint)` | `.pane.focused .row.sel { … }` | Only because of the run-time `--tint`. |
| `padding` | 1 / 91 | `0 calc(100vw - env(titlebar-area-x, 0px) - env(titlebar-area-width, 100vw)) 0 calc(env(titlebar-area-x, 6px) - 6px)` | `.top { … }` | **No `env()`**, and no `calc()` that mixes units (`100vw - 6px`): MOSS arithmetic is build-time and same-unit. |
| `min-height` | 1 / 12 | `calc(3 * 12px * 1.35 + 2px)` | `.tile .tds { … }` | Expressible without `calc`: MOSS evaluates `3 * 12px * 1.35 + 2px` itself. |
| `width` | 1 / 65 | `max-content` | `.zone.compact .card .body > table { width: max-content }` | No intrinsic size keywords. |
| `animation` | 1 / 4 | `none` | `.zone.entering, .zone.leaving { animation: none }` | No `none` (it is the reduced-motion override). |

Accepted, and worth knowing: `border-radius: 50%` and `999px`, `grid-template-columns: max-content 1fr` and
`repeat(auto-fill, minmax(236px, 1fr))`, `linear-gradient(135deg, …)` with colour stops, `rgba()`, negative margins,
`cubic-bezier()` easings, `currentColor` as a `background`, and all three `@keyframes`.

Outside the registry's properties, two more value forms have no MOSS equivalent: `top: calc(100% + 6px)` (mixed
units, on a missing property) and `font: inherit` / `color: inherit` on `button`.

## What J3 changed for this sheet

- 38 rules of the form `.a.b` are now one style with variants instead of having no MOSS form at all, and the two-class
  forms (`.zone.lifted.lifting`, `.stext.bad:focus`) have `when`.
- The precedence those rules rely on in CSS (`.pill.live` after `.pill`, same specificity, source order) is what the
  layers guarantee without depending on source order.
- No platform rule is needed by this sheet (it has no platform selector; the title bar's geometry comes from
  `env(titlebar-area-*)`).

## Not counted as gaps

- `!important`: the sheet has none.
- Vendor prefixes: `-webkit-app-region`, `-webkit-user-select` are listed with their unprefixed property.
- Comments and the order of rules: typed MOSS does not depend on it.
