# What the CSS costs

Measured on 2026-12-26 22:43 by `performance.py`, on an AMD Radeon 780M. The median of 3 runs. What an effect costs is what the page took more than the same boxes without it, in all the processes of the browser. ±2.0 ms a frame between two pages of plain boxes: what costs less than that cannot be told from nothing. Other programs were running on the machine. THE BOXES DID NOT MOVE in these runs, by a mistake of the bench found on 2026-12-27: the table says what the page itself costs at each frame (style, layout, what to draw), not what drawing it costs. What was measured of the drawing since is said apart.

## Drawing: 448 boxes of 36 px that move at each frame, in our engine

One run in our browser with the window behind the others, one in front, on 2026-12-27, once the boxes really moved. Edge was not measured this way. The other effects are still to be measured: `python performance.py` does it, with a window on the screen for some minutes.

| effect | graphics card, ms a frame | processor, ms a frame | ms between two frames | memory, MB more | graphics memory, MB more |
|---|---:|---:|---:|---:|---:|
| plain page (nothing to see in the boxes) | 0.02 | 2.8 | 16.7 | 0 | 0 |
| box-shadow, 40 px | 4.1 | 3.5 to 3.7 | 16.7 | 5 | 1 |
| conic-gradient | 1.8 | 4.8 to 5.1 | 16.7 | 7 | 1 |
| filter: blur(12px) | 40 to 42.1 | 11.6 to 11.8 | 50 | 17 | 11 |
| backdrop-filter: blur(20px) | 26.4 to 37 | 11.6 to 12.4 | 33.3 to 50 | 22 | 20 |

**The blurs are the dearest by far:** 448 of them leave 20 to 30 frames a second. The processor waits for the graphics card there.

## The work of the page alone: 448 boxes of 36 px, the same picture at each frame, in our engine

Sorted by what they add to a frame. A frame has 16.7 ms.

| effect | processor, µs a box | processor, ms a frame | of a core | graphics card, ms a frame | memory, MB more | graphics memory, MB more | ms between two frames |
|---|---:|---:|---:|---:|---:|---:|---:|
| background-clip: text | 21.4 ± | 12.17 | 73 % | — | — | — | 16.7 |
| columns | 19.7 | 11.65 | 70 % | — | — | — | 16.7 |
| 4 backgrounds | 10.6 ± | 7.29 | 44 % | — | — | — | 16.7 |
| mask-image, 2 of them | 7.2 ± | 7.04 | 42 % | — | — | — | 16.7 |
| linear-gradient, 6 stops | 7.1 | 5.71 | 34 % | — | — | — | 16.7 |
| transform-style: preserve-3d | 6.5 ± | 5.84 | 35 % | — | — | — | 16.7 |
| linear-gradient | 5.7 ± | 5.14 | 31 % | — | — | — | 16.7 |
| radial-gradient | 5 | 4.77 | 29 % | — | — | — | 16.7 |
| conic-gradient | 4.3 ± | 4.48 | 27 % | — | — | — | 16.7 |
| opacity with children | 4 | 4.34 | 26 % | — | — | — | 16.7 |
| flex in it | 3.9 | 4.49 | 27 % | — | — | — | 16.7 |
| text-shadow, 6 px | 3.4 | 4.18 | 25 % | — | — | — | 16.7 |
| grid in it | 3.4 | 4.32 | 26 % | — | — | — | 16.7 |
| clip-path: circle | 3.3 ± | 3.97 | 24 % | — | — | — | 16.7 |
| radius and overflow: hidden | 2.8 | 3.77 | 23 % | — | — | — | 16.7 |
| mask-image, gradient | 2.7 ± | 4.23 | 25 % | — | — | — | 16.7 |
| clip-path: polygon | 2.7 ± | 3.87 | 23 % | — | — | — | 16.7 |
| svg inside | 2.7 ± | 3.85 | 23 % | — | — | — | 16.7 |
| border | 1.9 ± | 3.68 | 22 % | — | — | — | 16.7 |
| border-image | 1.8 ± | 4.17 | 25 % | — | — | — | 16.7 |
| text | 1.7 | 3.39 | 20 % | — | — | — | 16.7 |
| text-shadow, sharp | 1.7 | 3.4 | 20 % | — | — | — | 16.7 |
| content-visibility: auto | 1.7 ± | 3.43 | 21 % | — | — | — | 16.7 |
| -webkit-text-stroke | 1.4 ± | 3.26 | 20 % | — | — | — | 16.7 |
| transform: 3D | 1.4 ± | 3.84 | 23 % | — | — | — | 16.7 |
| backdrop-filter: blur(4px) | 1.3 ± | 3.03 | 18 % | — | — | — | 16.7 |
| box-shadow, 3 of them | 0.9 ± | 3.14 | 19 % | — | — | — | 16.7 |
| outline | 0.8 ± | 3.38 | 20 % | — | — | — | 16.7 |
| filter: 3 of them | 0.6 ± | 3.22 | 19 % | — | — | — | 16.7 |
| box-shadow, 40 px | 0.3 ± | 2.88 | 17 % | — | — | — | 16.7 |
| opacity | 0.3 | 2.66 | 16 % | — | — | — | 16.7 |
| filter: blur(12px) | 0.3 ± | 2.87 | 17 % | — | — | — | 16.7 |
| backdrop-filter: blur(20px) | 0.3 ± | 3.1 | 19 % | — | — | — | 16.7 |
| border-radius | 0.2 ± | 2.47 | 15 % | — | — | — | 16.7 |
| box-shadow, sharp | 0.2 ± | 2.8 | 17 % | — | — | — | 16.7 |
| box-shadow, 8 px | 0.2 ± | 2.81 | 17 % | — | — | — | 16.7 |
| background-color | 0.1 ± | 2.73 | 16 % | — | — | — | 16.7 |
| border-radius 50 % | -0 | 2.53 | 15 % | — | — | — | 16.7 |
| box-shadow, inset | -0 | 2.72 | 16 % | — | — | — | 16.7 |
| filter: grayscale | -0.4 ± | 2.79 | 17 % | — | — | — | 16.7 |
| clip-path: path | -0.5 ± | 2.44 | 15 % | — | — | — | 16.7 |
| border, dashed | -0.5 ± | 3.51 | 21 % | — | — | — | 16.7 |
| transform: rotate | -0.6 ± | 2.72 | 16 % | — | — | — | 16.7 |
| border, 4 colors | -0.6 ± | 3.4 | 20 % | — | — | — | 16.7 |
| filter: blur(2px) | -0.7 | 2.8 | 17 % | — | — | — | 16.7 |
| mix-blend-mode | -0.8 ± | 2.75 | 16 % | — | — | — | 16.7 |
| border, dotted | -0.8 ± | 3.37 | 20 % | — | — | — | 16.7 |
| container-type | -0.8 ± | 2.34 | 14 % | — | — | — | 16.7 |
| position: sticky | -0.9 | 2.38 | 14 % | — | — | — | 16.7 |
| filter: drop-shadow | -1 ± | 2.77 | 17 % | — | — | — | 16.7 |
| will-change | -1 ± | 2.96 | 18 % | — | — | — | 16.7 |
| transform: translate | -1.1 ± | 2.66 | 16 % | — | — | — | 16.7 |
| isolation | -1.3 | 2.55 | 15 % | — | — | — | 16.7 |
| overflow: hidden | -8.7 ± | -1.33 | -8 % | — | — | — | 16.7 |
| nothing | 0 | 2.71 | 16 % | — | — | — | 16.7 |

## Style and layout: a rule given to 300 boxes and taken away

The time of the property's rule less that of a rule that says nothing (22.4 µs a box here, 5.6 in Edge). Those that cost more than 3 µs a box, or four times what they do in Edge.

| property | value | here, µs a box | Edge, µs a box | times Edge | memory in the engine, bytes a box |
|---|---|---:|---:|---:|---:|
| `content` | `url("data:image/gif;base64,R0lGODlhAQABAAAAACw=")` | 62.85 ± | 3.88 | 16.2 | — |
| `text-emphasis-style` | `"a"` | 33.7 | 4.41 | 7.6 | — |
| `text-fit` | `grow` | 33.49 | 7.1 | 4.7 | — |
| `text-align-last` | `center` | 31.9 | 4.81 | 6.6 | — |
| `white-space-collapse` | `break-spaces` | 31.66 | 5.08 | 6.2 | — |
| `text-wrap` | `balance` | 31.58 | 6.22 | 5.1 | — |
| `text-orientation` | `sideways` | 31.48 | 4.62 | 6.8 | — |
| `white-space` | `break-spaces` | 30.55 | 5.32 | 5.7 | — |
| `direction` | `rtl` | 30.41 | 6.33 | 4.8 | — |
| `text-justify` | `distribute` | 30.37 | 4.83 | 6.3 | — |
| `text-align` | `-webkit-right` | 29.68 | 4.9 | 6.1 | — |
| `writing-mode` | `sideways-lr` | 29.68 | 12.07 | 2.5 | — |
| `text-wrap-mode` | `nowrap` | 29.44 | 5.24 | 5.6 | — |
| `text-wrap-style` | `balance` | 29.36 | 6.22 | 4.7 | — |
| `zoom` | `2` | 28.73 | 17.78 | 1.6 | — |
| `letter-spacing` | `12px` | 28.33 | 6.01 | 4.7 | — |
| `font-weight` | `1` | 28.25 | 5.49 | 5.1 | — |
| `word-spacing` | `12px` | 27.22 | 13.41 | 2 | — |
| `font-variant` | `all-petite-caps` | 27.08 | 6.68 | 4.1 | — |
| `font-style` | `italic` | 25.36 | 5.16 | 4.9 | — |
| `font-family` | `red` | 25.08 | 5.5 | 4.6 | — |
| `font` | `10px auto` | 25 | 6.34 | 3.9 | — |
| `font-variant-caps` | `all-petite-caps` | 24.64 | 6.91 | 3.6 | — |
| `font-size` | `0` | 24.63 | 5.47 | 4.5 | — |
| `justify-self` | `first baseline` | 24.58 | 6.94 | 3.5 | — |
| `line-height` | `0` | 24.58 | 5.56 | 4.4 | — |
| `justify-content` | `safe center` | 24.07 | 5.42 | 4.4 | — |
| `unicode-bidi` | `bidi-override` | 22.5 | 7.34 | 3.1 | — |
| `backdrop-filter` | `url("data:image/gif;base64,R0lGODlhAQABAAAAACw=")` | 22.38 ± | 13.74 | 1.6 | — |
| `-webkit-border-start-style` | `dashed` | 21.66 | 5.77 | 3.8 | — |
| `container-type` | `size` | 21.66 ± | 9.56 | 2.3 | — |
| `translate` | `0` | 21.39 | 7.08 | 3 | — |
| `filter` | `url("data:image/gif;base64,R0lGODlhAQABAAAAACw=")` | 21.31 | 5.64 | 3.8 | — |
| `column-gap` | `0` | 21.19 ± | 5.12 | 4.1 | — |
| `transform-style` | `preserve-3d` | 21.11 | 7.59 | 2.8 | — |
| `text-transform` | `capitalize` | 20.71 | 6.11 | 3.4 | — |
| `visibility` | `collapse` | 20.55 | 4.44 | 4.6 | — |
| `font-kerning` | `none` | 20.47 | 5.2 | 3.9 | — |
| `margin-inline-end` | `12px` | 20.47 | 9.12 | 2.2 | — |
| `border-bottom-style` | `dashed` | 20.41 | 5.08 | 4 | — |
| `justify-items` | `first baseline` | 20.41 ± | 6.44 | 3.2 | — |
| `column-height` | `0` | 20.36 ± | 14.05 | 1.4 | — |
| `margin` | `12px` | 20 | 11.95 | 1.7 | — |
| `position` | `absolute` | 20 | 8.2 | 2.4 | — |
| `text-indent` | `12px` | 20 | 4.62 | 4.3 | — |
| `column-count` | `1` | 19.52 | 9.65 | 2 | — |
| `tab-size` | `0` | 19.4 | 5.13 | 3.8 | — |
| `box-decoration-break` | `clone` | 19.16 | 4.85 | 4 | — |
| `grid-row-start` | `1` | 19.16 | 5.37 | 3.6 | — |
| `max-inline-size` | `0` | 19.16 | 4.88 | 3.9 | — |
| `min-inline-size` | `12px` | 19.05 | 5.13 | 3.7 | — |
| `color` | `red` | 18.75 | 0.06 | — | — |
| `text-autospace` | `normal` | 18.75 | 5.63 | 3.3 | — |
| `transform` | `translate(10px, 20%)` | 18.61 ± | 10.29 | 1.8 | — |
| `block-size` | `0` | 18.33 | 5.52 | 3.3 | — |
| `word-wrap` | `anywhere` | 18.33 ± | 9.07 | 2 | — |
| `border-inline-style` | `solid dashed` | 18.25 | 6.19 | 2.9 | — |
| `grid-row` | `1` | 18.24 | 4.93 | 3.7 | — |
| `grid-row-end` | `1` | 18.24 | 5.12 | 3.6 | — |
| `grid-row-gap` | `0` | 18.24 | 5.07 | 3.6 | — |
| `border-block-style` | `solid dashed` | 18.05 | 5.37 | 3.4 | — |
| `place-self` | `center center` | 18.05 | 7.35 | 2.5 | — |
| `flex` | `0` | 17.97 | 5.93 | 3 | — |
| `margin-block-start` | `12px` | 17.97 | 8.43 | 2.1 | — |
| `margin-inline` | `12px` | 17.97 | 10.24 | 1.8 | — |
| `padding-block` | `12px` | 17.92 | 5.37 | 3.3 | — |
| `border-style` | `solid dashed` | 17.91 | 4.93 | 3.6 | — |
| `contain-intrinsic-height` | `0` | 17.86 ± | 4.63 | 3.9 | — |
| `content-visibility` | `auto` | 17.86 ± | 8.56 | 2.1 | — |
| `grid-column` | `1` | 17.86 | 5.21 | 3.4 | — |
| `widows` | `1` | 17.74 | 4.53 | 3.9 | — |
| `border-collapse` | `collapse` | 17.5 | 5.23 | 3.3 | — |
| `line-break` | `strict` | 17.5 | 4.49 | 3.9 | — |
| `min-height` | `12px` | 17.5 | 4.67 | 3.7 | — |
| `place-content` | `center center` | 17.5 | 5.79 | 3 | — |
| `-webkit-border-before-style` | `dashed` | 17.38 ± | 6.07 | 2.9 | — |
| `border-left-style` | `dashed` | 17.38 | 5.98 | 2.9 | — |
| `max-width` | `0` | 17.38 | 5.2 | 3.3 | — |
| `-webkit-margin-start` | `12px` | 17.26 | 5.62 | 3.1 | — |
| `border-inline-start-style` | `dashed` | 17.26 | 10.22 | 1.7 | — |

541 other properties cost less; all of them are in the page (`index.html`, Performance).

## Why the dearest ones cost what they do

Read in the code, not measured piece by piece: the places are sure, how much each one takes is not. 1, 2, 3 and 5 were changed on 27 December 2026; the figures they give are of 448 boxes that move, on a quiet machine, before and after (medians of two runs, a frame has 16.7 ms).

**1 to 5 were read for boxes that move.** The table of the page's own work above was measured on boxes that did not: these causes tell what is to be expected where things move, they do not explain its numbers. Why `columns` and `background-clip: text` already cost 12 ms a frame with nothing moving is only partly known (for the second, the search through all the texts of the page, which is done all the same).

1. **`columns`, and any text that moves. Partly done.** The runs of a text were kept by the exact place of its box: moved by 1 px, every line was placed again. They are now given again moved, while the box keeps its size and nothing in it changes (`lilyframe-ui/src/retained/paint.rs`, `CachedRuns::moved`): 21.5 to 17.0 ms of the processor for columns, 8.5 to 6.6 for plain text. *Left:* the host looks each face up by its name, and copies it, for each piece of text.
2. **`background-clip: text`. Done.** For each such box, all the texts of the page were gone through, and each one's ancestors up to the root. They are found once a frame for all the boxes (`lilyframe-host/src/view.rs`, `paint_text_mask`), as is each layer's nearest mask (`froglight/src/renderer.rs`, `masked_in`): 20.3 to 13.3 ms of the processor. Each box still takes two layers of its own: see 8.
3. **Several backgrounds, and any gradient that moves. Done.** A gradient's drawn picture was kept for the very same pixel only, though it depends on that place modulo 8. Up to eight of them are kept a box (`lilyframe-host/src/view_painted.rs`, `Dither`): 10.2 to 6.9 ms of the processor for four backgrounds.
4. **`transform-style: preserve-3d`.** One draw and one upload of 160 bytes for each plane (`froglight/src/order.rs:150`, `renderer.rs:1587`), the depths read again from their text at each frame (`lilyframe-ui/src/retained/space.rs:317`). *Idea:* the matrices in one buffer, read by instance.
5. **Blurs. Done.** A blur read each pixel's neighbours out to three times its standard deviation, twice: 146 readings a pixel at 12 px, 962 at 80 px. A wide one is worked out for one pixel in 2, 4, 8… each way and stretched (`renderer.rs`, `reduced`), within 4 levels of 255 of the whole of it. With 8, `filter: blur(12px)` went from 28.5 to 11.7 ms of the graphics card, 30 to 60 frames a second, and `backdrop-filter: blur(20px)` from 23.2 to 11.4. *Left:* the processor's part of 448 small blurs went up, from 5.8 to 12.9 ms (more steps, each a target of its own).
6. **Any property, given by a style sheet. Open.** Measured on 27 December 2026 for 300 boxes a rule reaches, in the control page (7,600 elements): some 3.3 ms a change of rule, the machine at rest: 73 % of it builds the 300 boxes again, 10 % finds the page's sheets, 8 % finds the boxes, 6 % adds the rule. Two ideas were tried or looked at. Letting a sheet's change patch the boxes in place gains nothing that can be measured (placing the page again is hardly anything beside building its boxes): taken back. (`content: url(…)` cost five times more for another reason, now mended: when its text came back in a box that had shown a picture, the whole page was compiled again.) Stopping where the computed values are the same as before helps no line of this table, where each rule does change a value. What is left to try: build one box of those that are alike, and copy it. `cargo test --release --test rule_cost -- --ignored --nocapture` (`lilyframe-compiler`) gives the measure without a browser, some 10.5 µs a box on this machine at rest.
7. **`content: url(data:…)`. Done.** The size of a `data:` picture was read from its whole text for each box; it is kept by its text's length and hash (`lilyframe-compiler/src/site.rs`, `image_size`). A 300 KB picture asked for by 500 boxes: 406 ms before, 23 ms now (medians of three runs, `cargo test --release --lib a_data_pictures -- --nocapture`).
8. **Every layer: masks, clips to a text, blurs, shadows of a filter, backdrops. Done.** Each was drawn into a target, then read at once, for which the graphics card waits. Those that read nothing under them, and the backdrops while nothing drawn since the first is under the next, are drawn together, up to 64 targets at a time, then each step of their filters (`renderer.rs`, `group` and `gather`): on the graphics card, two masks 11.6 to 6.9 ms, `background-clip: text` 12.9 to 5.2, `filter: drop-shadow` 18.6 to 12.1.
