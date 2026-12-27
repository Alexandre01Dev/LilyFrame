# What is left

Made by `remaining.py` on 2026-12-27 06:57, from the control page in our browser against Edge 159.

| part of the page | cases Edge takes | right | holes |
|---|---:|---:|---:|
| tables | 6454 | 6454 | 0 |
| generator | 53215 | 53213 (263 the same color written otherwise) | 2 |
| units, selectors, rules, cascade, animated values | 1078 | 1077 | 1 |

The generator tries 275605 values: Edge refuses 222390 of them, and our engine takes 0 of those.

## Generator: 2 holes

| property | value | here | Edge | why |
|---|---|---|---|---|
| `background` | `border-area` | `rgba(0, 0, 0, 0) none repeat scroll border-area 50% / auto padding-box border-box` | `rgba(0, 0, 0, 0) none repeat scroll 0% 0% / auto border-box border-area` | `border-area`, as `background-clip`. |
| `background-clip` | `border-area` | `border-box, content-box` | `border-area` | `border-area`: the background is painted under the border alone. It has to be drawn by the host where it paints a background (`lilyframe-host/src/view.rs`). |

## Taken here, refused by Edge: 0 values

None.

## Units, selectors, rules, cascade, animated values: 1 cases

- Said no on purpose. `document.startViewTransition()` runs its change at once and skips the transition, as the specification lets a browser do. To say yes, the page as it was has to be kept as a picture and drawn over the page as it is: that is the host's to do (`view.rs`, `froglight/src/main.rs`).
  - `(view-transition-name: a)`: `rgb(10, 20, 30)` here, `rgb(0, 128, 0)` in Edge

## Known, and not seen by the page

- `getComputedStyle(grid).gridTemplateColumns` gives the tracks as written (`1fr 2fr`); Edge gives them laid out (`100px 200px`). Needs the layout's sizes from the core.
- The width and the height of a pseudo-element (`::before`, `::picker(select)`) are read as written (`auto`, `fit-content`), not as laid out.
- A script that reads back what it wrote in `element.style`, or the `style` attribute, gets its own words (`#ff0000`, `RED`, `calc(1px * 2 + 10%)`); Edge writes them anew (`rgb(255, 0, 0)`, `red`, `calc(10% + 2px)`).
- `mix-blend-mode: plus-lighter` is drawn as `screen`, the nearest there is, and `@supports` says no.
- Told right but not drawn: gap decorations (`rule-*`, `row-rule-*`), `mask-mode: luminance`, a gradient as `list-style-image`.
- `corner-shape` with `overflow: hidden` and a border: what the box holds goes over the inside of the border at its corners.
- `transition-behavior: allow-discrete` moves `display` alone; the other properties that switch halfway change at once.
- The first color of the new notations (`oklch()`...) that a script brings to a page without any starts its transition from black on an element that holds no text.
- `@container` inside `@function` is ignored.
