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

From the one-run line on, each row is a whole run of the 30,822 pages on one tree, and is compared page by page with the
row before: the last won 39 pages and lost none.

The runner shapes scripts that join or stack their letters (Arabic, Indic) as the browser itself does since the row of
27,912: before, it compared pages of these scripts with letters laid one by one.

About 106 pages cannot pass as measured. In 29 of `motion`, Chromium's `getBoundingClientRect` leaves out where the path
starts, while its drawing has it (checked on `offset-path-ray-011`: it says 60, 50 and draws at 360, 250, where we do).
In 38 of them we follow the specification of `margin-trim`, as Safari does, and Chromium 152 does not have it. The list of
pages is never shortened: the share is always over 30,822.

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
  before another is looked for.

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

## What an image a script adds costs

**Method.** One test, `cost_of_rows_cloned_from_a_template` (`native/lilyframe-jsbridge/src/tests.rs`, ignored by the
suites): 1,000 rows of 10 elements put in a page by a script, 20 rounds, the bridge alone, V8, release build. The figure is
the instructions of one round (`/usr/bin/time -l`, the program's start taken off), the median of 3 to 5 runs. Apple M1 Pro,
16 GB, macOS 27.0, rustc 1.98.1, 22 and 23 December 2026. Instructions are given rather than times because other programs
were running (load average 17 to 102).

**A correction that made rows dearer.** An image cloned out of a `<template>` was never asked for: Chromium asks for it and
fires its `load` event. Since `702597b7` we do too.

| 1,000 rows | before `702597b7` | after |
|---|---|---|
| cloned, no image | 391.1 M | 402.9 M (+3 %) |
| cloned, an image each | 383.7 M | 663.8 M (**+73 %**) |
| `innerHTML`, no image | 534.3 M | 538.7 M |
| `innerHTML`, an image each | 762.3 M | 767.9 M |
| `new Image()` | 350.5 M | 351.0 M |

An earlier run of this measure gave 349.6 to 613.5 M for the cloned image (+75 %). In both the picture was missing.
In a real window (FrogLight 0.3.10), 1,000 rows without an image take 14 ms before and after (best of the runs); with one
each, 14 to 16 ms before and 22 to 25 ms after.

**Where the instructions go**, for one image that is found, about 200,000 in all: the path its event follows 75,500; the
`img` object made for the event 33,500; its address 31,200; its attributes and the choice of a source 13,900; the task
12,600; the record and the end 9,000; the listeners 7,500; its state and number 7,100; the event object 5,600; finding and
forgetting it 4,400.

**Three cuts**, for every page: no `load` or `error` event is made when nobody can hear it; the document's `<base>` is looked
for only when one came or went; an address is read without making a `URL` object. Four commits built the same way, medians of
5 runs taken in turn; the runs of one figure are within 8 M of each other, 14 M for the link's `href`. The last column has
the commits that followed too (a moved image asked for again, an iframe's origin).

| 1,000 rows | `55eb1441` | two cuts, `1d201b12` | three, `fcee06cb` | all, `52683057` |
|---|---|---|---|---|
| cloned, an image each | 593.2 M | 474.2 M | 458.4 M | 461.8 M (-22 %) |
| `innerHTML`, an image each | 697.9 M | 614.8 M | 599.3 M | 599.6 M (-14 %) |
| `new Image()` | 343.2 M | 306.6 M | 297.6 M | 283.4 M (-17 %) |
| a `<base href>`, an image each | 621.9 M | 478.4 M | 464.6 M | 468.2 M (-25 %) |
| a `<base href>`, a link's `href` read after each | 467.7 M | 445.7 M | 449.1 M | 448.5 M (-4 %) |
| an `onload` on each image | 666.6 M | 666.6 M | 656.2 M | 658.5 M (-1 %) |
| a listener capturing `load` | 594.9 M | 596.2 M | 587.0 M | 587.7 M (-1 %) |
| cloned, no image | 400.7 M | 402.1 M | 403.4 M | 403.4 M |

The third cut takes 15,800 instructions off an image. It does nothing for the link's `href`: what it shows there is less than
the runs differ by.

The search for `<base>` grew with the page, which its cut ends. A `<base>` without `href`, an earlier run, the first two cuts
only: 250 rows 220.5 to 142.1 M (-36 %), 1,000 rows 952.5 to 477.9 M (-50 %), 2,000 rows 2,579.3 to 905.8 M (-65 %).

**What stays.** A row with an image costs 14 % more than one without; it cost 48 % more before the cuts. An `onload` on each
image, or a listener that captures `load`, still pays for its events. These figures are the bridge's alone: no layout, no
drawing.

**What is checked.** Which events are heard, by whom and in which order (19 cases, `tests/load_listeners.js`), which `<base>`
counts (12, `tests/base_element.js`), and what an image moved from a document to another asks for (13,
`tests/moved_images.js`) are Chromium 152's own answers, kept beside the cases.

**Where an image still differs from Chromium.** These moments are left out of the cases:

- Read at once after its move to another document, an image that had loaded says 0 x 0 until it has loaded again.
  Chromium keeps the old one until the next microtask.
- `currentSrc` already names an image still on its way. Chromium's is empty until its size is known.
- An image given its address inside a removed iframe, then put back in the page, fires `load`. Chromium loads it and
  fires nothing.

## Safety

These have tests that must fail if the protection goes:

- A value read from an attribute by CSS (`attr()`) never becomes part of an address.
- A page of the web cannot make the browser ask an address of the local network, even through a redirect.
- A page's origin is never read from what its markup says: an `about:srcdoc` or `about:blank` iframe has that of the page
  that made it, a sandboxed one has none. A `<base>` naming another site does not make that site's pictures readable
  through a canvas (`tests/frame_origin.js`, `tests/sandbox_origin.js`: 17 pages, Chromium 152's answers).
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
