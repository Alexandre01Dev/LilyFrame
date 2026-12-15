# HTML and CSS control comparison

Open index.html in Chromium and in a scripted FrogLight window. Both engines use
the same static files. Click the category buttons, type and tab through the controls.
No network service or application account is needed. The page has 120 examples
across ten groups, including the 22 input types in the LilyFrame bridge. A hidden
input is exercised by a form, so it has no separate visual representation.

## Repeat the measurements on Windows

Use Node with playwright-core available on NODE_PATH, a Chromium installation
with its locale resources, and matching local builds of the engine, JS bridge and
FrogLight. From the repository root, adjust the build paths if using CARGO_TARGET_DIR.

```powershell
$env:FROG_ENGINE = Join-Path $HOME '.frog\bin\Engine.dll'
$env:FROG_JSBRIDGE = (Resolve-Path native/lilyframe-jsbridge/target/release/lilyframe_jsbridge.dll).Path
$env:FROGLIGHT = (Resolve-Path native/froglight/target/release/froglight.exe).Path
$env:CHROMIUM = (Get-ChildItem "$env:LOCALAPPDATA\ms-playwright\chromium-*\chrome-win64\chrome.exe" | Select-Object -First 1).FullName
$env:CONTROL_LOCALE = 'fr-BE'
& $env:FROGLIGHT --site tests/fidelity/controls --page index.html --size 1200x840 --color-scheme light
node tests/fidelity/controls/compare.cjs "$env:TEMP\lf-controls-current"
node tests/fidelity/controls/baselines.cjs "$env:TEMP\lf-captions" --exact
node tests/fidelity/controls/groups.cjs "$env:TEMP\lf-groups" --check
node tests/fidelity/controls/details.cjs "$env:TEMP\lf-controls-current" --check
node tests/fidelity/controls/variants.cjs "$env:TEMP\lf-control-variants"
Start-Process "$env:TEMP\lf-controls-current\report.html"
```

An optional second directory argument supplies a previous run with the same
case labels, geometry, browser, locale and threshold. Use distinct directories.
The report embeds all PNGs. The Node runner also writes raw BMP captures,
separate PNGs, a JSON file with per-case metrics and the FrogLight logs.

## Scope

Chromium and FrogLight receive the same pointer coordinates, Escape and colour
scheme. The script captures each group, then additional states for focus,
checkboxes, details and popovers. It checks the active tab and viewport, then
compares fixed rectangles around the examples. The runner stops on capture
failures, unexpected page dimensions or missing groups. The toggle check also returns a failing
exit status when a disabled checkbox changes, or an active checkbox or switch
fails to repaint after a click. It still writes the two reports of state changes
and the visual report. Differences remain visible for inspection. This is a diagnostic suite with no
acceptance threshold on the number of differing pixels.

The deliberately missing image source tests alternative text. Paint includes
asymmetric borders to exercise per-edge drawing. A changed pixel has at least one absolute RGB channel difference of 24 or more
out of 255. The summary describes the area affected, including whitespace.
Small symbols can be wrong even at a very low percentage. Compare the crops and
the full pages. Text rasterisation and native translations can differ by platform.
The focus capture can include a blinking caret. The popover covers the middle of
the page, so both that area and its trigger are measured. Inspect functionality
separately, especially native pickers, media playback, accessibility APIs,
other viewport sizes and keyboard-only use. This page samples HTML and CSS.
It cannot establish conformance to the entire platform.

## Caption alignment

The second command checks the text inside 216 fields at 1536 × 900. Each row
combines a font family, font size and field height. The columns vary the line
height for a text input, a native select and a select with appearance removed.
The test measures the four edges of the text in each image. The border and
arrow are outside that measurement. Compare chromium.png and froglight.png
alongside bounds.json. Exact mode fails for any differing edge. Omit
`--exact` for a diagnostic run on a system with different font metrics.

The audio example has no source. For local playback on Windows, run
`cargo test --manifest-path native/froglight/Cargo.toml --bin froglight local_pcm_audio`.
It generates a silent PCM WAV in the build output and checks the player
without requiring a network connection. A focused player accepts Space for
play or pause, M to mute, left and right to seek and up and down for volume.

## Fieldsets and CSS columns

The third command generates a standalone index.html and captures it at 1000 × 882.
It checks seven examples at widths of 232, 300 and 372 pixels in both colour
schemes. These include checkbox labels, a wrapped legend, a centred grid
caption and a multicolumn item in a vertical flex container. Each cell has
its own fixed measurement area. Inspect the two PNG files per theme and
groups.json for pixel counts. With `--check`, the command fails if any of the
42 cells differs on at least 1% of its pixels using the same RGB threshold as
the main gallery. Run without the flag to collect results on other platforms.

## Small details on the More page

The fourth command reads the two pairs of More screenshots saved by the
first command. It expects the Windows fonts and 1200 × 840 viewport above.
It writes details.json with the ink bounds and pass flags for each theme.
The test checks the height and position of the radical bar and the result,
the presence of a 16 px missing-image symbol next to the alternative text,
and three separated dots at the end of the second line, with no third line.
The bounds use a 48-level contrast cutoff against the surrounding surface.
The test ignores small horizontal rasterisation differences. It fails on
an unexpected reference or, with `--check`, a mismatch in either theme.

The fifth command renders a second page at 780 × 420 with 12 variants per
theme. It tests lines 82, 90 and 150 px wide, explicit breaks, bold text,
hidden and decorative images, a title fallback and roots at 14, 16 and
18 px. The command checks which cells have any visible content and compares
the four edges of the ink in each. It reports differing bounds to the console
and writes the coordinates to light.json and dark.json. Pass `--exact` to
fail on any difference. These measurements do not check individual strokes.
