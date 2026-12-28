# What we take of CSS, beside Chrome, Safari and Firefox

Made by [`css-control/support.py`](css-control/support.py) on 2026-12-28; to be made again, never edited by hand. Every CSS entry of MDN's table of browsers is in it: 4476.

- **here**: what our engine answers when asked, entry by entry, on Windows. `yes`: it takes it, and claims to do something with it. `read, no effect`: a page gets back what it wrote, nothing is done with it. `no`: refused. `not tested`: no question could be asked by a program, or Edge, asked the same, answered otherwise than MDN says of it.
- **Chrome, Safari, Firefox**: the version each has it since, from MDN's [browser-compat-data](https://github.com/mdn/browser-compat-data) 8.1.14 (2026-12-17), for which the current versions are Chrome 159, Safari 27.3 and Firefox 162. They were not measured here. `–`: does not have it. `flag`: only when switched on. `(part)`: in part. A name in brackets: under that prefix or name alone.
- **†**: deprecated, or in no standard.

`yes` does not say that every pixel is the same as in Edge. That is what the [control page](css-control.md) checks, value by value.

## In short

Of the entries our engine was asked, those each browser has without a prefix or a flag:

| | asked | here | Chrome | Safari | Firefox | here, read with no effect | not tested |
|---|---:|---:|---:|---:|---:|---:|---:|
| Properties | 675 | 565 (84%) | 609 (90%) | 533 (79%) | 471 (70%) | 45 | 0 |
| Values of properties | 2714 | 2315 (85%) | 2513 (93%) | 2337 (86%) | 2159 (80%) | 216 | 316 |
| Selectors | 176 | 133 (76%) | 154 (88%) | 132 (75%) | 118 (67%) | 12 | 48 |
| Rules, descriptors, media features | 153 | 152 (99%) | 136 (89%) | 114 (75%) | 113 (74%) | 0 | 34 |
| Functions, units, types | 294 | 276 (94%) | 283 (96%) | 278 (95%) | 260 (88%) | 1 | 66 |
| **All** | 4012 | 3441 (86%) | 3695 (92%) | 3394 (85%) | 3121 (78%) | 274 | 464 |
| All, but † left out | 3798 | 3296 (87%) | 3555 (94%) | 3237 (85%) | 3052 (80%) | 244 | 366 |

## Here, and in neither Safari nor Firefox

Our engine and Chrome have these (a property stands for its values too): 258 entries.

- **Rules, descriptors, media features** (21): `@media` `device-posture`, `@media` `display-mode`: `window-controls-overlay`, `@media` `horizontal-viewport-segments`, `@media` `prefers-reduced-transparency`, `@media` `vertical-viewport-segments`, `@page` `bottom-center`, `@page` `bottom-left`, `@page` `bottom-left-corner`, `@page` `bottom-right`, `@page` `bottom-right-corner`, `@page` `left-bottom`, `@page` `left-middle`, `@page` `left-top`, `@page` `right-bottom`, `@page` `right-middle`, `@page` `right-top`, `@page` `top-center`, `@page` `top-left`, `@page` `top-left-corner`, `@page` `top-right`, `@page` `top-right-corner`
- **Values of properties** (28): `align-content`: `flow-end`, `align-content`: `flow-start`, `align-items`: `flow-end`, `align-items`: `flow-start`, `align-self`: `flow-end`, `align-self`: `flow-start`, `break-after`: `avoid`, `break-before`: `avoid`, `column-rule-color`: multiple colors, `column-rule-color`: `repeat`, `columns`: `column-height`, `display`: `math`, `flex-flow`: `balance`, `flex-wrap`: `balance`, `forced-color-adjust`: `preserve-parent-color`, `justify-content`: `flow-end`, `justify-content`: `flow-start`, `justify-items`: `flow-end`, `justify-items`: `flow-start`, `justify-self`: `flow-end`, `justify-self`: `flow-start`, `place-content`: `flow-end`, `place-content`: `flow-start`, `place-items`: `flow-end`, `place-items`: `flow-start`, `place-self`: `flow-end`, `place-self`: `flow-start`, `word-break`: `auto-phrase`
- **Properties** (51): `border-shape`, `column-height`, `column-rule-break`, `column-rule-inset`, `column-rule-inset-cap`, `column-rule-inset-cap-end`, `column-rule-inset-cap-start`, `column-rule-inset-end`, `column-rule-inset-junction`, `column-rule-inset-junction-end`, `column-rule-inset-junction-start`, `column-rule-inset-start`, `column-rule-visibility-items`, `column-wrap`, `flex-line-count`, `initial-letter`, `interpolate-size`, `overlay`, `row-rule`, `row-rule-break`, `row-rule-color`, `row-rule-inset`, `row-rule-inset-cap`, `row-rule-inset-cap-end`, `row-rule-inset-cap-start`, `row-rule-inset-end`, `row-rule-inset-junction`, `row-rule-inset-junction-end`, `row-rule-inset-junction-start`, `row-rule-inset-start`, `row-rule-style`, `row-rule-visibility-items`, `row-rule-width`, `rule`, `rule-break`, `rule-color`, `rule-inset`, `rule-inset-cap`, `rule-inset-end`, `rule-inset-junction`, `rule-inset-start`, `rule-overlap`, `rule-style`, `rule-visibility-items`, `rule-width`, `scroll-marker-group`, `speak`, `text-fit`, `text-size-adjust`, `text-spacing-trim`, `view-transition-group`
- **Selectors** (5): `::column`, `::scroll-button(*)`, `::scroll-marker`, `::scroll-marker-group`, `::view-transition-group-children(*)`
- **Functions, units, types** (9): `basic-shape` `polygon`, `round`, `calc-size`, `env` `keyboard-inset-bottom`, `env` `keyboard-inset-height`, `env` `keyboard-inset-left`, `env` `keyboard-inset-right`, `env` `keyboard-inset-top`, `env` `keyboard-inset-width`, `url` `integrity`

## In all three, and not here

What sites may count on, and that we refuse or do nothing with: 148 entries.

- **Values of properties** (130): `align-content`: first baseline, `container`: `scroll-state`, `font-variant-alternates`: `annotation`, `font-variant-alternates`: `ornaments`, `font-variant-alternates`: `stylistic`, `font-variant-alternates`: `swash`, `inset-block`: `anchor`, `inset-block`: `anchor-size`, `inset-inline`: `anchor`, `inset-inline`: `anchor-size`, `margin-block`: `anchor-size`, `margin-inline`: `anchor-size`, `paint-order`: `markers`, `pointer-events`: `painted`, `pointer-events`: `visibleFill`, `pointer-events`: `visiblePainted`, `pointer-events`: `visibleStroke`, `position-try`: `block-end`, `position-try`: `block-start`, `position-try`: `bottom`, `position-try`: `center`, `position-try`: `end`, `position-try`: `flip-x`, `position-try`: `flip-y`, `position-try`: `inline-end`, `position-try`: `inline-start`, `position-try`: `left`, `position-try`: `right`, `position-try`: `self-block-end`, `position-try`: `self-block-start`, `position-try`: `self-end`, `position-try`: `self-inline-end`, `position-try`: `self-inline-start`, `position-try`: `self-start`, `position-try`: `self-x-end`, `position-try`: `self-x-start`, `position-try`: `self-y-end`, `position-try`: `self-y-start`, `position-try`: `span-all`, `position-try`: `span-block-end`, `position-try`: `span-block-start`, `position-try`: `span-bottom`, `position-try`: `span-end`, `position-try`: `span-inline-end`, `position-try`: `span-inline-start`, `position-try`: `span-left`, `position-try`: `span-right`, `position-try`: `span-self-block-end`, `position-try`: `span-self-block-start`, `position-try`: `span-self-end`, `position-try`: `span-self-inline-end`, `position-try`: `span-self-inline-start`, `position-try`: `span-self-start`, `position-try`: `span-self-x-end`, `position-try`: `span-self-x-start`, `position-try`: `span-self-y-end`, `position-try`: `span-self-y-start`, `position-try`: `span-start`, `position-try`: `span-top`, `position-try`: `span-x-end`, `position-try`: `span-x-start`, `position-try`: `span-y-end`, `position-try`: `span-y-start`, `position-try`: `start`, `position-try`: `top`, `position-try`: `x-end`, `position-try`: `x-start`, `position-try`: `y-end`, `position-try`: `y-start`, `position-try-fallbacks`: `block-end`, `position-try-fallbacks`: `block-start`, `position-try-fallbacks`: `bottom`, `position-try-fallbacks`: `center`, `position-try-fallbacks`: `end`, `position-try-fallbacks`: `flip-x`, `position-try-fallbacks`: `flip-y`, `position-try-fallbacks`: `inline-end`, `position-try-fallbacks`: `inline-start`, `position-try-fallbacks`: `left`, `position-try-fallbacks`: `position-area`, `position-try-fallbacks`: `right`, `position-try-fallbacks`: `self-block-end`, `position-try-fallbacks`: `self-block-start`, `position-try-fallbacks`: `self-end`, `position-try-fallbacks`: `self-inline-end`, `position-try-fallbacks`: `self-inline-start`, `position-try-fallbacks`: `self-start`, `position-try-fallbacks`: `self-x-end`, `position-try-fallbacks`: `self-x-start`, `position-try-fallbacks`: `self-y-end`, `position-try-fallbacks`: `self-y-start`, `position-try-fallbacks`: `span-all`, `position-try-fallbacks`: `span-block-end`, `position-try-fallbacks`: `span-block-start`, `position-try-fallbacks`: `span-bottom`, `position-try-fallbacks`: `span-end`, `position-try-fallbacks`: `span-inline-end`, `position-try-fallbacks`: `span-inline-start`, `position-try-fallbacks`: `span-left`, `position-try-fallbacks`: `span-right`, `position-try-fallbacks`: `span-self-block-end`, `position-try-fallbacks`: `span-self-block-start`, `position-try-fallbacks`: `span-self-end`, `position-try-fallbacks`: `span-self-inline-end`, `position-try-fallbacks`: `span-self-inline-start`, `position-try-fallbacks`: `span-self-start`, `position-try-fallbacks`: `span-self-x-end`, `position-try-fallbacks`: `span-self-x-start`, `position-try-fallbacks`: `span-self-y-end`, `position-try-fallbacks`: `span-self-y-start`, `position-try-fallbacks`: `span-start`, `position-try-fallbacks`: `span-top`, `position-try-fallbacks`: `span-x-end`, `position-try-fallbacks`: `span-x-start`, `position-try-fallbacks`: `span-y-end`, `position-try-fallbacks`: `span-y-start`, `position-try-fallbacks`: `start`, `position-try-fallbacks`: `top`, `position-try-fallbacks`: `x-end`, `position-try-fallbacks`: `x-start`, `position-try-fallbacks`: `y-end`, `position-try-fallbacks`: `y-start`, `position-visibility`: `anchor-valid`, `position-visibility`: `anchor-visible`, `shape-rendering`: `geometricPrecision`, `text-box`: `auto`, `text-indent`: `each-line`, `text-indent`: `hanging`, `text-rendering`: `geometricPrecision`, `vector-effect`: `non-scaling-stroke`
- **Properties** (1): `text-decoration-inset`
- **Selectors** (10): `:autofill`, `:buffering`, `:muted`, `:paused`, `:picture-in-picture`, `:playing`, `:seeking`, `:stalled`, `:visited`, `:volume-locked`
- **Functions, units, types** (1): `random`

## In Chrome alone, and not here

Newer, rarely used yet: 129 entries.

- **Rules, descriptors, media features** (1): `@supports` `named-feature`
- **Properties** (44): `animation-trigger`, `caret-animation`, `caret-shape`, `corner`, `corner-block-end`, `corner-block-start`, `corner-bottom`, `corner-bottom-left`, `corner-bottom-right`, `corner-end-end`, `corner-end-start`, `corner-inline-end`, `corner-inline-start`, `corner-left`, `corner-right`, `corner-start-end`, `corner-start-start`, `corner-top`, `corner-top-left`, `corner-top-right`, `font-language-override`, `frame-sizing`, `interactivity`, `interest-delay`, `interest-delay-end`, `interest-delay-start`, `margin-trim`, `reading-flow`, `reading-order`, `scroll-axis-lock`, `scroll-initial-target`, `scroll-target-group`, `timeline-trigger`, `timeline-trigger-activation-range`, `timeline-trigger-activation-range-end`, `timeline-trigger-activation-range-start`, `timeline-trigger-active-range`, `timeline-trigger-active-range-end`, `timeline-trigger-active-range-start`, `timeline-trigger-name`, `timeline-trigger-source`, `trigger-scope`, `view-transition-scope`, `window-drag`
- **Values of properties** (13): `container-type`: `anchored`, `container-type`: `scroll-state`, `dynamic-range-limit`: `constrained`, `dynamic-range-limit`: dynamic-range-limit-mix values, `dynamic-range-limit`: `standard`, `font-palette`: palette-mix function, `list-style-type`: `symbols`, `pointer-events`: `bounding-box`, `scroll-snap-type`: `pair`, `touch-action`: `pan-down`, `touch-action`: `pan-left`, `touch-action`: `pan-right`, `touch-action`: `pan-up`
- **Selectors** (12): `::column` nested scroll-marker, `:future`, `::interest-button`, `:interest-source`, `:interest-target`, `:navigation-source`, `:past`, `::search-text`, `:target-after`, `:target-before`, `:target-current`, `:xr-overlay`
- **Functions, units, types** (3): `dynamic-range-limit-mix`, `env` `preferred-text-scale`, `image` `paint`

## Properties

Their values are in [css-support-values.md](css-support-values.md).

| property | here | Chrome | Safari | Firefox |
|---|---|---|---|---|
| `-moz-float-edge` † | read, no effect | – | – | 1 |
| `-moz-force-broken-image-icon` † | read, no effect | – | – | 1 |
| `-moz-orient` † | read, no effect | – | – | 6 |
| `-moz-user-input` † | read, no effect | – | – | – |
| `-webkit-app-region` † | **yes** | 24 | – | – |
| `-webkit-border-before` † | **yes** | 8 | 5.1 | – |
| `-webkit-border-horizontal-spacing` † | **yes** | 1 | ≤4 | – |
| `-webkit-border-vertical-spacing` † | **yes** | 1 | ≤4 | – |
| `-webkit-box-reflect` † | **yes** | 4 | 4 | – |
| `-webkit-column-axis` † | read, no effect | – | 6 | – |
| `-webkit-column-break-after` † | **yes** | 1 | ≤4 | – |
| `-webkit-column-break-before` † | **yes** | 1 | ≤4 | – |
| `-webkit-column-break-inside` † | **yes** | 1 | ≤4 | – |
| `-webkit-column-progression` † | read, no effect | – | 7 | – |
| `-webkit-cursor-visibility` † | read, no effect | – | 7 | – |
| `-webkit-hyphenate-limit-after` † | read, no effect | – | ≤5.1 | – |
| `-webkit-hyphenate-limit-before` † | read, no effect | – | ≤5.1 | – |
| `-webkit-line-align` † | read, no effect | – | 6 | – |
| `-webkit-line-box-contain` † | read, no effect | – | ≤5.1 | – |
| `-webkit-line-grid` † | read, no effect | – | 6 | – |
| `-webkit-line-snap` † | read, no effect | – | 6 | – |
| `-webkit-locale` † | **yes** | 11 | ≤5.1 | – |
| `-webkit-logical-height` † | **yes** | 8 | 5.1 | – |
| `-webkit-logical-width` † | **yes** | 8 | 5.1 | – |
| `-webkit-mask-box-image` † | **yes** | 1 | 3.1 | – |
| `-webkit-mask-composite` † | **yes** | 1 | 3.1 | – |
| `-webkit-mask-position-x` † | **yes** | 1 | 3.1 | 49 |
| `-webkit-mask-position-y` † | **yes** | 1 | 3.1 | 49 |
| `-webkit-mask-source-type` † | read, no effect | – | 7 | – |
| `-webkit-max-logical-height` † | **yes** | 8 | 5.1 | – |
| `-webkit-max-logical-width` † | **yes** | 8 | 5.1 | – |
| `-webkit-min-logical-height` † | **yes** | 8 | 5.1 | – |
| `-webkit-min-logical-width` † | **yes** | 8 | 5.1 | – |
| `-webkit-nbsp-mode` † | read, no effect | – | ≤4 | – |
| `-webkit-perspective-origin-x` † | **yes** | 2 | ≤4 | – |
| `-webkit-perspective-origin-y` † | **yes** | 2 | ≤4 | – |
| `-webkit-rtl-ordering` † | **yes** | 1 | ≤4 | – |
| `-webkit-tap-highlight-color` † | **yes** | 16 | – | – |
| `-webkit-text-combine` † | **yes** | 9 | ≤5.1 | – |
| `-webkit-text-decorations-in-effect` † | **yes** | 1 | – | – |
| `-webkit-text-fill-color` | **yes** | 1 | 3 | 49 |
| `-webkit-text-security` † | **yes** | 1 | 3 | 114 |
| `-webkit-text-stroke` | **yes** | 4 | 3 | 49 |
| `-webkit-text-stroke-color` | **yes** | 1 | 3 | 49 |
| `-webkit-text-stroke-width` | **yes** | 1 | 3 | 49 |
| `-webkit-text-zoom` † | read, no effect | – | 10 | – |
| `-webkit-touch-callout` † | read, no effect | – | – | – |
| `-webkit-transform-origin-x` † | **yes** | 1 | ≤4 | – |
| `-webkit-transform-origin-y` † | **yes** | 1 | ≤4 | – |
| `-webkit-transform-origin-z` † | **yes** | 2 | ≤4 | – |
| `-webkit-user-drag` † | **yes** | 1 | ≤4 | – |
| `accent-color` | **yes** | 93 | 26.2 | 92 |
| `align-content` | **yes** | 29 | 9 | 28 |
| `align-items` | **yes** | 29 | 9 | 20 |
| `align-self` | **yes** | 29 | 9 | 20 |
| `alignment-baseline` | **yes** | 1 | 5.1 | 149 |
| `all` | **yes** | 37 | 9.1 | 27 |
| `anchor-name` | **yes** | 125 | 26 | 147 |
| `anchor-scope` | **yes** | 131 | 26 | 147 |
| `animation` | **yes** | 43 | 9 | 16 |
| `animation-composition` | **yes** | 112 | 16 | 115 |
| `animation-delay` | **yes** | 43 | 9 | 16 |
| `animation-direction` | **yes** | 43 | 9 | 16 |
| `animation-duration` | **yes** | 43 | 9 | 16 |
| `animation-fill-mode` | **yes** | 43 | 9 | 16 |
| `animation-iteration-count` | **yes** | 43 | 9 | 16 |
| `animation-name` | **yes** | 43 | 9 | 16 |
| `animation-play-state` | **yes** | 43 | 9 | 16 |
| `animation-range` | **yes** | 115 | 26 | 159 |
| `animation-range-end` | **yes** | 115 | 26 | 159 |
| `animation-range-start` | **yes** | 115 | 26 | 159 |
| `animation-timeline` | **yes** | 115 | 26 | 159 |
| `animation-timing-function` | **yes** | 43 | 9 | 16 |
| `animation-trigger` | read, no effect | 146 | – | – |
| `appearance` | **yes** | 84 | 15.4 | 80 |
| `aspect-ratio` | **yes** | 88 | 15 | 89 |
| `backdrop-filter` | **yes** | 76 | 18 | 103 |
| `backface-visibility` | **yes** | 36 | 15.4 | 16 |
| `background` | **yes** | 1 | 1 | 1 |
| `background-attachment` | **yes** | 1 | 1 | 1 |
| `background-blend-mode` | **yes** | 35 | 8 | 30 |
| `background-clip` | **yes** | 1 | 5 | 4 |
| `background-color` | **yes** | 1 | 1 | 1 |
| `background-image` | **yes** | 1 | 1 | 1 |
| `background-origin` | **yes** | 1 | 3 | 4 |
| `background-position` | **yes** | 1 | 1 | 1 |
| `background-position-x` | **yes** | 1 | 1 | 49 |
| `background-position-y` | **yes** | 1 | 1 | 49 |
| `background-repeat` | **yes** | 1 | 1 | 1 |
| `background-size` | **yes** | 3 | 5 | 4 |
| `baseline-shift` | **yes** | 1 | 4 | 149 |
| `baseline-source` | **yes** | 111 | – | 115 |
| `block-ellipsis` | no | – | – | – |
| `block-size` | **yes** | 57 | 12.1 | 41 |
| `border` | **yes** | 1 | 1 | 1 |
| `border-block` | **yes** | 87 | 14.1 | 66 |
| `border-block-color` | **yes** | 87 | 14.1 | 66 |
| `border-block-end` | **yes** | 69 | 12.1 | 41 |
| `border-block-end-color` | **yes** | 69 | 12.1 | 41 |
| `border-block-end-radius` | no | – | – | – |
| `border-block-end-style` | **yes** | 69 | 12.1 | 41 |
| `border-block-end-width` | **yes** | 69 | 12.1 | 41 |
| `border-block-start` | **yes** | 69 | 12.1 | 41 |
| `border-block-start-color` | **yes** | 69 | 12.1 | 41 |
| `border-block-start-radius` | no | – | – | – |
| `border-block-start-style` | **yes** | 69 | 12.1 | 41 |
| `border-block-start-width` | **yes** | 69 | 12.1 | 41 |
| `border-block-style` | **yes** | 87 | 14.1 | 66 |
| `border-block-width` | **yes** | 87 | 14.1 | 66 |
| `border-bottom` | **yes** | 1 | 1 | 1 |
| `border-bottom-color` | **yes** | 1 | 1 | 1 |
| `border-bottom-left-radius` | **yes** | 4 | 5 | 4 |
| `border-bottom-radius` | no | – | – | – |
| `border-bottom-right-radius` | **yes** | 4 | 5 | 4 |
| `border-bottom-style` | **yes** | 1 | 1 | 1 |
| `border-bottom-width` | **yes** | 1 | 1 | 1 |
| `border-collapse` | **yes** | 1 | 1.1 | 1 |
| `border-color` | **yes** | 1 | 1 | 1 |
| `border-end-end-radius` | **yes** | 89 | 15 | 66 |
| `border-end-start-radius` | **yes** | 89 | 15 | 66 |
| `border-image` | **yes** | 16 | 6 | 15 |
| `border-image-outset` | **yes** | 15 | 6 | 15 |
| `border-image-repeat` | **yes** | 15 | 6 | 15 |
| `border-image-slice` | **yes** | 15 | 6 | 15 |
| `border-image-source` | **yes** | 15 | 6 | 15 |
| `border-image-width` | **yes** | 16 | 6 | 13 |
| `border-inline` | **yes** | 87 | 14.1 | 66 |
| `border-inline-color` | **yes** | 87 | 14.1 | 66 |
| `border-inline-end` | **yes** | 69 | 12.1 | 41 |
| `border-inline-end-color` | **yes** | 69 | 12.1 | 41 |
| `border-inline-end-radius` | no | – | – | – |
| `border-inline-end-style` | **yes** | 69 | 12.1 | 41 |
| `border-inline-end-width` | **yes** | 69 | 12.1 | 41 |
| `border-inline-start` | **yes** | 69 | 12.1 | 41 |
| `border-inline-start-color` | **yes** | 69 | 12.1 | 41 |
| `border-inline-start-radius` | no | – | – | – |
| `border-inline-start-style` | **yes** | 69 | 12.1 | 41 |
| `border-inline-start-width` | **yes** | 69 | 12.1 | 41 |
| `border-inline-style` | **yes** | 87 | 14.1 | 66 |
| `border-inline-width` | **yes** | 87 | 14.1 | 66 |
| `border-left` | **yes** | 1 | 1 | 1 |
| `border-left-color` | **yes** | 1 | 1 | 1 |
| `border-left-radius` | no | – | – | – |
| `border-left-style` | **yes** | 1 | 1 | 1 |
| `border-left-width` | **yes** | 1 | 1 | 1 |
| `border-radius` | **yes** | 4 | 5 | 4 |
| `border-right` | **yes** | 1 | 1 | 1 |
| `border-right-color` | **yes** | 1 | 1 | 1 |
| `border-right-radius` | no | – | – | – |
| `border-right-style` | **yes** | 1 | 1 | 1 |
| `border-right-width` | **yes** | 1 | 1 | 1 |
| `border-shape` | **yes** | 147 | – | – |
| `border-spacing` | **yes** | 1 | 1 | 1 |
| `border-start-end-radius` | **yes** | 89 | 15 | 66 |
| `border-start-start-radius` | **yes** | 89 | 15 | 66 |
| `border-style` | **yes** | 1 | 1 | 1 |
| `border-top` | **yes** | 1 | 1 | 1 |
| `border-top-color` | **yes** | 1 | 1 | 1 |
| `border-top-left-radius` | **yes** | 4 | 5 | 4 |
| `border-top-radius` | no | – | – | – |
| `border-top-right-radius` | **yes** | 4 | 5 | 4 |
| `border-top-style` | **yes** | 1 | 1 | 1 |
| `border-top-width` | **yes** | 1 | 1 | 1 |
| `border-width` | **yes** | 1 | 1 | 1 |
| `bottom` | **yes** | 1 | 1 | 1 |
| `box-align` † | no | 1 (`-webkit-`) | 3 (`-webkit-`) | 49 (`-webkit-`) |
| `box-decoration-break` | **yes** | 130 | 7 (`-webkit-`) | 32 |
| `box-direction` † | no | 1 (`-webkit-`) | 3 (`-webkit-`) | 49 (`-webkit-`) |
| `box-flex` † | no | 1 (`-webkit-`) | 3 (`-webkit-`) | 49 (`-webkit-`) |
| `box-flex-group` † | no | – | 3 (`-webkit-`) | – |
| `box-lines` † | no | – | 3 (`-webkit-`) | – |
| `box-ordinal-group` † | no | 1 (`-webkit-`) | 3 (`-webkit-`) | 49 (`-webkit-`) |
| `box-orient` † | no | 1 (`-webkit-`) | 3 (`-webkit-`) | 49 (`-webkit-`) |
| `box-pack` † | no | 1 (`-webkit-`) | 3 (`-webkit-`) | 49 (`-webkit-`) |
| `box-shadow` | **yes** | 10 | 5.1 | 4 |
| `box-sizing` | **yes** | 10 | 5.1 | 29 |
| `break-after` | **yes** | 50 | 10 | 65 |
| `break-before` | **yes** | 50 | 10 | 65 |
| `break-inside` | **yes** | 50 | 10 | 65 |
| `buffered-rendering` † | **yes** | 28 | 7 | – |
| `caption-side` | **yes** | 1 | 1 | 1 |
| `caret-animation` | read, no effect | 140 | – | – |
| `caret-color` | **yes** | 57 | 11.1 | 53 |
| `caret-shape` | read, no effect | 144 | – | – |
| `clear` | **yes** | 1 | 1 | 1 |
| `clip` † | **yes** | 1 | 1 | 1 |
| `clip-path` | **yes** | 55 | 9.1 | 3.5 |
| `clip-rule` | **yes** | ≤15 | ≤5 | 3.5 |
| `color` | **yes** | 1 | 1 | 1 |
| `color-adjust` † | no | – | 15.4 | 48 |
| `color-interpolation` | **yes** | 1 | 4 | 3 |
| `color-interpolation-filters` | **yes** | 1 | 3 | 3 |
| `color-rendering` † | **yes** | 1 | – | – |
| `color-scheme` | **yes** | 81 | 13 | 96 |
| `column-count` | **yes** | 50 | 9 | 52 |
| `column-fill` | **yes** | 50 | 9 | 52 |
| `column-gap` | **yes** | 1 | 3 | 1.5 |
| `column-height` | **yes** | 145 | – | – |
| `column-rule` | **yes** | 50 | 9 | 52 |
| `column-rule-break` | **yes** | 149 | – | – |
| `column-rule-color` | **yes** | 50 | 9 | 52 |
| `column-rule-inset` | **yes** | 149 | – | – |
| `column-rule-inset-cap` | **yes** | 149 | – | – |
| `column-rule-inset-cap-end` | **yes** | 149 | – | – |
| `column-rule-inset-cap-start` | **yes** | 149 | – | – |
| `column-rule-inset-end` | **yes** | 149 | – | – |
| `column-rule-inset-junction` | **yes** | 149 | – | – |
| `column-rule-inset-junction-end` | **yes** | 149 | – | – |
| `column-rule-inset-junction-start` | **yes** | 149 | – | – |
| `column-rule-inset-start` | **yes** | 149 | – | – |
| `column-rule-style` | **yes** | 50 | 9 | 52 |
| `column-rule-visibility-items` | **yes** | 149 | – | – |
| `column-rule-width` | **yes** | 50 | 9 | 52 |
| `column-span` | **yes** | 50 | 9 | 71 |
| `column-width` | **yes** | 50 | 9 | 50 |
| `column-wrap` | **yes** | 145 | – | – |
| `columns` | **yes** | 50 | 9 | 52 |
| `contain` | **yes** | 52 | 15.4 | 69 |
| `contain-intrinsic-block-size` | **yes** | 95 | 17 | 107 |
| `contain-intrinsic-height` | **yes** | 95 | 17 | 107 |
| `contain-intrinsic-inline-size` | **yes** | 95 | 17 | 107 |
| `contain-intrinsic-size` | **yes** | 83 | 17 | 107 |
| `contain-intrinsic-width` | **yes** | 95 | 17 | 107 |
| `container` | **yes** | 105 | 16 | 110 |
| `container-name` | **yes** | 105 | 16 | 110 |
| `container-type` | **yes** | 105 | 16 | 110 |
| `content` | **yes** | 1 | 1 | 1 |
| `content-visibility` | **yes** | 85 | 18 | 125 |
| `continue` | no | – | – | – |
| `corner` | no | 160 | – | – |
| `corner-block-end` | no | 160 | – | – |
| `corner-block-end-shape` | **yes** | 139 | 27.3 | – |
| `corner-block-start` | no | 160 | – | – |
| `corner-block-start-shape` | **yes** | 139 | 27.3 | – |
| `corner-bottom` | no | 160 | – | – |
| `corner-bottom-left` | no | 160 | – | – |
| `corner-bottom-left-shape` | **yes** | 139 | 27.3 | – |
| `corner-bottom-right` | no | 160 | – | – |
| `corner-bottom-right-shape` | **yes** | 139 | 27.3 | – |
| `corner-bottom-shape` | **yes** | 139 | 27.3 | – |
| `corner-end-end` | no | 160 | – | – |
| `corner-end-end-shape` | **yes** | 139 | 27.3 | – |
| `corner-end-start` | no | 160 | – | – |
| `corner-end-start-shape` | **yes** | 139 | 27.3 | – |
| `corner-inline-end` | no | 160 | – | – |
| `corner-inline-end-shape` | **yes** | 139 | 27.3 | – |
| `corner-inline-start` | no | 160 | – | – |
| `corner-inline-start-shape` | **yes** | 139 | 27.3 | – |
| `corner-left` | no | 160 | – | – |
| `corner-left-shape` | **yes** | 139 | 27.3 | – |
| `corner-right` | no | 160 | – | – |
| `corner-right-shape` | **yes** | 139 | 27.3 | – |
| `corner-shape` | **yes** | 139 | 27.3 | – |
| `corner-start-end` | no | 160 | – | – |
| `corner-start-end-shape` | **yes** | 139 | 27.3 | – |
| `corner-start-start` | no | 160 | – | – |
| `corner-start-start-shape` | **yes** | 139 | 27.3 | – |
| `corner-top` | no | 160 | – | – |
| `corner-top-left` | no | 160 | – | – |
| `corner-top-left-shape` | **yes** | 139 | 27.3 | – |
| `corner-top-right` | no | 160 | – | – |
| `corner-top-right-shape` | **yes** | 139 | 27.3 | – |
| `corner-top-shape` | **yes** | 139 | 27.3 | – |
| `counter-increment` | **yes** | 2 | 3 | 1 |
| `counter-reset` | **yes** | 2 | 3 | 1 |
| `counter-set` | **yes** | 85 | 17.2 | 68 |
| `cursor` | **yes** | 1 | 1.2 | 1 |
| `custom-property` | **yes** | 49 | 9.1 | 31 |
| `cx` | **yes** | 43 | 9 | 69 |
| `cy` | **yes** | 43 | 9 | 69 |
| `d` | **yes** | 52 | – | 97 |
| `direction` | **yes** | 2 | 1 | 1 |
| `display` | **yes** | 1 | 1 | 1 |
| `dominant-baseline` | **yes** | 1 | 4 | 1 |
| `dynamic-range-limit` | **yes** | 136 | 26 | – |
| `empty-cells` | **yes** | 1 | 1.2 | 1 |
| `field-sizing` | **yes** | 123 | 26.2 | 152 |
| `fill` | **yes** | 1 | 4 | 3 |
| `fill-opacity` | **yes** | 1 | 4 | 1 |
| `fill-rule` | **yes** | 1 | 4 | 3 |
| `filter` | **yes** | 53 | 9.1 | 35 |
| `fit-tolerance` | no | – | 27.2 | – |
| `flex` | **yes** | 29 | 9 | 22 |
| `flex-basis` | **yes** | 29 | 9 | 22 |
| `flex-direction` | **yes** | 29 | 9 | 22 |
| `flex-flow` | **yes** | 29 | 9 | 28 |
| `flex-grow` | **yes** | 29 | 9 | 20 |
| `flex-line-count` | **yes** | 150 | – | – |
| `flex-shrink` | **yes** | 29 | 9 | 20 |
| `flex-wrap` | **yes** | 29 | 9 | 28 |
| `float` | **yes** | 1 | 1 | 1 |
| `flood-color` | **yes** | 5 | 6 | 3 |
| `flood-opacity` | **yes** | 5 | 6 | 3 |
| `font` | **yes** | 1 | 1 | 1 |
| `font-family` | **yes** | 1 | 1 | 1 |
| `font-feature-settings` | **yes** | 48 | 9.1 | 34 |
| `font-kerning` | **yes** | 33 | 9 | 32 |
| `font-language-override` | read, no effect | 143 | – | 34 |
| `font-optical-sizing` | **yes** | 79 | 13.1 | 62 |
| `font-palette` | **yes** | 101 | 15.4 | 107 |
| `font-size` | **yes** | 1 | 1 | 1 |
| `font-size-adjust` | **yes** | 127 | 16.4 | 3 |
| `font-smooth` † | no | 5 (`-webkit-font-smoothing`) | 4 (`-webkit-font-smoothing`) | 25 (`-moz-osx-font-smoothing`) |
| `font-stretch` | **yes** | 60 | 11 | 9 |
| `font-style` | **yes** | 1 | 1 | 1 |
| `font-synthesis` | **yes** | 97 | 9 | 34 |
| `font-synthesis-position` | no | – | – | 118 |
| `font-synthesis-small-caps` | **yes** | 97 | 16.4 | 111 |
| `font-synthesis-style` | **yes** | 97 | 16.4 | 111 |
| `font-synthesis-weight` | **yes** | 97 | 16.4 | 111 |
| `font-variant` | **yes** | 1 | 1 | 1 |
| `font-variant-alternates` | **yes** | 111 | 9.1 | 34 |
| `font-variant-caps` | **yes** | 52 | 9.1 | 34 |
| `font-variant-east-asian` | **yes** | 63 | 9.1 | 34 |
| `font-variant-emoji` | **yes** | 131 | flag | 141 |
| `font-variant-ligatures` | **yes** | 34 | 9.1 | 34 |
| `font-variant-numeric` | **yes** | 52 | 9.1 | 34 |
| `font-variant-position` | **yes** | 117 | 9.1 | 34 |
| `font-variation-settings` | **yes** | 62 | 11 | 62 |
| `font-weight` | **yes** | 2 | 1 | 1 |
| `font-width` | no | – | 18.4 | 155 |
| `forced-color-adjust` | **yes** | 89 | – | 113 |
| `frame-sizing` | read, no effect | 154 | – | – |
| `gap` | **yes** | 57 | 10.1 | 52 |
| `glyph-orientation-vertical` † | no | – | 4 | – |
| `grid` | **yes** | 57 | 10.1 | 52 |
| `grid-area` | **yes** | 57 | 10.1 | 52 |
| `grid-auto-columns` | **yes** | 57 | 10.1 | 70 |
| `grid-auto-flow` | **yes** | 57 | 10.1 | 52 |
| `grid-auto-rows` | **yes** | 57 | 10.1 | 70 |
| `grid-column` | **yes** | 57 | 10.1 | 52 |
| `grid-column-end` | **yes** | 57 | 10.1 | 52 |
| `grid-column-start` | **yes** | 57 | 10.1 | 52 |
| `grid-row` | **yes** | 57 | 10.1 | 52 |
| `grid-row-end` | **yes** | 57 | 10.1 | 52 |
| `grid-row-start` | **yes** | 57 | 10.1 | 52 |
| `grid-template` | **yes** | 57 | 10.1 | 52 |
| `grid-template-areas` | **yes** | 57 | 10.1 | 52 |
| `grid-template-columns` | **yes** | 57 | 10.1 | 52 |
| `grid-template-rows` | **yes** | 57 | 10.1 | 52 |
| `hanging-punctuation` | no | – | 26.5 | – |
| `height` | **yes** | 1 | 1 | 1 |
| `hyphenate-character` | **yes** | 106 | 17 | 98 |
| `hyphenate-limit-chars` | **yes** | 109 | 27.3 | 137 |
| `hyphenate-limit-lines` | no | – | 27.3 | – |
| `hyphens` | **yes** | 55 | 17 | 43 |
| `image-orientation` | **yes** | 81 | 13.1 | 26 |
| `image-rendering` | **yes** | 13 | 6 | 3.6 |
| `ime-mode` † | no | – | – | 3 |
| `initial-letter` | **yes** | 110 | 9 (`-webkit-`) | – |
| `inline-size` | **yes** | 57 | 12.1 | 41 |
| `inset` | **yes** | 87 | 14.1 | 66 |
| `inset-block` | **yes** | 87 | 14.1 | 63 |
| `inset-block-end` | **yes** | 87 | 14.1 | 63 |
| `inset-block-start` | **yes** | 87 | 14.1 | 63 |
| `inset-inline` | **yes** | 87 | 14.1 | 63 |
| `inset-inline-end` | **yes** | 87 | 14.1 | 63 |
| `inset-inline-start` | **yes** | 87 | 14.1 | 63 |
| `interactivity` | read, no effect | 135 | – | – |
| `interest-delay` | read, no effect | 142 | – | – |
| `interest-delay-end` | read, no effect | 142 | – | – |
| `interest-delay-start` | read, no effect | 142 | – | – |
| `interpolate-size` | **yes** | 129 | – | – |
| `isolation` | **yes** | 41 | 8 | 36 |
| `justify-content` | **yes** | 29 | 9 | 20 |
| `justify-items` | **yes** | 52 | 9 | 20 |
| `justify-self` | **yes** | 57 | 10.1 | 45 |
| `left` | **yes** | 1 | 1 | 1 |
| `letter-spacing` | **yes** | 1 | 1 | 1 |
| `lighting-color` | **yes** | 5 | 6 | 3 |
| `line-break` | **yes** | 58 | 11 | 69 |
| `line-clamp` | no | 6 (`-webkit-`) | 5 (`-webkit-`) | 68 (`-webkit-`) |
| `line-height` | **yes** | 1 | 1 | 1 |
| `link-parameters` | no | – | – | – |
| `list-style` | **yes** | 1 | 1 | 1 |
| `list-style-image` | **yes** | 1 | 1 | 1 |
| `list-style-position` | **yes** | 1 | 1 | 1 |
| `list-style-type` | **yes** | 1 | 1 | 1 |
| `margin` | **yes** | 1 | 1 | 1 |
| `margin-block` | **yes** | 87 | 14.1 | 66 |
| `margin-block-end` | **yes** | 69 | 12.1 | 41 |
| `margin-block-start` | **yes** | 69 | 12.1 | 41 |
| `margin-bottom` | **yes** | 1 | 1 | 1 |
| `margin-inline` | **yes** | 87 | 14.1 | 66 |
| `margin-inline-end` | **yes** | 69 | 12.1 | 41 |
| `margin-inline-start` | **yes** | 69 | 12.1 | 41 |
| `margin-left` | **yes** | 1 | 1 | 1 |
| `margin-right` | **yes** | 1 | 1 | 1 |
| `margin-top` | **yes** | 1 | 1 | 1 |
| `margin-trim` | read, no effect | 155 | 16.4 | – |
| `marker` | **yes** | 1 | 4 | 3 |
| `marker-end` | **yes** | 1 | 4 | 3 |
| `marker-mid` | **yes** | 1 | 4 | 3 |
| `marker-start` | **yes** | 1 | 4 | 3 |
| `mask` | **yes** | 120 | 15.4 | 53 |
| `mask-border` | no | 1 (`-webkit-mask-box-image`) | 17.2 | – |
| `mask-border-outset` | no | 1 (`-webkit-mask-box-image-outset`) | 17.2 | – |
| `mask-border-repeat` | no | 1 (`-webkit-mask-box-image-repeat`) | 17.2 | – |
| `mask-border-slice` | no | 1 (`-webkit-mask-box-image-slice`) | 17.2 | – |
| `mask-border-source` | no | 1 (`-webkit-mask-box-image-source`) | 17.2 | – |
| `mask-border-width` | no | 1 (`-webkit-mask-box-image-width`) | 17.2 | – |
| `mask-clip` | **yes** | 120 | 15.4 | 53 |
| `mask-composite` | **yes** | 120 | 15.4 | 53 |
| `mask-image` | **yes** | 120 | 15.4 | 53 |
| `mask-mode` | **yes** | 120 | 15.4 (part) | 53 |
| `mask-origin` | **yes** | 120 | 15.4 | 53 |
| `mask-position` | **yes** | 120 | 15.4 | 53 |
| `mask-repeat` | **yes** | 120 | 15.4 | 53 |
| `mask-size` | **yes** | 120 | 15.4 | 53 |
| `mask-type` | **yes** | 24 | 7 | 35 |
| `math-depth` | **yes** | 109 | 26.4 | 117 |
| `math-shift` | **yes** | 109 | 26.2 | 146 |
| `math-style` | **yes** | 109 | 14.1 | 117 |
| `max-block-size` | **yes** | 57 | 12.1 | 41 |
| `max-height` | **yes** | 1 | 1.3 | 1 |
| `max-inline-size` | **yes** | 57 | 12.1 | 41 |
| `max-lines` | no | – | – | – |
| `max-size` | no | – | – | – |
| `max-width` | **yes** | 1 | 1 | 1 |
| `min-block-size` | **yes** | 57 | 12.1 | 41 |
| `min-height` | **yes** | 1 | 1.3 | 3 |
| `min-inline-size` | **yes** | 57 | 12.1 | 41 |
| `min-size` | no | – | – | – |
| `min-width` | **yes** | 1 | 1 | 1 |
| `mix-blend-mode` | **yes** | 41 | 8 | 32 |
| `object-fit` | **yes** | 32 | 10 | 36 |
| `object-position` | **yes** | 32 | 10 | 36 |
| `object-view-box` | **yes** | 104 | 27.3 | – |
| `offset` | **yes** | 55 | 16 | 72 |
| `offset-anchor` | **yes** | 116 | 16 | 72 |
| `offset-distance` | **yes** | 55 | 16 | 72 |
| `offset-path` | **yes** | 55 | 15.4 | 72 |
| `offset-position` | **yes** | 116 | 16 | 122 |
| `offset-rotate` | **yes** | 56 | 16 | 72 |
| `opacity` | **yes** | 1 | 2 | 1 |
| `order` | **yes** | 29 | 9 | 20 |
| `orphans` | **yes** | 25 | 1.3 | – |
| `outline` | **yes** | 94 | 16.4 | 88 |
| `outline-color` | **yes** | 1 | 1.2 | 1.5 |
| `outline-offset` | **yes** | 1 | 1.2 | 1.5 |
| `outline-style` | **yes** | 1 | 1.2 | 1.5 |
| `outline-width` | **yes** | 1 | 1.2 | 1.5 |
| `overflow` | **yes** | 1 | 1 | 1 |
| `overflow-anchor` | **yes** | 56 | 27 | 66 |
| `overflow-block` | **yes** | 135 | 26 | 69 |
| `overflow-clip-margin` | **yes** | 90 (part) | – | 102 |
| `overflow-inline` | **yes** | 135 | 26 | 69 |
| `overflow-wrap` | **yes** | 23 | 7 | 49 |
| `overflow-x` | **yes** | 1 | 3 | 3.5 |
| `overflow-y` | **yes** | 1 | 3 | 3.5 |
| `overlay` | **yes** | 117 | – | – |
| `overscroll-behavior` | **yes** | 144 | 16 (part) | 150 |
| `overscroll-behavior-block` | **yes** | 144 | 16 (part) | 150 |
| `overscroll-behavior-inline` | **yes** | 144 | 16 (part) | 150 |
| `overscroll-behavior-x` | **yes** | 144 | 16 (part) | 150 |
| `overscroll-behavior-y` | **yes** | 144 | 16 (part) | 150 |
| `overscroll-container-type` | no | flag | – | – |
| `padding` | **yes** | 1 | 1 | 1 |
| `padding-block` | **yes** | 87 | 14.1 | 66 |
| `padding-block-end` | **yes** | 69 | 12.1 | 41 |
| `padding-block-start` | **yes** | 69 | 12.1 | 41 |
| `padding-bottom` | **yes** | 1 | 1 | 1 |
| `padding-inline` | **yes** | 87 | 14.1 | 66 |
| `padding-inline-end` | **yes** | 69 | 12.1 | 41 |
| `padding-inline-start` | **yes** | 69 | 12.1 | 41 |
| `padding-left` | **yes** | 1 | 1 | 1 |
| `padding-right` | **yes** | 1 | 1 | 1 |
| `padding-top` | **yes** | 1 | 1 | 1 |
| `page` | **yes** | 85 | 1 | 110 |
| `page-break-after` † | **yes** | 1 | 1.2 | 1 |
| `page-break-before` † | **yes** | 1 | 1.2 | 1 |
| `page-break-inside` † | **yes** | 1 | 1.3 | 19 |
| `paint-order` | **yes** | 123 | 11 | 60 |
| `path-length` | no | flag | – | – |
| `perspective` | **yes** | 36 | 9 | 16 |
| `perspective-origin` | **yes** | 36 | 9 | 16 |
| `place-content` | **yes** | 59 | 9 | 45 |
| `place-items` | **yes** | 59 | 11 | 45 |
| `place-self` | **yes** | 59 | 11 | 45 |
| `pointer-events` | **yes** | 1 | 4 | 1.5 |
| `position` | **yes** | 1 | 1 | 1 |
| `position-anchor` | **yes** | 151 | 27 | 151 |
| `position-area` | **yes** | 129 | 26 | 147 |
| `position-try` | **yes** | 125 | 26 | 147 |
| `position-try-fallbacks` | **yes** | 128 | 26 | 147 |
| `position-try-order` | **yes** | 125 | 26 | 148 |
| `position-visibility` | **yes** | 125 | 26.2 | 147 |
| `print-color-adjust` | **yes** | 136 | 15.4 | 97 |
| `quotes` | **yes** | 11 | 9 | 1.5 |
| `r` | **yes** | 43 | 9 | 69 |
| `reading-flow` | read, no effect | 137 | – | – |
| `reading-order` | read, no effect | 137 | – | – |
| `resize` | **yes** | 1 | 3 | 4 |
| `right` | **yes** | 1 | 1 | 1 |
| `rotate` | **yes** | 104 | 14.1 | 72 |
| `row-gap` | **yes** | 47 | 10.1 | 52 |
| `row-rule` | **yes** | 149 | – | – |
| `row-rule-break` | **yes** | 149 | – | – |
| `row-rule-color` | **yes** | 149 | – | – |
| `row-rule-inset` | **yes** | 149 | – | – |
| `row-rule-inset-cap` | **yes** | 149 | – | – |
| `row-rule-inset-cap-end` | **yes** | 149 | – | – |
| `row-rule-inset-cap-start` | **yes** | 149 | – | – |
| `row-rule-inset-end` | **yes** | 149 | – | – |
| `row-rule-inset-junction` | **yes** | 149 | – | – |
| `row-rule-inset-junction-end` | **yes** | 149 | – | – |
| `row-rule-inset-junction-start` | **yes** | 149 | – | – |
| `row-rule-inset-start` | **yes** | 149 | – | – |
| `row-rule-style` | **yes** | 149 | – | – |
| `row-rule-visibility-items` | **yes** | 149 | – | – |
| `row-rule-width` | **yes** | 149 | – | – |
| `ruby-align` | **yes** | 128 | 18.2 | 38 |
| `ruby-overhang` | **yes** | 151 | 18.2 | – |
| `ruby-position` | **yes** | 84 | 18.2 | 38 |
| `rule` | **yes** | 149 | – | – |
| `rule-break` | **yes** | 149 | – | – |
| `rule-color` | **yes** | 149 | – | – |
| `rule-inset` | **yes** | 149 | – | – |
| `rule-inset-cap` | **yes** | 149 | – | – |
| `rule-inset-end` | **yes** | 149 | – | – |
| `rule-inset-junction` | **yes** | 149 | – | – |
| `rule-inset-start` | **yes** | 149 | – | – |
| `rule-overlap` | **yes** | 149 | – | – |
| `rule-style` | **yes** | 149 | – | – |
| `rule-visibility-items` | **yes** | 149 | – | – |
| `rule-width` | **yes** | 149 | – | – |
| `rx` | **yes** | 43 | 17.4 | 69 |
| `ry` | **yes** | 43 | 17.4 | 69 |
| `scale` | **yes** | 104 | 14.1 | 72 |
| `scroll-axis-lock` | read, no effect | 153 | – | – |
| `scroll-behavior` | **yes** | 61 | 15.4 | 36 |
| `scroll-initial-target` | read, no effect | 133 | – | – |
| `scroll-margin` | **yes** | 69 | 14.1 | 90 |
| `scroll-margin-block` | **yes** | 69 | 15 | 68 |
| `scroll-margin-block-end` | **yes** | 69 | 15 | 68 |
| `scroll-margin-block-start` | **yes** | 69 | 15 | 68 |
| `scroll-margin-bottom` | **yes** | 69 | 14.1 | 68 |
| `scroll-margin-inline` | **yes** | 69 | 15 | 68 |
| `scroll-margin-inline-end` | **yes** | 69 | 15 | 68 |
| `scroll-margin-inline-start` | **yes** | 69 | 15 | 68 |
| `scroll-margin-left` | **yes** | 69 | 14.1 | 68 |
| `scroll-margin-right` | **yes** | 69 | 14.1 | 68 |
| `scroll-margin-top` | **yes** | 69 | 14.1 | 68 |
| `scroll-marker-group` | **yes** | 135 | – | – |
| `scroll-padding` | **yes** | 69 | 14.1 | 68 |
| `scroll-padding-block` | **yes** | 69 | 15 | 68 |
| `scroll-padding-block-end` | **yes** | 69 | 15 | 68 |
| `scroll-padding-block-start` | **yes** | 69 | 15 | 68 |
| `scroll-padding-bottom` | **yes** | 69 | 14.1 | 68 |
| `scroll-padding-inline` | **yes** | 69 | 15 | 68 |
| `scroll-padding-inline-end` | **yes** | 69 | 15 | 68 |
| `scroll-padding-inline-start` | **yes** | 69 | 15 | 68 |
| `scroll-padding-left` | **yes** | 69 | 14.1 | 68 |
| `scroll-padding-right` | **yes** | 69 | 14.1 | 68 |
| `scroll-padding-top` | **yes** | 69 | 14.1 | 68 |
| `scroll-snap-align` | **yes** | 69 | 11 | 68 |
| `scroll-snap-stop` | **yes** | 75 | 15 | 103 |
| `scroll-snap-type` | **yes** | 69 | 11 | 99 |
| `scroll-target-group` | read, no effect | 140 | – | – |
| `scroll-timeline` | **yes** | 115 | 26 | 159 |
| `scroll-timeline-axis` | **yes** | 115 | 26 | 159 |
| `scroll-timeline-name` | **yes** | 115 | 26 | 159 |
| `scrollbar-color` | **yes** | 121 | 26.2 | 64 |
| `scrollbar-gutter` | **yes** | 94 | 18.2 | 97 |
| `scrollbar-width` | **yes** | 121 | 18.2 | 64 |
| `shape-image-threshold` | **yes** | 37 | 10.1 | 62 |
| `shape-margin` | **yes** | 37 | 10.1 | 62 |
| `shape-outside` | **yes** | 37 | 10.1 | 62 |
| `shape-rendering` | **yes** | 1 | 4 | 3 |
| `size` | **yes** | – | – | – |
| `speak` | **yes** | ≤80 (part) | – | – |
| `speak-as` | no | – | 11.1 | – |
| `stop-color` | **yes** | 1 | 4 | 3 |
| `stop-opacity` | **yes** | 1 | 4 | 3 |
| `stroke` | **yes** | 1 | 4 | 1.5 |
| `stroke-color` | no | – | 11.1 | – |
| `stroke-dasharray` | **yes** | 1 | 4 | 1.5 |
| `stroke-dashoffset` | **yes** | 1 | 4 | 1.5 |
| `stroke-linecap` | **yes** | 1 | 4 | 1.5 |
| `stroke-linejoin` | **yes** | 1 | 4 | 1.5 |
| `stroke-miterlimit` | **yes** | 1 | 4 | 1.5 |
| `stroke-opacity` | **yes** | 1 | 4 | 1.5 |
| `stroke-width` | **yes** | 1 | 4 | 1.5 |
| `tab-size` | **yes** | 21 | 7 | 91 |
| `table-layout` | **yes** | 14 | 1 | 1 |
| `text-align` | **yes** | 1 | 1 | 1 |
| `text-align-last` | **yes** | 47 | 16 | 49 |
| `text-anchor` | **yes** | 1 | 4 | 3 |
| `text-autospace` | **yes** | 140 | 18.4 | 145 |
| `text-autospace-size` | no | – | – | – |
| `text-box` | **yes** | 133 | 18.2 | 154 |
| `text-box-edge` | **yes** | 133 | 18.2 | 154 |
| `text-box-trim` | **yes** | 133 | 18.2 | 154 |
| `text-combine-upright` | **yes** | 48 | 15.4 | 48 |
| `text-decoration` | **yes** | 1 | 1 | 1 |
| `text-decoration-color` | **yes** | 57 | 12.1 | 36 |
| `text-decoration-inset` | read, no effect | 157 | 27.3 | 146 |
| `text-decoration-line` | **yes** | 57 | 12.1 | 36 |
| `text-decoration-skip` † | no | – | 12.1 | – |
| `text-decoration-skip-ink` | **yes** | 64 | 15.4 | 70 |
| `text-decoration-skip-spaces` | no | flag | – | – |
| `text-decoration-style` | **yes** | 57 | 12.1 | 36 |
| `text-decoration-thickness` | **yes** | 89 | 12.1 | 70 |
| `text-emphasis` | **yes** | 99 | 7 | 46 |
| `text-emphasis-color` | **yes** | 99 | 7 | 46 |
| `text-emphasis-position` | **yes** | 99 | 7 | 46 |
| `text-emphasis-style` | **yes** | 99 | 7 | 46 |
| `text-fit` | **yes** | 150 | – | – |
| `text-indent` | **yes** | 1 | 1 | 1 |
| `text-justify` | **yes** | 145 | – | 55 |
| `text-orientation` | **yes** | 48 | 14 | 41 |
| `text-overflow` | **yes** | 1 | 1.3 | 7 |
| `text-rendering` | **yes** | 4 | 5 | 1 |
| `text-shadow` | **yes** | 2 | 1.1 | 3.5 |
| `text-size-adjust` | **yes** | 54 | – | – |
| `text-spacing-trim` | **yes** | 123 | – | – |
| `text-transform` | **yes** | 1 | 1 | 1 |
| `text-underline-offset` | **yes** | 87 | 12.1 | 70 |
| `text-underline-position` | **yes** | 33 | 12.1 | 74 |
| `text-wrap` | **yes** | 114 | 17.4 | 121 |
| `text-wrap-mode` | **yes** | 130 | 17.4 | 124 |
| `text-wrap-style` | **yes** | 130 | 17.5 | 124 |
| `timeline-scope` | **yes** | 116 | 26 | 159 |
| `timeline-trigger` | read, no effect | 146 | – | – |
| `timeline-trigger-activation-range` | read, no effect | 146 | – | – |
| `timeline-trigger-activation-range-end` | read, no effect | 146 | – | – |
| `timeline-trigger-activation-range-start` | read, no effect | 146 | – | – |
| `timeline-trigger-active-range` | read, no effect | 146 | – | – |
| `timeline-trigger-active-range-end` | read, no effect | 146 | – | – |
| `timeline-trigger-active-range-start` | read, no effect | 146 | – | – |
| `timeline-trigger-name` | read, no effect | 146 | – | – |
| `timeline-trigger-source` | read, no effect | 146 | – | – |
| `top` | **yes** | 1 | 1 | 1 |
| `touch-action` | **yes** | 36 | 13 | 52 |
| `transform` | **yes** | 36 | 9 | 16 |
| `transform-box` | **yes** | 64 | 11 | 55 |
| `transform-origin` | **yes** | 36 | 9 | 16 |
| `transform-style` | **yes** | 36 | 9 | 16 |
| `transition` | **yes** | 26 | 9 | 16 |
| `transition-behavior` | **yes** | 117 | 17.4 | 129 (part) |
| `transition-delay` | **yes** | 26 | 9 | 16 |
| `transition-duration` | **yes** | 26 | 9 | 16 |
| `transition-property` | **yes** | 26 | 9 | 16 |
| `transition-timing-function` | **yes** | 26 | 9 | 16 |
| `translate` | **yes** | 104 | 14.1 | 72 |
| `trigger-scope` | read, no effect | 146 | – | – |
| `unicode-bidi` | **yes** | 2 | 1.3 | 1 |
| `user-modify` † | no | 1 (`-webkit-`) | 3 (`-webkit-`) | – |
| `user-select` | **yes** | 54 | 27.3 | 69 |
| `vector-effect` | **yes** | 6 | 5.1 | 15 |
| `vertical-align` | **yes** | 1 | 1 | 1 |
| `view-timeline` | **yes** | 115 | 26 | 159 |
| `view-timeline-axis` | **yes** | 115 | 26 | 159 |
| `view-timeline-inset` | **yes** | 115 | 26 | 159 |
| `view-timeline-name` | **yes** | 115 | 26 | 159 |
| `view-transition-class` | **yes** | 125 | 18.2 | 144 |
| `view-transition-group` | **yes** | 140 | – | – |
| `view-transition-name` | **yes** | 111 | 18 | 144 |
| `view-transition-scope` | read, no effect | 147 | – | – |
| `visibility` | **yes** | 1 | 1 | 1 |
| `white-space` | **yes** | 1 | 1 | 1 |
| `white-space-collapse` | **yes** | 114 | 17.4 | 124 |
| `white-space-trim` | no | – | 27.3 | – |
| `widows` | **yes** | 25 | 1.3 | – |
| `width` | **yes** | 1 | 1 | 1 |
| `will-change` | **yes** | 36 | 9.1 | 36 |
| `window-drag` | read, no effect | 152 | – | – |
| `word-break` | **yes** | 1 | 3 | 15 |
| `word-spacing` | **yes** | 1 | 1 | 1 |
| `wrap-inside` | no | – | 27.3 | – |
| `writing-mode` | **yes** | 48 | 10.1 | 41 |
| `x` | **yes** | 42 | 9 | 69 |
| `y` | **yes** | 42 | 9 | 69 |
| `z-index` | **yes** | 1 | 1 | 1 |
| `zoom` | **yes** | 1 | 3.1 | 126 |

## Selectors

| entry | here | Chrome | Safari | Firefox |
|---|---|---|---|---|
| `::-moz-color-swatch` † | no | – | – | 27 |
| `:-moz-first-node` † | no | – | – | 55 |
| `:-moz-last-node` † | no | – | – | 55 |
| `::-moz-list-bullet` † | no | – | – | 1 |
| `::-moz-list-number` † | no | – | – | 1 |
| `::-moz-meter-bar` † | no | – | – | 16 |
| `:-moz-only-whitespace` † | no | – | – | 1 |
| `::-moz-progress-bar` † | no | – | – | 6 |
| `::-moz-range-progress` † | no | – | – | 22 |
| `::-moz-range-thumb` † | no | – | – | 21 |
| `::-moz-range-track` † | no | – | – | 21 |
| `:-moz-window-inactive` † | no | – | – | 4 |
| `::-webkit-inner-spin-button` † | **yes** | 6 | 5 | – |
| `::-webkit-meter-bar` † | **yes** | 12 | 5.1 | – |
| `::-webkit-meter-even-less-good-value` † | **yes** | 12 | 5.1 | – |
| `::-webkit-meter-inner-element` † | **yes** | 23 | 7 | – |
| `::-webkit-meter-optimum-value` † | **yes** | 12 | 5.1 | – |
| `::-webkit-meter-suboptimum-value` † | **yes** | 12 | 5.1 | – |
| `::-webkit-progress-bar` † | **yes** | 25 | 7 | – |
| `::-webkit-progress-inner-element` † | **yes** | 23 | 7 | – |
| `::-webkit-progress-value` † | **yes** | 25 | 7 | – |
| `::-webkit-resizer` † | **yes** | 2 | 4 | – |
| `::-webkit-scrollbar` † | **yes** | 2 | 4 | – |
| `::-webkit-scrollbar-button` † | **yes** | 2 | 4 | – |
| `::-webkit-scrollbar-corner` † | **yes** | 2 | 4 | – |
| `::-webkit-scrollbar-thumb` † | **yes** | 2 | 4 | – |
| `::-webkit-scrollbar-track` † | **yes** | 2 | 4 | – |
| `::-webkit-scrollbar-track-piece` † | **yes** | 2 | 4 | – |
| `::-webkit-search-cancel-button` † | **yes** | 1 | 3 | – |
| `::-webkit-search-results-button` † | not tested | 1 | 3 | – |
| `::-webkit-slider-runnable-track` † | **yes** | 26 | 18 | – |
| `::-webkit-slider-thumb` † | **yes** | 32 | 18 | – |
| `:active` | **yes** | 1 | 1 | 1 |
| `:active` non a elements | not tested | 1 | 1 | 1 |
| `:active` top-layer ancestor matching boundary | not tested | 149 | – | – |
| `:active-view-transition` | **yes** | 125 | 18 | 144 |
| `:active-view-transition-type(a)` | **yes** | 125 | 18.2 | 147 |
| `::after` | **yes** | 1 | 4 | 1.5 |
| `::after` animation and transition support | not tested | 26 | 7 | 4 |
| `::after` nested marker | **yes** | 135 | – | 143 |
| `:any-link` | **yes** | 65 | 9 | 50 |
| `:any-link` not match link | not tested | 65 | 15 | 87 |
| `[a]` | **yes** | 1 | 3 | 1 |
| `[a]` case insensitive modifier | **yes** | 49 | 9 | 47 |
| `[a]` case sensitive modifier | **yes** | – | 27 | 66 |
| `:autofill` | read, no effect | 110 | 15 | 86 (part) |
| `::backdrop` | **yes** | 37 | 15.4 | 47 |
| `::backdrop` dialog | not tested | 32 | 15.4 | 98 |
| `::backdrop` fullscreen | not tested | 69 | 16.4 | 47 |
| `::backdrop` inherit from originating element † | not tested | 122 | 17.4 | 120 |
| `::backdrop` popover | not tested | 114 | 17 | 125 |
| `::before` | **yes** | 1 | 4 | 1.5 |
| `::before` animation and transition support | not tested | 26 | 7 | 4 |
| `::before` nested marker | **yes** | 135 | – | 143 |
| `:buffering` | read, no effect | 158 | 15.4 | 150 |
| `:checked` | **yes** | 1 | 3.1 | 1 |
| `::checkmark` | **yes** | 133 | 27 | – |
| `a > b` | **yes** | 1 | 1 | 1 |
| `.a` | **yes** | 1 | 1 | 1 |
| `::column` | **yes** | 135 | – | – |
| `::column` nested scroll-marker | no | 135 | – | – |
| `::cue` | **yes** | 26 | 7 | 55 |
| `::cue` selector argument | **yes** | 26 | 7 | – |
| `:default` | **yes** | 10 | 5 | 4 |
| `:defined` | **yes** | 54 | 10 | 63 |
| `a b` | **yes** | 1 | 1 | 1 |
| `::details-content` | **yes** | 131 | 18.4 | 143 |
| `:dir(ltr)` | **yes** | 120 | 16.4 | 49 |
| `:disabled` | **yes** | 1 | 3.1 | 1 |
| `:empty` | **yes** | 1 | 3.1 | 1 |
| `:enabled` | **yes** | 1 | 3.1 | 1 |
| `::field-content` | no | – | 27.2 | – |
| `::file-selector-button` | **yes** | 89 | 14.1 | 82 |
| `:first` | **yes** | 18 | 6 | 116 |
| `:first-child` | **yes** | 4 | 3.1 | 3 |
| `:first-child` no parent required | not tested | 57 | – | 52 |
| `::first-letter` | **yes** | 1 | 1 | 1 |
| `::first-letter` dutch ij digraph † | not tested | – | 27 | 87 |
| `::first-letter` svg text element † | not tested | – | – | 124 |
| `::first-line` | **yes** | 1 | 1 | 1 |
| `::first-line` svg text element † | not tested | – | – | 124 |
| `:first-of-type` | **yes** | 1 | 3.1 | 3.5 |
| `:focus` | **yes** | 1 | 1 | 1 |
| `:focus-visible` | **yes** | 86 | 15.4 | 85 |
| `:focus-within` | **yes** | 60 | 10.1 | 52 |
| `:focus-within` top-layer ancestor matching boundary | not tested | 149 | – | – |
| `:fullscreen` | **yes** | 71 | 16.4 | 64 |
| `:fullscreen` all elements | not tested | – | – | 43 |
| `:future` | read, no effect | 23 | 7 | – |
| `::grammar-error` | **yes** | 121 | 17.4 | – |
| `:has(a)` | **yes** | 105 | 15.4 | 121 |
| `:has-slotted` | no | – | – | 136 |
| `:heading` | no | – | 27 | 162 |
| `:heading(1)` | no | – | – | 162 |
| `::highlight(a)` | **yes** | 105 | 17.2 | 149 |
| `:host` | **yes** | 54 | 10 | 63 |
| `:host` has compound selector | not tested | 131 | 27 | – |
| `:host-context(a)` † | **yes** | 54 | – | – |
| `:host(a)` | **yes** | 54 | 10 | 63 |
| `:hover` | **yes** | 1 | 2 | 1 |
| `:hover` a elements | not tested | 1 | 2 | 1 |
| `:hover` all elements | not tested | 1 | 2 | 1 |
| `:hover` top-layer ancestor matching boundary | not tested | 149 | – | – |
| `#a` | **yes** | 1 | 1 | 1 |
| `:in-range` | **yes** | 10 | 5.1 | 29 |
| `:indeterminate` | **yes** | 1 | 3 | 2 |
| `:indeterminate` checkbox | not tested | 1 | 3 | 3.6 |
| `:indeterminate` progress | not tested | 6 | 5.1 | 6 |
| `:indeterminate` radio | not tested | 39 | 10 | 51 |
| `::interest-button` | no | 149 | – | – |
| `:interest-source` | no | 142 | – | – |
| `:interest-target` | no | 142 | – | – |
| `:invalid` | **yes** | 10 | 5 | 4 |
| `:invalid` form | not tested | 40 | 9 | 13 |
| `:is(a)` | **yes** | 88 | 14 | 78 |
| `:is(a)` forgiving selector list | not tested | 88 | 14 | 82 |
| `:lang(en)` | **yes** | 1 | 3.1 | 1 |
| `:lang(en)` argument list | no | – | 9 | 114 |
| `:lang(en)` wildcards | no | – | 9 | 114 |
| `:last-child` | **yes** | 1 | 3.1 | 1 |
| `:last-child` no parent required | not tested | 57 | – | 52 |
| `:last-of-type` | **yes** | 1 | 3.1 | 3.5 |
| `:left` | **yes** | 6 | 5 | – |
| `:link` | **yes** | 1 | 1 | 1 |
| `:link` not match link | not tested | 1 | 15 | 87 |
| `list` | not tested | 1 | 1 | 1 |
| `::marker` | **yes** | 86 | 27.3 | 68 |
| `::marker` animation and transition support | not tested | 86 | 14.1 | 80 |
| `::marker` counter support | not tested | – | – | 147 |
| `::marker` quotes support | not tested | – | – | 147 |
| `:modal` | **yes** | 105 | 15.6 | 103 |
| `:muted` | read, no effect | 158 | 15.4 | 150 |
| `namespace` | not tested | 1 | 3 | 1 |
| `:navigation-source` | no | 156 | – | – |
| `&` | **yes** | 120 | 17.2 | 117 |
| `&` at-scope | not tested | 143 | 26.2 | 142 |
| `a + b` | **yes** | 1 | 1 | 1 |
| `:not(a)` | **yes** | 1 | 3.1 | 1 |
| `:not(a)` selector list | **yes** | 88 | 9 | 84 |
| `:nth-child(1)` | **yes** | 1 | 3.1 | 3.5 |
| `:nth-child(1)` no parent required | not tested | 57 | – | 52 |
| `:nth-child(1)` of syntax | **yes** | 111 | 9 | 113 |
| `:nth-last-child(1)` | **yes** | 4 | 3.1 | 3.5 |
| `:nth-last-child(1)` no parent required | not tested | 57 | – | 52 |
| `:nth-last-child(1)` of syntax | **yes** | 111 | 9 | 113 |
| `:nth-last-of-type(1)` | **yes** | 4 | 3.1 | 3.5 |
| `:nth-of-type(1)` | **yes** | 1 | 3.1 | 3.5 |
| `:only-child` | **yes** | 2 | 3.1 | 1.5 |
| `:only-child` no parent required | not tested | 57 | 17 | 52 |
| `:only-of-type` | **yes** | 1 | 3.1 | 3.5 |
| `:open` | **yes** | 133 | 26.5 | 136 |
| `:optional` | **yes** | 10 | 5 | 4 |
| `:out-of-range` | **yes** | 10 | 5.1 | 29 |
| `::overscroll-backdrop` | no | flag | – | – |
| `::overscroll-closed` | no | flag | – | – |
| `::overscroll-open` | no | flag | – | – |
| `::part(a)` | **yes** | 73 | 13.1 | 72 |
| `:past` | read, no effect | 23 | 7 | – |
| `:paused` | read, no effect | 158 | 15.4 | 150 |
| `::picker(select)` | **yes** | 135 | 27 | – |
| `::picker-icon` | **yes** | 133 | 27 | – |
| `:picture-in-picture` | read, no effect | 110 | 13.1 | 153 |
| `::placeholder` | **yes** | 57 | 10.1 | 51 |
| `:placeholder-shown` | **yes** | 47 | 9 | 51 |
| `:placeholder-shown` non text types | not tested | 47 | 9 | 59 |
| `:playing` | read, no effect | 158 | 15.4 | 150 |
| `:popover-open` | **yes** | 114 | 17 | 125 |
| `:read-only` | **yes** | 1 | 4 | 78 |
| `:read-write` | **yes** | 1 | 4 | 78 |
| `:required` | **yes** | 10 | 5 | 4 |
| `:right` | **yes** | 6 | 5 | – |
| `:root` | **yes** | 1 | 1 | 1 |
| `:scope` | **yes** | 27 | 7 | 32 |
| `:scope` dom api | not tested | 27 | 7 | 32 |
| `::scroll-button(*)` | **yes** | 135 | – | – |
| `::scroll-button(*)` block-end | **yes** | 135 | – | – |
| `::scroll-button(*)` block-start | **yes** | 135 | – | – |
| `::scroll-button(*)` down | **yes** | 135 | – | – |
| `::scroll-button(*)` inline-end | **yes** | 135 | – | – |
| `::scroll-button(*)` inline-start | **yes** | 135 | – | – |
| `::scroll-button(*)` left | **yes** | 135 | – | – |
| `::scroll-button(*)` right | **yes** | 135 | – | – |
| `::scroll-button(*)` star | **yes** | 135 | – | – |
| `::scroll-button(*)` up | **yes** | 135 | – | – |
| `::scroll-marker` | **yes** | 135 | – | – |
| `::scroll-marker-group` | **yes** | 135 | – | – |
| `::search-text` | no | 144 | – | – |
| `:seeking` | read, no effect | 158 | 15.4 | 150 |
| `::selection` | **yes** | 1 | 1.1 | 62 |
| `::selection` text-decoration | not tested | 105 | – | – |
| `::slotted(a)` | **yes** | 50 | 10 | 63 |
| `::spelling-error` | **yes** | 121 | 17.4 | – |
| `:stalled` | read, no effect | 158 | 15.4 | 150 |
| `:state(a)` | **yes** | 125 | 17.4 | 126 |
| `a ~ b` | **yes** | 1 | 3 | 1 |
| `:target` | **yes** | 1 | 1.3 | 1 |
| `:target-after` | no | 142 | – | – |
| `:target-before` | no | 142 | – | – |
| `:target-current` | no | 135 | – | – |
| `::target-text` | **yes** | 89 | 18.2 | 131 |
| `a` | **yes** | 1 | 1 | 1 |
| `a` namespaces | not tested | 1 | 1.3 | 1 |
| `*` | **yes** | 1 | 1 | 1 |
| `*` namespaces | not tested | 1 | 1.3 | 1 |
| `:user-invalid` | **yes** | 119 | 16.5 | 88 |
| `:user-valid` | **yes** | 119 | 16.5 | 88 |
| `:valid` | **yes** | 10 | 5 | 4 |
| `:valid` form | not tested | 40 | 9 | 13 |
| `::view-transition` | **yes** | 109 | 18 | 144 |
| `::view-transition-group(*)` | **yes** | 109 | 18 | 144 |
| `::view-transition-group-children(*)` | **yes** | 140 | – | – |
| `::view-transition-image-pair(*)` | **yes** | 109 | 18 | 144 |
| `::view-transition-image-pair(*)` inherits animation timing properties | not tested | 140 | 26.2 | 144 |
| `::view-transition-new(*)` | **yes** | 109 | 18 | 144 |
| `::view-transition-new(*)` inherits animation timing properties | not tested | 140 | 26.2 | 144 |
| `::view-transition-old(*)` | **yes** | 109 | 18 | 144 |
| `::view-transition-old(*)` inherits animation timing properties | not tested | 140 | 26.2 | 144 |
| `:visited` | read, no effect | 1 | 1 | 1 |
| `:visited` not match link † | not tested | 1 | 15 | 87 |
| `:visited` privacy measures † | not tested | 6 | 5 | 4 |
| `:volume-locked` | read, no effect | 158 | 15.4 | 150 |
| `:where(a)` | **yes** | 88 | 14 | 78 |
| `:where(a)` forgiving selector list | not tested | 88 | 14 | 82 |
| `:xr-overlay` | no | 83 | – | – |

## Rules, descriptors, media features

| entry | here | Chrome | Safari | Firefox |
|---|---|---|---|---|
| `@apply` | not tested | flag | – | – |
| `@charset` | not tested | 2 | 4 | 1.5 |
| `@container` | **yes** | 105 | 16 | 110 |
| `@container` anchor position queries | not tested | 143 | – | – |
| `@container` anchor position queries: `fallback` | not tested | 143 | – | – |
| `@container` anchor position queries: `fallback`: any value | not tested | 143 | – | – |
| `@container` container-query optional | not tested | 148 | 26.4 | 149 |
| `@container` scroll-state queries | not tested | 133 | – | – |
| `@container` scroll-state queries: `scrollable` | not tested | 133 | – | – |
| `@container` scroll-state queries: `scrolled` | not tested | 144 | – | – |
| `@container` scroll-state queries: `snapped` | not tested | 133 | – | – |
| `@container` scroll-state queries: `stuck` | not tested | 133 | – | – |
| `@container` style queries for custom properties | **yes** | 111 | 18 | 151 |
| `@container` style queries for custom properties: range syntax | not tested | 142 | – | 151 |
| `@contents` | not tested | flag | – | – |
| `@counter-style` | **yes** | 91 | 17 | 33 |
| `@counter-style` `additive-symbols` | **yes** | 91 | 17 | 33 |
| `@counter-style` `fallback` | **yes** | 91 | 17 | 33 |
| `@counter-style` `negative` | **yes** | 91 | 17 | 33 |
| `@counter-style` `pad` | **yes** | 91 | 17 | 33 |
| `@counter-style` `prefix` | **yes** | 91 | 17 | 33 |
| `@counter-style` `range` | **yes** | 91 | 17 | 33 |
| `@counter-style` `speak-as` | **yes** | 91 | – | 33 |
| `@counter-style` `suffix` | **yes** | 91 | 17 | 33 |
| `@counter-style` `symbols` | **yes** | 91 (part) | 17 | 33 (part) |
| `@counter-style` `system` | **yes** | 91 | 17 | 33 |
| `@custom-media` | **yes** | – | – | flag |
| `@document` † | **yes** | – | – | 61 (`-moz-`) |
| `@font-face` | **yes** | 1 | 3.1 | 3.5 |
| `@font-face` OpenType CBDT CBLC | not tested | 66 | – | – |
| `@font-face` OpenType COLRv0 | not tested | 53 | 11.1 | 31 |
| `@font-face` OpenType COLRv1 | not tested | 98 | – | 107 |
| `@font-face` OpenType SBIX | not tested | 66 | 9.1 | – |
| `@font-face` OpenType SVG | not tested | – | 12.1 | 31 |
| `@font-face` SVG fonts † | not tested | – | 3.1 | – |
| `@font-face` `WOFF` | not tested | 6 | 5.1 | 3.5 |
| `@font-face` WOFF 2 | not tested | 36 | 10 | 39 |
| `@font-face` `ascent-override` | **yes** | 87 | 27.3 | 89 |
| `@font-face` `descent-override` | **yes** | 87 | 27.3 | 89 |
| `@font-face` `font-display` | **yes** | 60 | 11.1 | 58 |
| `@font-face` `font-family` | **yes** | 4 | 3.1 | 3.5 |
| `@font-face` `font-feature-settings` | **yes** | 140 | 10 | 34 |
| `@font-face` `font-stretch` | **yes** | 62 | 10.1 | 62 |
| `@font-face` `font-style` | **yes** | 4 | 3.1 | 3.5 |
| `@font-face` `font-variant` † | **yes** | 4 | 3.1 | 3.5 |
| `@font-face` `font-variation-settings` | **yes** | 140 | – | 62 |
| `@font-face` `font-weight` | **yes** | 4 | 3.1 | 3.5 |
| `@font-face` `font-width` | not tested | 154 | 18.4 | – |
| `@font-face` `line-gap-override` | **yes** | 87 | 27.3 | 89 |
| `@font-face` `size-adjust` | **yes** | 92 | 17 | 92 |
| `@font-face` `src` | **yes** | 4 | 3.1 | 3.5 |
| `@font-face` `src`: drop invalid item | not tested | 108 (part) | – | 109 |
| `@font-face` `src`: format keyword | not tested | 108 | 4 | 105 |
| `@font-face` `src`: format variations † | not tested | 66 | 11 | 62 |
| `@font-face` `src`: tech keyword | not tested | 108 | 17 | 107 |
| `@font-face` `unicode-range` | **yes** | 1 | 3.1 | 36 |
| `@font-feature-values` | **yes** | 111 | 9.1 | 34 |
| `@font-feature-values` `annotation` | **yes** | 111 | 9.1 | 34 |
| `@font-feature-values` `character-variant` | **yes** | 111 | 9.1 | 34 |
| `@font-feature-values` `historical-forms` † | **yes** | – | 9.1 | – |
| `@font-feature-values` `ornaments` | **yes** | 111 | 9.1 | 34 |
| `@font-feature-values` `styleset` | **yes** | 111 | 9.1 | 34 |
| `@font-feature-values` `stylistic` | **yes** | 111 | 9.1 | 34 |
| `@font-feature-values` `swash` | **yes** | 111 | 9.1 | 34 |
| `@font-palette-values` | **yes** | 101 | 15.4 | 107 |
| `@font-palette-values` `base-palette` | **yes** | 101 | 15.4 | 107 |
| `@font-palette-values` `font-family` | **yes** | 101 | 15.4 | 107 |
| `@font-palette-values` `override-colors` | **yes** | 101 | 15.4 | 107 |
| `@function` | **yes** | 139 | 27.3 | – |
| `@function` `result` | **yes** | 139 | 27.3 | – |
| `@import` | **yes** | 1 | 1 | 1 |
| `@import` `layer` | **yes** | 99 | 15.4 | 97 |
| `@import` `supports` | **yes** | 122 | 17.5 | 115 |
| `@keyframes` | **yes** | 43 | 9 | 16 |
| `@keyframes` ignore important declarations | not tested | 45 | 10.1 | 19 |
| `@keyframes` named range keyframes | not tested | 115 | 26 | – |
| `@layer` | **yes** | 99 | 15.4 | 97 |
| `@media` | **yes** | 1 | 3 | 1 |
| `@media` `-moz-device-pixel-ratio` † | **yes** | – | – | 4 |
| `@media` `-webkit-animation` † | **yes** | – | 4 | – |
| `@media` `-webkit-device-pixel-ratio` | **yes** | 1 | 3 | 63 |
| `@media` `-webkit-max-device-pixel-ratio` | **yes** | 1 | 3 | 63 |
| `@media` `-webkit-min-device-pixel-ratio` | **yes** | 1 | 3 | 63 |
| `@media` `-webkit-transform-2d` † | **yes** | – | 4 | – |
| `@media` `-webkit-transform-3d` | **yes** | 2 | 4 | 49 |
| `@media` `-webkit-transition` † | **yes** | – | 4 | – |
| `@media` `any-hover` | **yes** | 41 | 9 | 64 |
| `@media` `any-pointer` | **yes** | 41 | 9 | 64 |
| `@media` `aspect-ratio` | **yes** | 3 | 5 | 3.5 |
| `@media` `calc` | **yes** | 66 | 12 | 59 |
| `@media` `color` | **yes** | 1 | 3 | 2 |
| `@media` `color-gamut` | **yes** | 58 | 10 | 110 |
| `@media` `color-gamut`: `p3` | **yes** | 58 | 10 | 110 |
| `@media` `color-gamut`: `rec2020` | **yes** | 58 | 10 | 110 |
| `@media` `color-gamut`: `srgb` | **yes** | 58 | 10 | 110 |
| `@media` `color-index` | **yes** | 29 | 8 | – |
| `@media` `device-aspect-ratio` † | **yes** | 1 | 3 | 2 |
| `@media` `device-height` † | **yes** | 1 | 3 | 2 |
| `@media` `device-posture` | **yes** | 132 | – | – |
| `@media` `device-width` † | **yes** | 1 | 3 | 2 |
| `@media` `display-mode` | **yes** | 42 | 13 | 47 |
| `@media` `display-mode`: `browser` | **yes** | 42 | 13 | 47 |
| `@media` `display-mode`: `fullscreen` | **yes** | 47 | 13 (part) | 47 (part) |
| `@media` `display-mode`: `minimal-ui` | **yes** | 42 | 13 | 57 |
| `@media` `display-mode`: `picture-in-picture` | **yes** | 123 | – | 151 |
| `@media` `display-mode`: `standalone` | **yes** | 42 | 13 | 57 |
| `@media` `display-mode`: `window-controls-overlay` | **yes** | 105 | – | – |
| `@media` `display-state` | **yes** | flag | – | – |
| `@media` `dynamic-range` | **yes** | 98 | 13.1 | 100 |
| `@media` `forced-colors` | **yes** | 89 | 16 | 89 |
| `@media` `grid` | **yes** | 1 | 3 | 2 |
| `@media` `height` | **yes** | 1 | 3 | 2 |
| `@media` `horizontal-viewport-segments` | **yes** | 138 | – | – |
| `@media` `hover` | **yes** | 38 | 9 | 64 |
| `@media` `inverted-colors` | **yes** | – | 9.1 | flag |
| `@media` media features | not tested | 1 | 3 | 1 |
| `@media` media query values | not tested | 66 | – | 59 |
| `@media` `monochrome` | **yes** | 1 | 3 | 2 |
| `@media` `nested-queries` | **yes** | 26 | 7 | 11 |
| `@media` or syntax | **yes** | 104 | 16.4 | 64 |
| `@media` `orientation` | **yes** | 3 | 5 | 2 |
| `@media` `overflow-block` | **yes** | 113 | 17 | 66 |
| `@media` `overflow-inline` | **yes** | 113 | 17 | 66 |
| `@media` `pointer` | **yes** | 41 | 9 | 64 |
| `@media` `prefers-bold-text` | **yes** | flag | – | – |
| `@media` `prefers-color-scheme` | **yes** | 76 | 12.1 | 67 |
| `@media` `prefers-color-scheme`: `no-preference` † | **yes** | – | – | – |
| `@media` `prefers-color-scheme`: `respects-inherited-scheme` † | not tested | 129 | – | 105 |
| `@media` `prefers-color-scheme`: `respects-meta-color-scheme` | **yes** | – | – | – |
| `@media` `prefers-contrast` | **yes** | 96 | 14.1 | 101 |
| `@media` `prefers-reduced-data` | **yes** | flag | – | – |
| `@media` `prefers-reduced-motion` | **yes** | 74 | 10.1 | 63 |
| `@media` `prefers-reduced-transparency` | **yes** | 118 | – | flag |
| `@media` range syntax | **yes** | 104 | 16.4 | 102 |
| `@media` `resizable` | **yes** | flag | – | – |
| `@media` `resolution` | **yes** | 29 | 16 | 8 |
| `@media` `scan` | **yes** | 104 | 16.4 | 63 |
| `@media` `scripting` | **yes** | 120 | 17 | 113 |
| `@media` `update` | **yes** | 113 | 17 | 102 |
| `@media` `vertical-viewport-segments` | **yes** | 138 | – | – |
| `@media` `video-dynamic-range` | **yes** | flag | – | 100 |
| `@media` `width` | **yes** | 1 | 3 | 2 |
| `@mixin` | **yes** | flag | – | – |
| `@namespace` | **yes** | 1 | 1 | 1 |
| `@page` | **yes** | 2 | 18.2 | 19 |
| `@page` `bottom-center` | **yes** | 131 | – | – |
| `@page` `bottom-left` | **yes** | 131 | – | – |
| `@page` `bottom-left-corner` | **yes** | 131 | – | – |
| `@page` `bottom-right` | **yes** | 131 | – | – |
| `@page` `bottom-right-corner` | **yes** | 131 | – | – |
| `@page` `left-bottom` | **yes** | 131 | – | – |
| `@page` `left-middle` | **yes** | 131 | – | – |
| `@page` `left-top` | **yes** | 131 | – | – |
| `@page` `page-margin-safety` | not tested | 150 | – | – |
| `@page` `page-orientation` | **yes** | 85 | – | 122 |
| `@page` `right-bottom` | **yes** | 131 | – | – |
| `@page` `right-middle` | **yes** | 131 | – | – |
| `@page` `right-top` | **yes** | 131 | – | – |
| `@page` `size` | **yes** | 15 | 18.2 | 95 |
| `@page` `size`: `jis-b4` | **yes** | 83 | 18.2 | 95 |
| `@page` `size`: `jis-b5` | **yes** | 83 | 18.2 | 95 |
| `@page` `size`: `landscape` | **yes** | 15 | – | 95 |
| `@page` `size`: `portrait` | **yes** | 15 | – | 95 |
| `@page` `top-center` | **yes** | 131 | – | – |
| `@page` `top-left` | **yes** | 131 | – | – |
| `@page` `top-left-corner` | **yes** | 131 | – | – |
| `@page` `top-right` | **yes** | 131 | – | – |
| `@page` `top-right-corner` | **yes** | 131 | – | – |
| `@position-try` | **yes** | 125 | 26 | 147 |
| `@private` | **yes** | flag | – | – |
| `@property` | **yes** | 85 | 16.4 | 128 |
| `@property` `inherits` | **yes** | 85 | 16.4 | 128 |
| `@property` `initial-value` | **yes** | 85 | 16.4 | 128 |
| `@property` `syntax` | **yes** | 85 | 16.4 | 128 |
| `@scope` | **yes** | 118 | 26.4 | 146 |
| `@starting-style` | **yes** | 117 | 17.5 | 129 |
| `@supports` | **yes** | 28 | 9 | 22 |
| `@supports` `at-rule` | **yes** | 148 | 27.3 | 157 |
| `@supports` `font-format` | **yes** | 108 | 17 | 106 |
| `@supports` `font-tech` | **yes** | 108 | 17 | 106 |
| `@supports` `named-feature` | no | 150 | 27.3 | – |
| `@supports` `named-feature`: `anchor-position-follows-transforms` | not tested | 150 | 27.3 | – |
| `@supports` `named-feature`: `single-axis-scroll-container` | not tested | 154 | 27.3 | – |
| `@supports` `selector` | **yes** | 83 | 14.1 | 69 |
| `@view-transition` | **yes** | 126 | 18.2 | 162 |
| `@view-transition` `navigation` | **yes** | 126 | 18.2 | 162 |
| `@view-transition` `types` | **yes** | 126 | 18.2 | 162 |

## Functions, units, types

| entry | here | Chrome | Safari | Firefox |
|---|---|---|---|---|
| `-moz-image-rect` † | not tested | – | – | – |
| `abs` | **yes** | 138 | 15.4 | 118 |
| `acos` | **yes** | 111 | 15.4 | 108 |
| `anchor` | **yes** | 125 | 26 | 147 |
| `anchor` is animatable | not tested | 125 | 26 | – |
| `anchor-size` | **yes** | 125 | 26 | 147 |
| `anchor-size` inset margin | **yes** | 132 | 26 | 147 |
| `anchor-size` is animatable | not tested | 125 | 26 | – |
| `angle` | **yes** | 2 | 4 | 3.6 |
| `angle` `deg` | **yes** | 2 | 4 | 3.6 |
| `angle` `grad` | **yes** | 2 | 4 | 3.6 |
| `angle` `rad` | **yes** | 2 | 4 | 3.6 |
| `angle` `turn` | **yes** | 2 | 4 | 13 |
| `angle-percentage` | **yes** | 2 | 4 | 3.6 |
| `asin` | **yes** | 111 | 15.4 | 108 |
| `atan` | **yes** | 111 | 15.4 | 108 |
| `atan2` | **yes** | 111 | 15.4 | 108 |
| `attr` | **yes** | 2 | 3.1 | 1 |
| `attr` attr-name accepts namespaces | not tested | – | 27.3 | 155 |
| `attr` `declaration-value` | not tested | 133 | 18.4 | 119 |
| `attr` `fallback` | **yes** | 133 | 18.4 | 119 |
| `attr` `raw-string` | not tested | 136 | 27.3 | 155 |
| `attr` type function | **yes** | 133 | 27.3 | 155 |
| `attr` type function, `angle` | not tested | 133 | 27.3 | 155 |
| `attr` type function, `color` | not tested | 133 | 27.3 | 155 |
| `attr` type function, `custom-ident` | not tested | 133 | 27.3 | 155 |
| `attr` type function, `ident` | not tested | 133 | 27.3 | 155 |
| `attr` type function, `image` | not tested | 133 | 27.3 | 155 |
| `attr` type function, `integer` | not tested | 133 | 27.3 | 155 |
| `attr` type function, `length` | not tested | 133 | 27.3 | 155 |
| `attr` type function, `length-percentage` | not tested | 133 | 27.3 | 155 |
| `attr` type function, `number` | not tested | 133 | 27.3 | 155 |
| `attr` type function, `percentage` | not tested | 133 | 27.3 | 155 |
| `attr` type function, `resolution` | not tested | 133 | 27.3 | 155 |
| `attr` type function, `string` | not tested | 133 | 27.3 | 155 |
| `attr` type function, `time` | not tested | 133 | 27.3 | 155 |
| `attr` type function, `transform-function` | not tested | 133 | 27.3 | 155 |
| `basic-shape` | **yes** | 37 | 10.1 | 54 |
| `basic-shape` `animation` † | not tested | 37 | 10.1 | 54 |
| `basic-shape` `circle` | **yes** | 37 | 10.1 | 54 |
| `basic-shape` `circle`, `closest-corner` | **yes** | – | 18.4 | – |
| `basic-shape` `circle`, `farthest-corner` | **yes** | – | 18.4 | – |
| `basic-shape` `ellipse` | **yes** | 37 | 10.1 | 54 |
| `basic-shape` `ellipse`, `closest-corner` | not tested | – | 18.4 | – |
| `basic-shape` `ellipse`, `farthest-corner` | not tested | – | 18.4 | – |
| `basic-shape` `inset` | **yes** | 37 | 10.1 | 54 |
| `basic-shape` `path` | **yes** | 52 | 13.1 | 72 |
| `basic-shape` `path`, `clip-path` | not tested | 88 | 13.1 | 72 |
| `basic-shape` `path`, `d` | not tested | 52 | – | 97 |
| `basic-shape` `path`, `offset-path` | not tested | 56 | 16 | 72 |
| `basic-shape` `polygon` | **yes** | 37 | 10.1 | 54 |
| `basic-shape` `polygon`, `round` | **yes** | 150 | – | – |
| `basic-shape` `rect` | **yes** | 119 | 17.2 | 122 |
| `basic-shape` `shape` | **yes** | 135 | 18.4 | 148 |
| `basic-shape` `xywh` | **yes** | 119 | 17.2 | 122 |
| `blend-mode` | **yes** | 35 | 8 | 30 |
| `calc` | **yes** | 26 | 7 | 16 |
| `calc` color component | **yes** | 119 | 16.4 | 128 |
| `calc` gradient color stops | **yes** | 19 | 6 | 19 |
| `calc` `nested` | **yes** | 51 | 11 | 48 |
| `calc` number values | **yes** | 31 | 6 | 48 |
| `calc` typed division produces unitless number | **yes** | 140 | 26 | 158 |
| `calc-keyword` | **yes** | 99 | 15.4 | 108 |
| `calc-keyword` `NaN` | **yes** | 99 | 16 | 114 |
| `calc-keyword` `e` | **yes** | 110 | 15.4 | 108 |
| `calc-keyword` `infinity` | **yes** | 99 | 16 | 114 |
| `calc-keyword` `pi` | **yes** | 109 | 15.4 | 108 |
| `calc-mix` | no | – | 27.3 | – |
| `calc-size` | **yes** | 129 | – | – |
| `clamp` | **yes** | 79 | 13.1 | 75 |
| `color` | **yes** | 1 | 1 | 1 |
| `color` `alpha` | **yes** | 152 | 27 | 155 |
| `color` `color` | **yes** | 111 | 15 | 113 |
| `color` `color`, colorSpace parameter accepts display-p3-linear value | not tested | 144 | 26.2 | 146 |
| `color` `color`, mixed type parameters | not tested | 111 | 15 | 113 |
| `color` `color`, relative syntax | **yes** | 119 | 18 | 128 |
| `color` `color-mix` | **yes** | 111 | 16.2 | 113 |
| `color` `color-mix`, requires color interpolation method | not tested | – | – | – |
| `color` `color-mix`, variadic color arguments | not tested | – | 27 | 150 |
| `color` `contrast-color` | **yes** | 147 | 26 | 146 |
| `color` `currentcolor` | **yes** | 1 | 4 | 1.5 |
| `color` from currentcolor | **yes** | 131 | 18 | 133 |
| `color` `hsl` | **yes** | 1 | 3.1 | 1 |
| `color` `hsl`, alpha parameter | **yes** | 65 | 12.1 | 52 |
| `color` `hsl`, mixed type parameters | **yes** | 121 | 18 | 122 |
| `color` `hsl`, relative syntax | **yes** | 125 | 18 | 128 |
| `color` `hsl`, space separated parameters | **yes** | 65 | 12.1 | 52 |
| `color` `hsla` | **yes** | 1 | 3.1 | 1 |
| `color` `hwb` | **yes** | 101 | 15 | 96 |
| `color` `hwb`, mixed type parameters | **yes** | 121 | 18 | 122 |
| `color` `hwb`, relative syntax | **yes** | 125 | 18 | 128 |
| `color` `lab` | **yes** | 111 | 15 | 113 |
| `color` `lab`, mixed type parameters | **yes** | 116 | 16.2 | 113 |
| `color` `lab`, relative syntax | **yes** | 119 | 16.4 | 128 |
| `color` `lch` | **yes** | 111 | 15 | 113 |
| `color` `lch`, mixed type parameters | **yes** | 116 | 16.2 | 113 |
| `color` `lch`, relative syntax | **yes** | 119 | 18 | 128 |
| `color` `light-dark` | **yes** | 123 | 17.5 | 120 |
| `color` `light-dark`, image value | not tested | 150 | 27 | 150 |
| `color` `named-color` | **yes** | 1 | 1 | 1 |
| `color` `named-color`, `rebeccapurple` | not tested | 38 | 9 | 33 |
| `color` `named-color`, `transparent` | not tested | 1 | 3.1 | 3 |
| `color` `oklab` | **yes** | 111 | 15.4 | 113 |
| `color` `oklab`, mixed type parameters | **yes** | 116 | 16.2 | 113 |
| `color` `oklab`, relative syntax | **yes** | 122 | 16.4 | 128 |
| `color` `oklch` | **yes** | 111 | 15.4 | 113 |
| `color` `oklch`, mixed type parameters | **yes** | 116 | 16.2 | 113 |
| `color` `oklch`, relative syntax | **yes** | 122 | 18 | 128 |
| `color` `rgb` | **yes** | 1 | 1 | 1 |
| `color` `rgb`, alpha parameter | **yes** | 65 | 12.1 | 52 |
| `color` `rgb`, float values | **yes** | 66 | 12.1 | 52 |
| `color` `rgb`, mixed type parameters | **yes** | 122 | 18 | 113 |
| `color` `rgb`, relative syntax | **yes** | 122 | 18 | 128 |
| `color` `rgb`, space separated parameters | **yes** | 65 | 12.1 | 52 |
| `color` rgb hexadecimal notation | **yes** | 1 | 1 | 1 |
| `color` rgb hexadecimal notation, alpha hexadecimal notation | **yes** | 62 | 10 | 49 |
| `color` `system-color` | **yes** | 1 | 1 | 1 |
| `color` `system-color`, `accentcolor` | not tested | 149 | 16.5 | 103 |
| `color` `system-color`, `accentcolortext` | not tested | 149 | 16.5 | 103 |
| `color` `system-color`, `buttonborder` | not tested | 101 | – | 109 |
| `color` `system-color`, `mark` | not tested | 102 | – | 109 |
| `color` `system-color`, `marktext` | not tested | 102 | – | 109 |
| `color` `transparent` | **yes** | 1 | 1 | 1 |
| `corner-shape-value` | **yes** | 139 | 27.3 | – |
| `corner-shape-value` `bevel` | **yes** | 139 | 27.3 | – |
| `corner-shape-value` `notch` | **yes** | 139 | 27.3 | – |
| `corner-shape-value` `round` | **yes** | 139 | 27.3 | – |
| `corner-shape-value` `scoop` | **yes** | 139 | 27.3 | – |
| `corner-shape-value` `square` | **yes** | 139 | 27.3 | – |
| `corner-shape-value` `squircle` | **yes** | 139 | 27.3 | – |
| `corner-shape-value` `superellipse` | **yes** | 139 | 27.3 | – |
| `cos` | **yes** | 111 | 15.4 | 108 |
| `counter` | **yes** | 1 | 3 | 1 |
| `counters` | **yes** | 1 | 3 | 1.5 |
| `dashed-function` | **yes** | 139 | 27.3 | – |
| `dimension` | **yes** | 1 | 1 | 1 |
| `dynamic-range-limit-mix` | read, no effect | 136 | – | – |
| `easing-function` | **yes** | 4 | 3.1 | 4 |
| `easing-function` `cubic-bezier` | **yes** | 16 | 6 | 4 |
| `easing-function` `linear-function` | **yes** | 113 | 17.2 | 112 |
| `easing-function` `steps` | **yes** | 8 | 5.1 | 4 |
| `easing-function` `steps`, `jump` | not tested | 77 | 14 | 65 |
| `env` | **yes** | 69 | 11.1 | 65 |
| `env` `keyboard-inset-bottom` | **yes** | 94 | – | – |
| `env` `keyboard-inset-height` | **yes** | 94 | – | – |
| `env` `keyboard-inset-left` | **yes** | 94 | – | – |
| `env` `keyboard-inset-right` | **yes** | 94 | – | – |
| `env` `keyboard-inset-top` | **yes** | 94 | – | – |
| `env` `keyboard-inset-width` | **yes** | 94 | – | – |
| `env` nested references | not tested | – | – | 161 |
| `env` `preferred-text-scale` | no | 138 | – | – |
| `env` `safe-area-inset-bottom` | **yes** | 69 | 11 | 65 |
| `env` `safe-area-inset-left` | **yes** | 69 | 11 | 65 |
| `env` `safe-area-inset-right` | **yes** | 69 | 11 | 65 |
| `env` `safe-area-inset-top` | **yes** | 69 | 11 | 65 |
| `env` `titlebar-area-height` | not tested | 93 | – | – |
| `env` `titlebar-area-width` | not tested | 93 | – | – |
| `env` `titlebar-area-x` | not tested | 93 | – | – |
| `env` `titlebar-area-y` | not tested | 93 | – | – |
| `env` `viewport-segment-bottom` | not tested | 138 | – | – |
| `env` `viewport-segment-height` | not tested | 138 | – | – |
| `env` `viewport-segment-left` | not tested | 138 | – | – |
| `env` `viewport-segment-right` | not tested | 138 | – | – |
| `env` `viewport-segment-top` | not tested | 138 | – | – |
| `env` `viewport-segment-width` | not tested | 138 | – | – |
| `exp` | **yes** | 120 | 15.4 | 118 |
| `filter-function` | **yes** | 18 | 6 | 35 |
| `filter-function` `blur` | **yes** | 18 | 6 | 35 |
| `filter-function` `brightness` | **yes** | 18 | 6 | 35 |
| `filter-function` `contrast` | **yes** | 18 | 6 | 35 |
| `filter-function` `drop-shadow` | **yes** | 18 | 6 | 35 |
| `filter-function` `grayscale` | **yes** | 18 | 6 | 35 |
| `filter-function` `hue-rotate` | **yes** | 18 | 6 | 35 |
| `filter-function` `invert` | **yes** | 18 | 6 | 35 |
| `filter-function` `opacity` | **yes** | 18 | 6 | 35 |
| `filter-function` `saturate` | **yes** | 18 | 6 | 35 |
| `filter-function` `sepia` | **yes** | 18 | 6 | 35 |
| `flex` | **yes** | 29 | 10.1 | 40 |
| `global_keywords` | not tested | 1 | 1 | 1 |
| `global_keywords` `inherit` | **yes** | 1 | 1 | 1 |
| `global_keywords` `initial` | **yes** | 1 | 1.2 | 19 |
| `global_keywords` `revert` | **yes** | 84 | 9.1 | 67 |
| `global_keywords` `revert-layer` | **yes** | 99 | 15.4 | 97 |
| `global_keywords` `revert-rule` | **yes** | 148 | 27 | 150 |
| `global_keywords` `unset` | **yes** | 41 | 9.1 | 27 |
| `gradient` | **yes** | 26 | 7 | 3.6 |
| `gradient` `conic-gradient` | **yes** | 69 | 12.1 | 83 |
| `gradient` `conic-gradient`, `doubleposition` | **yes** | 72 | 12.1 | 83 |
| `gradient` `conic-gradient`, hue interpolation method | **yes** | 111 | 16.2 | 127 |
| `gradient` `conic-gradient`, interpolation color space | **yes** | 111 | 16.2 | 127 |
| `gradient` `conic-gradient`, single color stop | **yes** | 135 | 18.4 | 136 |
| `gradient` `linear-gradient` | **yes** | 26 | 7 | 16 |
| `gradient` `linear-gradient`, `doubleposition` | **yes** | 71 | 12.1 | 64 |
| `gradient` `linear-gradient`, hue interpolation method | **yes** | 111 | 16.2 | 127 |
| `gradient` `linear-gradient`, interpolation color space | **yes** | 111 | 16.2 | 127 |
| `gradient` `linear-gradient`, interpolation hints | **yes** | 40 | 7 | 36 |
| `gradient` `linear-gradient`, premultiplied gradients | not tested | 29 | 15 | 36 |
| `gradient` `linear-gradient`, single color stop | **yes** | 135 | 18.4 | 136 |
| `gradient` `linear-gradient`, `to` | **yes** | 26 | 7 | 10 |
| `gradient` `linear-gradient`, unitless 0 angle | **yes** | 26 | 7 | 55 |
| `gradient` `radial-gradient` | **yes** | 26 | 7 | 16 |
| `gradient` `radial-gradient`, `at` | **yes** | 26 | 7 | 10 |
| `gradient` `radial-gradient`, `doubleposition` | **yes** | 71 | 12.1 | 64 |
| `gradient` `radial-gradient`, hue interpolation method | **yes** | 111 | 16.2 | 127 |
| `gradient` `radial-gradient`, interpolation color space | **yes** | 111 | 16.2 | 127 |
| `gradient` `radial-gradient`, interpolation hints | **yes** | 40 | 7 | 36 |
| `gradient` `radial-gradient`, premultiplied gradients | not tested | 29 | 15 | 36 |
| `gradient` `radial-gradient`, single color stop | **yes** | 135 | 18.4 | 136 |
| `gradient` `repeating-conic-gradient` | **yes** | 69 | 12.1 | 83 |
| `gradient` `repeating-conic-gradient`, hue interpolation method | **yes** | 111 | 16.2 | 127 |
| `gradient` `repeating-conic-gradient`, interpolation color space | **yes** | 111 | 16.2 | 127 |
| `gradient` `repeating-conic-gradient`, single color stop | **yes** | 135 | 18.4 | 136 |
| `gradient` `repeating-linear-gradient` | **yes** | 26 | 7 | 16 |
| `gradient` `repeating-linear-gradient`, `doubleposition` | **yes** | 71 | 12.1 | 64 |
| `gradient` `repeating-linear-gradient`, hue interpolation method | **yes** | 111 | 16.2 | 127 |
| `gradient` `repeating-linear-gradient`, interpolation color space | **yes** | 111 | 16.2 | 127 |
| `gradient` `repeating-linear-gradient`, interpolation hints | **yes** | 40 | 7 | 36 |
| `gradient` `repeating-linear-gradient`, single color stop | **yes** | 135 | 18.4 | 136 |
| `gradient` `repeating-linear-gradient`, `to` | **yes** | 26 | 7 | 10 |
| `gradient` `repeating-linear-gradient`, unitless 0 angle | **yes** | 26 | 7 | 55 |
| `gradient` `repeating-radial-gradient` | **yes** | 26 | 7 | 16 |
| `gradient` `repeating-radial-gradient`, `at` | **yes** | 26 | 7 | 16 |
| `gradient` `repeating-radial-gradient`, `doubleposition` | **yes** | 71 | 12.1 | 64 |
| `gradient` `repeating-radial-gradient`, hue interpolation method | **yes** | 111 | 16.2 | 127 |
| `gradient` `repeating-radial-gradient`, interpolation color space | **yes** | 111 | 16.2 | 127 |
| `gradient` `repeating-radial-gradient`, interpolation hints | **yes** | 40 | 7 | 36 |
| `gradient` `repeating-radial-gradient`, single color stop | **yes** | 135 | 18.4 | 136 |
| `hypot` | **yes** | 120 | 15.4 | 118 |
| `ident` | not tested | – | 27.3 | 163 |
| `if` | **yes** | 137 | 27.3 | – |
| `if` `style` | **yes** | 137 | 27.3 | – |
| `if` `style`, range syntax | not tested | 142 | 27.3 | – |
| `image` | **yes** | 1 | 1 | 1 |
| `image` `cross-fade` | no | 17 (`-webkit-`) | 10 | – |
| `image` `element` | no | – | – | 57 (`-moz-`) |
| `image` `filter` | no | – | 9.1 | – |
| `image` `image-set` | **yes** | 113 | 17 | 89 |
| `image` `paint` | no | 65 | – | – |
| `inherit` | no | – | 27.3 | – |
| `integer` | **yes** | 1 | 1 | 1 |
| `length` | **yes** | 1 | 1 | 1 |
| `length` `Q` | **yes** | 63 | 13.1 | 49 |
| `length` `cap` | **yes** | 118 | 17.2 | 97 |
| `length` `ch` | **yes** | 27 | 7 | 1 |
| `length` container query length units | **yes** | 105 | 16 | 110 |
| `length` `em` | **yes** | 1 | 1 | 1 |
| `length` `ex` | **yes** | 1 | 1 | 1 |
| `length` `ic` | **yes** | 106 | 15.4 | 97 |
| `length` `lh` | **yes** | 109 | 16.4 | 120 |
| `length` `rcap` | **yes** | 118 | 17.2 | 147 |
| `length` `rch` | **yes** | 111 | 17.2 | 147 |
| `length` `rem` | **yes** | 4 | 5 | 3.6 |
| `length` `rex` | **yes** | 111 | 17.2 | 147 |
| `length` `ric` | **yes** | 111 | 17.2 | 147 |
| `length` `rlh` | **yes** | 111 | 16.4 | 120 |
| `length` `vb` | **yes** | 108 | 15.4 | 101 |
| `length` `vh` | **yes** | 20 | 6 | 19 |
| `length` `vi` | **yes** | 108 | 15.4 | 101 |
| `length` viewport percentage units dynamic | **yes** | 108 | 15.4 | 101 |
| `length` viewport percentage units large | **yes** | 108 | 15.4 | 101 |
| `length` viewport percentage units small | **yes** | 108 | 15.4 | 101 |
| `length` `vmax` | **yes** | 26 | 7 | 19 |
| `length` `vmin` | **yes** | 26 | 7 | 19 |
| `length` `vw` | **yes** | 20 | 6 | 19 |
| `length-percentage` | **yes** | 1 | 1 | 1 |
| `line-style` | **yes** | 1 | 1 | 1 |
| `line-width` | **yes** | 1 | 1 | 1 |
| `log` | **yes** | 120 | 15.4 | 118 |
| `max` | **yes** | 79 | 11.1 | 75 |
| `min` | **yes** | 79 | 11.1 | 75 |
| `mod` | **yes** | 125 | 15.4 | 118 |
| `mod` mixed type parameters | **yes** | 125 | 17.2 | 118 |
| `number` | **yes** | 1 | 1 | 1 |
| `number` scientific notation | **yes** | 43 | 10.1 | 29 |
| `overflow` | **yes** | 1 | 1 | 1 |
| `overflow` `clip` | **yes** | 90 | 16 | 81 |
| `overflow` `overlay` † | **yes** | 114 | 12 | 112 |
| `param` | not tested | – | – | – |
| `percentage` | **yes** | 1 | 1 | 1 |
| `position` | **yes** | 1 | 1 | 1 |
| `position` four value syntax | **yes** | 25 | 7 | 13 |
| `position` keyword value syntax | **yes** | 1 | 1 | 1 |
| `pow` | **yes** | 120 | 15.4 | 118 |
| `progress` | **yes** | 138 | 26 | 155 |
| `progress` `no-clamp` | no | – | – | 155 |
| `random` | no | 156 | 26.2 | 161 |
| `random` `auto` | no | 156 | 26.2 | 161 |
| `random` `dashed-ident` | no | 156 | 26.2 | 161 |
| `random` `element-scoped` | no | 156 | 26.2 | 161 |
| `random` `fixed` | no | 156 | 26.2 | 161 |
| `random` `property-index-scoped` | not tested | 156 | 27.3 | 161 |
| `random` `property-scoped` | not tested | 156 | 27.3 | 161 |
| `random` `step` | no | 156 | 26.2 | 161 |
| `random-item` | no | – | 27.3 | – |
| `ratio` | **yes** | 3 | 5 | 3.5 |
| `ratio` number value | not tested | – | – | 78 |
| `ray` | **yes** | 116 | 16 | 122 |
| `ray` `position` | **yes** | 116 | 17.2 | 122 |
| `ray` `size` | **yes** | 116 | 17 | 122 |
| `rem` | **yes** | 125 | 15.4 | 118 |
| `rem` mixed type parameters | **yes** | 125 | 17.2 | 118 |
| `resolution` | **yes** | 29 | 16 | 8 |
| `resolution` `dpcm` | **yes** | 29 | 16 | 8 |
| `resolution` `dpi` | **yes** | 29 | 16 | 8 |
| `resolution` `dppx` | **yes** | 29 | 16 | 16 |
| `resolution` `x` | **yes** | 68 | 16 | 62 |
| `round` | **yes** | 125 | 15.4 | 118 |
| `round` mixed type parameters | **yes** | 125 | 17.2 | 118 |
| `shape` † | **yes** | 1 | 1.3 | 1 |
| `shape` `rect` † | **yes** | 1 | 1.3 | 1 |
| `sibling-count` | **yes** | 138 | 26.2 | 154 |
| `sibling-index` | **yes** | 138 | 26.2 | 154 |
| `sign` | **yes** | 138 | 15.4 | 118 |
| `sign` typed division produces unitless number | **yes** | 140 | 26 | 158 |
| `sin` | **yes** | 111 | 15.4 | 108 |
| `sqrt` | **yes** | 120 | 15.4 | 118 |
| `string` | **yes** | 1 | 1 | 1 |
| `string` unicode escaped characters | not tested | 1 | 1 | 1 |
| `superellipse` | **yes** | 139 | 27.3 | – |
| `tan` | **yes** | 111 | 15.4 | 108 |
| `text-edge` | **yes** | 133 | 18.2 | 154 |
| `text-edge` `alphabetic` | not tested | 133 | 18.2 | 154 |
| `text-edge` `cap` | **yes** | 133 | 18.2 | 154 |
| `text-edge` `ex` | **yes** | 133 | 18.2 | 154 |
| `text-edge` `ideographic` | no | – | – | 154 |
| `text-edge` `ideographic-ink` | no | – | – | 154 |
| `text-edge` `text` | **yes** | 133 | 18.2 | 154 |
| `time` | **yes** | 1 | 3.1 | 4 |
| `timeline-range-name` | not tested | 119 | 26 | 159 |
| `timeline-range-name` `scroll` | not tested | 147 | 26.5 | 159 |
| `transform-function` | **yes** | 1 | 3.1 | 3.5 |
| `transform-function` `matrix` | **yes** | 1 | 3.1 | 3.5 |
| `transform-function` `matrix3d` | **yes** | 12 | 4 | 10 |
| `transform-function` `perspective` | **yes** | 12 | 4 | 10 |
| `transform-function` `perspective`, `none` | not tested | 97 | 15.4 | 93 |
| `transform-function` `rotate` | **yes** | 1 | 3.1 | 3.5 |
| `transform-function` `rotate3d` | **yes** | 12 | 4 | 10 |
| `transform-function` `rotateX` | **yes** | 12 | 4 | 10 |
| `transform-function` `rotateY` | **yes** | 12 | 4 | 10 |
| `transform-function` `rotateZ` | **yes** | 12 | 4 | 10 |
| `transform-function` `scale` | **yes** | 1 | 3.1 | 3.5 |
| `transform-function` `scale3d` | **yes** | 12 | 4 | 10 |
| `transform-function` `scaleX` | **yes** | 1 | 3.1 | 3.5 |
| `transform-function` `scaleY` | **yes** | 1 | 3.1 | 3.5 |
| `transform-function` `scaleZ` | **yes** | 12 | 4 | 10 |
| `transform-function` `skew` | **yes** | 1 | 3.1 | 3.5 |
| `transform-function` `skewX` | **yes** | 1 | 3.1 | 3.5 |
| `transform-function` `skewY` | **yes** | 1 | 3.1 | 3.5 |
| `transform-function` `translate` | **yes** | 1 | 3.1 | 3.5 |
| `transform-function` `translate3d` | **yes** | 12 | 4 | 10 |
| `transform-function` `translateX` | **yes** | 1 | 3.1 | 3.5 |
| `transform-function` `translateY` | **yes** | 1 | 3.1 | 3.5 |
| `transform-function` `translateZ` | **yes** | 12 | 4 | 10 |
| `type` | not tested | 139 | 27.3 | – |
| `url` | **yes** | 1 | 1 | 1 |
| `url` `cross-origin` | **yes** | 150 | 26.2 | – |
| `url` `integrity` | **yes** | 150 | – | – |
| `url` `referrer-policy` | **yes** | 150 | 26.2 | – |
| `var` | **yes** | 49 | 9.1 | 31 |
| `var` nested references | not tested | – | 27.3 | 161 |
