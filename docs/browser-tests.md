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

The same suites on the engine of version 0.3.15 (`7d09b5a4`, 2026-12-23, evening), whole:

| Suite | Passed | Failed | Skipped |
|---|---|---|---|
| Core | 1,031 | 0 | |
| Compiler | 1,001 | 0 | |
| Host | 1,216 | 0 | |
| FrogLight | 232 | 0 | |
| V8 bridge | 708 | 0 | |
| QuickJS bridge | 695 | 0 | |
| Electron side | 590 | 0 | 14 |
| Browser, driven as a user would, with V8 and then with QuickJS | 42 and 42 | 0 | |

(The browser's 42 are the checks of its new window alone; the 90 of the table above count the older ones too.)

And on the engine that follows it (`0afa3114`, 2026-12-24, 01:05 to 01:31, the machine busy with other builds), each once:

| Suite | Passed | Failed | Skipped |
|---|---|---|---|
| Core | 1,128 | 0 | |
| Compiler | 1,073 | 0 | |
| Host | 1,317 | 0 | |
| FrogLight | 237 | 0 | |
| HTML parser | 15 | 0 | |
| V8 bridge (on `e5bc907e`, the same bridge) | 733 | 1 | |
| QuickJS bridge (on `e5bc907e`, the same bridge) | 719 | 0 | |
| Electron side | 621 | 2 | 14 |

The V8 one that failed is the one named below; alone, it passed 3 times of 3. The two of the Electron side fail each time:

- `apart`: the test still expected an old limit. A `srcdoc` document may now read the pixels of a picture of its own page's
  site, as in Chromium 152. The test is brought up to date and passes with V8 and with QuickJS; its two others, on what
  isolated documents and other sites must not read, had passed.
- `address-names`: on macOS, a page at `/a:b/c:d/` or at `/a%5Cb` closes its window. Versions 0.3.15 and 0.3.16 do so too:
  the test is new, the fault is not. Mended in the lot after them (`724699b7`).

Of the Electron side, the 38 tests of the views and of the page hosts were run again on `ab65f564` (one host test of that
lot failed at first, a page that did not follow the user's wish for less motion: mended, and run again). The pictures of
other sites as scripts see them, the page's fetches, its cache and its early requests (30 tests) were run on `7d5c550b`:
two of the four picture tests had been failing since `0c5955c7` (22 December), where bodies began to be handed over as
the network brings them: such a picture was drawn, but told the page's scripts that it was 0 by 0. No installed version
had it. It was found by running the same test on older commits, one after the other.

And on the engine after that (`b1c30339`, 2026-12-24, 02:50 to 03:34, the machine very busy: up to 166 programs waiting for
its 8 cores), each once:

| Suite | Passed | Failed | Skipped |
|---|---|---|---|
| Core | 1,144 | 0 | |
| Compiler | 1,093 | 2 | |
| Host | 1,359 | 0 | |
| FrogLight | 238 | 0 | |
| Fonts | 33 | 0 | |
| HTML parser | 15 | 0 | |
| V8 bridge | 753 | 0 | |
| QuickJS bridge | 738 | 0 | |
| Electron side | 628 | 0 | 14 |
| Its security files with QuickJS | 18 | 0 | |
| Browser, driven as a user would, with V8 and then with QuickJS | 41 and 42 | 1 | |

The compiler's two are bounds on time (`deep_parentheses_in_any_property_compile_on_a_small_stack`, 164.7 s for 120;
`refused_and_shorthand_expansions_count_in_the_budget`): both passed when run alone, with 90 programs waiting. The browser's
one was not named by the script that ran it, a fault of the script; all 42 passed when run again. Repeated six more times it
failed once and was named: a fault of the browser's own page, not of the machine's load ("A line that stayed behind" below).

And on the engine after that (`2008e333`, 2026-12-24, 04:35 to 05:18, the machine busy: 40 to 100 programs waiting for its 8
cores), each once:

| Suite | Passed | Failed | Skipped |
|---|---|---|---|
| Core | 1,156 | 1 | |
| Compiler | 1,100 | 0 | |
| Host | 1,363 | 1 | |
| FrogLight | 241 | 0 | |
| Fonts | 33 | 0 | |
| HTML parser | 15 | 0 | |
| V8 bridge | 756 | 0 | |
| QuickJS bridge | 740 | 0 | |
| Electron side | 629 | 0 | 14 |
| Its security files with QuickJS | 18 | 0 | |
| Browser, driven as a user would, with V8 and then with QuickJS | 42 and 42 | 0 | |

The two are bounds on time: `abi44_spanner_rows_stay_within_bounds` took 24.9 s of the 20 it has, and
`an_overlay_bar_at_rest_wakes_its_view_when_it_fades_and_does_not_animate_until_then` 1.164 s. Both passed when run alone. The
first takes no longer than on the version before: 3.6, 3.8 and 3.8 s of processor here, 3.9, 3.9 and 4.1 there.

And on the engine after that (`41bda1e6`, 2026-12-24, 06:39 to 07:28, the machine busier still: 70 to 220 programs waiting),
each once:

| Suite | Passed | Failed | Skipped |
|---|---|---|---|
| Core | 1,163 | 0 | |
| Compiler | 1,103 | 0 | |
| Host | 1,386 | 0 | |
| FrogLight | 241 | 0 | |
| Fonts | 33 | 0 | |
| HTML parser | 15 | 0 | |
| V8 bridge | 778 | 0 | |
| QuickJS bridge | 762 | 0 | |
| Electron side | 634 | 0 | 14 |
| Its security files with QuickJS | 18 | 0 | |
| Browser, driven as a user would, with V8 and then with QuickJS | 41 and 41 | 1 and 1 | |

The browser's two are two different checks, once each. With V8, a page was shown and its tab still said "loading" 20 s later
("pages déjà vues"): it passed 8 times of 8 alone, as on 0.3.17. The whole 42 were then run twelve times more, six on this version
and six on 0.3.17, in turn (07:31 to 07:56, V8): no failure in any. **It was not reproduced and its cause is not known.** With QuickJS, "relief" read the page's heights 0.1 s after the move had ended, before the
page had the last of them (-0.6 px of more than -1): the check's own wait is too short for a machine that busy.

And on the engine after that (the Electron side and both bridges on `12689016`, the rest on `f700785d`, whose layout, compiler
and host are the same; 2026-12-24, 08:25 to 09:43, the machine as busy: 30 to 196 programs waiting), each once:

| Suite | Passed | Failed | Skipped |
|---|---|---|---|
| Core | 1,182 | 0 | |
| Compiler | 1,110 | 0 | |
| Host | 1,408 | 0 | |
| FrogLight | 242 | 0 | |
| Fonts | 33 | 0 | |
| HTML parser | 15 | 0 | |
| V8 bridge | 790 | 0 | |
| QuickJS bridge | 774 | 0 | |
| Electron side | 720 | 3 | 14 |
| Browser, driven as a user would, with V8 and then with QuickJS (`f700785d`) | 42 and 42 | 0 | |

And on the engine after that (`a42cd2cf`; 2026-12-24, 12:41 to 13:18, the machine busy: 20 to 250 programs waiting), each once:

| Suite | Passed | Failed | Skipped |
|---|---|---|---|
| Core | 1,198 | 0 | 9 |
| Compiler | 1,125 | 0 | 4 |
| Host | 1,439 | 0 | 6 |
| FrogLight | 244 | 0 | 2 |
| Fonts | 33 | 0 | |
| HTML parser | 15 | 0 | |
| Drawings (`lilyframe-svg`) | 47 | 0 | |
| V8 bridge | 808 | 0 | 17 |
| QuickJS bridge | 792 | 0 | 14 |
| Electron side | 749 | 0 | 14 |
| Its security files with QuickJS | 18 | 0 | |
| Browser, driven as a user would, with V8 and then with QuickJS | 42 and 42 | 0 | |

What the runs before the last found, first and last:

- **A regression of that lot, mended before it was pushed.** A module written in the page (`<script type="module"
  crossorigin="use-credentials">`) asked for what it imports without the cookies its element says. The `foreign-modules` test
  failed 11 times of 11 with it, and passed 24 times of 24 since, with V8 and with QuickJS, 30 to 196 programs waiting.
- **The page of an iframe asked for twice.** Two of the three above, the third is the test that holds them: an iframe that leaves
  right after its load. It failed now and then, by who came first. Mended after this run (`949251f7`); the whole test, 86 cases,
  was then run six times. V8: 3 of 3. QuickJS: 2 of 3; the case that failed, once, with 166 programs waiting, had its two pages
  asked for as they should, and what the second one says of itself had not come. That is another matter, and not explained.
- **A fault of a test.** `page-caches` counted as used by a site the fonts of the system, which every site touches.
- **Not explained.** A worker of the `foreign-modules` test was said "unheard" in the first runs, about 08:40. It answered each
  time since (35 runs).

Known: one V8 test fails now and then on a busy machine
(`unused_iframes_make_no_realm_and_a_removed_ones_realm_is_freed`), and two QuickJS tests too. The V8 one, run twelve at a
time in turn on two versions (2026-12-23, 192 runs of each): 15 failures on `7d09b5a4`, 21 on `57bdcfaa`; alone, none in 6.
The iframe's realm is freed every time. What fails is a bound on the bytes left after it: 5.1 or 6.7 MB there, of 6.3 to 7.5
with the iframe and 3.4 before it. What V8 still holds then was not looked for.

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
| lines of atomic inlines and of `nowrap`, `text-fit`, ruby, one HTML parser (`4c37df91`; 0.3.15 is the row before) | 29,510 | 95.7 % |
| anchors read in `calc()`, their percentages and their scrolling, by a second Mac | 29,597 | 96.0 % |
| flex and grid alignment, `sibling-index()`, scroll bars' room, by a Windows PC | 29,614 | 96.1 % |
| CSS 2: list markers, `<details>`, tables, cascade layers, calculations; empty boxes at a line's end (59 won, 19 lost, of which 17 are mended in the last row) | 29,654 | 96.2 % |
| nested columns with spanners and absolute boxes (`3ffe26ed`; 19 won, none lost) | 29,673 | 96.3 % |
| namespaces in selectors, vertical captions, zoomed pages, font features (`eb4bb7dc`; 22 won, 3 lost) | 29,692 | 96.3 % |
| keyword sizes against a maximum, baselines of flex and grid containers that scroll, absolute boxes past their columns (`470cea23`; 5 won, none lost) | 29,697 | 96.35 % |
| what is on a line before a float, breaks at the edges of inline boxes, a closed `<details>`, times without their unit, fonts' sizes on a Retina screen (`0afa3114`; `css/CSS2/floats` 1 and `css/CSS2/floats-clear` 1 won, none lost) | 29,699 | 96.36 % |
| tables and grids cut between columns by their rows, columns in columns, stacked grids' subgrids (`0426d549`; 82 won, none lost) | 29,781 | 96.62 % |
| rows of columns that wrap, around spanners and in the columns of another, by a Windows PC; buttons, sticky boxes (`35e5f47b`; 22 more won, none lost) | 29,803 | 96.69 % |
| tab stops and the room between texts of two scripts, spanners among nested rows by a Windows PC, what columns moved told where it is (`70e3a872`; 25 won, none lost) | 29,828 | 96.78 % |
| nested columns that go on in rows, the edges of boxes, grids and fieldsets cut between columns, empty rows of a cut grid (`41bda1e6`; 31 won, none lost) | 29,859 | 96.88 % |
| floats beside one another cut between columns, the string a hyphenated line ends with, letters that kern across a box's edge; rows of flex containers and grids whose breaks are bad ones, by a Windows PC (`8d5535ae`; 46 won, none lost) | 29,905 | 97.02 % |
| absolute boxes in columns and down broken flex containers, what overflows a column and the heights and gaps of their rows, by a Windows PC and here; animated `::before` and `::after`, the drawings of an SVG past its box; boxes found under a turned clip (`a42cd2cf`; 53 won, none lost) | 29,958 | 97.20 % |

From the one-run line on, each row is a whole run of the 30,822 pages on one tree, and is compared page by page with the
row before: the last three won 129 pages together and lost none.

Three things about the measure itself, found on the way and mended:

- **Fourteen references were wrong**: Chromium had been asked before the page's fonts were there. They were made again; 13
  pages passed with no change of the engine.
- **The runner did not play animations** (it asked for a page's first instant only): 12 pages won and 1 lost by that alone.
- **The drawing library it measured text with was a day old** until the last row. Run again with the one that ships: 2 pages
  won, 1 lost. That page told of a real fault (the font of a letter after a rare sign, below).

Pages counted as lost because Chromium 152, the reference, does not do what newer browsers do (Edge 159 was asked): 11 of
`flow-start` and `flow-end`, 6 of `css-viewport/zoom/shape-outside-*`, 4 of `*-single-axis-scroll-container`, 2 of
`intrinsic-percent-replaced`, 1 of `css-sizing/replaced-percent-min-width-max-content`, and `border-spacing-014`, `-036`
and `-047` of CSS 2. We follow the newer ones and the share pays for it: 27 pages.

The runner shapes scripts that join or stack their letters (Arabic, Indic) as the browser itself does since the row of
27,912: before, it compared pages of these scripts with letters laid one by one. On Windows, where the pages are compared with
Edge 159's boxes, it has the engine shape emoji sequences and ligatures since `b82ef6f2`: 2 pages, `font-variant-position-04` and
`letter-spacing-ligatures-001`, were won there by the runner alone, with no change of the engine.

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
- **Lines chosen together beside floats** (`text-wrap: balance` and `pretty`): the lines are chosen with the room of their
  own place, as many being beside the floats as the block's own line height tells, when that room changes once (floats of
  one width one under the other are one float; one that starts within the first line counts from its top). `balance`
  keeps, for each word, the way there whose lines leave the least room (the sum of the squares), not the best of all
  ways; a last line of one word costs more; more than six lines are left as they are. `pretty` waits, line by line, until
  the room changes no more than once. Where the first word does not fit beside the float, `balance` takes the narrowest
  width that gives as many lines. A picture in the text, a `vertical-align`, a larger font in the line, a
  `shape-outside` or a float among the words leaves the lines full. Measured on 23 December 2026 with Chromium
  152.0.7977.30: 82 written cases, 50 of them broken otherwise before and none now; random paragraphs of 5 to 26 words,
  2,500 beside one float and 2,500 beside two, each laid out in the three styles: Chromium chose the lines of 2,773 of the
  10,000 balanced or pretty ones, all otherwise than here before (looked at on the first 250 of each), 10 now. Not alike:
  a float in the middle of a word, which goes down with it in Chromium.
- **The font of a block's lines**: a block whose text is all in inline boxes has the text's face, made ones too (a weight
  between two hundreds, a slant, a `font-size-adjust`). Without it each line of GitLab's quote, at weight 660, was 1 px
  too high.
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
- **Lengths that are no number** (`1e39px`, a division by zero in a `calc()`): Chromium holds them to 33554432 px. Ours
  holds a sum to 33554428 and refuses a declaration one of whose parts is written beyond what a number holds: its
  property keeps its former value. Known, left as it is; the test tells both (`tests/abi41_43.rs`).
- **Text set upright from top to bottom** (`writing-mode: vertical-rl`, ten Japanese letters at 16 px): not alike for fonts
  that lack the letters. Chromium gives 160 px where the font asked for is Arial, `sans-serif` or Courier, and 155.656 for
  `system-ui`; ours 163.203, the letters' width across. Times, `serif`, Hiragino Sans and Hiragino Mincho are alike. Not
  mended yet.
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

In quirks mode classes and ids match whatever their case (`.Foo` and `class=foo`), in style sheets and in scripts, as in
Chromium (`any_case_names.html`: 28 elements, both modes).

Known differences left on purpose, because they are faults of Chromium itself or of its version: a table's columns in a
direction of their own (`table-progression`, 5 pages), an empty relative inline box counted twice, `justify-self: left` at
a right-to-left static position (Chromium 152 fails that test).

## Fidelity to Chromium on known sites

`tests/fidelity` in unbound-web opens each address in our engine and in Chromium 152, same size, same language, and
compares the two pictures (`ssim`, a likeness from 0 to 1) and the place of each word. 28 sites on 23 December 2026,
18:04 to 18:17, one page at a time, one run each, with the engine of version 0.3.15 (commit `ab7d54bc`; the one mend after
it changes nothing drawn) on a MacBook Pro M1 Pro with macOS 27:

| Site | First screen | Whole page | Height, Chromium / ours |
|---|---|---|---|
| Hacker News | 1.000 | 1.000 | 1267 / 1267 |
| react.dev | 1.000 | 0.975 | 8886 / 9096 |
| vuejs.org | 1.000 | 1.000 | 2431 / 2431 |
| wikipedia.org (short page) | 1.000 | 0.972 | 3114 / 3114 |
| duckduckgo.com | 0.999 | 0.989 | 11242 / 11242 |
| google.com | 0.998 |  |  |
| svelte.dev | 0.998 | 0.979 | 3343 / 3344 |
| youtube.com | 0.998 |  |  |
| wikipedia.org | 0.997 | 0.964 | 34436 / 34437 |
| rust-lang.org | 0.996 | 0.996 | 3490 / 3490 |
| curl.se | 0.995 | 0.977 | 1901 / 1901 |
| nextjs.org | 0.995 | 0.993 | 6242 / 6243 |
| lobste.rs | 0.994 | 0.993 | 1783 / 1783 |
| getbootstrap.com | 0.992 | 0.990 | 1025 / 1025 |
| developer.mozilla.org | 0.992 | 0.966 | 5400 / 5401 |
| github.com | 0.991 | 0.988 | 3599 / 3599 |
| dreamnetwork.cloud | 0.989 | 0.963 | 5939 / 5939 |
| nodejs.org | 0.982 | 0.977 | 977 / 978 |
| example.com | 0.977 |  |  |
| apple.com | 0.976 | 0.984 | 6080 / 6080 |
| tailwindcss.com | 0.971 | 0.919 | 10272 / 10271 |
| archlinux.org | 0.968 | 0.961 | 1695 / 1694 |
| vercel.com | 0.966 | 0.972 | 5126 / 5670 |
| stripe.com | 0.964 | 0.929 | 15150 / 14510 |
| lemonde.fr | 0.963 | 0.954 | 11378 / 11390 |
| sqlite.org | 0.958 |  |  |
| python.org | 0.894 | 0.854 | 2867 / 2843 |
| about.gitlab.com | 0.868 | 0.882 | 9540 / 9547 |

- 26 of these 28 first screens are at 0.95 or more, and 20 of the 24 whole pages measured. The others are single screens.
- python.org shows another picture of its carousel at each load. Le Monde changes at each load too: pages that change by
  the minute lower a figure without a fault of ours.
- What was found under the low figures, and is mended after that version: a quote's lines 1 px too high and its text not
  balanced beside its picture (GitLab), scripts that asked for `document.currentScript` in a promise (Tailwind's
  animations). Still there: letters a font changes by their neighbours (Vercel's « AI », 3.5 px), what a box left for later
  (`content-visibility: auto`) keeps as its height (Vercel's 5670 for 5126), a part of Stripe's page (14510 for 15150).
- Where a page of a site was measured before with version 0.3.10: Stripe's whole page 0.843, Le
  Monde's 0.564, GitLab's 0.887.
- **A fault of versions 0.3.11 to 0.3.13**: files named by a style sheet of another folder were looked for in the wrong
  place, so sites lost pictures, fonts and imported sheets (from 22 December, 23:20, commit `06c43213`, mended in
  `429413ad`). The page tests above and the suites did not see it; this comparison did. First screens before and after the
  mend: archlinux.org 0.567 and 0.968, tailwindcss.com 0.780 and 0.971, svelte.dev 0.910 and 0.998, nodejs.org 0.914 and
  0.982, nextjs.org 0.924 and 0.995, getbootstrap.com 0.950 and 0.969. Since then it is run before each version.
- stackoverflow.com, npmjs.com, bbc.com, reddit.com and chatgpt.com asked for a human check, or refused: not measured.
  The tests never try to pass such a check.

## What a page does, beside Chromium 152

Pages of our own, gone through by Chromium 152 (chrome-headless-shell 152.0.7977.30, a new profile each time) and by the
engine, with a server on this machine that writes down what it is asked. They are the fixtures of the tests named, in
`native/unbound-electron/test`, which hold what Chromium did.

### The last events of a page

`last-events.test.cjs`, three runs of Chromium, the same each time:

- `beforeunload` comes when the page is asked to go, inside the click for a link; then `pagehide` (`persisted` false, the
  page still visible), `visibilitychange` (hidden) and `unload`.
- **The outermost document first**: the three of the window's page, then those of its first iframe, of the iframe in
  that one, of its second iframe. The HTML standard's text says the innermost first. Chromium is followed.
- The promises settled in one run before the next; no timer, frame or message does.
- A handler that never ends is stopped, and the next page comes. (Here after 500 ms, the next page being loaded
  meanwhile. Chromium's ran 11 s when the next page was of the same site, which waited 8 s for it, and its 20 s to the
  end when it was of another, which came at once; two runs.) A `beforeunload` that asks to stay, without a gesture of
  the user in the page, is not obeyed.

Before (`51664ba5`), none of the four events came in either engine, whichever way the page was left.

**A closed window is out of sight at once**, whatever its page does then. With a page that takes 600 ms over its last
events, the window server's list read all the while (`fixtures/closed-at-once`, 6 windows of each kind in turn, load
average about 40): it left the screen 31 to 140 ms after `close()`, and 798 to 1,119 ms before, after `closed` itself
(603 to 610 ms, the same in both): AppKit's animation waited for the page.

**What they cost the next page**: nothing that can be told from the machine's own noise. Two pages of a server of this
machine, each a click away from the other; from the click to the next page's first script, by the machine's clock, window
hidden; pages with no listener, with one for each of the four events, and with an `unload` that never ends. Medians, on a
busy machine (load average 80 to 150), the versions one after the other in each turn:

| | Clicks of each kind | No listener | Four listeners | An endless `unload` (20 clicks) |
|---|---|---|---|---|
| V8, without the events | 78 | 464 ms | 476 ms | 472 ms |
| V8, with them | 78 | 600 ms | 618 ms | 593 ms |
| QuickJS, without the events | 78 | 716 ms | 746 ms | 729 ms |
| QuickJS, with them | 78 | 615 ms | 608 ms | 656 ms |
| V8, without, a second time | 68 | 425 ms | 442 ms | |
| V8, with them, a second time | 68 | 433 ms | 428 ms | |

Only a line is to be read across: from one line to another the machine's load counts more than the version (V8's 136 ms
of the first time are 8 ms the second). Within one run, a page with four listeners came from 48 ms sooner to 37 ms later
than one without, where the events are sent and where they are not.

### What a page still says as it is left

`last-words.test.cjs`, three runs of Chromium: a beacon (`navigator.sendBeacon`), a `fetch` with `keepalive` and a plain
one, to the page's own site and to another, asked in the script that leaves and in each of the four events, for 8 ways
of leaving (a link to its own site and to another, the address bar, a reload, the window closed, and a link from a page
of each of three referrer policies). The server's side of it, in every run:

- every beacon and every `keepalive` arrives; a plain one sometimes, in Chromium, and never here;
- the origin, the referrer and the cookies are those of the page that is left: its whole address for its own site and
  its origin for another, or what its policy says; its `Lax` and `Strict` cookies for its own site alone;
- 64 KiB of bodies under way for each document, both kinds together, an iframe having its own 64 KiB;
- a server that never answers is let go 30.0 s after the page went, an answer that never ends 0.3 s after (one run).

Before (one run with each engine), nothing asked in one of the four events arrived. Of what the script that leaves asks,
V8's page sent some for one of the six ways that have such a script and nothing for the others, QuickJS's some or all for
the six.

### Which iframes load

`frames-below.test.cjs`: 17 places in a page 21,000 pixels tall seen through a window of 400 by 300. Each iframe's page has a
script, a picture, an iframe and a lazy one; what counts is all the server was asked for.

| Where the iframe is | Before | Now |
|---|---|---|
| in view; lazy, in view; lazy, far below | as Chromium | as Chromium |
| just below the window's edge: of its own site, of another, `srcdoc`, added by a script, lazy (5 places) | nothing, ever | as Chromium |
| below, far below, above, beside, not shown; far below of another site, `srcdoc`, added by a script (8 places) | itself, nothing of the iframes in it | as Chromium |
| lazy, not shown | loaded | as Chromium: not loaded |
| **The same as Chromium** | **3 of 17** | **17 of 17** |

"Before" is one run with V8, "now" one with each engine.

### Tab stops

Where a tab goes, against Chromium 152, on 46 boxes of 22 lines (2026-12-24, one run, Retina scale 1): 14 were elsewhere, 1
is now. The stops are counted in the spaces of the block whose lines they are on, with its letter and word spacing, whatever
the text a tab is in has: a `<code>` of 13 px in a `<pre>` of 16 has the stops of 16. Ours were of the text's own font. A
`tab-size` may be a fraction (2.5) or as large as one likes (400px): ours was a whole number up to 126, or pixels up to 127.
On a justified line each tab is widened as each space is, once at its stop (21 lines probed): ours gave nothing to what came
before the last tab.

The one left: with `white-space: break-spaces`, a tab past its line's start is as wide as one at it. **Not mended yet.**

### A page written from right to left, in its window

The window has the writing mode and the direction of its page (CSS Writing Modes 3, "the principal writing mode"): the body's,
or the html element's where the body gives the window nothing. So a page of `dir=rtl` narrower or wider than its window is set
against its right side, and a box fixed or placed in it stands there too: with `left`, `right` and `width` all given it is `left`
that gives way, and a box with neither stands at the right. Ours gave the direction to the page and not to the window: the text
was right, and every such box was at the left.

- Method: 17 pages of roots and of fixed and absolute boxes (right to left, vertical, both; html and body of different
  directions; html narrower and wider than the window, with margins, with `contain`), laid out by Chromium 152 and by the
  engine, each element's rectangle compared to within 0.02 px. MacBook Pro M1 Pro, macOS 27.0, window 1000 px wide, no bars,
  scale 1, 2026-12-24. One run: layout has no noise.
- Boxes that differ: none (up to 8 of the 12 of a page before).
- The window's own vertical bar stays on its right, though a box that scrolls and runs from right to left has its bar on its left
  (`LF_UI_OVERFLOW_BAR_ON_RIGHT`). Headless Chromium shows no classic bars: this follows its source and what Edge 159 showed on
  Windows, and has not been compared box by box.
- A change of the direction or of the writing mode of the html element or the body by a script or a width compiles the page
  again; any other change of the two is still made in place.
- Different, and known: an iframe whose page runs from right to left has its classic bar on its left in Chromium, on its right
  here.
- WPT: four pages of css-anchor-position (`position-area-overflow-icb-*`) pass with it, none of the 30,822 is lost.
- Tests: `right_to_left_windows.rs` of the host (ten pages, Chromium's boxes), `window_direction.rs` of the compiler,
  `a_right_to_left_window_keeps_its_bar_on_its_right` of the core. The host's `window_scrolls_back.rs` and `rtl_box_bars.rs`,
  which were skipped but on Windows, hold no text: they now run on every machine.

### Letters that kern across an inline box's edge

`P<span>A</span>`: the two letters are nearer to one another than their widths say, and the `span` starts somewhere between
them. Where depends on the font. HarfBuzz, which Chromium shapes text with, takes half of a pair's kerning off the first
letter and half off the second when the font keeps its pairs in an old `kern` or `kerx` table (`hb_kern_machine_t`); all of it
off the first one when they are in `GPOS`. On macOS, Times, Helvetica and Helvetica Neue have the old tables only; Arial,
Verdana, Avenir and most web fonts have `GPOS` or no pairs.

The engine knew of the halves (`FontTraits::split_kerning`) and moved the box's edge by one, but not the word in it, and a
box is as wide as both: the change never showed, and no test had it on. Now a word that kerns with another text's is told with
the two shares (`Sink::word_between`), for the boxes, for what is painted and for the lines a script reads.

- Method: four pages of small lines (`P<span>A</span>` and their like, nested boxes, spaces before and after the edge, collapsed
  and kept, `letter-spacing`, right-to-left blocks, `<bdo>`, lines broken between the two letters) in Times, Helvetica, Arial and
  Avenir, laid out by Chromium 152 and by the engine; each element's rectangle compared to within 0.02 px.
  MacBook Pro M1 Pro, macOS 27.0, window 1000 px wide, scale 1. One run: layout has no noise.
- Boxes that differ, of 159: 4 (47 of the 132 of the first three pages before the change).
- Those left: one in Avenir (1.08 px, not looked into), and three at the start of a line that a break put there: Chromium sets
  the first word of such a line again by itself, so it kerns no more with what follows it in another element either. Ours only
  drops what it shared with the line before.
- WPT: seven pages of css-display and one of CSS2 pass with it, none of the 4,679 pages of text and of the 963 that failed is
  lost.

### What a hyphenated line ends with

`hyphenate-character` says what is drawn where a line breaks at a soft hyphen. Our `@supports` answered that it was known, and
nothing read it. Against Chromium 152 (2026-12-24, one run, Retina scale 1, 36 texts of one soft hyphen: 16 in their least
width, 20 in a given one), 17 differed, 2 do now. What was probed, and is ours:

- the string is as wide as its letters in the text's own font, with no letter spacing, not even between them, and a whole
  number of layout units (1/64 px);
- it is counted where the line breaks and in the least width; one with no room for it goes past the line's end;
- `auto` is the font's hyphen (U+2010), or its hyphen-minus when it has none (Monaco);
- it is inherited, `-webkit-hyphenate-character` is the same property, and `getComputedStyle` answers it as a string.

The two left: a string of a letter the text's font lacks is as wide as that font's empty box (Chromium takes another font's
letter), and a line break in a string is as wide as a space of the text's font (Chromium: 5 px for 5.56).

**Not mended yet**, `hyphens: auto` on a word broken twice: Chromium hyphenates again what is left of the word at each line's
start (`im-ple-men-tation`, as `tation` has no hyphen of its own), ours hyphenates the word once (`im-ple-men-ta-tion`).
46 of 162 boxes of nine long words, 2 to 10.5 letters wide, have another number of lines for it.

### The room between ideographs and letters

`text-autospace: normal` puts an eighth of an em between an ideograph and a letter or a digit. Against Chromium 152, on 343
boxes of 94 lines in six pages (2026-12-24, one run, Retina scale 1, sans-serif of 20 px): 154 were elsewhere, 32 are now
(one line more or less moves all those under it, so these are not as many faults). We gave none between two texts, `abc<i>永</i>`.

- Between two texts the room is in one of their boxes: at the end of the first, in its font's size; or at the start of the
  second, in its own, when the last such room of the paragraph was before the first one, or that one is set right to left.
  What is between them does not matter (padding, a border, another font); a space, a picture or a `<br>` does.
- Where the line breaks between them that room stays, at the line's end or at the next one's start, and counts in what fits.
  Within one text it goes when the line breaks there. The parts a fallback font cuts a text into are one text.
- A combining mark after a letter is passed over.

Left, and why:

- A letter with its marks (`b́` and the like) beside an ideograph, 24 boxes: on macOS the host gives the two one private
  letter before the core sees them, which is of no script.
- A text of `text-autospace: no-autospace` between two others is not counted in what the last room was, 2 boxes.
- `width: min-content`: Chromium counts the room inside a text where the line breaks; ours does not (1 box).
- A right-to-left paragraph has it on the other side of the ideograph (3 boxes), a `<wbr>` has a box with us and none in
  Chromium (2 boxes).

WPT: 7 pages of css-text/text-autospace, none lost over the 4,679 pages of text.

### What is typed, and what has the focus

`typed-focus.test.cjs`, 188 steps, two runs of Chromium, the same each time. Each step moves the focus or tries to, then
types a letter: what `document.activeElement` is, the events in their order, the text selected, which field has the letter.

- **Tab and Shift+Tab** from a text field to a text field, a password field, a button, a link, a list and a text area, and
  back: `change` when the text was edited, then `blur`, `focusout`, `focus`, `focusin`; the text of a one-line field is
  selected on arrival. A `keydown` that calls `preventDefault` keeps the focus.
- A field removed, disabled or hidden (`display: none` on it or around it, `visibility`, `inert`, `content-visibility`, a
  closed `details`, a dialog that closes) loses the focus, and what is typed next goes to no field. One of `opacity: 0` or
  of no size keeps it, as does a field in a box that opens with an animation. Whether a field is hidden is asked by the
  frame that follows a change, its layout just made: the field hears of it in 0 to 50 ms, and no layout is made for it.
- **The page's focus and the window's are compared at each key.** Where they part, the key is dropped: written in no field,
  and its text in no log or trace.

| Steps as in Chromium | 0.3.10 | now |
|---|---|---|
| V8 | 37 of 188 | 188 of 188 |
| QuickJS | 37 of 188 | 188 of 188 |

**A fault of 0.3.10 and of the versions after it, until this**: Tab in a text field moved the window's focus and not the
page's. The letters that followed went on into the field left, under a focus drawn on the next one: a password typed after
Tab was written in clear in the field of the name. The key events of the system gave the same (15 steps in a hidden window,
both engines: every letter in the first field; since, each in the field that has the focus, or in none).

The 8 answers left then were those of an iframe: Tab went neither into its page nor out of it (6 steps), and the iframe's
element heard `focus` and `blur` itself, where Chromium's windows do (2 steps). All 188 are Chromium's in both engines since
the focus goes from page to page ("The focus among a page and its iframes").

What a removal costs, now that what has the focus is told first: nothing is looked for in the nodes removed (it is asked,
once a removal, whether what has the focus is in them, up from it). Each time in milliseconds, the least of 7 on a busy
machine: nothing has the focus / a field beside has it / one in what is removed has it (`what_a_removal_costs`, the
bridge's tests).

| Way, V8 then QuickJS | 10,000 nodes | 20,000 | 40,000 |
|---|---|---|---|
| `innerHTML = ''`, V8 | 2.7 / 2.3 / 2.3 | 4.6 / 4.2 / 5.3 | 11.2 / 10.4 / 8.9 |
| `innerHTML = ''`, QuickJS | 16.9 / 20.2 / 17.1 | 62.3 / 56.3 / 40.1 | 85.9 / 89.1 / 67.9 (*) |
| `remove()` of what holds them, V8 | 0.8 / 0.9 / 0.9 | 1.6 / 1.6 / 1.7 | 3.3 / 3.3 / 3.3 |
| `remove()` of what holds them, QuickJS | 7.7 / 20.1 / 13.1 | 21.5 / 23.9 / 24.2 | 55.0 / 52.4 / 51.9 |
| `remove()` one by one, V8 | 5.2 / 4.8 / 4.6 | 9.8 / 11.7 / 10.6 | 18.0 / 22.5 / 28.1 |
| `remove()` one by one, QuickJS | 41.9 / 42.7 / 44.2 | 105.2 / 89.9 / 70.4 | 134.0 / 111.9 / 128.6 |
| `textContent = ''`, V8 | 1.0 / 1.1 / 1.0 | 2.0 / 1.9 / 2.0 | 3.8 / 3.9 / 3.7 |
| `textContent = ''`, QuickJS | 10.3 / 10.1 / 9.9 | 20.2 / 20.1 / 21.2 | 41.1 / 43.2 / 43.9 |

(*) Measured again, alone: 98.4 / 155.3 / 184.0 the first time, with some 40 programs waiting for the 8 cores.

### The text of a one-line field, aligned

`field_align.rs` (host) and `field_align.rs` (compiler): `text-align` and `text-indent` in one-line inputs, 88 fields measured in Chromium
152 (`start`, `end`, `left`, `right`, `center`, left to right and right to left, a placeholder, a number, a search, a text
wider than its field). A text wider than its field starts at its start, whatever the alignment; a number keeps 15 pixels
for its buttons and a search the width of its cross. Before, every text started at the left.

Not as Chromium (two of the 88): `text-align` on `::placeholder` itself is not followed; the field's is. A text area's
`text-indent` is not followed either.

### The words of a button and of a drop-down list

`button_text.rs` (host): 76 controls measured in Chromium 152, each `<input type=submit>` beside a `<button>` of the same
styles: `text-align`, `text-indent` (a length, a percentage, below zero, `-9999px`), right to left, a label wider than its
button, on one line or several, `display: flex` and `grid`; then lists. An input's button is now built as a `<button>` is.

Before: `text-indent` was followed in none of them, so a button that hides its words under its picture by
`text-indent: -9999px` showed both; an input's button centred its words whatever its `text-align`, and past both its edges
when they were wider than it; a list began its text at its start.

Not as Chromium: `text-indent` of a date's fields and of a file input is not followed.

### A page that writes its `location`

`window-location.test.cjs`; what a page written `location = …`, `location.href = …`, `assign`, `replace` and a link do,
then which addresses stop its reading.

- `window.location = address` goes there and leaves `location` what it was. Before, the page kept the string in its place
  and went nowhere.
- A page that goes elsewhere is read no further: no script after that one runs, `DOMContentLoaded` and `load` do not
  come. **It stops only once the window has said that the page goes.** One that is kept is read to its end, as if nothing
  had been asked: an address of the same document (`#part`), one the app's `will-navigate` prevents, one this engine
  refuses. The last of two addresses written in a row wins.
- An address nobody answers (connection refused, host not found, a port browsers never ask) empties the window, which is
  at that address; the page before it is not left half drawn. One answered with nothing to show (204, 205) leaves the
  window at its page, read no further, as Chromium does; it showed an empty page.

Not as Chromium:

- After the stop, the elements that were already in the page's text are all drawn, where Chromium has not put in those
  after the script.
- `mailto:`, `tel:`, a scheme nobody handles, `about:blank` and `blob:` do not stop the page; Chromium stops there. For
  the first three it then stays half read for good.
- A page address then a `mailto:`, or then `stop()`: the page goes; Chromium gives the first up.
- What a page in a sandbox or of another site may not reach comes to nothing, without the `SecurityError`.
- `will-redirect` prevented by the app leaves the page as it stopped.

### Where a press puts the caret of a field

`field-caret.test.cjs`, 119 steps, two runs of Chromium, the same each time: a press, a drag, a double press, Shift and a
press, in a one-line field, a textarea with wrapped lines, a password field and a contenteditable, then a letter or a
deletion; `selectionStart`, `selectionEnd`, `selectionchange` and the text after each. A script that sets the selection in
`mousedown`, `focus` or `mouseup` has the last word, as in Chromium. A password's text never leaves its field for this.

The window drew a caret where the press was, and the page's scripts, which type, were not told: a letter typed after a
press went where the caret had been before it.

| Steps like Chromium's | 0.3.10 | now |
|---|---|---|
| V8 | 12 of 119 | 115 of 119 |
| QuickJS | 7 of 119 | 115 of 119 |

Not as Chromium (the four left): `selectionchange` on the document comes once more where a script sets the selection in
`mousedown`, and once less for a press on a field's `label`; a press in an iframe whose page has no script, and what is
typed there, are not told to the page around it.

### A local page that goes to another

`local-pages.test.cjs`, an Electron app whose window shows a file, then a page of the app's own scheme. By `location`, a
link or a reload the window goes to the other page, with the same preload, the same session and storage, and the same
folder served. Before (0.3.10, both engines), the first of them closed the window.

The page may go to a file of the folder its first page was served from, links on the way resolved, and to a scheme the
app answers. A page of the app's scheme never reaches a file, and a page of the web neither a file nor the app's scheme.
The app hears of each address in `will-navigate` first, but for those of a page of the web, and what is refused leaves
the page as it was, read to its end.

Not as Electron: a file out of that folder is not opened, a folder is not listed, and a file that is not there leaves the
page in place (`did-fail-load` with `ERR_FILE_NOT_FOUND`) where Chromium shows its error page. `did-navigate` is still sent
for pages of the web alone.

### What is pressed, for a page's scripts

`pressed.test.cjs`, 22 steps, three runs of Chromium, the same each time: what `querySelectorAll(':active')` finds in each
event of a press and between them, on a text, a button (disabled too), a label, a check box, a link, a field and in a shadow
tree; the pointer moved off and let go elsewhere; what is pressed taken out; a press the page takes. It is so from before
`pointerdown` to before `pointerup`, a label's control with it. Before, nothing was for a script, only for the style sheets:
10 of the 22 alike (the steps when nothing is pressed), both engines; now all 22, both engines (three runs).

### The indent of a text directly in a flex or a grid box

`native/lilyframe-host/tests/item_text.rs`: the text of a flex or a grid box is an item of its own, whose first line follows the
box's `text-indent`. 17 boxes (a length, a percentage, `-9999px`, inline ones as wide as their text, several lines, texts beside
an element, columns, right to left, `display: contents`) with the size of each box and the ends of each line, as
`getClientRects()` gives them in Chromium 152. Before: such a text was never indented when it was alone, so a flex link that puts
its label away by `text-indent: -9999px` showed it. The compiler's `flex_text.rs`, `incremental.rs` and `changing_boxes.rs` check
the same page compiled in place when the indent comes and goes, by the box's own value, an inherited one, or a width.

### What the user is in the middle of, when a page is compiled again

Some changes a script makes have the page compiled again whole (here a background that is a picture, given to `body`). The
user must not notice: what they typed, scrolled, selected, hold or drag goes on.

`page-again.test.cjs`, 20 steps, three runs of Chromium, the same each time: real input, the page compiled again, the input
going on: a text typed and its caret, an area, boxes scrolled by a script and by the wheel, a press, a selection dragged, an
editable text, a slider held, a drag in an iframe, the window's own scroll. What a point is over is read as well as
`scrollTop`: a box could say 100 and be drawn at 0.

| Steps as in Chromium | before | now |
|---|---|---|
| V8 | 6 of 20 | 18 of 20 |
| QuickJS | 6 of 20 | 18 of 20 |

- Before, boxes went back to their start, a wheel's turn stopped (the window at 3 px of 100), a selection being dragged
  ended there (`ome wo`, for `ome words to s`), and an iframe a drag began in lost the pointer.
- The two steps left are of the test's input: `sendInputEvent` moves the pointer to where it lets a button go, one
  `mousemove` more, compiled again or not.

`again-ratio`: until the next frame the page, and an iframe until its own first, had a screen's pixel ratio of 1. On a screen
of 2 the page heard 12 `resize` and 12 `matchMedia` changes in 48 compilations, and some of its `srcset` gave the pictures
of 1; its iframe heard as much. None now.

An svg's animations began again at each compilation; they go on.

### What takes the focus is brought in view

`focus-scroll.test.cjs`, 115 steps in a window of 500 by 400 on a screen of 2, two runs of Chromium, the same each time: the
window's scroll and that of two boxes after `focus()`, Tab, Shift and Tab, a press, a label, a dialog or a popover that opens
or closes, and what is typed.

- Out of view, it comes to the middle of the height; cut by an edge, just to that edge; sideways always just to the edge.
  Every box around it scrolls, then the window; what is in a fixed box moves no page.
- The page is where it goes before `focus` is heard. `preventScroll` is obeyed. A press moves nothing, a press on a label
  does; giving the focus back when a dialog closes does not.
- What is typed brings the caret just to the edge, a key that moves it to the middle. A letter that goes nowhere moves
  nothing, nor does a value or a selection set by a script, or its `execCommand`.
- A scroll rests on a whole pixel of the screen, a script's too: `scrollTo(10.3, 10.75)` is at 10.5 and 11 on a screen of 2.
- A box of a window scrolled sideways is where it shows for a script: `getBoundingClientRect().x` was the same wherever the
  window was scrolled across.

| Steps as in Chromium | before | now |
|---|---|---|
| V8 | 25 of 115 | 115 of 115 |
| QuickJS | 25 of 115 | 115 of 115 |

It is one path with `scrollIntoView()`. A page not laid out yet scrolls after its next frame, unless the focus has moved.
A letter makes no layout of its own: the window looks at the caret once the frame it makes anyway is laid out.

**Stricter than Chromium, on purpose**: an iframe that takes the focus scrolls inside itself only. In Chromium `focus()` in an
iframe of any site scrolls the page around it too.

What Tab costs in a page of many fields, one in each row of a table, the least a page does (a `keydown` listener and a
`focusin` one), from the key to the focus. Tab looked at every element of the page, several questions each, and sorted them;
it looks from the one that has the focus to the next that takes it now. Before: the median of 7. Now: the quickest of 7, on
a machine with much else to do (the medians of those runs, up to 118 ms with V8 and 45 with QuickJS in 40,000 fields, have
waits for the processor in them).

| Fields | V8, before | V8, now | QuickJS, before | QuickJS, now |
|---|---|---|---|---|
| 1,000 | 2 to 3 ms | 0.4 ms | 8 to 9 ms | 0.5 ms |
| 10,000 | 16 to 22 ms | 3 ms | 72 to 82 ms | 3 ms |
| 40,000 | 108 to 141 ms | 12 ms | 439 to 622 ms | 12 to 14 ms |

### `autofocus`

`autofocus.test.cjs`, 29 pages, two runs of Chromium. The first element put in the page with the attribute that can take
the focus has it at the first frame, before that frame's callbacks, once for the page. Nothing does when something had the
focus before, or when the address names a place of the page (`#part`). One hidden or disabled then is passed over; the
attribute set later says nothing. It is the order in which they were put in that counts, not that of the page. Before, the
attribute did nothing: 3 of 29 pages alike, both engines; now 28 of 29.

In one of Chromium's two runs its window had no focus yet for the page that gives a field the focus and takes it back at
once: it heard fewer events there. The fuller answer is the one kept.

Not as Chromium: an iframe's page gives itself no focus.

### The focus among a page and its iframes

`focus-frames.test.cjs`, 43 steps, two runs of Chromium, the same each time. Tab goes into an iframe's page and out of it on
the other side, through one within another, past one with nothing to stop at, and into one that runs no script; a press and
`focus()` do too. `document.activeElement` of the page around is the iframe, `document.hasFocus()` is true in both, and it is
the windows that hear `focus` and `blur`, not the iframe's element. Before, Tab stopped at the iframe's element and its page
was reached by a press alone, of which no window heard.

Not in the steps, and not as Chromium: past the page's last stop Chromium gives the focus to its toolbar for one Tab, and
here it goes round to the first; and a window heard no `focus` of its own as it opens.

| Steps as in Chromium | before | now |
|---|---|---|
| V8 | 1 of 43 | 43 of 43 |
| QuickJS | 1 of 43 | 43 of 43 |

### What an element is told of its answer

`answers-in-error.test.cjs`: a style sheet, a script, a module, the three kinds of preload, an iframe and a picture, written
in the page or put in by a script, each with 11 answers (whole, 404 or 500 with a body and without, 204, another type, empty,
cut in the middle, nobody there, another site's 404). Two runs of Chromium, the same. An element hears `load` or `error` once,
before the window's `load`. Before, a style sheet nobody answered, another site's in error and any preload in
error heard `load`, a module in error both, a `modulepreload` nothing, and a picture that came with a 404 was not shown.

| Answers told as in Chromium | before | now |
|---|---|---|
| V8 | 103 of 173 | 173 of 173 |
| QuickJS | 103 of 173 | 173 of 173 |

### What a form and a document give by name

`document.login.user` is the field `user` of the form `login`: old pages read their forms so, and a script that found nothing
there stopped. A form gives its fields by name, by id and by place, and its images by a name that is no field's; several of one
name are a list that has a `value`; a field renamed is still given by its last name. A document gives its forms, images,
iframes, embeds and objects. Each hides a member it has the name of, as `<input name=action>` hides the form's `action`.

`a_form_and_a_document_give_what_the_page_names_as_chromium` (the bridge's tests, both engines) runs 75 cases of a page's
script and compares each answer with Chromium 152's (`src/tests/named.json`, two runs alike): what is given, what `in`, the keys
and the descriptors say, what an assignment and a `delete` do, and what changes as fields are put in, renamed, moved or
taken out. Not compared: the keys that are symbols.

A form's object is a Proxy for that, the document's names are accessors of its own, as Blink makes them. No name is kept up as the
page changes: the DOM's core keeps the hashes of the names that fields ever had, so that a member's name (`className`)
is known not to be one without a look at the form, and a form's fields are listed when one is read by name, once for as
long as no field changes. `what_the_names_of_fields_cost`, in
milliseconds, the middle one of three runs, the build before and the one after in turn, on a machine at a load of 124 to 150
(Chromium 152's headless shell: the same lines, one run, a load of 110):

| | QuickJS before | after | V8 before | after | Chromium |
| --- | --- | --- | --- | --- | --- |
| 1,000,000 `div.className` | 244 | 309 | 251 | 122 | 16 |
| 1,000,000 `form.className` | 313 | 1,606 | 249 | 609 | 87 |
| 1,000,000 `form.parentNode` | 352 | 2,007 | 34 | 379 | 100 |
| 40,000 fields put in a form | 2,595 | 2,233 | 390 | 363 | 159,782 |
| the first read by name | | 133 | | 80 | 32 |
| each by name | | 146 | | 162 | 139 |
| each by place, up to `form.length` | 402 | 187 | 89 | 49 | 50,792 |
| `form.elements` gone through | 105 | 115 | 25 | 38 | 55 |
| 1,000 fields renamed, a member read after each | 19 | 12 | 2 | 5 | 7,229 |
| 20 fields renamed, one read by name after each | | 3,190 | | 2,344 | 116 |

So a member of a form costs 0.4 µs more in V8 and 1.3 to 1.7 µs more in QuickJS, a form alone: no other element is a Proxy. And
the fields are listed again after a rename: 0.1 s for 40,000 of them, where Chromium keeps a list by name.

What is written in a `<form>` that a `<table>` splits is not in it here, nor sent with it: the parser gives such a field its
form in Chromium.

### A window scrolled sideways

`sideways.test.cjs`, 19 steps gone through at two places of a page of 3,000 by 3,000 pixels scrolled both ways, two runs of
Chromium, the same: where things are for a script, and what a press or a drag finds in a field, a text area, an editing host,
a text, a box that scrolls, something moved, a slider, what is fixed and an iframe. Everything drawn is moved left once drawn,
and what looks for a place did not know it: a press found the start of the line, a script was given a text's boxes and
`caretRangeFromPoint` where they are without that scroll, and an iframe brought in from the right was neither drawn nor
pressed. An input method's window and a date's picker opened beside their field too; Chromium's answers do not tell of those:
`a_window_scrolled_both_ways_finds_what_it_shows` (host) compares such a window with one at its start.

| Steps as in Chromium | before | now |
|---|---|---|
| V8 | 5 of 38 | 36 |
| QuickJS | 5 of 38 | 36 |

Not as Chromium: a text's box is as high as its line, not as its font (2 steps), scrolled or not.

What is drawn there was cut as well: the window's own clip, and the one an iframe's page is drawn in, stayed where they were as
the page moved, so that a box with `overflow: hidden` or a field's text that was out of the window before the scroll showed
only the part that was in it, or nothing. They move with the page now (`a_page_scrolled_sideways_draws_what_it_shows`, host: a
window and an iframe scrolled by 400 px draw what they draw of the same at their start).

Lazy iframes a script puts in a page scrolled 10,000 px both ways, 20 px each and 50 px apart: asked for up to 2,495 px from the
window's edge on its four sides, as Chromium (none was asked for); below a box that scrolls, up to 2,995 where Chromium stops at
2,495: ours are measured to the window's edge, not to the box's.

### The time of a page's first scripts

A page's clock (`performance.now()`, its timers) goes on from its first script. It stood still until the page's first
frame: a timer of 400 ms set in `load` after 2.8 s of scripts came 16 ms later, where Chromium 152 gives 402. Tests:
`a_pages_clock_goes_on_from_its_first_script_when_its_host_says_so` (bridge, both engines) and
`first_scripts_clock.rs` (host). A capture on a virtual clock is as before.

Four scripts of one page each work for 700 ms, then set a timer of 400 ms; what `performance.now()` saw of the work, and
after how long the timer came (a hidden window, this machine under a load of about 40; Chromium 152: two runs alike):

| Script | Chromium 152 | before | now, V8 | now, QuickJS |
| --- | --- | --- | --- | --- |
| the first, inline | 700 ms, 2106 ms | 0 ms, 2110 ms | 700 ms, 2122 ms | 700 ms, 2118 ms |
| the second, inline | 700 ms, 1401 ms | 0 ms, 1410 ms | 700 ms, 1421 ms | 700 ms, 1418 ms |
| a deferred one | 700 ms, 700 ms | 0 ms, 709 ms | 700 ms, 718 ms | 700 ms, 718 ms |
| the `load` event | 700 ms, 401 ms | 0 ms, 9 ms | 700 ms, 409 ms | 700 ms, 416 ms |

### When a script put in the page runs, and how often

The same steps in Chromium 152 (headless, the files served from this machine, two runs alike) and in the bridge, on a page
of the web and on one of a folder: 10 lines on the scripts a `<template>` holds, 38 on modules and `blob:` files. The tests
hold Chromium's lines: `a_templates_scripts_run_once_put_in_the_page`, `a_module_runs_once_whatever_names_it` and the two
after it. Seven more pages import a graph that lacks a file, which is put there after the first import failed: Chromium
answers `TypeError` still, and asked for it once (`src/tests/module_graph.rs`).

| | Chromium 152 | before |
| --- | --- | --- |
| a script that a `<template>` of the page holds | runs when it, or a copy, is put in the page | ran as the page was read, never after |
| a module file that two scripts name, or a script and an `import` | runs once, asked for once | ran once for each script |
| one that throws | its error told for each script | the same, run again each time |
| a module file that is not there | asked for once, an `error` for each script; missing for the page's life, though it comes | asked for each time |
| a script, a module or not, of a `blob:` address | runs, also when the page lets go of the address right after | an `error`, never run |
| an inline module that a script puts in | runs in a later task, of the text it had | ran inside the insertion |
| an inline module | no `load` event | had one when it was in the page's markup |
| a module that imports one that is not there | does not run, `error` on its script | the window's `error` |

A module is known by its address, its fragment included: `m.js#here` is another one than `m.js`, in Chromium too. In a
real window (V8, hidden, one run, 24 December 2026) the 38 lines are Chromium's too.

#### Scripts in an svg

None ran: not one that a page's markup holds, nor one that a script puts in. They are scripts as HTML's in Chromium, and go
here through the same functions (`scriptSays` alone says what differs). A page of 18 lines as it is read, then 37 as a script
steps through it (`src/tests/svg_scripts.html`), gives Chromium 152's 55 lines on a page of the web and on one of a folder
(two runs of Chromium alike, 24 December 2026; `an_svgs_scripts_run_as_htmls`). In a real window (V8, hidden, one run) the 55
lines are Chromium's too.

- The file is named by `href`, by `xlink:href` without one; `src` says nothing, the text runs.
- `type` counts (a module, an import map), and `async`. `defer`, `nomodule`, `language`, `crossorigin` and `referrerpolicy` say
  nothing: a file with `defer` has the page wait for it, and the next script with it.
- As HTML's, one that `innerHTML`, `insertAdjacentHTML` or a `DOMParser` made never runs. Unlike HTML's, neither does one of
  `createContextualFragment`.

Five faults of HTML's own scripts were found on the way, and mended with it:

| | Chromium 152 | before |
| --- | --- | --- |
| the `src` of a script changed, or taken away, right after it was put in | the first file runs | the second one ran, or the text |
| a file of the page's markup that is not there | its `error` comes before the script after it | came after |
| `<h:script>` of an XML text, put in the page | never runs | ran |
| `<script src="">`, or of spaces | nothing is asked for; its `error` comes in a task | the page itself was asked for, and run as a script: a `SyntaxError`, then `load` |
| `href.baseVal` of an svg's script | its address, read and written | `href` was undefined |

Not done: a script that `document.write` puts inside another element (`<div>`, `<svg>`) does not have the writing wait for its
file, HTML's as an svg's. `href` is still undefined on the other elements of an svg that have one (`a`, `use`, `image`).

### Pictures ready before they come into view

A picture was decoded as it came within 128 px of the window, whatever the page's speed, and drawn by the frame after its
decode: scrolled fast, it was first an empty box. The pictures a page comes to in 100 ms at the speed it has are now
decoded before (`view_ahead.rs`), 1,250 px ahead at the most, the nearest first and after all that is seen. At rest there
are none.

A page of 400 pictures of its own, 300 px each, one under the other, scrolled by the clock for 1.5 s in the real FrogLight
(a hidden window of 1,000 by 700, a screen of 120 frames a second, V8). A hole is a picture in the window in a frame drawn
before its texture was there; so many holes of so many pictures seen, frame by frame. Three runs, the two versions one
after the other in each, 23 December 2026, a Mac of 8 cores and 16 GB with builds beside it (a load of 30 to 39):

| 24,000 px a second | Before | Now |
|---|---|---|
| Files of 300 by 300 px | 62 of 531, 88 of 499, 71 of 527 | 2 of 529, 3 of 531, 2 of 512 |
| Files of 900 by 900 px (one run) | 160 of 535 | 2 of 548 |
| Time of all the page's frames | 394, 400, 400 ms | 384, 372, 408 ms |

Chromium 152 shows no hole at that speed, by what its page is told (`complete`); headless, it draws 62 frames a second,
which leaves it more time from one to the next. "Now" was measured with the first version of this mend, which painted
those pictures out of the window. The one here asks for the same ones and paints nothing. Measured in turn with the old
code on 24 December 2026 (`3509e5c4`, three runs, the same Mac with builds beside it, a load of 91 to 126):

| Pictures not lazy, the final code | Before | Now |
|---|---|---|
| 12,000 px a second | 4 of 613, 8 of 565, 0 of 601 | 0 of 602, 0 of 601, 0 of 567 |
| 24,000 px a second | 53 of 596, 54 of 577, 68 of 613 | 0 of 605, 0 of 626, 2 of 574 |
| 24,000, files of 900 by 900 px (one run) | 91 of 600 | 1 of 603 |
| Drawing its frames at 24,000, in all | 190, 183, 183 ms | 185, 193, 185 ms |

**Memory.** The pictures ahead take what the others leave of the 64 million pixels a page's textures may hold: those
scrolled past are given back first, then those ahead, to a picture that is seen; past that, one is not decoded, nor is it
refused for good. A picture decoded that no frame asks for within 12 is let go; it was kept as long as the page. Tests:
`pictures_ahead_take_the_room_the_others_leave` (3,000 pictures scrolled through) and those of `view_ahead.rs`.

**Not done.** A box that scrolls inside the page has its 128 px alone, and so have the pictures of its iframes, those
inside a transformation and a page scrolled sideways. Gradients, svgs and the shadows of a picture's box are made as they come.

### Which pictures are asked for

An image that says `loading="lazy"` is asked for once it is near the window. 43 invented pages of such images, each opened
in a window of 1000 by 700 with a server on this machine that writes down what it is asked (Chromium 152.0.7977.30,
headless), and a page of each of the cases held by the tests.

**The distance.** Chromium has a table of it, by the speed of the link: 1250 px on 4G, 2500 on 3G, 6000 on 2G, 8000 slower
or offline for images; 2500, 3500, 6000 and 8000 for iframes. We take the 4G row. **It is read in the browser's own
settings, not seen in a page as it comes**: the headless shell knows nothing of its link and uses 3000 px (4000 for
iframes), measured. Told to use the 4G row (`--blink-settings`), it asks for images up to 1249 px above and below the
window, and half of that, 624 px, on its left and right; for iframes, up to 2495 px on the four sides (steps of 5 px).

What else Chromium does, followed here:

- A box that scrolls, or that hides what is past its edges, is a window as large again to what it holds; one with
  `overflow: clip` is not. An absolute image is clipped by the box it is placed in, not by those in between.
- An iframe of another origin than the page's gets no distance: only what is in view is asked for, as its page would
  learn how far it is from the window. A page that runs no script has all its pictures at once, as they would tell its
  server how far its reader has gone.
- An image without a box (`display: none`, a closed `<details>`, a dialog or a popover) is not asked for; one that is only
  not seen (`visibility: hidden`, `opacity: 0`) is.
- Until it is asked for, an image is as its attributes and its style size it, or 0 by 0: no broken mark, no `alt` text,
  `complete` false, no event. One of an empty address is broken at once, wherever it is.
- An address the page has already is shown at once, however far, at no request.
- An image that came near is lazy no more: another `src` is asked for wherever it is.

**The same pages in FrogLight**, the real program in a window that is not shown, with V8, before (`70734840`) and now. One
run each: what is counted is what the server was asked, not a time.

| | Before | Now | Chromium 152 |
|---|---|---|---|
| Cases whose whole answer is Chromium's | 0 of 42 | **32 of 42** | |
| 40,000 lazy images of 10 px, 100 px apart, scrolled 100 px a frame, 300 frames: pictures asked for | 40,000 | 240 | 319 |
| The same page: processor time of the page's process, a frame | 7.63 ms | 3.17 ms | 48.8 ms |

(Chromium's processor time is that of all its processes, ours of the page's alone: they are not to be compared with each
other, each with itself.) The machine was in use by other builds: an M-series Mac of 8 cores and 16 GB.

The ten cases that differ: two of them, the picture under a `clip-path` that hides it and the one 1,200 px down in a
`content-visibility: auto` box, are asked for here and not there. A line that holds an image is 22.5 px tall here on a
screen of two pixels a point, 23 there on one of one; a stack of images of no size yet asks for 105 of them against 108.
An image that gets another `src` while it is far keeps its picture there until the new one comes, and is empty here. An
image of an address another one is waiting for has its size at once there. The window's `load` waits there for the images
that are not lazy, and not here; one of them is asked for there before the page's sheet has come, here after it.
`<link rel=preload as=image>` asks for nothing here. Lazy iframes that a script puts in the page are all asked for,
however far, when they are of the page's own origin. None of the ten was as Chromium before.

**Not followed, or not measured**: `<video loading=lazy>`, which Chromium 152 has; printing, not measured; `loading` reads
`eager` when it is missing or unknown, as the HTML standard says, where Chromium 152 says `auto`; an address that another
image is waiting for gives its size to a far one once it comes, not its `naturalWidth`.

### One request for an image of another site

A picture of another origin was asked for twice: once by the page, to draw it, and once for its script, which needs the
`load` event and a size. Chromium asks once. Now the script waits for the page's own request, as it does for a picture of
the page's own origin, and is told the size, `load` or `error`, and nothing else: no bytes, no type, no status, no length.
A canvas it is drawn into stays unreadable unless CORS let the page read it, or every address on its way was the page's own
origin's. The process that asked says so with each picture; one it says nothing of is shown, and never read. (Two ways to
lose that word were found while writing this, both closed: it was first the other way round, `foreign` for what may not be
read; and a picture the page had first named as a style sheet took the answer of that sheet, asked for early, which does
not say where it came from. The second is a case of the table.)

The cases are 55 pages, each with two servers of its own on this machine: the page's and the pictures'. For each: the
requests with their headers, the events in their order, the size at the end, and whether a canvas may be read. Chromium
152 (headless) gave the same answers in two runs, kept in `test/fixtures/image-requests/chromium.txt`; the test
(`image-requests.test.cjs`) compares every line in a real window.

| Pages whose every line is Chromium's | |
|---|---|
| Before, on two earlier lists of 42 and 17 pages (V8) | 3 of 42, 1 of 17 |
| Now (V8, one run) | 55 of 55 |

(The real FrogLight, hidden windows, four pages at a time; 24 December 2026, a Mac of 8 cores and 16 GB, macOS 27.) Before,
every such `<img>` was asked for twice, and two of one address three times. It was 54 of 55 while a request's
kind was guessed from its address (below): a style sheet whose address ends as a picture's said it was one.

A first run had 51 of 55. Three pages change an `<img>` while its picture is on its way, 60 to 120 ms after their script
starts; a window that was still starting had asked for the picture so long before that it had come, and its `load` was due.
The delay of an answer is now counted from the page's first script. Chromium's lines did not change.

What Chromium does that we had otherwise:

- `crossorigin` and no `crossorigin` are two requests, never one answer; giving the attribute later, or taking it away,
  asks again and fires `load` again.
- What its server says `no-store` is shared while an `<img>` of the page has it, given its address again included. Once the
  last one has let go of it, the next asks again.
- An address is one however it is written: spaces, `..`, a fragment, an upper-case scheme, `//host/…`.
- A 404 whose body is a picture fires `load`. An answer cut before the picture's data is an `error`; cut after, a `load`.
  (Every length of 8 small files, in `tests/images/cut.txt`: PNG up to its first IDAT, JPEG its scan, GIF its first image,
  WebP its first frame, BMP its header.)
- A photograph whose colours are kept at half its size has them spread over its points as Chromium's library spreads them, where
  Apple's does otherwise: on the Mac, the pictures of 1 January 2027 differ from those of before by half a level in the mean, and by more
  than 10, 27 at most, on one point in a thousand, along edges. One whose colours are whole is the same; a progressive one, within 3.

Not done: the page of an iframe that is gone leaves a `no-store` picture with the window until the page is left; an
address with a user's name, an IPv6 host or a host to be written in Punycode is one name only when it is written the same
way each time.

### What a request says it is for

A browser tells a server what a file is for: `Sec-Fetch-Dest` (a style sheet, a script, a font…), `Sec-Fetch-Mode` (whether
CORS decides who reads it) and `Accept`. The main process guessed it from the ending of the address: `/css?family=Inter`
was sent with no word of what it was for, a script at `/collect.png` as a picture, and a font whose address ends with
nothing was asked for outside CORS. The guess also decided what `webRequest` tells the app (`resourceType`).

Now the kind is what asks for the file: a `<link rel=stylesheet>` or an `@import`, a `<script>`, a `@font-face`, a worker, a
player. The compiler and the window's host say it with the request (`site::AskedAs`), and one function of the main process
reads it (`typeAsked`, `windows.cjs`). The address is not looked at. (Chromium 152 has one case where the ending counts: an
`<embed>` without a `type`, whose address ends as a picture's, is asked for as a file and not as a document.)

The cases are 36 ways to ask for a file, each with an address that ends with nothing, with the ending of its kind and with
another kind's: 108 pages, from a server on this machine that writes down the headers it receives. Chromium 152 (headless)
gave the same answers in two runs (`test/fixtures/request-kinds/chromium.txt`); the test (`request-kinds.test.cjs`) compares
every line in a real window, and the pages that still differ are listed with why (`here.txt`).

| Pages whose every request is as in Chromium | |
|---|---|
| Before (V8, one run) | 52 of 108 |
| Now (V8, one run) | 84 of 108 |

(The real FrogLight, hidden windows; 24 December 2026, a Mac of 8 cores and 16 GB, macOS 27.) Two things change for a page.
A font of another site is now always asked for under CORS, so one the site does not share is refused, as in Chromium; and a
worker's script says `worker`, `same-origin`.

The 24 pages are 8 ways of asking, each the same whatever the address ends with: a style sheet with `crossorigin` and a
mask's picture are asked for outside CORS; a script's `new FontFace` asks as its page's `fetch`; an `<object>` and an
`<embed>` ask for a picture; and nothing is asked for a `<use>` of another file, a `<track>`, an `EventSource` (there is
none), nor ahead for data (`rel=preload as=fetch`).

### How much of its address a page says

A page may ask that its address, or all of it but its site, is not told to those it asks things of: `<meta name=referrer>`,
its answer's `Referrer-Policy`, `referrerpolicy` on an element, `rel=noreferrer` on a link, the options of a `fetch`. Only the
answer's header was heard for everything; the meta and the attribute were heard for iframes alone. A page that asked for no
`Referer` had one sent with its pictures, its scripts, its style sheets and its links.

A request goes by the first of these that names a policy: what the element, the link or the script says; the page's last meta as
it stood when the request was made; its answer. A word that names no policy counts for nothing. One place judges in the main
process, which sends what a page asks for (`policyFor` and `referrerFor`). A script's `fetch` or `XMLHttpRequest` of another
origin, without cookies, goes over the bridge's own network, which follows its redirects itself: it has the same rule
(`net/cors.rs`), and one list of 34 lines tests both (`rule.txt`). A navigation is judged in `_navigate`, which every one goes through: a browser that
stops a page's navigation to load the address itself says who asked, and not by what policy, so a judgement made earlier would
have been right in our tests and absent from the browser.

The cases are 184 pages, each with two servers of its own on this machine, the page's and another site's. For each: every
request with its `Referer` and its `Origin`, and the `document.referrer` of the page a link leads to. Chromium 152 (headless)
gave the same answers in two runs, kept in `test/fixtures/referrer-policies/chromium.txt`; the test
(`referrer-policies.test.cjs`) compares every line in a real window, the navigations twice: left to the engine, and taken by the
app as a browser takes them.

Lines as Chromium's, in the real FrogLight (a hidden window, V8, 24 December 2026, a Mac of 8 cores and 16 GB, one run each):

| | First run, 138 pages | Then, 150 pages | Now, 184 pages |
|---|---|---|---|
| What the page asks for, its navigations left to the engine | 68 of 117 | 112 of 129 | 149 of 163 |
| Where its links and forms lead, taken by the app | 47 of 59 | 57 of 59 | 91 of 93 |

The first run found a fault that every narrower test had missed, since each looked at the main process's network alone: a
`fetch` or an `XMLHttpRequest` of another origin that goes over the bridge's own network always said the page's origin, to a
page of `no-referrer` too. The policy goes with the request now, and the two networks are tested with the same list. The
second run found that an `import()` in a script with a `referrerpolicy` went by the page's policy; it goes by the script's.

What Chromium does that is easily missed:

- The last meta put in the page wins, over the header too, even when it says more. It holds from where it stands: what is
  asked for before it goes by the header. Emptied, renamed or taken out, it still holds.
- `content` with spaces around it, or a list, is no policy; the old words (`never`, `always`, `default`,
  `origin-when-crossorigin`) are, in a meta and on `<img>` and `<iframe>`, not on a link or a script.
- What a module imports goes by its script's policy, not by its page's.
- A redirect's own `Referrer-Policy` holds for the request it sends on, whether it says more or less; `document.referrer`
  never says more than the navigation was asked with. A request that said nothing goes on saying nothing.
- A navigation that posts says `Origin: null` when it has no `Referer`, and from the first redirect to another origin on. The
  redirect's policy changes its `Referer`, not its `Origin`.

Where we differ, on purpose or not yet done (`here.txt` holds the lines):

- `rel=noreferrer` on a form is heard, as the HTML Standard asks. Chromium 152 does not hear it (7 cases, two runs).
- A picture of an inline `<style>` follows the page's policy; Chromium says the page's origin even when the page asks for nobody.
- What a style sheet, a module or a worker asks for says the page's address by the page's policy, not the sheet's, the module's
  or the worker's by that file's own answer. A font of a sheet of another site is so told the page's origin, where Chromium tells
  it the sheet's: more than it should know, and still to be mended.
- A lazy picture goes by the policy the page has when it is asked for, not when its `<img>` was read.
- A form goes by the browser's preload; the engine alone does not send it yet.
- An address of `https` that asks one of `http` for something is tested on the function alone: these servers have no TLS.

### How soon a lazy picture shows in a page scrolled fast

At 24,000 px a second the 1250 px a lazy picture is asked for at are gone by in 52 ms: with an answer in 40 ms, a frame
lost on the way is an empty box on the screen. The page is that of the section above, its 400 pictures lazy, each answered
in 40 ms by a server on this machine; a hole is a picture in the window in a frame drawn before its texture was there. (We
first counted `complete`, which said 321 holes where the screen had 556: the screen is what counts.)

Where the time went, picture by picture at 24,000 px a second (the medians of three runs, then the most):

| From | to | Before | Now |
|---|---|---|---|
| its answer | brought into the page | 26 to 30 ms, 61 | 5 to 7 ms, 44 |
| its answer | its `load` event | 27 to 28 ms, 61 | 7 to 8 ms, 44 |
| 1250 px away | asked for | the next frame, a frame later still after each layout | the same frame (tested, not timed) |
| in the page | its decode | as it came within 128 px of the window | see "Pictures ready before they come into view" |

- Pictures that came were brought in together every 50 ms, for one layout. Those near the window are now brought in at the
  next frame, as long as that takes a quarter of the time at most; those nobody sees still wait 50 ms.
- An image waiting for its picture asked again by a timer, 50 ms later and up to 800. The host now names the pictures that
  came, and only the images that wait for those ask again. A page that shows a picture on its `load` gains it too.

Holes on the screen, of pictures seen, frame by frame, on the final code (`3509e5c4`; three runs, the two versions one
after the other in each; the real FrogLight, a hidden window of 1,000 by 700, 120 frames a second, V8; 24 December 2026, a
Mac of 8 cores and 16 GB with builds beside it, a load of 91 to 126):

| Speed, px a second | Before | Now |
|---|---|---|
| 12,000 | 22 of 603, 23 of 628, 20 of 603 | 0 of 600, 0 of 611, 1 of 598 |
| 24,000 | 520 of 632, 582 of 738, 471 of 602 | 76 of 611, 112 of 577, 116 of 596 |
| 36,000 | 730 of 747, 697 of 715, 530 of 544 | 574 of 610, 474 of 531, 510 of 570 |
| 24,000, files of 900 by 900 px (one run) | 517 of 664 | 176 of 608 |
| Drawing its frames at 24,000, in all | 124, 109, 104 ms | 167, 150, 162 ms |

**The bar was not met at 24,000**: no more holes than pictures that are not lazy had before, 62 to 88 of about 530. One run
of three is under it. A picture that is late is so by one frame (8 ms, the median). It has 52 ms from where it is asked for
to the window; its answer takes 40, and it is on the screen 14 to 16 ms after that: a frame to be brought in, a decode and
a frame to be drawn. At 12,000 px a second one hole in all, a frame long, for 1,809 pictures seen. The frames cost more because
the pictures are there to be drawn: 0.9 ms each in place of 0.6, none over the 8.3 ms a screen of 120 frames a second gives.

An earlier count, with a load of 30 to 39, had 242 of 604, 204 of 613 and 188 of 620 at 24,000: without the last two mends,
asking in the same frame and the decode ahead as it is now. (The first was thought to be in those runs. It asked for
nothing: an image that still waits has no address to give, which its test found after the measure.) Chromium 152 with its
4G distance, by `complete`: 0 of 309 at 24,000, 10 of 320 at 36,000; by that same count, 0, 4 and 3 at 24,000 here.
Headless, it draws 62 frames a second and FrogLight 120: from one frame that asks to one that shows, it has 48 to 64 ms
where FrogLight has 44 to 52.

Forty thousand lazy images that come near together are found once each and asked for in one pass. Their folder is asked
of the system once: it was for each of them, and asking took 13.5 s in a build made for tests, where the page compiled in
3.3 (`lazy_images_near_together_ask_for_their_folder_once`, `many_images_come_near_together`).

What it costs, on the same three runs: opening a page of 130 pictures, all its frames together took 41, 33 and 33 ms before,
34, 33 and 34 after. In a page of 30,000 more elements, 427, 509 and 485 ms before, 505, 540 and 516 after, 10 % more, the
longest frame alike (202 to 224 ms before, 210 to 223 after): probably because its pictures are brought in as they come, in
more layouts of a page where each is long (not checked). Waiting up to 2 ms a frame for a small picture's decode was tried
and left out: that first opening then took 79, 88 and 92 ms, against 57, 61 and 62 in the same runs.

Tests: `a_lazy_image_is_asked_for_as_it_comes_near` (compiler), `pictures_pace.rs` and `view_lazy.rs` (host),
`an_image_is_told_as_its_picture_comes` (bridge), `lazy_images.rs` (host, through the bridge).

### What a page's `load` waits for

`frames-load.test.cjs`, three runs of Chromium, the same each time. A window's `load` waits for its iframes, those of
another site, those not shown and those that are missing included, for the pictures and the iframes in them, and for its
own pictures, a `new Image()` in no document included. It does not wait for a lazy iframe, for a `fetch`, nor for an iframe
that was taken out. One sent to another address while it loads says `load` once, for the page that came.

Before, a window's `load` came before all its iframes and its pictures (it waited for its sheets and its scripts), and
an iframe's 1 ms after it was put in, whatever its server did: a page that reads its frame in either found nothing.
Captures on a virtual clock are unchanged: they draw what is there. An iframe the page's window does not know is taken
for loaded after 3 s.

Each document an iframe loads has its `load`, also one that goes elsewhere as soon as it has loaded: the next one is shown
once the scripts of the page around had their turn. (On a machine at 80 to 130 tasks waiting for 8 cores, 2 of the 82 cases of
`frame-goes.test.cjs` lost the first `load` so.) A picture whose `src` is taken away as it comes holds nothing any more, and
has no event. In a page held by a style sheet the pictures are asked for once it has come (563 ms after the start for a sheet
of 500 ms, its `async` script at 177 ms): Chromium asks for them at once, and they come before that script there, after it
here.

The page goes on meanwhile. Beside one iframe of its own site whose server answers after 4 s (a hidden window, times from the
app's start, the median of three runs with V8, one engine then the other on the same busy machine; before, a sample of the
process had all of the wait in `frame.document`):

| | Before | Now |
|---|---|---|
| its first script | 507 ms | 518 ms |
| `DOMContentLoaded` | 4,496 ms | 519 ms |
| its first animation frame | 4,506 ms | 529 ms |
| `load` | 4,496 ms | 4,627 ms |

Every page from the web with an iframe of its own origin waited so, for each of them in turn; those of other sites were not
waited for. `slow`, in the same test, has what a page reaches of such an iframe before its document, and of one sent
elsewhere: what it showed until the next has come, by the same `contentWindow` all along.

An address that no document is asked at (`mailto:`, `tel:`, another app's scheme, `file:` from a page of the web) leaves an
iframe the page it has, without a `load`, and holds nobody's (`nowhere`, in the same test; 18 kinds of address, each written
in the page, put in by a script and gone to from a page, asked of Chromium for it). Such an iframe had a `load` before.

A page that holds itself in an iframe is shown once in itself and no more (`frame-within.test.cjs`, six pages, three runs of
Chromium, the same each time): by its own address, whatever its fragment, by another's that holds it, by a redirect, or by a
script that sends the iframe there. Each went on in the last for ever: 403 requests in 12 s, no `load`. A window has 1,000
iframes with a page at most, as Chromium's. One difference: an address that redirects to such a page is known by where it led,
once more asked for than by Chromium, which stops before the last request.

## One HTML parser, Chromium's tree

Until December 2026 LilyFrame read HTML twice, with two parsers of its own: the compiler's, for the page, and the one of
the page's scripts, for `innerHTML` and `document.write`. They did not agree with each other, nor either with Chromium.
There is one now, the crate `lilyframe-html`: the HTML Standard's tokenizer and tree construction, which makes its nodes
through whoever asks (`Sink`), so that the page and its scripts have the same tree.

**How the page's tree and its scripts' are matched.** The page is parsed once, by the compiler. When a script needs the
document, the host writes the compiler's tree down node for node, each with its number, and the bridge makes its own from
that: nothing is matched by guessing, and no wrong element was ever changed. What a different tree cost was elsewhere:
scripts ran on a tree Chromium does not have. Two faults of that hand-over were mended with it: `<svg>` and `<math>`
elements reached the scripts without their namespace, and the doctype and its mode did not reach them at all.

**Method.** The same bytes are given to Chromium 152.0.7977.30 (headless, `innerHTML`, `DOMParser` or a file), to the
compiler's parser and to the bridge's; the three trees are written in the notation of html5lib's suite and compared as
text. The pages are of three kinds: 909 written by hand, one rule each; random ones, made of the tags, attributes and
broken markup that move nodes about; and html5lib's own suite (commit 9329e64). Where Chromium and the suite differ,
Chromium wins, and the case is in a list with its reason (`tests/data/html5lib-exceptions.txt`); a listed case that
agrees again fails the test.

| Trees equal to Chromium's | the compiler's, before | the scripts', before | both, now |
| --- | --- | --- | --- |
| pages written by hand | 398 of 863 | 893 of 909 | 909 of 909 |
| random pages | 1,151 of 4,422 | 4,939 of 5,000 | all of 205,000 |
| html5lib's suite, scripting on and off | not run | not run | 1,782 of 1,792, the 10 others as Chromium has them |

- The compiler's column has fewer cases: a page's parser has no fragments (`innerHTML` of a `<tr>`…).
- In 55 of the 4,422 random pages the old compiler also had the wrong mode, quirks or standards.
- 1,203 random cases and all the written ones are in the repository with Chromium's answer, and run with the crate's tests.
- The first long random run found three fragments of 206,000 that differed (a `<noscript>` in a template's context):
  mended, and among the cases kept.

**Names in quirks mode.** In a page without a doctype `.Foo` matches `class=foo`. The compiler keeps such names in lower
case next to the attribute, and lowers the selectors' once as it reads them, on those pages only; 28 elements whose
colours tell which rule matched give Chromium's answer in both modes (`tests/any_case_names.rs`).

**Speed and memory of a parse.** Nine saved pages, each parsed 30 times by a program that does nothing else (release
build). Instructions of one parse (`/usr/bin/time -l`, the program's start taken off) and peak memory of a program that
parses once: medians of 3 runs. Time: the best of them. Apple M1 Pro, 16 GB, macOS 27.0, rustc 1.98.1, 23 December 2026,
with other programs running (load average 50 to 60), so the instructions are the figure to trust.

| Page | Size | the compiler's parser: instructions | peak | time | the scripts' parser: instructions | peak | time |
| --- | --- | --- | --- | --- | --- | --- | --- |
| fr.wikipedia.org, France | 2,951 KB | 350.0 to 234.4 M (-33 %) | 20.1 to 19.8 MB | 20.95 to 12.31 ms | 915.3 to 261.2 M (-71 %) | 24.5 to 13.3 MB | 68.06 to 19.41 ms |
| en.wikipedia.org, Frog | 1,294 KB | 136.2 to 87.9 M (-35 %) | 8.1 to 7.8 MB | 8.45 to 4.60 ms | 400.1 to 98.5 M (-75 %) | 10.6 to 5.9 MB | 30.85 to 7.81 ms |
| github.com/react/react | 325 KB | 28.5 to 17.5 M (-38 %) | 1.8 to 1.7 MB | 1.84 to 1.01 ms | 100.8 to 18.9 M (-81 %) | 2.8 to 1.3 MB | 8.08 to 1.55 ms |
| developer.mozilla.org | 121 KB | 11.8 to 7.3 M (-38 %) | 1.0 to 1.0 MB | 0.73 to 0.41 ms | 50.9 to 7.7 M (-85 %) | 1.4 to 0.7 MB | 3.87 to 0.55 ms |
| lemonde.fr | 949 KB | 80.1 to 51.6 M (-36 %) | 5.2 to 5.3 MB | 4.77 to 2.64 ms | 209.9 to 48.8 M (-77 %) | 7.2 to 3.2 MB | 14.52 to 3.33 ms |
| apple.com | 253 KB | 17.1 to 10.0 M (-42 %) | 1.3 to 1.3 MB | 1.01 to 0.54 ms | 85.6 to 9.7 M (-89 %) | 2.2 to 1.1 MB | 5.46 to 0.66 ms |
| react.dev | 254 KB | 19.9 to 12.2 M (-39 %) | 1.4 to 1.4 MB | 1.24 to 0.65 ms | 52.0 to 12.9 M (-75 %) | 2.2 to 1.1 MB | 3.64 to 0.95 ms |
| news.ycombinator.com | 32 KB | 6.4 to 4.6 M (-27 %) | 0.5 to 0.5 MB | 0.36 to 0.23 ms | 12.9 to 4.5 M (-65 %) | 0.6 to 0.3 MB | 0.91 to 0.28 ms |
| youtube.com | 955 KB | 25.6 to 4.7 M (-82 %) | 1.1 to 1.2 MB | 1.11 to 0.25 ms | 476.5 to 4.9 M (-99 %) | 5.0 to 1.1 MB | 24.14 to 0.29 ms |

No page got slower. The compiler's peak is the same within the runs' spread; the scripts' is about half. A first run was thrown
away: both columns of the compiler gave the new parser's figures, its old program having been linked to it. The two are now
built in folders of their own, and the measure stops if the old program has a function of the new parser's.

**A page opened whole.** What a visitor gains is small, a parse being a small part of an opening. FrogLight and its bridge
built twice from the same commit (`51664ba5`), with the old parsers and with the new; the saved pages opened without network
nor window, 5 processes of each in turn, medians of each one's second to sixth opening:

| Page | instructions to open | time to open |
| --- | --- | --- |
| fr.wikipedia.org, France | 2,881 to 2,787 M (-3 %) | 304.9 to 299.9 ms |
| en.wikipedia.org, Frog | 1,169 to 1,127 M (-4 %) | 122.4 to 119.5 ms |
| github.com/react/react | 200 to 190 M (-5 %) | 21.7 to 20.6 ms |
| news.ycombinator.com | 76 to 74 M (-3 %) | 8.2 to 8.5 ms |

The layout after it takes the same instructions, within 1 %. The times differ by less than they vary here (load average 26 to
47): Hacker News' is higher by 0.3 ms with fewer instructions.

**Hostile input.** The time is in proportion to the input: no tag's question walks the open elements, and the work that
misnested formatting asks for without writing anything is counted (65,536 steps, then 4 for each byte read). Past that
budget formatting elements are no longer made again: the text is all there, some of its bold or italic is not. Every page
of the tests takes less than a quarter of the first 65,536 (`tests/bounds.rs`). No element is deeper than the
513th from `<html>`, as in Chromium (its own dump of 510, 511, 512, 513 and 1,000 nested `<div>`).

**What still differs from Chromium.**

- Past 512 open elements, a table's row with no `<tbody>`, and misnested formatting, end up elsewhere.
- Chromium cuts a text node every 65,536 characters as it parses; ours is one.
- The option copied into `<selectedcontent>` is not.
- The compiler has no processing instructions (scripts have them); the name of a doctype cut by the page's very end is lost.

**A template's contents.** They belong to a document of their own, without a window, as the standard says: nothing in
them runs or loads. Before, an `<img onerror>` that a script put into one, to look at it before trusting it, asked for its
picture and ran. The tests hold what Chromium answered to the same scripts: eleven ways into a template, with the
requests counted by a server, thirteen moves of nodes with their events, and a video's or an audio's states and events
there (31 lines). In the page's own tree they are apart too: a sheet, an id or a picture written in a `<template>` was
the page's until then. Twelve elements whose colours tell what the selectors found have Chromium's
(`tests/template_contents.rs`).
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

MDN's figures above are the tool's as much as ours: with `--hide-scrollbars`, Edge still keeps the 15 px of MDN's
`scrollbar-gutter: stable`, and our hidden bar takes none. With real bars on both sides (`run.mjs --bars`, on Windows,
25 December, `7c7c7285`): the whole page 0.991, 5440 px high in both, where it was 0.691 and 5440 / 5412. Pages that change at
each load say something only from a copy kept, without its scripts, given to both: dreamnetwork.cloud's is at 0.990;
lemonde.fr's at 0.835, 60 px higher here, its bold title font making the spaces around « » and : narrower by a contextual
substitution not read yet (« Harry: 61.7 px, 63.5 here).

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

- **`border-spacing`**: Chromium 152 cuts it to whole pixels of the screen (`1cm` spaces cells 37 px apart), Edge 159 keeps
  the fraction to 1/64 px (37.78). We follow Edge 159.
- **The clock of `<input type=time>`** (the button that opens its picker): in Edge 159 on Windows its content box is
  1.2em, in Chromium 152 1.05em and 2 px (`Compilation::picker_indicator`). Both come to 16 px at the default font size,
  13.33 px. The field, 8 px higher than it, was measured in Edge at 10, 13.33, 20 and 40 px: 20, 24, 32 and 56 px high,
  here 20.5, 24, 31 and 52. We follow Chromium 152. WPT `css-overflow/line-clamp/line-clamp-form-input-001.tentative`
  (25 px) is lost against Edge 159, most likely by it. Whether it is Edge's own or a later Chromium's was not looked for.
- **Where a line of `white-space: nowrap` and atomic inlines breaks** (about 960 lines of our own laid out by both): in a
  `nowrap` box there is no break between two atomic inlines, also when the box has no text; one in a `nowrap` parent gives
  none after it, the end of a `nowrap` box in a wrapping parent does. The trailing space of a `nowrap` box joins what follows
  it, with no break there, unless a space that wraps comes next. Between two texts, or a text and an atomic inline, the
  wrapping of the one before decides, and then Unicode's line breaking (an atomic inline is U+FFFC there).
- **Inline boxes with nothing in them** (or white space alone) that come after the break stay at the end of the line that
  breaks, however wide their padding, after the text's end without the collapsed space; the narrowest width of a text counts
  them with the piece before. One that holds only an absolute box is not empty: it goes to the next line with it.
- **An absolute box in a line** is where the next thing would be: right after some content it stays on that line, right
  after an empty box it is at the start of the next, unless the text that follows begins with an ideograph.
- **`:first-line` with a smaller font** does not make the first line lower: the block's own strut keeps its font (16 px of
  text, 10 px on its first line: 18 px high).
- **Columns filled in turn, nested in others**: as high as what is in their flow, not as their absolute boxes; these are
  broken in columns as high as the room left in the outer column.

| Rows of our own that differ from Chromium 152 | rows | before (`c232859f`) | CSS 2 lot alone | now |
|---|---|---|---|---|
| `nowrap` and atomic inlines, third set | 210 | 134 | 22 | 22 |
| fourth set | 121 | 38 | 9 | 2 |
| fifth set | 390 | 232 | 72 | 42 |
| sixth set | 108 | not run | 15 | 7 |
| empty boxes at a line's end | 50 | not run | 5 | 0 |

What is left there: after an atomic inline that wraps, a `nowrap` box that starts with a space (3 rows); `<wbr>` has a box of
no width with us and none in Chromium; `<b> </b>` after a collapsed space has a rectangle of zeros there. The others were not
looked at one by one.

### Boxes on a Retina screen

Chromium cuts lengths in 64ths of a pixel of the screen: on a Mac's screen, where a CSS pixel is two of them, in 128ths of a
CSS pixel. Ours cut them in 64ths of a CSS pixel until `80227dc3`. One page of 123 boxes with widths, margins, paddings,
gaps, borders and font sizes drawn at random with three decimals (blocks of text, flex and grid containers, tables, floats,
absolute boxes), at scale 2, each box asked by a script (`getBoundingClientRect`) in the program itself and in Chromium
152.0.7977.30, 2026-12-23:

| | Boxes that differ by more than 0.001 px | by more than 0.1 px |
|---|---|---|
| Before (`ab7d54bc`) | 123 of 123 | 112 |
| With it | 42 | 36 |
| With the fonts' sizes too (`e1b4f67a`) | 36 | 34 |

Of the 36, 34 are tables and what comes under them: the space between cells keeps its fraction of a pixel here, as in newer
browsers (see "Web Platform Tests"), and Chromium 152 drops it. The 2 others are inline boxes over two lines, 0.007 px
narrower. One page, one run of each.

A font's size is cut too: Chromium keeps hundredths of a pixel of the screen, so 200ths of a CSS pixel there. Twelve sizes
were asked in Chromium 152 at scale 2 through the width of 880 letters of Arial: 18.72 and 18.715 are drawn at 18.715,
18.71 at 18.705, 13.333 and 13.33 at 13.33, 10.358 and 10.355 at 10.355; 13.28, 10.35, 14.4, 16 and 17.6 as they are. Ours
kept hundredths of a CSS pixel, and pieces of text were up to 0.17 px off
(`a_font_s_size_is_cut_in_hundredths_of_the_screen_s_pixels`).

A font made larger or smaller by its style sheet (`size-adjust`) kept a whole number for its em: 1053 units where 95 % makes
1052.63. The code of developer.mozilla.org was 0.03 % narrower than in Chromium 152, which adds up along a line. The font we
make now says its em in full (`b911041f`; `font_metrics_override.rs` fails without it).

### Boxes that stick

18 kinds of `position: sticky` in one page (held by its top, its bottom or both; with margins, with percentages; in an inline
box, a column, a flex container, another sticky box, `display: contents`), read by a script at 21 scroll offsets in the
program itself and in Chromium 152, 2026-12-23:

| | Kinds placed as in Chromium at every offset |
|---|---|
| 0.3.16 (`0afa3114`) | 7 of 18 |
| `ed88bca1` | 18 of 18 |

The right column of developer.mozilla.org is one of the 11: its parent is `display: contents`. Not followed yet: a box that
sticks sideways against the window. Test: `sticky_tests.rs` of the host.

### Tests that proved nothing

On 23 December 2026, 37 tests of the host's `css2_boxes.rs`, 2 of `outside_markers.rs` and 1 of `blocks_in_inline_boxes.rs`
were found to compare two empty lists: they opened a page, never laid it out, and passed. They lay it out now and say so
when a list is empty. Laid out, 22 of 35 tests of the first file failed. Each of its rows was then put beside
Chromium 152: in some the expectation was wrong, in others the engine is. A test is now run once without its mend, and must
fail, before it is taken.

What is left of it, 2026-12-24: of the 765 small pages of that file, 18 are still laid out otherwise than in Chromium 152,
and 1 of the 19 of `blocks_in_inline_boxes.rs`. They are named in the tests (`LEFT`) with Chromium's boxes: lines beside a
column spanner in a trimmed box (2), floats in the middle of a line or before right-to-left text (2), an outside marker
beside a float or a line of no height (2), a time field at twice its size (2), empty boxes beside blocks whose margins go
through them (3), and one each for a smaller font on the first line, an absolute box after a word too long, a raised box, an
empty box between two ideographs, `border: revert`, an inline `<details>` and `<wbr>`. A test fails when one of them comes
right, until it is taken off the list.

Two host tests failed for a reason of our own tool: it ran the programs of a suite in a folder without the library they
load (`inspect_embedder`). And a test that needs an ideograph's font says that it was not checked when no engine is named.

## Animations, instant by instant

WPT looks at a page at rest: it says nothing of a wheel that turns by half. Animations are compared apart, since 2026-12-24.

- Method: one animated thing is put many times on a sheet, each copy stopped at an instant of its own (`animation-play-state:
  paused`, a negative delay). The sheet is one picture, taken by Chromium 152.0.7977.30 (headless) and by FrogLight in a hidden
  window, 1280 by 800, and the two are compared by blocks of 40 pixels, then by eye. A thing moved by a script is put at its
  place by the script. FrogLight draws at a scale of 2 and its picture is made smaller, Chromium at 1: edges are not smoothed alike, and
  differences of a few pixels wide along them are counted as none.
- Not measured so: whether the motion is smooth. That is counted elsewhere (frames sent to the screen).
- A fault of the method, found by a user on YouTube the same day: the first sheets had a white background, and the fault was white.
  The sheet of the loading wheel was called right at its 84 instants while most of them had two or four white corners. Every sheet is
  now drawn on a colour that is nowhere in the thing compared.

| What | Copies | Before | After |
| --- | --- | --- | --- |
| A loading wheel whose two halves are `::after` boxes, each cut by a turned box | 84 instants of one turn | no half drawn, at any instant | as Chromium at all 84 |
| The same wheel, light grey on dark blue | 84 | white triangles at the corners of its turned boxes at most instants (versions up to 0.3.18) | none (0.3.19) |
| A shape cut by a turned box, with round corners or not | 48 pairs of angles | cut upright, or not cut along the sides | as Chromium at all 48 |
| Forms of an animated `::before` and `::after` | 8 | none moved | as Chromium |
| A drawing (inline svg) with a view box, a part of it out of its box, `overflow: visible` | 24 ways: by its attribute, by CSS, by a class with an animation, through `use`, a nested svg, a filter, a text, a thick line… | 18 cut at the box, 3 more not moved at all | as Chromium at all 24 |
| A character of the Froglet site that jumps out of its box (its own trial page, the boxes made smaller) | 80 poses, 10 looked at closely | its head cut | as Chromium |

What was wrong, each for every page and not for one:

- A `::before` or `::after` had neither its animations nor its transitions.
- A clip by a turned box cut at its round corners only.
- What a drawing draws past its box was kept only when the svg had no view box, though nearly all have one.
- `transform`, `translate`, `rotate`, `scale`, `transform-origin` and `transform-box` in CSS did nothing to a part of a drawing, nor did the
  geometry properties (`cx`, `r`, `x`, `d`…): only the attributes were read. Nor were they animated.

What it costs: a drawing of 242 shapes in 600 by 360 CSS pixels (scale 2), one of them moved by a script at each frame, takes
16.4 ms of CPU time a frame cut at its box, 17.4 ms when it is not (3 runs of 400 frames each, taken in turn; the program before: 15.0
and 15.0). The machine was loaded (load average 120): these are orders of size, and that a program is slower than another by
9 % is not shown by them. The whole drawing is made again at each frame, though one shape in it has moved: that is
the part to mend.

### White corners

A box that hides what goes past it and is turned is drawn as a mask. When it shows a single thing, that thing was drawn straight over
the mask, to spare a picture; where it is turned otherwise than the mask, its own square does not reach the mask's corners, which stayed
white. It is done so now only when the four corners of the mask lie in what is drawn over it. The first test written for it passed without
the mend (a whole ring is drawn another way): it draws the wheel's own arc now, and fails without it (`mask_targets.rs`).

### The value of each property on its way

A page of 172 pairs, each a property with a value at 0 % and one at 100 %, an animation of each stopped at 30 %, and what
`getComputedStyle` gives there, in Chromium 152 and in the browser (`values.html` and `values.js` in `tests/animations`).

| | Same as Chromium 152, of 172 |
| --- | --- |
| 0.3.18 (`a42cd2cf`) | 19 |
| lot 23 | 157 |

Before, only what the host moves by itself went from one value to the other (colours, sizes, transformations, opacity, shadows); all the
rest jumped at half way. They are now worked out as declarations of the moment, and the page's compilation applies those of all the elements in one go.
Left: `circle(closest-side)` said `circle()`, a gradient's `from 0deg` left out, `background`'s own colour in the shorthand, perspective
origins and percentages told as they are used, `grid-template-rows` in `fr` read as laid out, `offset-*` without a path, `font-style: oblique
<angle>`, colours that are not of the old forms (mixed in sRGB and not in oklab), `interpolate-size` and `height: auto`.

### Transitions

A second page changes 50 styles that name a transition, and says which transitions run, what each is worth at its start and 3 s later (of 10).

| | Before | After | Of |
| --- | --- | --- | --- |
| Values as in Chromium 152 | not counted | 52 | 60 |
| Cases with the same transitions | not counted | 56 | 60 |

The differences left are of writing at the very start (`0%` kept beside `0px`, a flex basis of `0%`), the duration of one reversed half way
(5000.000333 ms) and `text-decoration-color` read while a `color` transition runs.

- The events of a frame are told in Chromium's order: by the time they were due, element by element, an element's transitions by when they
  began and then by name, each `transitionrun` followed by its `transitionstart`.
- A border or an underline in the text's own colour follows a transition of `color`.
- `border-radius: calc(5% + 10px)` was not read at all, and `width: calc(10px + 10%)` lost its 10 % in a keyframe.
- A script that sets `currentTime` and measures in the same turn has the new state, not the last frame's.

Not done: a page whose scripts change so much that it is compiled again whole starts no transition; `transition-behavior:
allow-discrete`; a transition of the shapes inside a drawing of the page, or of their `currentColor`; an attribute of style (`width=…`) changed by a script.

### What many transitions cost

A script changes the class of so many elements at once, each with a transition; debug build, the machine loaded, one run: orders of size only.
Milliseconds of the first frame, of one half way, of the last.

| | Before the mends | After |
| --- | --- | --- |
| a colour, 500 elements | 282 / 38 / 63 | 116 / 7 / 19 |
| 2,000 | 1,881 / 80 / 80 | 497 / 18 / 34 |
| 8,000 | 10,124 / 231 / 235 | 2,547 / 73 / 111 |
| two properties, 500 | 172 / 14 / 19 | 225 / 27 / 53 |
| 2,000 | 2,086 / 45 / 60 | 891 / 107 / 192 |
| 8,000 | 48,931 / 358 / 880 | 3,316 / 264 / 565 |
| `filter`, 500 | 872 / 522 / 1,128 | 971 / 262 / 349 |

"Before the mends" is the first state of this work, not a version that was given out. With two properties, the frames half way are dearer
than they were: twice as much is worked out in them, where one of the two jumped before.

In release, a page of 2,000 elements loaded and left alone: 2,219-2,292 M instructions and 64.0-64.5 MB at
most before, 2,256-2,324 M and 66.4-66.6 MB after. With a transition of every property on each: 2,300 M and 68.4-68.6 MB, then 2,367-2,429 M
and 69.0-70.5 MB; of `filter`: 2,320 M and 69.7-70.2 MB, then 2,466-2,476 M and 70.3-70.7 MB.

### Old names of properties

`-webkit-animation`, `-webkit-transform`, `word-wrap` and 160 others: which names a browser takes, and what `getComputedStyle` then says of the
standard one. Chromium 152 answers for 162 names in one page and 62 in another.

| | Same as Chromium 152 | Of |
| --- | --- | --- |
| 0.3.18, first page | about 91 | 162 |
| lot 23 | 147 | 162 |
| 0.3.18, second page | about 10 | 62 |
| lot 23 | 35 | 62 |

One table (`old_names.txt`) serves the style sheets and the scripts: they each had their own, which did not agree.

### Not played yet

SMIL (`<animate>`) is not played, nor the CSS animations inside a file shown by `<img>`. The arrow heads of a drawing (`marker`) are not drawn.

Tests: `svg_motion.rs`, `animation_times.rs`, `declared_transitions.rs`, `script_animations.rs`, `structure.rs` (host), `transform_animation.rs`,
`svg_values.rs`, `animated_values.rs`, `changed_values.rs` (compiler), `old_names.rs` (bridge), `mask_targets.rs` (FrogLight), `draw.rs` (clips),
`css_transform.rs`, `ink.rs` (lilyframe-svg). Those of the first three files were seen to fail on the program before.

### Names with capitals

Found on 24 December 2026 by comparing the animations of real sites (`document.getAnimations()`, in Chromium 152 and in the browser): the
value of a property was read in small letters whole, the names a page makes with it. `animation: fadeIn 1s` looked for `fadein`, which
no rule defines, and did not run; `@container Box`, an area `Main` of a grid beside another `main`, `anchor(--Foo)` and `transition: --myVar`
were wrong too. The names a tool makes of a style's file and a hash (`corner-dot-chase__aZ6slS` at github.com, `YX15kq_introShineSweep` at
linear.app) nearly always have capitals: none of those animations ran, in any version up to 0.3.19. No test had a name with a capital.

17 boxes sized or placed by such names, of animations, containers, grids and anchors: 7 as in Chromium 152 before, 17 after
(`page_names.rs` of the host). Names of counters and of lists' styles were right already.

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

Columns nested in columns are in it too, two columns 40 high filled in turn at each level: an outer container lays out
again the nested ones its column ends cut, in rows. Before the mend, every box in columns that held columns passed the
layout cache by: 20 levels with a float first were laid out 311,337 times, 10 with a flex row 3,071, 10 with a grid
39,368. Now each layout of a container that nests columns keeps its own cache for those boxes, and only three levels
lay out the ones they hold in rows (`MAX_BAND_LEVELS`): 40 levels cut at each one by a margin, 156 layouts for 43 boxes;
with a float first, 89 for 83. What stays 2^k is a box that holds columns and is asked for two sizes: with
`min-height: min-content`, 4, 8, 16 and 32 layouts for one to four levels, then 16 a level (608 for 40 levels, 42
without columns).
### Pages of tens of thousands of siblings

A search among a box's siblings costs nothing on a page of the tests and hangs on one of 40,000 children. Eleven such pages
are timed at each lot (`page` command of the WPT runner, which is not optimised: compare the columns, never quote them as
the browser's speed). Processor time, seconds:

| Page (40,000 children, but for the last lines) | before | `3ffe26ed` |
|---|---|---|
| absolute boxes in a split inline box, the first ones | 46.2 | 2.9 |
| the same, the last ones | 166.1 | 2.9 |
| floats in one inline box | 27.4 | 23.6, then 3.9 |
| a list of 40,000 floating items | | 41.0, then 8.2 |
| 20,000 lines beside a long column, a float in each | | 12.9, then 5.3 |
| 20,000 floats, each cleared by a break | | 21.1, then 9.7 |
| blocks and absolute boxes in inline boxes | | 6.0 |
| split inline boxes in each other | | 6.6 |
| empty inline boxes, between breaks, nested | | 2.3 to 3.1 |
| 4,000 empty boxes, each followed by a space | 32.1 | 0.5 |

Each line and each float read every float of its context. Blocks of 64 now say at once that none of theirs is beside it, or
what room they leave together ("then"; the boxes are the same to the last).

### The stack

A program that takes the engine in may give it a thread of 2 MiB (FrogLight's own has 64). Every kind of box nested down to
the deepest level (128) lays out in less, in a release build on an M1: 1,094 KiB for absolute boxes, 1,020 for inline
blocks, 990 for writing modes in turn, 871 for grids, 782 for floats, 709 for multi-column containers in
each other, 707 for blocks, 604 for tables, 545 for flex
containers (`every_kind_of_box_at_the_deepest_level_lays_out_on_a_thread_s_stack`). A debug build takes more, up to 16 MiB:
two tests had to be given a larger stack for it.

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
- Markup a script puts in a `<template>`, or parses with `DOMParser`, neither runs nor loads anything.
- A module graph that fails to load leaves nothing of itself in use (QuickJS, below).

### What a page's Content-Security-Policy would refuse

FrogLight does not enforce these policies yet (`frame-ancestors` apart, which it does). It can say what one would refuse: with
`UNBOUND_ELECTRON_TRACE_POLICY=1` in the environment of the app, the main process writes on its error stream the policies of
each document and each request they would refuse, by which directive. Nothing is refused by it, no query string is written, and
without the variable no policy is read. A request is judged by the policies of the document that asks, at every address it is
sent on to, for what its page asked it for: the destination its `Sec-Fetch-Dest` says (`protocol.cjs`, `destinationOf`).

- **The matcher** (`lib/electron/csp.cjs`, `test/csp.test.cjs`): 96 lists of sources against 41 addresses for each of
  `connect-src`, `frame-src` and `form-action`, 64 pages against `'self'`, 18 headers. The answers are Chromium 152's own, read
  from the `securitypolicyviolation` events of pages of ours on this machine, and kept beside the test. `frame-src`,
  `form-action` and `frame-ancestors` do not judge as the others do: Chromium reads them in another process, with stricter rules
  for the ports and the paths.
- **In a window** (`test/policy.test.cjs`): 35 files asked by a page, its sheets, its scripts, its worker and its iframe, under 7 policies,
  beside what Chromium reports of the same page, in both JavaScript engines. Two requests are known not to be judged: those of
  the bridge's own network (another site's answer, without credentials), which the main process never sees.
- **On public sites**, 24 December 2026, French address, V8, first screen only, with the fidelity tool (one page at a time,
  nothing enforced): 28 sites, 17 of which send a policy. FrogLight would have refused none of their requests, and Chromium,
  read by its developer protocol on the same pages, refused no address. (It refused one `eval`, on Next.js's site: a page's
  own text is not judged yet.) So that this zero means something, the same was done on three of them with a matcher that
  refuses everything: every request is named but the page's own (83 of 84 on Wikipedia, 157 of 158 on Vercel, 216 of 218 on
  GitLab, whose page is sent on once). Five sites refuse a browser they do not know and were left alone. Nothing was scrolled,
  clicked or signed in to.

### Faults of safety found and mended

Each is written down with the versions that had it, how it was proven and the test that holds it.

- **An iframe that asked as the window's own page** (grave; versions 0.3.13 and 0.3.14, and `main` from 23 December, 11:34,
  commit `810788db`, to the mend `7d09b5a4`; not 0.3.10, tried). When the page of an iframe was compiled again, which it
  can bring about itself by changing its root or its body's background, it was no longer known who it was: what it asked
  next went with the origin and the cookies of the page around it. Another site's iframe could so read that page's site as
  its signed-in user. Found by reading the code the same day, proven on this machine with two servers of our own, mended
  in 0.3.15. Tests: `test/frame-again.test.cjs` (fails with 0.3.14's engine, passes with 0.3.15's, both
  JavaScript engines), and in the host `a_page_compiled_again_keeps_its_origin_and_its_iframes_messages`. So that it does
  not come back in another form, `View::replace_page` now names each of a page's 211 fields: one added later does not
  compile until it is said whether it goes on.
- **A page that ended its own process** (V8 only, every version up to 0.3.15): it took an iframe out and changed its
  body's background, asking for its layout after each. Its window alone was lost. Test: `test/frame-again.test.cjs` with the
  fixture `frame-gone`.
- **Collections shared by the windows of a page** (QuickJS, a fault of quickjs-ng 0.18.0): a page's `Map` lost its keys to an
  iframe's methods. Of 27,780 checks, 13,284 were wrong before and none now (`vendor/quickjs-ng/LILYFRAME.md`).

### A module graph that fails, in QuickJS

Mended on 2026-12-23. quickjs-ng 0.18.0, as its authors publish it, frees the modules of an import that failed while one
that came with them can still point at one of those: the next import then read freed memory. Any page can have such an
import.

- **Concerned**: every version of ours that runs a page's scripts with QuickJS, from the bridge's first (2026-11-22): the
  browser started with `--js quickjs` (0.3.x) and the light builds. A page's module workers use the same code.
- **Not concerned**: V8, the default, which has none of this code.
- Now the modules of a graph are marked together, loaded or not, and none is freed before its page: what failed is asked
  for again by the next import.

`tests/module_graph.rs` of the bridge checks it, in both engines and with the answers of Chromium 152: a file missing at
each place of cycles of two and three modules, imported again from each of them and once the file is there; by a page's
module scripts, by `import()`, by a module of the graph, by a page and its iframe; an export that is not there; a module
that throws. One answer is not Chromium's: a file that was missing is asked for again, where Chromium never does in the
same page (one run). The seven tests were also run with QuickJS alone under a memory checker (AddressSanitizer), one
process each: five of them are stopped by it before the mend, none after.
The `bellard` build of the bridge, in no version of ours, **is not known to be safe**: its engine stops on the same graph
(a null pointer read), and it was not mended.

Not protected yet: a page's own Content-Security-Policy is not enforced, and page processes are not in a system sandbox.
**This must be said wherever the browser is presented.**

## Stability

Asked for apart, because none of the suites above stays longer than a minute on a page.

### What ended by itself

The reports macOS wrote for the program on the machine of the tests on 2026-12-23. All of them came from test windows of ours,
none from the installed browser in use:

| When | What ended | Cause | Now |
|---|---|---|---|
| 21:24 | the whole program | the system could not make a window; the engine's 0 was taken for one | mended (`86655446`), the window is refused |
| 00:33, after 2 h 06 of use | one page's process | V8 had no memory left while a page made functions from text (`new Function`): a page of the browser had V8's own limit, 1.4 GB | it now has Chromium's, half the computer's memory and 4 GB at most. **What the page kept there was not found.** Past the limit the tab alone goes, and says so |
| 18:10 and 18:11, three times | a page's process, from a worker's thread | WebGL said something on the error stream after the browser at its other end had ended: the usual way of writing there ends the program then | mended: a line nobody can read is dropped, in every library |
| 19:05 to 19:16, five times | a page's process | the test of a page that ends its own process, before its mend | mended (`6a9aa3cf`) |
| 01:52 on the 24th | a page's process, as it was ending | the same as at 18:10, by its stack; not proven | the same mend |

### What a page keeps

One page makes and drops 1,500 things of a kind seven times over; after each round the memory of its process is read (macOS
`footprint`). 0.3.16's program, V8, a window 1280 x 800 at scale 2, one run, 2026-12-24, MB:

| Kind | After round 1 | After round 7 | |
|---|---|---|---|
| nodes; markup; listeners; functions; styles | 84; 95; 106; 105; 99 | 95; 97; 99; 112; 102 | level |
| images; fetches; workers; storage | 490; 521; 526; 553 | 521; 528; 527; 553 | level |
| observers; promises | 519; 558 | 549; 584 | up and down, then level |
| shadow trees; iframes (60 a round) | 70; 80 | 77; 83 | level |
| **canvases** | **163** | **483** | **a leak**: every canvas drawn on was kept as long as the page |
| animations | 530 | 552 | read too soon, see below |

- The canvases are given back since `4e985961`. 0.3.16 and every version before it have the leak.
- The animations were taken apart, with 12 s of rest before each reading: 47.6, 42.3, 48.5 and 48.9 MB after 1,000, 2,000,
  3,000 and 4,000 of them, against 43.8 to 48.1 for the same nodes without any (five runs). No leak.
- In two of those ten runs the page went up by 47 MB at once and stayed there, with or without animations. macOS had put the
  window's process to sleep (App Nap, 30 s after a window nobody ever saw was opened, on an overloaded machine): three
  pictures sent to it were not given back, 15 MB each. Seen again 5 times of 5, with macOS's own log beside. Mended
  (`f8b1e5f9`): a window nobody can see is sent no picture ("A window nobody ever saw" in browser-benchmarks.md). The jumps after the
  mend were not counted yet.
- The kinds were run one after the other in one page: a figure holds what the kinds before it left. Read the lines, not the
  columns.

### Four hours of use

The browser itself (0.3.17's engine but its last lot, `35e5f47b`; V8; a hidden window 1280 x 800) for 4 h 01 on 2026-12-24, 03:01
to 07:03, by Unbound's `tests/stability` (seed 1, 10 tabs at most, one run). The machine built and tested other things all the
while: 15 to 276 programs waiting for its 8 cores, 68 in the middle.

| | |
|---|---|
| Steps; pages opened | 10,135; 1,983, of which 487 of 24 public sites |
| Pages that ended by themselves; pages without an answer for 20 s | 0; 0 |
| Pages that could not be loaded; the browser standing still for 1 s | 0; 0 |
| Answers that took more than 1 s | 256 |
| Memory with seven tabs or more, all processes | 1,106 MB in the middle, 503 to 2,233 |
| The largest one page took | 652 MB |

- **235 of the 256 slow answers are of one page of the test itself**, a list of thousands of rows that a script goes on
  changing: 1.7 s in the middle, 9.3 s at most. Two causes were found in the engine and are general: a loop over a live
  list went through the page again at each step (mended in `d7527d1f`, after this run), and the layout's memory of what it
  had measured was thrown away every few changes (mended next). 9 are of the page of iframes, 12 of real sites (DuckDuckGo 3,
  Wikipedia 2, seven others one each: 1.1 to 2.0 s), on a machine that busy.
- **Memory at rest does not grow without end.** Every 21 minutes all tabs were closed but an empty one. The browser's own
  process, MB: 24, 49, 58, 57, 65, 57, 61, 65, 63, 63, 62, 67, 65; with the empty page 94, then 127 to 153. It rises for the first
  hour and stays.
- With tabs open it depends on which pages are there: 957, 894, 1,000, 983, 1,539, 803, 1,098, 1,004, 1,334, 1,244 and 1,115 MB in
  the middle of each of these stretches.
- The run before it, on 0.3.16, was stopped after ten minutes: the leak of canvases below had one page at 2,551 MB.
- Not tried: a person at the keyboard, a film, a sign-in, the computer going to sleep, a window on the screen.

One report of the system's is of the same hours and not of this run: a test's window ended with an abort at 05:57:54 while it was
closing. A thread that hears an answer wakes the window through the engine, whose lock was gone by then. The program had
nothing more to lose, but it is a crash: mended in the engine (FrogEngine `4792095`, whose `WakeAtExitTest` ends with signal 6
before and returns after).

### A press lost on a new tab

Found before 0.3.16 was given out, by the browser's own check "a tab pulled out makes a window", which began to fail now and
then. Repeated ten times on each build, 2026-12-24:

| Build | Presses lost |
|---|---|
| 0.3.15 | 0 of 10 |
| the engine of 0.3.16, the browser as it was | 7 of 10 |
| the same engine, the browser's own style changed | 0 of 10 with V8, 0 of 10 with QuickJS |

It was first put down to the machine's load, wrongly. The bar of tabs said `flex: 0 1 210px` in a container as wide as its
content. Chromium 152 does not count such a basis in that width, and neither does the engine any more (22 boxes of 22 the
same): the tabs came out as wide as their titles, 109 px in place of 157, and the press fell on the bar beside them. The
browser counted on the engine's old fault. Its tabs now say `width: 210px; flex: 0 1 auto`.

### A line that stayed behind

The browser's check of two pages side by side failed once in six rounds of the 42 checks (2026-12-24, V8, a busy machine).
The line between the two pages follows the pointer by a timer of 8 ms; let go before the timer, the last place was
dropped, and the line stayed where it had been a moment before. A person who drags fast meets it too: it was in 0.3.16 and
before. The last place is now told as the button is let go (Unbound `1345a0f`). The check lets go at once: seen failing on
the old page, 3 passes of 3 on the new one.

### A page's font lost until the program ended (Windows)

One page of the tests (WPT css-text `text-transform-capitalize-014`) passed or failed from one count to the next, twice in
thirty (2026-12-24). Alone it never changed; opened by several processes at once, one process in twenty or thirty drew some of
its letters in Arial instead of the page's own font, and went on so until it ended.

A page's font, once decoded, is kept on the disk, in a folder all processes share, and was marked as used by its time of
change. A process that opened the font as another marked it did not get it, and the engine's fallback kept that answer.

| Ten processes at once, one page each | Font lost |
| --- | --- |
| Before | 91 of 2,000 |
| The font not marked at all | 0 of 2,000 |
| Marked by its time of access (`0b9d91b1`) | 0 of 3,000 |
| Before, but the engine opening a font that failed again, twice at most | 0 of 2,000 (104 of 2,000 without, the same hour) |

That DirectWrite refuses a file whose time of change moved between being named and being opened is a guess that fits these
counts; it was not read anywhere, nor shown apart. The second attempt is the engine's (FrogEngine-CPP, `file()` in
`engine_font_fallback.cpp`): tried on a copy, not in it yet.

The time of access is written by the program, not left to the system. It was read back on this machine's disk, where Windows
keeps those times by itself; not on a disk where that is turned off, nor on a network share. If it cannot be written, nothing
is: a font may then be thrown away sooner than it should, and is decoded again.

## Not tested, or only by hand

- Real macOS full screen, and the sound itself (that it is heard).
- Dead keys and accents in rich editors, on a real keyboard.
- Any site behind a login.
- Windows: what was measured there says so. Its suites are run on its own branch before each merge, not on each commit. A
  part of its drawing is by Direct3D 11 and has no counterpart here.
- Linux: nothing.
- macOS before 26: the program is built for 26 and newer. It was run on two Macs only, one with macOS 27.0 and one with 26.1.
  On the second (MacBook Air M2), the package made on 2026-12-23 at about 10:30 (before 0.3.13) ended the user's session when
  YouTube was opened: the system's window server stopped in its own Metal code. Metal 4 is used from macOS 27 on only since, Metal 3 below; that this mends it has
  not been confirmed on such a Mac.

### Lot 23, counted after it was pushed (24 December 2026)

The 30,822 pages with LilyFrame 30ac5e0d (release runner, viewport 1000, MacBook Pro M1 Pro, macOS 27.0), against the 29,958 of
version 0.3.20: 23 won, 1 lost. The lost one, `css/css-borders/border-radius-dynamic-from-no-radius.html`, was a fault of the lot:
a corner of `calc(100% - 1px)`, read since, is below zero until its box is known, and the core refused the whole page for it. A
style's radii are now bounded before the core is given them (`Style::bound_radii`, test `lilyframe-host/tests/corner_sums.rs`,
seen failing without it). The core's own tests: 1,198 passed, 1 failed, `abi44_spanner_rows_stay_within_bounds`, a time limit, on
a machine at a load of about 100. The page lost passes again with c231fc5b (played alone; the 30,822
were not counted again). The compiler's: 1,138 passed, 1 failed, `a_state_moves_a_generated_box`, which counted a line the lot adds
beside a page's own transitions, for a border in the text's colour: the test was behind the code, and is right again.
