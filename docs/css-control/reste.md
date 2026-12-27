# What is left

Made by `remaining.py` on 2026-12-27 11:38, from the control page in our browser against Edge 159.

| part of the page | cases Edge takes | right | holes |
|---|---:|---:|---:|
| tables | 6454 | 6454 | 0 |
| generator | 53215 | 53215 (263 the same color written otherwise) | 0 |
| units, selectors, rules, cascade, animated values | 1078 | 1078 | 0 |

The generator tries 275605 values: Edge refuses 222390 of them, and our engine takes 0 of those.

## Generator: 0 holes


## Taken here, refused by Edge: 0 values

None.

## Units, selectors, rules, cascade, animated values: 0 cases


## Known, and not seen by the page

- `getComputedStyle(grid).gridTemplateColumns` gives the tracks as written (`1fr 2fr`); Edge gives them laid out (`100px 200px`). Needs the layout's sizes from the core.
- The width and the height of a pseudo-element (`::before`, `::picker(select)`) are read as written (`auto`, `fit-content`), not as laid out.
- A script that reads back what it wrote in `element.style`, or the `style` attribute, gets its own words (`#ff0000`, `RED`, `calc(1px * 2 + 10%)`); Edge writes them anew (`rgb(255, 0, 0)`, `red`, `calc(10% + 2px)`).
- Told right but not drawn: gap decorations (`rule-*`, `row-rule-*`), `mask-mode: luminance`, a gradient as `list-style-image`.
- `corner-shape` with `overflow: hidden` and a border: what the box holds goes over the inside of the border at its corners.
- `transition-behavior: allow-discrete` moves `display` alone; the other properties that switch halfway change at once.
- The first color of the new notations (`oklch()`...) that a script brings to a page without any starts its transition from black on an element that holds no text.
- `@container` inside `@function` is ignored.
- A view transition is for a change within a page. Between two documents (`@view-transition { navigation: auto }`), the new page opens at once; no group is put in another (`view-transition-group: nearest`); one asked for in a page scrolled sideways or magnified by a pinch is skipped, its change made at once.
