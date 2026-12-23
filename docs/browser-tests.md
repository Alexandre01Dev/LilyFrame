# Unbound Browser on macOS: the tests

What says that the engine and the browser are right. How fast they are is in
[browser-benchmarks.md](browser-benchmarks.md). Machine and versions are the ones given there.

## The suites of the engine

Run on LilyFrame `ab65f564`, 2026-12-23, but for the core (`3522f9e3`, the same day), the whole Electron side and the live
browser (`fef0355d`, 2026-12-22). "Skipped" are tests of another system or of a library that is not in the kit.

| Suite | What it checks | Run | Passed | Failed | Skipped |
|---|---|---|---|---|---|
| Compiler | HTML and CSS to a page: the cascade, selectors, values, changes in place equal to a whole compile | `cargo test` in `native/lilyframe-compiler` | 812 | 0 | |
| Core | layout, hit tests, painting order, accessibility | `cargo test` in `native/lilyframe-ui` | 883 | 0 | |
| Host | a page's life: events, scrolling, pictures, films, text fields, its limits | `cargo test` in `native/lilyframe-host` | 1136 | 0 | |
| FrogLight | the program: windows, textures, options | `cargo test` in `native/froglight` | 230 | 0 | |
| V8 bridge | the DOM and the web's interfaces as scripts see them | `cargo test --release --features v8 --lib` in `native/lilyframe-jsbridge` | 682 | 0 | |
| QuickJS bridge | the same, with the small engine | `cargo test --release --lib` in `native/lilyframe-jsbridge` | 669 | 0 | |
| ANGLE library | one display in a process, whoever opens it | `cargo test` in `native/graphic-angle` | 8 | 0 | |
| WebGL library | arguments of hostile pages, limits | `cargo test` in `native/lilyframe-webgl` | 27 | 0 | |
| Electron side | the browser's processes, sessions, cookies, network, permissions, in real windows | `node --test` in `native/unbound-electron` | 553 | 0 | 14 |
| Browser, live | Unbound Browser itself (the new window, `b8a0ce2`), driven as a user would | `node --test tests/live` in unbound-web | 90 | 0 | 10 |

Of the Electron side, the 38 tests of the views and of the page hosts were run again on `ab65f564` (one host test of that
lot failed at first, a page that did not follow the user's wish for less motion: mended, and run again).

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

From the one-run line on, each row is a whole run of the 30,822 pages on one tree, and is compared page by page with the
row before: the last two won 70 and 26 pages and lost none.

77 pages cannot pass as measured. In 38 of them we follow the specification of `margin-trim`, as Safari does, and
Chromium 152 does not have it. The list of pages is never shortened: the share is always over 30,822.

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
  are drawn by both and compared: at least 99.98 % of the pixels were the same after the last batch.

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
