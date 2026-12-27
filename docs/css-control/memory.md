# What each element and property holds in memory

Made by `memory.py` on 2026-12-27 00:59: the engine's own bytes for 2000 boxes with it, less the same boxes without, to some 5 bytes a box. Neither the scripts' engine nor the graphics card is in it.

An empty page: 2.43 MB. An empty `div` of its own, with its place in the layout: **3555 bytes**.

## Elements, each in such a box

| element | bytes |
|---|---:|
| details | 17742 |
| select of 3 options | 17008 |
| table of 1 cell | 15624 |
| ul of 1 li | 13086 |
| button | 11482 |
| input text | 10203 |
| div with 100 letters | 9804 |
| textarea | 8666 |
| a with a text | 7424 |
| h2 with a text | 6784 |
| div with a text | 6690 |
| img not found | 6664 |
| p with a text | 6648 |
| b with a text | 6423 |
| svg with a path | 6291 |
| label | 6286 |
| span with a text | 6281 |
| input range | 5259 |
| canvas | 5201 |
| svg empty | 5175 |
| input checkbox | 5112 |
| hr | 4839 |
| progress | 4755 |
| meter | 4740 |
| 5 data- attributes | 3822 |
| style attribute | 3644 |
| 10 classes | 3628 |
| div | 3544 |
| br | 3408 |
| text alone (in the div) | 3293 |
| img of 1 px | 970 |

## Effects

| effect | bytes a box |
|---|---:|
| animation | 12148 |
| ::before | 5342 |
| grid | 3455 |
| 4 backgrounds | 3093 |
| flex | 2606 |
| transform | 2097 |
| gradient | 1793 |
| transition | 1604 |
| backdrop-filter | 1552 |
| position: absolute | 1552 |
| mask | 1478 |
| filter: blur | 1447 |
| clip-path | 1342 |
| box-shadow | 1232 |
| columns | 1201 |
| overflow: auto | 152 |
| overflow: hidden | 110 |
| radius | 68 |
| 5 custom properties | 5 |

## Properties

| property | value | bytes a box |
|---|---|---:|
| `rotate` | `48deg` | 3712 |
| `scale` | `0` | 3712 |
| `display` | `-webkit-box` | 2606 |
| `font-variant` | `all-petite-caps` | 2553 |
| `font-variant-caps` | `all-petite-caps` | 2553 |
| `anchor-name` | `--nom` | 2543 |
| `transform` | `translate(10px, 20%)` | 2097 |
| `offset-path` | `url("data:image/gif;base64,R0lGODlhAQABAAAAACw=")` | 2076 |
| `-webkit-border-before-style` | `dashed` | 1866 |
| `border-top-style` | `dashed` | 1866 |
| `border-block-end-style` | `dashed` | 1861 |
| `border-block-start-style` | `dashed` | 1861 |
| `-webkit-border-after-style` | `dashed` | 1856 |
| `border-bottom-style` | `dashed` | 1856 |
| `border-block-style` | `solid dashed` | 1762 |
| `translate` | `0` | 1657 |
| `transition` | `1.2s` | 1610 |
| `transition-delay` | `1.2s` | 1604 |
| `transition-duration` | `1.2s` | 1604 |
| `border-image` | `url("data:image/gif;base64,R0lGODlhAQABAAAAACw=")` | 1578 |
| `position` | `absolute` | 1552 |
| `border-image-source` | `url("data:image/gif;base64,R0lGODlhAQABAAAAACw=")` | 1510 |
| `border-shape` | `circle(10px at 5px 6px)` | 1478 |
| `position-anchor` | `--nom` | 1468 |
| `float` | `inline-end` | 1452 |
| `mask-image` | `url("data:image/gif;base64,R0lGODlhAQABAAAAACw=")` | 1395 |
| `-webkit-logical-height` | `0` | 1368 |
| `-webkit-max-logical-height` | `0` | 1368 |
| `height` | `0` | 1368 |
| `max-block-size` | `0` | 1368 |
| `block-size` | `0` | 1363 |
| `max-height` | `0` | 1363 |
| `background-image` | `url("data:image/gif;base64,R0lGODlhAQABAAAAACw=")` | 1321 |
| `outline-style` | `auto` | 1248 |
| `border-inline-style` | `solid dashed` | 1206 |
| `grid-area` | `1` | 1206 |
| `grid-column` | `1` | 1206 |
| `grid-column-end` | `1` | 1206 |
| `grid-row` | `1` | 1206 |
| `grid-row-start` | `1` | 1206 |
| `-webkit-border-end-style` | `dashed` | 1201 |
| `-webkit-border-start-style` | `dashed` | 1201 |
| `border-inline-end-style` | `dashed` | 1201 |
| `border-inline-start-style` | `dashed` | 1201 |
| `border-left-style` | `dashed` | 1201 |
| `border-right-style` | `dashed` | 1201 |
| `column-count` | `1` | 1201 |
| `grid-column-start` | `1` | 1201 |
| `grid-row-end` | `1` | 1201 |
| `backdrop-filter` | `url("data:image/gif;base64,R0lGODlhAQABAAAAACw=")` | 1195 |
| `border-style` | `solid dashed` | 1174 |
| `perspective` | `0` | 1164 |
| `scroll-snap-align` | `center center` | 1153 |
| `scroll-snap-type` | `x mandatory` | 1153 |
| `box-shadow` | `10px 20px` | 1148 |
| `column-height` | `0` | 1138 |
| `transform-style` | `preserve-3d` | 1096 |
| `backface-visibility` | `hidden` | 1059 |
| `-webkit-column-break-after` | `always` | 1028 |
| `-webkit-column-break-before` | `always` | 1028 |
| `-webkit-column-break-inside` | `avoid` | 1028 |
| `box-decoration-break` | `clone` | 1028 |
| `break-after` | `column` | 1028 |
| `break-before` | `column` | 1028 |
| `break-inside` | `avoid` | 1028 |
| `column-span` | `all` | 1028 |
| `page-break-after` | `always` | 1028 |
| `page-break-before` | `always` | 1028 |
| `page-break-inside` | `avoid` | 1028 |
| `z-index` | `0` | 1012 |
| `mix-blend-mode` | `color` | 991 |
| `opacity` | `0` | 975 |
| `background-clip` | `border-box, content-box` | 949 |
| `app-region` | `drag` | 944 |
| `counter-increment` | `red` | 215 |
| `counter-reset` | `red` | 215 |
| `text-emphasis-style` | `"a"` | 184 |
| `container-type` | `size` | 157 |
| `overflow` | `auto auto` | 152 |
| `overflow-block` | `scroll` | 152 |
| `overflow-inline` | `scroll` | 152 |
| `overflow-x` | `scroll` | 152 |
| `overflow-y` | `scroll` | 152 |
| `-webkit-text-fill-color` | `red` | 131 |
| `accent-color` | `red` | 131 |
| `caret-color` | `red` | 131 |
| `column-rule-color` | `red` | 131 |
| `scrollbar-color` | `red blue` | 131 |
| `text-decoration-color` | `red` | 131 |
| `text-emphasis` | `red` | 131 |
| `text-emphasis-color` | `red` | 131 |
| `fill` | `red` | 126 |
| `flood-color` | `red` | 126 |
| `font` | `10px auto` | 126 |
| `lighting-color` | `red` | 126 |
| `stop-color` | `red` | 126 |
| `stroke` | `red` | 126 |
| `font-style` | `italic` | 121 |
| `content-visibility` | `auto` | 115 |
| `filter` | `url("data:image/gif;base64,R0lGODlhAQABAAAAACw=")` | 110 |
| `background-color` | `red` | 89 |
| `counter-set` | `red` | 89 |
| `writing-mode` | `sideways-lr` | 89 |
| `font-size-adjust` | `0` | 79 |
| `mask` | `0` | 79 |
| `text-shadow` | `10px 20px` | 79 |
| `background-position` | `0` | 73 |
| `clip-path` | `url("data:image/gif;base64,R0lGODlhAQABAAAAACw=")` | 73 |
| `flood-opacity` | `0` | 73 |
| `mask-position` | `0` | 73 |
| `shape-image-threshold` | `1` | 73 |
| `shape-outside` | `url("data:image/gif;base64,R0lGODlhAQABAAAAACw=")` | 73 |
| `text-decoration` | `0` | 73 |
| `text-size-adjust` | `24%` | 73 |
| `-webkit-text-stroke` | `12px` | 68 |
| `aspect-ratio` | `0` | 68 |
| `background-position-x` | `0` | 68 |
| `background-position-y` | `0` | 68 |
| `background-size` | `0` | 68 |
| `border-bottom-left-radius` | `12px` | 68 |
| `border-bottom-right-radius` | `12px` | 68 |
| `border-image-outset` | `1` | 68 |
| `border-image-slice` | `0` | 68 |
| `border-image-width` | `0` | 68 |
| `border-radius` | `12px` | 68 |
| `border-spacing` | `12px` | 68 |
| `border-top-left-radius` | `12px` | 68 |
| `border-top-right-radius` | `12px` | 68 |
| `column-rule` | `0` | 68 |
| `column-rule-width` | `0` | 68 |
| `column-width` | `0` | 68 |
| `columns` | `0` | 68 |
| `contain-intrinsic-height` | `0` | 68 |
| `contain-intrinsic-width` | `0` | 68 |
| `corner-bottom-left-shape` | `bevel` | 68 |
| `corner-bottom-right-shape` | `bevel` | 68 |
| `corner-top-left-shape` | `bevel` | 68 |
| `corner-top-right-shape` | `bevel` | 68 |
| `fill-opacity` | `0` | 68 |
| `flex` | `0` | 68 |
| `flex-basis` | `0` | 68 |
| `flex-grow` | `1` | 68 |
| `flex-shrink` | `0` | 68 |
| `font-stretch` | `24%` | 68 |
| `font-variation-settings` | `"wght" 700` | 68 |
| `font-weight` | `1` | 68 |
| `mask-size` | `0` | 68 |
| `math-depth` | `1` | 68 |
| `object-position` | `0` | 68 |
| `order` | `1` | 68 |
| `orphans` | `1` | 68 |
| `outline` | `0` | 68 |
| `outline-offset` | `12px` | 68 |
| `outline-width` | `0` | 68 |
| `perspective-origin` | `0` | 68 |
| `shape-margin` | `12px` | 68 |
| `stop-opacity` | `0` | 68 |
| `stroke-dasharray` | `0` | 68 |
| `stroke-dashoffset` | `1` | 68 |
| `stroke-miterlimit` | `0` | 68 |
| `stroke-opacity` | `0` | 68 |
| `stroke-width` | `0` | 68 |
| `tab-size` | `0` | 68 |
| `text-decoration-thickness` | `0` | 68 |
| `text-indent` | `12px` | 68 |
| `text-underline-offset` | `0` | 68 |
| `vertical-align` | `0` | 68 |
| `widows` | `1` | 68 |
| `word-spacing` | `12px` | 68 |
| `-webkit-border-after` | `red` | 63 |
| `-webkit-border-after-color` | `red` | 63 |
| `-webkit-border-before` | `red` | 63 |
| `-webkit-border-before-color` | `red` | 63 |
| `-webkit-border-end` | `red` | 63 |
| `-webkit-border-end-color` | `red` | 63 |
| `-webkit-border-start` | `red` | 63 |
| `-webkit-border-start-color` | `red` | 63 |
| `border` | `red` | 63 |
| `border-block` | `red` | 63 |
| `border-block-color` | `red` | 63 |
| `border-block-end` | `red` | 63 |
| `border-block-end-color` | `red` | 63 |
| `border-block-start` | `red` | 63 |
| `border-block-start-color` | `red` | 63 |
| `border-bottom` | `red` | 63 |
| `border-bottom-color` | `red` | 63 |
| `border-color` | `red` | 63 |
| `border-inline` | `red` | 63 |
| `border-inline-color` | `red` | 63 |
| `border-inline-end` | `red` | 63 |
| `border-inline-end-color` | `red` | 63 |
| `border-inline-start` | `red` | 63 |
| `border-inline-start-color` | `red` | 63 |
| `border-left` | `red` | 63 |
| `border-left-color` | `red` | 63 |
| `border-right` | `red` | 63 |
| `border-right-color` | `red` | 63 |
| `border-top` | `red` | 63 |
| `border-top-color` | `red` | 63 |
| `color` | `red` | 63 |
| `outline-color` | `red` | 63 |
| `-webkit-tap-highlight-color` | `red` | 58 |
| `-webkit-text-stroke-color` | `red` | 58 |
| `row-rule-color` | `red` | 58 |
| `rule-color` | `red` | 58 |
| `font-family` | `red` | 52 |
| `justify-self` | `first baseline` | 37 |
| `place-self` | `center center` | 37 |
| `background` | `0` | 10 |
| `text-decoration-line` | `underline` | 10 |
| `-webkit-border-before-width` | `0` | 5 |
| `-webkit-border-end-width` | `0` | 5 |
| `-webkit-border-vertical-spacing` | `12px` | 5 |
| `-webkit-box-align` | `baseline` | 5 |
| `-webkit-box-ordinal-group` | `2` | 5 |
| `-webkit-box-pack` | `center` | 5 |
| `-webkit-box-reflect` | `above` | 5 |
| `-webkit-font-smoothing` | `antialiased` | 5 |
| `-webkit-mask-box-image` | `url("data:image/gif;base64,R0lGODlhAQABAAAAACw=")` | 5 |
| `-webkit-mask-box-image-source` | `url("data:image/gif;base64,R0lGODlhAQABAAAAACw=")` | 5 |
| `-webkit-mask-position-x` | `0` | 5 |
| `-webkit-mask-position-y` | `0` | 5 |
| `-webkit-min-logical-width` | `12px` | 5 |
| `-webkit-text-combine` | `horizontal` | 5 |
| `-webkit-text-security` | `circle` | 5 |
| `-webkit-user-drag` | `element` | 5 |
| `-webkit-user-modify` | `read-write` | 5 |
| `align-content` | `first baseline` | 5 |
| `align-items` | `first baseline` | 5 |
| `align-self` | `first baseline` | 5 |
| `animation` | `0` | 5 |
| `animation-timeline` | `--nom` | 5 |
| `animation-timing-function` | `cubic-bezier(.1, .2, .3, .4)` | 5 |
| `background-attachment` | `fixed` | 5 |
| `background-blend-mode` | `multiply, screen` | 5 |
| `baseline-source` | `first` | 5 |
| `border-inline-start-width` | `0` | 5 |
| `border-inline-width` | `0` | 5 |
| `border-right-width` | `0` | 5 |
| `buffered-rendering` | `static` | 5 |
| `caret-animation` | `manual` | 5 |
| `clip-rule` | `evenodd` | 5 |
| `column-rule-inset-cap-end` | `12px` | 5 |
| `column-rule-inset-cap-start` | `12px` | 5 |
| `column-rule-inset-end` | `12px` | 5 |
| `column-rule-inset-junction-start` | `12px` | 5 |
| `column-rule-style` | `dashed` | 5 |
| `corner-block-end-shape` | `bevel` | 5 |
| `corner-bottom-shape` | `bevel` | 5 |
| `corner-inline-end-shape` | `bevel` | 5 |
| `corner-inline-start-shape` | `bevel` | 5 |
| `corner-left-shape` | `bevel` | 5 |
| `corner-right-shape` | `bevel` | 5 |
| `corner-shape` | `bevel` | 5 |
| `corner-top-shape` | `bevel` | 5 |
| `cursor` | `pointer` | 5 |
| `cy` | `1` | 5 |
| `direction` | `rtl` | 5 |
| `dominant-baseline` | `alphabetic` | 5 |
| `field-sizing` | `content` | 5 |
| `fill-rule` | `evenodd` | 5 |
| `flex-direction` | `column` | 5 |
| `flex-flow` | `column` | 5 |
| `font-feature-settings` | `"wght" 700` | 5 |
| `font-kerning` | `none` | 5 |
| `font-language-override` | `"a"` | 5 |
| `font-optical-sizing` | `none` | 5 |
| `font-variant-alternates` | `historical-forms` | 5 |
| `font-variant-ligatures` | `common-ligatures` | 5 |
| `font-variant-numeric` | `diagonal-fractions` | 5 |
| `grid` | `5px / 10px` | 5 |
| `grid-template` | `5px / 10px` | 5 |
| `grid-template-columns` | `0` | 5 |
| `grid-template-rows` | `0` | 5 |
| `hyphens` | `auto` | 5 |
| `inset-inline` | `12px` | 5 |
| `interactivity` | `inert` | 5 |
| `justify-items` | `first baseline` | 5 |
| `list-style-image` | `url("data:image/gif;base64,R0lGODlhAQABAAAAACw=")` | 5 |
| `margin-inline` | `12px` | 5 |
| `margin-inline-start` | `12px` | 5 |
| `margin-left` | `12px` | 5 |
| `mask-repeat` | `no-repeat repeat` | 5 |
| `mask-type` | `alpha` | 5 |
| `object-view-box` | `inset(1px 2px round 3px)` | 5 |
| `offset` | `0` | 5 |
| `offset-anchor` | `0` | 5 |
| `offset-position` | `0` | 5 |
| `place-content` | `center center` | 5 |
| `place-items` | `center center` | 5 |
| `position-area` | `left top` | 5 |
| `position-try` | `left top` | 5 |
| `position-try-fallbacks` | `left top` | 5 |
| `position-try-order` | `most-block-size` | 5 |
| `row-rule` | `0` | 5 |
| `row-rule-inset-cap-start` | `12px` | 5 |
| `row-rule-style` | `dashed` | 5 |
| `rule` | `0` | 5 |
| `rule-overlap` | `column-over-row` | 5 |
| `rule-style` | `dashed` | 5 |
| `rule-visibility-items` | `all` | 5 |
| `scroll-target-group` | `auto` | 5 |
| `scroll-timeline` | `--nom` | 5 |
| `shape-rendering` | `crispedges` | 5 |
| `speak` | `digits` | 5 |
| `text-box` | `auto` | 5 |
| `text-decoration-inset` | `12px` | 5 |
| `text-emphasis-position` | `under left` | 5 |
| `text-spacing-trim` | `space-all` | 5 |
| `text-transform` | `capitalize` | 5 |
| `text-underline-position` | `under left` | 5 |
| `timeline-trigger` | `0` | 5 |
| `timeline-trigger-active-range` | `0` | 5 |
| `timeline-trigger-active-range-end` | `0` | 5 |
| `timeline-trigger-source` | `--nom` | 5 |
| `transition-timing-function` | `cubic-bezier(.1, .2, .3, .4)` | 5 |
| `view-timeline` | `--nom` | 5 |
| `view-transition-group` | `red` | 5 |
| `view-transition-scope` | `all` | 5 |
| `white-space` | `break-spaces` | 5 |
| `will-change` | `red` | 5 |
| `zoom` | `2` | 5 |
| `-webkit-border-after-width` | `0` | 0 |
| `-webkit-border-horizontal-spacing` | `12px` | 0 |
| `-webkit-border-start-width` | `0` | 0 |
| `-webkit-box-direction` | `reverse` | 0 |
| `-webkit-box-flex` | `1` | 0 |
| `-webkit-box-orient` | `vertical` | 0 |
| `-webkit-line-clamp` | `1` | 0 |
| `-webkit-locale` | `"a"` | 0 |
| `-webkit-logical-width` | `0` | 0 |
| `-webkit-margin-end` | `12px` | 0 |
| `-webkit-margin-start` | `12px` | 0 |
| `-webkit-mask-box-image-outset` | `1` | 0 |
| `-webkit-mask-box-image-repeat` | `repeat` | 0 |
| `-webkit-mask-box-image-slice` | `0` | 0 |
| `-webkit-mask-box-image-width` | `0` | 0 |
| `-webkit-max-logical-width` | `0` | 0 |
| `-webkit-padding-end` | `12px` | 0 |
| `-webkit-padding-start` | `12px` | 0 |
| `-webkit-rtl-ordering` | `visual` | 0 |
| `-webkit-text-stroke-width` | `12px` | 0 |
| `alignment-baseline` | `alphabetic` | 0 |
| `anchor-scope` | `--nom` | 0 |
| `animation-composition` | `accumulate` | 0 |
| `animation-delay` | `1.2s` | 0 |
| `animation-direction` | `alternate` | 0 |
| `animation-duration` | `1.2s` | 0 |
| `animation-fill-mode` | `backwards` | 0 |
| `animation-iteration-count` | `0` | 0 |
| `animation-name` | `red` | 0 |
| `animation-play-state` | `paused` | 0 |
| `animation-range` | `0` | 0 |
| `animation-range-end` | `0` | 0 |
| `animation-range-start` | `0` | 0 |
| `appearance` | `auto` | 0 |
| `background-origin` | `border-box, content-box` | 0 |
| `background-repeat` | `no-repeat repeat` | 0 |
| `baseline-shift` | `1` | 0 |
| `border-block-end-width` | `0` | 0 |
| `border-block-start-width` | `0` | 0 |
| `border-block-width` | `0` | 0 |
| `border-bottom-width` | `0` | 0 |
| `border-collapse` | `collapse` | 0 |
| `border-end-end-radius` | `12px` | 0 |
| `border-end-start-radius` | `12px` | 0 |
| `border-image-repeat` | `repeat` | 0 |
| `border-inline-end-width` | `0` | 0 |
| `border-left-width` | `0` | 0 |
| `border-start-end-radius` | `12px` | 0 |
| `border-start-start-radius` | `12px` | 0 |
| `border-top-width` | `0` | 0 |
| `border-width` | `0` | 0 |
| `bottom` | `12px` | 0 |
| `box-sizing` | `content-box` | 0 |
| `caption-side` | `bottom` | 0 |
| `caret-shape` | `bar` | 0 |
| `clear` | `both` | 0 |
| `clip` | `rect(1px 20px 30px 2px)` | 0 |
| `color-interpolation` | `auto` | 0 |
| `color-interpolation-filters` | `auto` | 0 |
| `color-rendering` | `optimizespeed` | 0 |
| `color-scheme` | `red` | 0 |
| `column-fill` | `auto` | 0 |
| `column-gap` | `0` | 0 |
| `column-rule-break` | `intersection` | 0 |
| `column-rule-inset` | `12px` | 0 |
| `column-rule-inset-cap` | `12px` | 0 |
| `column-rule-inset-junction` | `12px` | 0 |
| `column-rule-inset-junction-end` | `12px` | 0 |
| `column-rule-inset-start` | `12px` | 0 |
| `column-rule-visibility-items` | `all` | 0 |
| `column-wrap` | `nowrap` | 0 |
| `contain` | `inline-size style` | 0 |
| `contain-intrinsic-block-size` | `0` | 0 |
| `contain-intrinsic-inline-size` | `0` | 0 |
| `contain-intrinsic-size` | `0` | 0 |
| `container` | `red` | 0 |
| `container-name` | `red` | 0 |
| `corner-block-start-shape` | `bevel` | 0 |
| `corner-end-end-shape` | `bevel` | 0 |
| `corner-end-start-shape` | `bevel` | 0 |
| `corner-start-end-shape` | `bevel` | 0 |
| `corner-start-start-shape` | `bevel` | 0 |
| `cx` | `1` | 0 |
| `d` | `path("M 0 0 L 10 10")` | 0 |
| `dynamic-range-limit` | `constrained` | 0 |
| `empty-cells` | `hide` | 0 |
| `flex-line-count` | `2` | 0 |
| `flex-wrap` | `balance` | 0 |
| `font-palette` | `--nom` | 0 |
| `font-synthesis` | `none` | 0 |
| `font-synthesis-small-caps` | `none` | 0 |
| `font-synthesis-style` | `none` | 0 |
| `font-synthesis-weight` | `none` | 0 |
| `font-variant-east-asian` | `full-width` | 0 |
| `font-variant-emoji` | `emoji` | 0 |
| `font-variant-position` | `sub` | 0 |
| `forced-color-adjust` | `none` | 0 |
| `gap` | `0` | 0 |
| `grid-auto-columns` | `0` | 0 |
| `grid-auto-flow` | `row dense` | 0 |
| `grid-auto-rows` | `0` | 0 |
| `grid-column-gap` | `0` | 0 |
| `grid-gap` | `0` | 0 |
| `grid-row-gap` | `0` | 0 |
| `grid-template-areas` | `"a b" "c d"` | 0 |
| `hyphenate-character` | `"a"` | 0 |
| `hyphenate-limit-chars` | `1` | 0 |
| `image-orientation` | `none` | 0 |
| `image-rendering` | `crisp-edges` | 0 |
| `initial-letter` | `1` | 0 |
| `inline-size` | `0` | 0 |
| `inset` | `12px` | 0 |
| `inset-block` | `12px` | 0 |
| `inset-block-end` | `12px` | 0 |
| `inset-block-start` | `12px` | 0 |
| `inset-inline-end` | `12px` | 0 |
| `inset-inline-start` | `12px` | 0 |
| `interest-delay` | `1.2s` | 0 |
| `interest-delay-end` | `1.2s` | 0 |
| `interest-delay-start` | `1.2s` | 0 |
| `interpolate-size` | `allow-keywords` | 0 |
| `isolation` | `isolate` | 0 |
| `justify-content` | `safe center` | 0 |
| `left` | `12px` | 0 |
| `letter-spacing` | `12px` | 0 |
| `line-break` | `strict` | 0 |
| `line-height` | `0` | 0 |
| `list-style` | `red` | 0 |
| `list-style-position` | `inside` | 0 |
| `list-style-type` | `red` | 0 |
| `margin-inline-end` | `12px` | 0 |
| `margin-right` | `12px` | 0 |
| `margin-trim` | `block` | 0 |
| `marker` | `url("data:image/gif;base64,R0lGODlhAQABAAAAACw=")` | 0 |
| `marker-end` | `url("data:image/gif;base64,R0lGODlhAQABAAAAACw=")` | 0 |
| `marker-mid` | `url("data:image/gif;base64,R0lGODlhAQABAAAAACw=")` | 0 |
| `marker-start` | `url("data:image/gif;base64,R0lGODlhAQABAAAAACw=")` | 0 |
| `mask-clip` | `content-box` | 0 |
| `mask-composite` | `exclude` | 0 |
| `mask-mode` | `alpha` | 0 |
| `mask-origin` | `content-box` | 0 |
| `math-shift` | `compact` | 0 |
| `math-style` | `compact` | 0 |
| `max-inline-size` | `0` | 0 |
| `max-width` | `0` | 0 |
| `min-inline-size` | `12px` | 0 |
| `min-width` | `12px` | 0 |
| `object-fit` | `contain` | 0 |
| `offset-distance` | `12px` | 0 |
| `offset-rotate` | `48deg` | 0 |
| `overflow-anchor` | `none` | 0 |
| `overflow-clip-margin` | `12px` | 0 |
| `overflow-wrap` | `anywhere` | 0 |
| `overscroll-behavior` | `auto none` | 0 |
| `overscroll-behavior-block` | `chain` | 0 |
| `overscroll-behavior-inline` | `chain` | 0 |
| `overscroll-behavior-x` | `chain` | 0 |
| `overscroll-behavior-y` | `chain` | 0 |
| `padding-inline` | `12px` | 0 |
| `padding-inline-end` | `12px` | 0 |
| `padding-inline-start` | `12px` | 0 |
| `padding-left` | `12px` | 0 |
| `padding-right` | `12px` | 0 |
| `page` | `red` | 0 |
| `paint-order` | `markers` | 0 |
| `pointer-events` | `all` | 0 |
| `position-visibility` | `always` | 0 |
| `print-color-adjust` | `exact` | 0 |
| `quotes` | `"a b" "c d"` | 0 |
| `r` | `1` | 0 |
| `reading-flow` | `flex-flow` | 0 |
| `reading-order` | `1` | 0 |
| `resize` | `auto` | 0 |
| `right` | `12px` | 0 |
| `row-gap` | `0` | 0 |
| `row-rule-break` | `intersection` | 0 |
| `row-rule-inset` | `12px` | 0 |
| `row-rule-inset-cap` | `12px` | 0 |
| `row-rule-inset-cap-end` | `12px` | 0 |
| `row-rule-inset-end` | `12px` | 0 |
| `row-rule-inset-junction` | `12px` | 0 |
| `row-rule-inset-junction-end` | `12px` | 0 |
| `row-rule-inset-junction-start` | `12px` | 0 |
| `row-rule-inset-start` | `12px` | 0 |
| `row-rule-visibility-items` | `all` | 0 |
| `row-rule-width` | `0` | 0 |
| `ruby-align` | `center` | 0 |
| `ruby-overhang` | `none` | 0 |
| `ruby-position` | `under` | 0 |
| `rule-break` | `intersection` | 0 |
| `rule-inset` | `12px` | 0 |
| `rule-inset-cap` | `12px` | 0 |
| `rule-inset-end` | `12px` | 0 |
| `rule-inset-junction` | `12px` | 0 |
| `rule-inset-start` | `12px` | 0 |
| `rule-width` | `0` | 0 |
| `rx` | `0` | 0 |
| `ry` | `0` | 0 |
| `scroll-axis-lock` | `none` | 0 |
| `scroll-behavior` | `smooth` | 0 |
| `scroll-initial-target` | `nearest` | 0 |
| `scroll-margin` | `12px` | 0 |
| `scroll-margin-block` | `12px` | 0 |
| `scroll-margin-block-end` | `12px` | 0 |
| `scroll-margin-block-start` | `12px` | 0 |
| `scroll-margin-bottom` | `12px` | 0 |
| `scroll-margin-inline` | `12px` | 0 |
| `scroll-margin-inline-end` | `12px` | 0 |
| `scroll-margin-inline-start` | `12px` | 0 |
| `scroll-margin-left` | `12px` | 0 |
| `scroll-margin-right` | `12px` | 0 |
| `scroll-margin-top` | `12px` | 0 |
| `scroll-marker-group` | `after` | 0 |
| `scroll-padding` | `0` | 0 |
| `scroll-padding-block` | `0` | 0 |
| `scroll-padding-block-end` | `0` | 0 |
| `scroll-padding-block-start` | `0` | 0 |
| `scroll-padding-bottom` | `0` | 0 |
| `scroll-padding-inline` | `0` | 0 |
| `scroll-padding-inline-end` | `0` | 0 |
| `scroll-padding-inline-start` | `0` | 0 |
| `scroll-padding-left` | `0` | 0 |
| `scroll-padding-right` | `0` | 0 |
| `scroll-padding-top` | `0` | 0 |
| `scroll-snap-stop` | `always` | 0 |
| `scroll-timeline-axis` | `inline` | 0 |
| `scroll-timeline-name` | `--nom` | 0 |
| `scrollbar-gutter` | `stable both-edges` | 0 |
| `scrollbar-width` | `none` | 0 |
| `stroke-linecap` | `round` | 0 |
| `stroke-linejoin` | `bevel` | 0 |
| `table-layout` | `fixed` | 0 |
| `text-align` | `-webkit-right` | 0 |
| `text-align-last` | `center` | 0 |
| `text-anchor` | `end` | 0 |
| `text-autospace` | `normal` | 0 |
| `text-box-edge` | `text` | 0 |
| `text-box-trim` | `trim-both` | 0 |
| `text-combine-upright` | `all` | 0 |
| `text-decoration-skip-ink` | `all` | 0 |
| `text-decoration-style` | `dashed` | 0 |
| `text-justify` | `distribute` | 0 |
| `text-orientation` | `sideways` | 0 |
| `text-overflow` | `"a"` | 0 |
| `text-rendering` | `optimizelegibility` | 0 |
| `text-wrap` | `balance` | 0 |
| `text-wrap-mode` | `nowrap` | 0 |
| `text-wrap-style` | `balance` | 0 |
| `timeline-scope` | `--nom` | 0 |
| `timeline-trigger-activation-range` | `0` | 0 |
| `timeline-trigger-activation-range-end` | `0` | 0 |
| `timeline-trigger-activation-range-start` | `0` | 0 |
| `timeline-trigger-active-range-start` | `0` | 0 |
| `timeline-trigger-name` | `--nom` | 0 |
| `top` | `12px` | 0 |
| `touch-action` | `pan-x pan-y` | 0 |
| `transform-box` | `border-box` | 0 |
| `transform-origin` | `0` | 0 |
| `transition-behavior` | `allow-discrete` | 0 |
| `transition-property` | `red` | 0 |
| `trigger-scope` | `--nom` | 0 |
| `unicode-bidi` | `bidi-override` | 0 |
| `user-select` | `all` | 0 |
| `vector-effect` | `non-scaling-stroke` | 0 |
| `view-timeline-axis` | `inline` | 0 |
| `view-timeline-inset` | `0` | 0 |
| `view-timeline-name` | `--nom` | 0 |
| `view-transition-class` | `red` | 0 |
| `view-transition-name` | `red` | 0 |
| `white-space-collapse` | `break-spaces` | 0 |
| `width` | `0` | 0 |
| `window-drag` | `move` | 0 |
| `word-break` | `auto-phrase` | 0 |
| `word-wrap` | `anywhere` | 0 |
| `x` | `1` | 0 |
| `y` | `1` | 0 |
| `font-size` | `0` | -10 |
| `text-fit` | `grow` | -10 |
| `-webkit-margin-after` | `12px` | -21 |
| `-webkit-min-logical-height` | `12px` | -26 |
| `margin` | `12px` | -26 |
| `margin-block` | `12px` | -26 |
| `margin-block-end` | `12px` | -26 |
| `margin-bottom` | `12px` | -26 |
| `min-block-size` | `12px` | -26 |
| `min-height` | `12px` | -26 |
| `-webkit-margin-before` | `12px` | -73 |
| `-webkit-padding-after` | `12px` | -73 |
| `-webkit-padding-before` | `12px` | -73 |
| `margin-block-start` | `12px` | -73 |
| `margin-top` | `12px` | -73 |
| `padding-block-end` | `12px` | -73 |
| `padding-block-start` | `12px` | -73 |
| `padding-bottom` | `12px` | -73 |
| `padding-top` | `12px` | -73 |
| `padding` | `12px` | -89 |
| `padding-block` | `12px` | -89 |
| `visibility` | `collapse` | -115 |
| `content` | `url("data:image/gif;base64,R0lGODlhAQABAAAAACw=")` | -1143 |
