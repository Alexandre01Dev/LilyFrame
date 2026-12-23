# lilyframe-wpt: the Rust host's web-platform-tests bench

Each test page of a web-platform-tests checkout goes the way the Rust host takes a page: `LiveSite::open` (the page,
its style sheets, images and fonts read from the checkout), `lilyframe-compiler` (best effort, as FrogLight compiles a
site), `open_bundle`, the core's layout in a 1000×1000 window. Every element under the body then gives its border
box, compared with Edge's (tolerance 0.5 px; a page whose every box is Edge's within 0.002 px is *exact*).

It measures boxes. It does not judge a reftest's reference, a testharness assertion, paint or text raster.
(`paint-compare.py` compares the colours of the boxes some pages paint with Chromium's; what it leaves out is at its top.)

## The three steps

Build (a target folder of its own: `lilyframe_ui` is cdylib and rlib, never share one):

```
cd native/lilyframe-wpt
CARGO_TARGET_DIR=C:\lf-build\<name> cargo build --release
```

Edge's references, once per page (a cache; a page whose bytes changed is taken again). Edge 158 headless, the walk
and the serving of `Tools/LilyFrameConformance/ChromeLayout.cs` (scripts blocked, 1000×1000 frame), the light colour
scheme forced, each element's tag added:

```
lilyframe-wpt list --wpt <wpt checkout> > pages.tsv
node native/lilyframe-wpt/edge-refs.mjs --wpt <wpt checkout> --cache <cache folder> --list pages.tsv --taffy <taffy checkout> --jobs 6
```

`--taffy` is only read while the WPT checkout has no `fonts/Ahem.ttf`: Taffy's copy of Ahem then stands in for
`/fonts/ahem.css` on both sides (`<cache>/ahem.woff`). `INFO.json` in the cache says which Edge, which WPT commit,
which Ahem. A page that names a font added to the checkout later must be taken again (`--force` with a filtered list).

A pass:

```
lilyframe-wpt run --wpt <wpt checkout> --cache <cache folder> --out <folder> [--label "main 2663499"]
                  [--domain css/css-flexbox,css/CSS2/floats] [--filter <text or css/*/pattern-*.html>]
                  [--jobs N] [--timeout 20] [--causes 20] [--list pages.tsv]
```

`--list` takes the pages from `lilyframe-wpt list --all --wpt <checkout> > pages.tsv` instead of walking the checkout
again (its tens of thousands of files read: minutes on a Windows disk whose cache is cold, for a pass of about one
minute); `--domain` and `--filter` still choose among them. Write the list again when the checkout changes.
`scripts/fidelity/all.mjs` keeps one per WPT commit.

One process a page (a page that panics, overflows its stack or never ends is that page's result: `panic`, `crash`,
`timeout`), as many at once as there are processors. It writes, in `--out`:

- `results.json`: every page of the domains with its status (`pass`, `fail`, `not-compiled`, `panic`, `crash`,
  `timeout`, `no-reference`, `skipped`), the reason, the worst difference, the first wrong box (element, Edge's box,
  ours), what the compiler approximated;
- `report.md`: by domain, the pages that **exist**, tried, compiled, passed, exact, failed, not compiled, without a
  reference, and both rates (passed over tried, passed over existing; never over the compiled pages alone); then for
  each domain why pages are not tried or not compiled, and the 20 largest causes its failures share;
- `pages.tsv`: a line a page, its status and first wrong box.

Before and after a change (two `results.json`):

```
lilyframe-wpt --before before/results.json --after after/results.json
```

lists the pages won and lost with their first wrong box, by domain. Also: `lilyframe-wpt report results.json`,
`lilyframe-wpt pages results.json --failures`, and `lilyframe-wpt page --wpt <checkout> --page css/…/x.html` (one
page's boxes as JSON, what a pass runs).

## References taken on macOS

References from `chrome-headless-shell` on macOS are read the same way, with two conditions the pass has to share:

- `FROG_ENGINE=<path to Engine.dylib>` in the environment: the platform's font fallback comes from the engine's library.
  Without it a text its face lacks characters of is measured in that face, and most Japanese, Arabic or symbol pages fail.
- The font settings of a Chromium without its browser (`fallback::set_embedder_defaults`), which `page.rs` turns on: the
  generic families are the shell's (one for every script), not those the browser's preferences give. Nothing else does.

## What counts

- **Domain**: `css/<folder>`, `css/CSS2/<folder>`, else the first folder (`mathml`, `svg`).
- **Existing**: `.html`, `.htm`, `.xht`, `.xhtml`, `.svg` files of the domain, without what tests load (`support`,
  `resources`, `reference`…) and without references (`*-ref*`, `ref-*`, `*-notref`).
- **Not tried** (counted, with why): manual tests, crash tests, folders that check no layout (parsing, computed style,
  animation), script-only testharness tests (no `check-layout`, no `data-expected`, no `rel=match`), SVG documents.
- **Failed**: the two walks part (the page read differently: tags compared), or a box is further than 0.5 px from
  Edge's. An element Edge shows and the host gives no box for is counted (`missing`) but, as in the C# bench, does
  not fail the page by itself.
- A failure's **cause** is where it starts: the first element whose box, relative to its parent's, differs from
  Edge's: `<div> (block) in <div> (flex): width`.
