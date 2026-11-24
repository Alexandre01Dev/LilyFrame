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
`LilyFrameDesktop`, with [`hidden-capture.patch`](hidden-capture.patch) applied for hidden captures, built against this
repository's `lilyframe_ui.dll`), and FrogLight's `froglight.exe`.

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

`walkdiff.mjs` finds where the compiler's elements and Edge's walk part when the bench says « documents differ ».
`runs/<date>.json` names the commits measured and the causes found by looking at the pictures; keep one per run.
