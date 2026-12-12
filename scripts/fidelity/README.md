# Fidelity against Chromium (plan L9)

These scripts measure how close LilyFrame's native hosts draw the site corpus to Edge 158, and write
[`docs/fidelity.md`](../../docs/fidelity.md). Node 22, no package to install. The corpus and the measurements live outside
this repository, in `conformance-data` (`sites/<page>/` and `report/<run>/`).

## What is measured

- **Layout to 0.5 px**: every element's box, relative to its parent, against Edge's (the C# bench's walk).
- **Pixels, with a tolerance per case**: native captures against Edge 158 drawn by the GPU, share of pixels within 8;
  each page's thresholds come from [`tolerances.json`](tolerances.json) (defaults, then its category, then the page itself,
  each lowering with its reason).
- **Text by its ink, line by line**: every text line Edge lays out is looked at in both pictures; a line matches when its
  ink's bounding box is Edge's within 1 px and 90 % of its pixels are within 8 (lines over a picture or a gradient are left
  out). A second figure moves the native ink onto Edge's before comparing: text drawn like Edge, wherever it is placed.

## Running it

`<scratch>` holds the builds: FrogLight's `froglight.exe` and a FrogEngine-Csharp `LilyFrameDesktop` folder (its
`Engine.dll`; its `LilyFrameDesktop.exe` is LilyHostView, the same Rust host in a FrogEngine window).

Until plan H4.5 (2026-12-01) step 1 was the C# site bench, `benchall.mjs`: FrogEngine-Csharp's `LilyFrameConformance`
walked each page's boxes against Edge's and the C# host took its captures (`native-<i>.png`). Both went with the C#
compiler and painter; `benchall.mjs` now stops with that message, and the C# host's last captures stay as the reference
they were. `follow.mjs` followed that bench's log, so it has nothing to follow now: take the pages' references and
captures with `edgeref.mjs` and `flcapture.mjs`, given pages. Both read a page's scrolls from
`report/<run>/site-<page>/scrolls.txt`, which the C# bench wrote: the pages measured so far keep theirs, a new page
gets one by hand (one scroll a line), or is shot at the top only.

```powershell
# 1. Edge's GPU references (screenshots, text lines, group opacity), then FrogLight's captures.
$env:FL_EXE = "<froglight.exe>"; $env:FL_BIN = "<LilyFrameDesktop folder>"
node edgeref.mjs <scratch> <conformance-data> fidelity <pages>
node flcapture.mjs <scratch> <conformance-data> fidelity <pages>
# 2. The pages with group opacity again under grayscale text (the engine fades such layers twice under Edge text);
#    FL_HOST=lhv takes LilyHostView's pictures instead of FrogLight's.
$env:FL_TEXT = "grayscale"; $env:FL_HOST = "fl"; $env:FL_TAG = "flgray"; node flcapture.mjs <scratch> <conformance-data> fidelity <pages>
# 3. Aggregate, compare, generate.
node analyze.mjs <conformance-data>                 # report/fidelity/bench-data.json (BENCH_OUT=fidelity)
node compare.mjs <conformance-data> fidelity         # report/fidelity/fidelity-data.json
node generate.mjs <conformance-data> fidelity ..\..\docs\fidelity.md runs\2026-11-24.json
```

## The fast mode: FrogLight against Edge and the C# host in about a minute

Once Edge's references (`edgegpu-<i>.png`, `edgegpu.json`) exist, a change to FrogLight's painting is measured on every
page with [`fast.mjs`](fast.mjs) (plan §2.3b, H4.2): 211 pages (the corpus and `lily-tests`), about 400 shots.

- `froglight --batch <plan>` captures a list of shots in one process (the engine, the hidden window and the faces made
  once; each page compiled afresh from its site folder, as `froglight --site` does, and drawn until it has settled as
  `--capture` waits), and compares each picture with Edge's and the C# host's on the spot (pixels within 8 on every
  channel), printing a line a shot. Its pictures are those of `--capture`, pixel for pixel (`--keep` writes them as
  `flfast-<i>.bmp` to check).
- `workers` FrogLights at once, the shots shared out by what each took the last time (`times.json` in the cache).
- The C# column is the C# host's last captures (`native-<i>.png|bmp` in each suite's `cs` folder), a reference that no
  longer moves: the C# host went with plan H4.5. Until then pages were opened from bundles the C# host wrote
  (`LilyFrameDesktop --bundle`, kept in the cache) and `--cs` took its pictures again; nothing writes a bundle now
  (FrogLight and the host still read one), `--cs` stops with an error and `--site-mode` is the only way, still accepted.
- `--rust-host <LilyFrameDesktop folder>` measures LilyHostView instead of FrogLight: its pictures taken from the sites,
  `workers` hidden at once, then compared by the batch.
- A video's first picture is waited for up to `LILYFRAME_VIDEO_WAIT` = 20 s (5 s otherwise): sixteen decoders at once
  start slowly.

```powershell
# config.json: { "froglight": "<froglight.exe>", "engine": "<Engine.dll>", "cache": "<folder>", "workers": 16,
#   "suites": [ { "name": "corpus", "sites": "<conformance-data>\\sites", "edge": "<conformance-data>\\report\\fidelity",
#                 "cs": "<conformance-data>\\report\\<run with the C# host's native-<i>.png>" } ] }
node fast.mjs config.json --out after.json --before before.json   # pages under the C# host by more than 0.1 point, pages moved
node fast.mjs config.json --only video,bs5-blog --keep-pages video
node fast.mjs config.json --before before.json --overlay overlays 5  # the 5 worst pages and every page moved by > 0.05, superposed
```

**Take the `--before` in the same sitting as the after**, with the same config but the other `froglight.exe`: a
`before.json` from another day measures other things than the change. On 2026-11-25 the Edge references of the pages
with a dark scheme were taken again in the light one, and those pages went from about 1 % to about 85 % between two
runs of the same build. Three more things move a page without any change of the code, to rule out before reading a
difference: `engine` must be an Engine.dll as recent as FrogLight's (until H4.5 an old `desktop` folder also meant old
bundles: Foundation's grid cells stacked, 55 % instead of 89 %, until the cache was written again); two runs of one build differ by up to 0.05 point on pages with a video or an animation (its first frame), and
by a few antialiasing pixels in about one picture in seven (53 of 363), so a byte comparison of the pictures proves
nothing: run the baseline twice to know the noise, and look at the moved pages with `diffreport.mjs`.

**Every comparison of pictures is looked at superposed; a percentage alone is no proof.** `--overlay <folder> [n]` takes
FrogLight's shots of the n worst pages and of the moved ones again, keeps them in the folder and superposes each on
Edge's and on the C# host's: `overlay.mjs <a> <b> [out.html]` writes a page for a person (A, B, blink, onion skin, swipe,
amplified difference, a magenta mask, zoom, the pixel under the pointer); `diffreport.mjs <a> <b> [outdir]` prints for an
agent the regions that differ, the largest first (box, pixels, mean colours, a hint: shifted, only on one side, a flat
colour), and writes `mask.png` and `region-<n>.png` to open. Say in the journal what differs and where (element, edge,
offset in px), with the overlays' folder. The same tools are the `image-diff` skill.

`walkdiff.mjs` finds where the compiler's elements and Edge's walk part when the bench says « documents differ ».
`edgeref.mjs`, `edgeboxes.mjs` and `walkdiff.mjs` drive Edge through `edge.mjs` (its path, the pages served as the
bench serves them, the DevTools protocol).
`runs/<date>.json` names the commits measured and the causes found by looking at the pictures; keep one per run.

## Every suite in one command

[`all.mjs`](all.mjs) runs the three suites that cover HTML and CSS against Edge, one after the other, each in `workers`
resident FrogLights or bench workers, and writes one report: `<runs>/<stamp>-<label>/report.md` and `summary.json`.

- **bench**: `fast.mjs` on every suite of the config (the corpus, `lily-tests`, `tests/fidelity`), pixels within 8.
  A suite with `"takeEdge": true` gets Edge's pictures first for its pages that have none or an older one
  (`edgeref.mjs`).
- **boxes**: `lilyframe-wpt run --list`, every box of the WPT pages within 0.5 px of Edge's walk (cached). The list of
  pages is made once per WPT commit (`runs/wpt-pages-<commit>.tsv`).
- **reftests**: `native/lilyframe-wpt/reftest.mjs`, each WPT reftest and its reference drawn in the same FrogLight
  (`froglight --batch`, the reference column `site:<folder>|<page>`), judged on the pixels with the test's fuzzy
  tolerance; the first failures of each domain get a mask.

The report gives each suite's result against the run before (pages won and lost, bench pages moved), the WPT pass rates
by domain and the bench's worst pages. On 2026-12-12, 8 processes on a loaded machine: 6 minutes in all (bench 64 s,
boxes 84 s, reftests 199 s), against 13 the first time (the WPT checkout walked for its list, reftests in static queues).

```powershell
# all.json: { "froglight": "<froglight.exe>", "engine": "<Engine.dll>", "wptBench": "<lilyframe-wpt.exe>", "workers": 8,
#   "runs": "<folder>", "wpt": "<conformance-data>\\wpt", "wptEdgeCache": "<conformance-data>\\wpt-edge-cache",
#   "reftestFrames": 3, "suites": [ { "name": "corpus", "sites": "...", "edge": "...", "cs": "..." },
#                                   { "name": "cases", "sites": "<repo>\\tests\\fidelity", "edge": "<folder>", "takeEdge": true } ] }
node scripts/fidelity/all.mjs all.json --label after
node scripts/fidelity/all.mjs all.json --only bench,reftests --label quick
```

## One page while it changes: the hot-reload loop

[`watch.mjs`](watch.mjs) keeps a headless Edge and FrogLight's hot reload (`froglight --site <dir> --watch
--watch-capture`) open on one site folder: each time a file of it is saved, FrogLight reloads and captures, Edge shoots
the page again, and a `FIDELITY {json}` line gives the pixels within 8, the figure before, both times and the regions
that differ, with a mask to open (`diffreport.mjs`). `--once` compares once and stops.

```powershell
node scripts/fidelity/watch.mjs tests/fidelity/vertical-text --froglight <froglight.exe> --engine <Engine.dll> --out out
```

### Proving a page's loss on the shadows alone

When drawing box-shadow lowers a page's score, the audit asks for two proofs per page: with the shadows off
(`LILYFRAME_NO_BOX_SHADOW=1`) FrogLight's score is back at its starting one, and a box that carries a shadow is laid out
elsewhere than in Edge (the shadow, right, falls where Edge shows the background).

```powershell
node fast.mjs config.json --out on.json --boxes fl-boxes.json          # the boxes of FrogLight's nodes with a shadow
$env:LILYFRAME_NO_BOX_SHADOW = "1"; node fast.mjs config.json --only <pages> --out off.json; Remove-Item Env:LILYFRAME_NO_BOX_SHADOW
node edgeboxes.mjs <scratch> <conformance-data>\sites edge-boxes.json <pages>   # Edge's, by getBoundingClientRect
node shadowproof.mjs start.json on.json off.json fl-boxes.json edge-boxes.json <pages>
```
