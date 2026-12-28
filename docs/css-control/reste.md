# What is left

Made by `remaining.py` on 2026-12-28 11:41, from the control page in our browser against Edge 159.

| part of the page | cases Edge takes | right | holes |
|---|---:|---:|---:|
| tables | 6454 | 6454 | 0 |
| generator | 53215 | 53215 (240 the same color written otherwise) | 0 |
| units, selectors, rules, cascade, animated values | 1078 | 1078 | 0 |
| flips, tracks, pseudo-elements, functions, view transitions | 1596 | 1594 | 2 |
| a style read back | 53767 | 53767 | 0 |
| what is drawn, by its picture | 464 | 459 | 5 |

The generator tries 275605 values: Edge refuses 222390 of them, and our engine takes 0 of those.

## Generator: 0 holes


## Taken here, refused by Edge: 0 values

None.

## Units, selectors, rules, cascade, animated values: 0 cases


## Flips, tracks, pseudo-elements, functions, view transitions: 2 cases

- `Transitions that flip`, `margin-block: 12px to 10px auto`: `11.5px 12px \| 11px 12px \| 10.9844px 0px` here, `11.5px 12px \| 11.002px 12px \| 10.998px 12px` in Edge. Edge gives the margin of its last layout there: the same change reads `12px`, `auto` or `0px` by what is beside the box, and `0px` once the style is still. Here it is what the box has.
- `Transitions that flip`, `margin-inline: 12px to 10px auto`: `11.5px 12px \| 11px 12px \| 10.9844px 0px` here, `11.5px 12px \| 11.002px 12px \| 10.998px 12px` in Edge. The same.

## What is drawn, by its picture: 5 cases

- `Corners`, `transformed`: `269 pixels otherwise` here. The corners are alike; the stripes of the gradient in them are not: Edge works out a turned gradient at each pixel of the screen (jagged edges), here it is a picture that is turned (smooth ones). It would take gradients drawn by the graphics card.
- `SVG`, `a text on a path`: `47 pixels otherwise` here. The letters are where Edge has them, turned as they are there; the edges of turned letters are smoothed a little otherwise.
- `Alternates of a font`, `chosen by the letters beside`: `330 pixels otherwise` here. Gabriola chooses these letters by those beside them (its contextual substitutions). Here a feature changes a letter for another whatever is beside it, and several letters for one (ligatures); the rest would take a step of shaping of its own.
- `Alternates of a font`, `chosen by the letters beside, by the feature`: `330 pixels otherwise` here. The same.
- `Letters stroked`, `small`: `50 pixels otherwise` here. The strokes are the same; those of small letters are smoothed in colors in Edge (ClearType), in grays here.

## Read, no effect: 28 properties

The page counts what is read back of them, which is right. They are not supported: nothing is laid out, drawn or done by them.

`animation-trigger`, `caret-animation`, `caret-shape`, `font-language-override`, `frame-sizing`, `interactivity`, `interest-delay`, `interest-delay-end`, `interest-delay-start`, `margin-trim`, `page-margin-safety`, `reading-flow`, `reading-order`, `scroll-axis-lock`, `scroll-initial-target`, `scroll-target-group`, `timeline-trigger`, `timeline-trigger-activation-range`, `timeline-trigger-activation-range-end`, `timeline-trigger-activation-range-start`, `timeline-trigger-active-range`, `timeline-trigger-active-range-end`, `timeline-trigger-active-range-start`, `timeline-trigger-name`, `timeline-trigger-source`, `trigger-scope`, `view-transition-scope`, `window-drag`


## Known, and not seen by the page

- These states are read in a style sheet and no element is ever in them; the page asks none of them of an element that is in one: `:playing`, `:paused`, `:muted`, `:seeking`, `:buffering`, `:stalled`, `:volume-locked`, `:picture-in-picture`, `:autofill`, `:current`, `:past`, `:future`, `:window-inactive`.
- Edge knows these names and our engine does not: `:-webkit-any()`, `:interest-source`, `:interest-target`, `:target-after`, `:target-before`, `:target-current`, `:xr-overlay`, `::search-text`.
- The pointer on the shapes of an inline svg: one that is in a plane seen in depth (`perspective`) takes the pointer as a whole; one an `<img>` or a background shows has no shape for it, as in Edge.
- `systemLanguage` in an svg's `switch`: English and French are taken for the user's languages, whatever the browser's are (`navigator.language` has them; the svg engine is not told).
- Letters that stand on a vertical line are smoothed in colors down the screen here, across it in Edge.
- `revert-rule` of a longhand whose shorthand is in the same rule: the shorthand's value stays (Edge rolls it back too).
- Forms: what a custom element says of its validity (`ElementInternals.setValidity()`) is taken and not judged; the bubble Edge shows under a wrong field is not drawn; a comma typed as a number's point (French) is refused.
