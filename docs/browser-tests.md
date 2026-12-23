# Unbound Browser on macOS: the tests

What says that the engine and the browser are right. How fast they are is in
[browser-benchmarks.md](browser-benchmarks.md). Machine and versions are the ones given there.

## The suites of the engine

Run on LilyFrame `5ee5ca69`, 2026-12-23, but for the two libraries (`ab65f564`, the same day), the whole Electron side and
the live browser (`fef0355d`, 2026-12-22). "Skipped" are tests of another system or of a library that is not in the kit.

| Suite | What it checks | Run | Passed | Failed | Skipped |
|---|---|---|---|---|---|
| Compiler | HTML and CSS to a page: the cascade, selectors, values, changes in place equal to a whole compile | `cargo test` in `native/lilyframe-compiler` | 839 | 0 | |
| Core | layout, hit tests, painting order, accessibility | `cargo test` in `native/lilyframe-ui` | 911 | 0 | |
| Host | a page's life: events, scrolling, pictures, films, text fields, its limits | `cargo test` in `native/lilyframe-host` | 1139 | 0 | |
| FrogLight | the program: windows, textures, options | `cargo test` in `native/froglight` | 230 | 0 | |
| V8 bridge | the DOM and the web's interfaces as scripts see them | `cargo test --release --features v8 --lib` in `native/lilyframe-jsbridge` | 682 | 0 | |
| QuickJS bridge | the same, with the small engine | `cargo test --release --lib` in `native/lilyframe-jsbridge` | 669 | 0 | |
| ANGLE library | one display in a process, whoever opens it | `cargo test` in `native/graphic-angle` | 8 | 0 | |
| WebGL library | arguments of hostile pages, limits | `cargo test` in `native/lilyframe-webgl` | 27 | 0 | |
| Electron side | the browser's processes, sessions, cookies, network, permissions, in real windows | `node --test` in `native/unbound-electron` | 553 | 0 | 14 |
| Browser, live | Unbound Browser itself (the new window, `b8a0ce2`), driven as a user would | `node --test tests/live` in unbound-web | 90 | 0 | 10 |

Of the Electron side, the 38 tests of the views and of the page hosts were run again on `ab65f564` (one host test of that
lot failed at first, a page that did not follow the user's wish for less motion: mended, and run again). The pictures of
other sites as scripts see them, the page's fetches, its cache and its early requests (30 tests) were run on `7d5c550b`:
two of the four picture tests had been failing since `0c5955c7` (22 December), where bodies began to be handed over as
the network brings them: such a picture was drawn, but told the page's scripts that it was 0 by 0. No installed version
had it. It was found by running the same test on older commits, one after the other.

Known: one V8 test fails now and then
(`unused_iframes_make_no_realm_and_a_removed_ones_realm_is_freed`), and two QuickJS tests fail when the machine is busy.

Two copies of the repository must not share a `CARGO_TARGET_DIR` for the QuickJS suite: its C library is made by
`build.rs` in a folder both use, and one copy was linked with the other's. (It failed to link; no result was wrong.)

Four host tests fail when the host is run with a kit's JavaScript library (`abi_node`, `abi_security`, `console_text`,
`frame_storage`). They are not explained yet.

## Web Platform Tests

The CSS part of the [web platform tests](https://github.com/web-platform-tests/wpt), commit `c2d2f02c`: 30,822 pages.

- **How**: each page is compiled, laid out in a 1000 x 1000 window, and every element's box is compared with
  Chromium 152's for the same file (`native/lilyframe-wpt`). A page passes when **every** box is within 0.5 px.
- **What it does not say**: it is not the WPT's own verdict. It does not run the tests' scripts, nor compare colours or
  text shapes. It must not be put beside the percentages of [wpt.fyi](https://wpt.fyi), which count other things.

| Date | Pages | Share |
|---|---|---|
| 2026-12-21, step 9 | 26,678 to 26,725 | 86.7 % |
| step 11 | 26,793 | 86.9 % |
| step 12 | 26,858 | 87.1 % |
| 2026-12-22, batches 13 and 14 | 26,909 | 87.3 % |
| `attr()`, `if()` and others, measured apart from 13 and 14 | 26,984 | 87.5 % |
| all of them together, in one run (`88e80160`) | 27,035 | 87.7 % |
| containing blocks, `shape-outside`, `text-box-trim`, controls, images | 27,387 | 88.9 % |
| containment, absolute boxes of vertical containers | 27,629 | 89.6 % |
| 2026-12-23, that lot after its review (`37842a76`) | 27,633 | 89.7 % |
| flex baselines and shorthand, font units, view-box images, quirks margins | 27,799 | 90.2 % |
| `place-self` of absolute boxes, `unsafe`, `cap`/`ic`/`rcap` units | 27,825 | 90.3 % |
| emoji and symbol fonts, font units, vertical text, first multi-column fixes | 27,912 | 90.6 % |
| combined and upright letters, vertical controls, letter spacing, emphasis marks | 28,064 | 91.1 % |
| ruby, justification, `text-autospace`, float shapes, natural sizes of SVG | 28,283 | 91.8 % |
| parts of tables, collapsed rows, negative margins, quirks line heights | 28,310 | 91.9 % |
| absolute boxes in cells, in split inline boxes and at their static position (`5a6bd867`) | 28,364 | 92.0 % |
| pages without a doctype, absolute boxes among lines, last baseline of a table | 28,403 | 92.2 % |
| tables in flex columns, lines of a font size of 0, empty editable boxes (`9bcaebb6`; 13 of the 100 won are the references mended below) | 28,503 | 92.5 % |
| 3D transforms, container queries, small capitals, float shapes from pictures, stand-in fonts (`8634659c`) | 28,843 | 93.6 % |
| columns and their breaks, anchors, absolute boxes, right-to-left columns (`14be8ef3`; 334 won, 11 lost) | 29,166 | 94.6 % |
| security and private pages, no change of layout (`55eb1441`) | 29,166 | 94.6 % |
| line clamps, scroll snapping, initial letters, first lines, translated boxes in columns (`c232859f`) | 29,340 | 95.2 % |

From the one-run line on, each row is a whole run of the 30,822 pages on one tree, and is compared page by page with the
row before: the last won 39 pages and lost none.

Three things about the measure itself, found on the way and mended:

- **Fourteen references were wrong**: Chromium had been asked before the page's fonts were there. They were made again; 13
  pages passed with no change of the engine.
- **The runner did not play animations** (it asked for a page's first instant only): 12 pages won and 1 lost by that alone.
- **The drawing library it measured text with was a day old** until the last row. Run again with the one that ships: 2 pages
  won, 1 lost. That page told of a real fault (the font of a letter after a rare sign, below).

Pages counted as lost because Chromium 152, the reference, does not do what newer browsers do (Edge 159 was asked): 11 of
`flow-start` and `flow-end`, 6 of `css-viewport/zoom/shape-outside-*`, 4 of `*-single-axis-scroll-container`, 2 of
`intrinsic-percent-replaced`. We follow the newer ones and the share pays for it.

The runner shapes scripts that join or stack their letters (Arabic, Indic) as the browser itself does since the row of
27,912: before, it compared pages of these scripts with letters laid one by one.

About 106 pages cannot pass as measured. In 29 of `motion`, Chromium's `getBoundingClientRect` leaves out where the path
starts, while its drawing has it (checked on `offset-path-ray-011`: it says 60, 50 and draws at 360, 250, where we do).
In 38 of them we follow the specification of `margin-trim`, as Safari does, and Chromium 152 does not have it. The list of
pages is never shortened: the share is always over 30,822.

**The runner does not compare what is painted.** A page whose box should be hidden and is not, or the reverse, passes: all
the `position-visibility-*` pages of css-anchor-position passed before anything implemented the property. On 2026-12-23
those 37 pages were compared apart, by `native/lilyframe-wpt/paint-compare.py`: Chromium 152 ran their scripts and gave its
screenshot (800 x 600), and the engine's draw list for the same document, scrolled the same, was filled in pixel by pixel.
The boxes' colours were the same on 37 pages of 37 (34 before two repairs this found). Not compared: text (made transparent
in both), images, scroll bars, and the changes a script makes seen as they happen: the engine drew the document as the
scripts left it.

**Fallbacks while scrolling.** Chromium keeps the last `position-try-fallbacks` option that fitted until it no longer
fits; we take the first that fits at each layout, so a box goes back to its own place sooner. Measured: a 300 x 200
`position: relative` box holds a scroller of the same size with an anchor 40 px high, 300 px down, and a box 50 px high with
`top: anchor(top); position-try-fallbacks: flip-block`. Unscrolled, both flip it, to 290. Scrolled by 150 once shown,
Chromium keeps it flipped, at 140; ours is back at 150.

### Rules measured in Chromium, not written in a specification

Where the specifications leave the choice, or Chromium does otherwise, small pages of our own were laid out by both and
compared box by box (`native/lilyframe-wpt`'s `page` command against Chromium 152). What came out:

- **Quirks mode** (no doctype, as on Hacker News): a line is only as high as what it holds, percentage heights go through
  blocks of automatic height, and so do the lines of the limited-quirks doctypes (HTML 4.01 and XHTML 1.0 Transitional).
  A table starts its text afresh (size, weight, style, alignment) and takes the color of the page's body, not of what
  holds it; a form has a margin under it; a text field's width includes its borders; `width: 20` is 20 pixels, but not
  `gap: 20`, `border-radius: 20` nor `border: 1 solid`; `color: 0f0` is a color, but not in `background`. A picture that
  did not load and was given one side is a square.
- **Tables**: a row under `visibility: collapse` takes no spacing in its group, but every group keeps the one before it; a
  table whose borders collapse has no padding; a misplaced caption or column is wrapped in a table of its own.
- **Absolute boxes** without insets shrink to the room from their static position to the edge they grow to, and to twice
  the way to the nearer edge when centered. In a cell aligned to its middle or bottom, one with a `top` or a `bottom`
  does not move with the content. One held by an inline box that a block splits is placed from the start of the first
  piece to the end of the last. Among lines, its static position is a point in width and the whole line in height: it is
  aligned by its own `justify-self` and `align-self` there, never by what its parent sets for its items.
- **Ruby**: the line makes room for the annotation's em box alone, and the annotations of a line share one baseline.
- **A line break** in a line height of 0 has no height, and a table lined up by last baselines sits on its last row's.
- **Justification**: with tabs in a line, only the spaces after the last one are stretched.
- **Emoji** (Apple Color Emoji): an emoji is as wide as CoreText draws it at that size, rounded to a pixel of the screen
  (20 px at 16 px of text), not as wide as the font's own table says.
- **A system font standing in** for letters a page's font lacks is tried on all the letters of that script still lacking
  before another is looked for. The letter it is chosen for is the first one that has a script: a kana after a rare
  bracket is drawn in the font it has alone, not in the bracket's.
- **A clamped text** (`line-clamp`) counts the lines of the blocks in it, those in its inline boxes as well, and has its
  ellipsis when anything in the flow follows its last line, an empty block too, a float not.

### What a script may set

A browser throws an invalid value away and the element keeps the one it had. Ours kept the invalid one: `e.style.left =
'NaNpx'`, or a `calc(100% + )`, sent the element elsewhere, on any site whose scripts compute a position before they know
it. Now the value is judged first (`css.refused`, answered by the compiler).

- **How it was measured**: 78,935 pairs of a property and a value were set by a script in Chromium 152 and in ours, words and
  units crossed with 712 properties, and values gathered in the sites of our fidelity tests; then 5,229 pairs of functions
  and arguments for `transform`, `filter` and colors.
- **Result**: of the 56,271 and 709 values Chromium keeps, none is refused. Of the 7,487 and 4,520 it refuses, 3,210 and
  692 are still kept: mostly a `calc()` of the wrong type (`translate(calc(2 * 3))`) and values whose parts are each right
  but wrongly put together. 15,177 pairs are of properties our bridge does not know.
- `@supports` and `CSS.supports` still say no to 1,930 pairs Chromium takes: long lists of fonts, some shorthands, old
  `-webkit-` names.

Not followed yet: in quirks mode, Chromium matches classes and ids whatever their case (`.Foo` and `class=foo`); we do not.

Known differences left on purpose, because they are faults of Chromium itself or of its version: a table's columns in a
direction of their own (`table-progression`, 5 pages), an empty relative inline box counted twice, `justify-self: left` at
a right-to-left static position (Chromium 152 fails that test).

## Fidelity to Chromium on known sites

`tests/fidelity` in unbound-web opens each address in our engine and in Chromium 152, same size, same language, and
compares the two pictures (`ssim`, a likeness from 0 to 1) and the place of each word. 24 sites, version 0.3.10:

| Site | First screen | Whole page | | Site | First screen | Whole page |
|---|---|---|---|---|---|---|
| vuejs.org | 1.000 | | | duckduckgo.com | 1.000 | 0.974 |
| Hacker News | 1.000 | 0.976 | | wikipedia.org (short page) | 0.999 | 0.972 |
| youtube.com | 0.998 | | | rust-lang.org | 0.996 | 0.996 |
| nextjs.org | 0.995 | 0.993 | | curl.se | 0.995 | 0.977 |
| github.com | 0.990 | 0.988 | | dreamnetwork.cloud | 0.988 | 0.950 |
| apple.com | 0.983 | 0.987 | | nodejs.org | 0.982 | 0.977 |
| example.com | 0.977 | | | google.com | 0.975 | |
| getbootstrap.com | 0.973 | 0.972 | | tailwindcss.com | 0.971 | 0.919 |
| archlinux.org | 0.969 | 0.960 | | stripe.com | 0.967 | 0.843 |
| vercel.com | 0.966 | 0.966 | | sqlite.org | 0.959 | |
| lemonde.fr | 0.956 | 0.564 | | python.org | 0.956 | 0.916 |
| developer.mozilla.org | 0.939 | 0.928 | | gitlab.com | 0.916 | 0.887 |

- 22 of these 24 first screens are at 0.95 or more, and 13 of the 19 whole pages measured.
- svelte.dev is not in the table: its whole page is at 0.981 and its first screen was not kept.
- Le Monde's whole page is low because ours is 800 px too tall: everything under it is compared with something else.
- Pages that change by the minute (news, advertisements, animations) lower a figure without a fault of ours.
- stackoverflow.com, npmjs.com, bbc.com, reddit.com and chatgpt.com asked for a human check, or refused: not measured.
  The tests never try to pass such a check.

## A zoomed page, against Edge

Measured on Windows on 2026-12-23, against Edge 159 with the page's own zoom (its profile's), in a window of 1,276 x 808
pixels. FrogLight's page is drawn in a window, or in a view (a tab): seven pages of nine drawn both ways are the same to
one level in 255 at 90, 110 and 150 %.

Lines of text off by a pixel or more, in 50 blocks of ten fonts at five fractional places:

| Zoom | 90 % | 100 % | 110 % | 125 % | 150 % | 200 % |
|---|---|---|---|---|---|---|
| Lines rounded to the screen alone (`1c6ecd77`) | 44 | 0 | 45 | 40 | 42 | 49 |
| to the screen and the zoom (`16723ddc`) | 12 | 0 | 5 | 8 | 4 | 0 |
| borders too (`20eec14f`) | 11 | 0 | 5 | 6 | 0 | 0 |
| lengths in 64ths of a zoomed pixel | 5 | 0 | 5 | 5 | 0 | 0 |

The five left are on the same rows as Edge's, which smooths them in gray (`will-change: transform`). Every box of the 50
is where Edge has it.

Drawn pixels that differ by more than 48 in 255 on a channel, in the test pages of the fidelity tool: before all of it, with
the lines, with the borders and the fields, with the 64ths and what scripts add:

| Page | 110 % | 125 % | 150 % |
|---|---|---|---|
| components | 55.6, 50.2, 50.2, 0.0 % | 53.9, 42.1, 42.1, 0.2 % | 42.5, 38.9, 38.9, 0.0 % |
| layout | 3.4, 2.7, 0.4, 0.2 % | 7.5, 6.3, 1.0, 0.3 % | 19.3, 18.5, 0.4, 0.3 % |
| legacy | 19.9, **23.1**, 23.0, 3.8 % | 36.1, 31.2, 27.0, 24.0 % | 44.2, 18.8, 16.4, 5.7 % |
| tables | 27.6, 21.5, 1.0, 0.2 % | 30.3, 27.5, 18.0, 0.4 % | 37.5, 32.7, 0.7, 0.6 % |
| forms | 48.8, 23.8, 19.5, 8.8 % | 40.9, **45.5**, 9.3, 8.5 % | 39.6, 28.4, 10.5, 10.3 % |

- **forms at 125 %** was worse with the lines alone because of its borders and its fields' widths.
- **legacy at 110 %** was worse because of its lengths: in 64ths of a CSS pixel, its boxes were up to 0.22 px too tall.
- **legacy at 125 %** still has a line of text a row off where its boxes are Edge's to 0.03 px: not explained yet.
- **Lines** (a border, an outline and its offset, a rule between columns) are whole pixels of the screen, rounded down and
  never under one, on a screen of 125 or 150 % as at that zoom (`tests/line_widths.rs`). An underline's thickness is not.

Left to do:

- `visualViewport`'s size, rounded where Edge's is not, and `outerWidth`, the page's where Edge has the window's;
- list markers, ruby and emphasis marks are now rounded at the zoom as the rest, but were not measured one by one;
- a real screen of 125 or 150 %: only its rule was measured, in Edge. FrogLight was not run on one.

Edge's rules for the two controls (`tests/control_sizes.rs`: ten fonts and sizes, six zooms, two screens; macOS's are not
measured, and unchanged), in the screen's pixels, `s` of them a CSS
pixel and the font at its size times `s`:

- **a text area** is `ceil(A x cols)` wide and its scrollbar's room, `A` a field's average width (the `x`'s, or its rounded
  value when greater); the room is 15 pixels at any zoom, 19 and 23 on a screen of 125 and 150 %, none with
  `overflow: hidden`;
- **a drop-down list**'s content is the font's rounded ascent and descent, without its line gap, and twice `floor(s)` more
  (nothing at 90 %, 2 at 100 to 150 %, 4 at 200 %); without its appearance, no more than the ascent and descent. The room
  beside its caption, 18, 20, 21, 25, 30 and 40 pixels at 90 to 200 %, is a fit of those six values, not a proven rule.

Which texts Edge 159 smooths in gray on Windows (each case alone on a white page, a screen of 1; measured, **not followed
yet**: only group opacity and filters are). A text is in subpixels unless it is in, or over, a layer of its own:

- **always gray**: in a box with `opacity` below 1, a `filter`, a `mask`, a `mix-blend-mode`, a scale, `will-change:
  transform`, or an animation of its transformation;
- **gray but over an opaque background of the same layer** (round corners and a child's background count, one at 90 % does
  not): `translateZ`, `backface-visibility: hidden`, `will-change: opacity`, `filter` or `top`, an animation of its opacity,
  `backdrop-filter`, `position: fixed`, and `sticky` where the page scrolls;
- **gray too**: a text painted over such a layer, where they meet, without an opaque background of its own;
- **in subpixels**: a 2D translation, a turn of half a degree, `overflow: auto`, `perspective` or `preserve-3d` alone,
  `clip-path`, `contain: paint`, rounded clips.

macOS draws every text in gray: nothing is to change there.

## Equal to itself

Several shortcuts are only allowed because a test shows that they change nothing:

- **Changes in place**: after any change by a script, the page's records must be those of a page compiled whole
  (`tests/support/in_place.rs`).
- **Pages before their pictures and fonts**: each one brought in, in any order, gives the page that waited for all
  (`tests/late_pictures.rs`).
- **The window's picture**: `FROGLIGHT_VERIFY_PICTURE=1` compares what is sent to the window, pixel by pixel.
- **One build to the next**: saved pages of seven sites (Wikipedia, react.dev, GitHub, Hacker News, Apple, MDN, YouTube)
  are drawn by both and compared at their top and 2,400 px lower. After `5a6bd867`, on nine sites: at least 99.7 % of the
  pixels were the same, but for the bottom of Hacker News (89.9 %), which is what the quirks above are for. After
  `7d5c550b`, the same nine sites: at least 99.8 %, but for Hacker News again (89.4 %), whose form now has its margin.
  Against Chromium 152, 34 of its 767 boxes were off before and 5 after; with the next lot (`39ed472f`), none is.

### No layout may double at each level

Some properties need a box laid out twice (a clamp, a float, a first line, a ruby annotation). If each level of a page
does, forty nested boxes are laid out 2^40 times and the window hangs. `retained/paint/tests/nesting.rs` nests 21 such
properties, alone and by pairs, in blocks and in inline boxes, 5 to 40 deep, and counts: at most 24 layouts a box.
It does not find what it does not nest: a review, by reading alone, found such a fault in blocks with ruby annotations
(`ba4e134e` to `55eb1441`, never in an installed version). They are in the test now, which hangs without the mend and takes
13 s with it.

## Safety

These have tests that must fail if the protection goes:

- A value read from an attribute by CSS (`attr()`) never becomes part of an address.
- A page of the web cannot make the browser ask an address of the local network, even through a redirect.
- A page process has only the network rights of the page it is given, and leaves when its browser does.
- `flet://` pages never run native code, never reach files, the environment or other programs.
- A script cannot read the clipboard without the user's own paste.

Not protected yet: a page's own Content-Security-Policy is not enforced, and page processes are not in a system sandbox.
**This must be said wherever the browser is presented.**

## Not tested, or only by hand

- Real macOS full screen, and the sound itself (that it is heard).
- Dead keys and accents in rich editors, on a real keyboard.
- Any site behind a login.
- Windows and Linux: every figure here is from macOS.
