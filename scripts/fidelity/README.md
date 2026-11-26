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

`<scratch>` holds the builds: `bin-u\conformance` and `bin-u\desktop` (FrogEngine-Csharp `LilyFrameConformance` and
`LilyFrameDesktop`, whose `--hidden` keeps a capture's window hidden (in `master` since 2026-11-26; `fast.mjs --cs`
stops with an error when a picture is not written), built against this repository's `lilyframe_ui.dll`), and
FrogLight's `froglight.exe`.

```powershell
# 1. The C# site bench: boxes, the C# host's captures at each section (report/<run>/site-<page>/).
$env:BENCH_OUT = "fidelity"; $env:BENCH_BIN = "bin-u"
node benchall.mjs <scratch> <conformance-data>
# 2. Edge's GPU references (screenshots, text lines, group opacity) and FrogLight's captures, page batch by batch as step 1
#    finishes them (or edgeref.mjs and flcapture.mjs on their own, given pages).
$env:FL_EXE = "<froglight.exe>"; $env:FL_BIN = "<scratch>\bin-u\desktop"
node follow.mjs <scratch> <conformance-data> fidelity <page count>
# 3. The pages with group opacity again under grayscale text (the engine fades such layers twice under Edge text).
$env:FL_TEXT = "grayscale"; $env:FL_HOST = "cs"; $env:FL_TAG = "csgray"; node flcapture.mjs <scratch> <conformance-data> fidelity <pages>
$env:FL_HOST = "fl"; $env:FL_TAG = "flgray"; node flcapture.mjs <scratch> <conformance-data> fidelity <pages>
# 4. Aggregate, compare, generate.
node analyze.mjs <conformance-data>                 # report/fidelity/bench-data.json (BENCH_OUT=fidelity)
node compare.mjs <conformance-data> fidelity         # report/fidelity/fidelity-data.json
node generate.mjs <conformance-data> fidelity ..\..\docs\fidelity.md runs\2026-11-24.json
```

## The fast mode: FrogLight against Edge and the C# host in about 35 seconds

Once Edge's references (`edgegpu-<i>.png`, `edgegpu.json`) and the C# host's captures (`native-<i>.png`) exist, a change
to FrogLight's painting is measured on every page with [`fast.mjs`](fast.mjs) (plan §2.3b, H4.2): 211 pages (the corpus
and `lily-tests`), 399 shots, in 33-35 s on this machine (16 cores, Radeon RX 7800 XT), where the slow way took an hour.

- Bundles (`LilyFrameDesktop --bundle`, 2-10 s each) are kept in a cache, written again only where the page's files or the
  C# writer changed (then on every core at once: 150 s for all of them).
- `froglight --batch <plan>` captures a list of shots in one process (the engine, the hidden window and the faces made
  once; each page opened afresh from its bundle and drawn until it has settled as `--capture` waits), and compares each
  picture with Edge's and the C# host's on the spot (pixels within 8 on every channel), printing a line a shot. Its
  pictures are those of `--capture`, pixel for pixel (`--keep` writes them as `flfast-<i>.bmp` to check).
- `workers` FrogLights at once, the shots shared out by what each took the last time (`times.json` in the cache).
- `--cs` takes the C# host's pictures again (another C# build or core: 16 hidden LilyFrameDesktops at once, about 9 min)
  as `native-<i>.bmp` in each suite's `cs` folder.
- A video's first picture is waited for up to `LILYFRAME_VIDEO_WAIT` = 20 s (5 s otherwise): sixteen decoders at once
  start slowly.

```powershell
# config.json: { "desktop": "<LilyFrameDesktop folder>", "froglight": "<froglight.exe>", "cache": "<folder>", "workers": 16,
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
difference: `desktop` must be the folder the current compilers are built in (`lf-wt\lilyframe-run`; with an old one the
bundles in `cache` are old too: Foundation's grid cells stacked, 55 % instead of 89 %, until the cache was written
again); two runs of one build differ by up to 0.05 point on pages with a video or an animation (its first frame), and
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
`runs/<date>.json` names the commits measured and the causes found by looking at the pictures; keep one per run.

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
