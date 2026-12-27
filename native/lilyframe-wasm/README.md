# LilyFrame inside a web page: a trial

The page engine compiled to WebAssembly lays out and paints a page of HTML and CSS in memory; the page around it shows that
picture as a WebGL 2 texture. The browser gives WebAssembly, WebGL and the input. The trial's page is the example game (Five
Lamps) with its interface, `site/home/sections/game/pc/frogs/hud/`, drawn by LilyFrame. Nothing of the site uses this folder.

Figures: 2026-12-27, Apple M1 Pro, Chromium 158, on a machine busy with other builds (load 30 to 75).

## Run it

```bash
bash native/lilyframe-wasm/build.sh small
```

```bash
node native/lilyframe-wasm/web/serve.mjs native/lilyframe-wasm/target/lilyframe_wasm.small.wasm site
```

Then <http://127.0.0.1:8437/web/?stats> (`&lang=fr`, `&still` the game stopped, `&calm` no CSS animation). It needs the game's files
(branch `design-composants-3665cc` until it is merged).

## How it is made

- **Target**: `wasm32-unknown-unknown`, no emscripten. `lilyframe-ui`, `-compiler`, `-html`, `-css-color`, `-truetype`, `-svg` and
  `-host` whole (without its C ABI, `frog-memory`, WebGL and the inspector), and of `lilyframe-embed` its painter, its glyphs
  and its pictures.
- **What the engine asks of the system** is answered by `web-std/`, which takes `std`'s name in each crate: files in memory, the
  page's clock, threads whose work is done at once.
- **The engine is not changed here**: `build.sh` copies it to `target/engine` and applies `engine.patch` there. What the patch
  does: `std` replaced, exported C names left out, `Path::exists` and `is_file` asked of `std::fs`, no `dlopen`, and one `hypot` a
  pixel replaced by a square root (below).
- **`src/`**: a page opened, given input, laid out, drawn (`page.rs`); the exports (`abi.rs`); scripts run by somebody else
  (`world.rs`, the host's `JsWorld`).
- **`web/`**: `lilyframe.js` loads the engine and sends the changed rectangles to the texture; `dom.js` is the HUD's DOM, kept in
  JavaScript, whose changes go to the engine as records; `game.js` is the test page.
- **`examples/native.rs`**: the same page drawn without WebAssembly, to compare.

A font must be given (`font()`): a web page has none to lend.

## What was seen

- **The HUD is drawn by LilyFrame over the game**, in English and in French: perspective panels, map, lamps, messages, bag. The
  page holds one `canvas`; the browser lays out and paints nothing of it.
- **Drawn only when something changes**: with its waves stopped, 0 pictures of the HUD in 241 of the game; after a change of
  health, those of its transition, then none. The waves are a CSS animation: as they are, the HUD is drawn at each picture.
- **Input**: 10 clicks on a message's answers heard out of 10, the key G too, and a press beside the panels goes to the game.
- **Against the engine without WebAssembly** (1280 x 800, animations stopped, the same glyph drawer): the same boxes and
  colours, the same nine elements under nine points. Letters differ at their edges, by a few levels; on macOS CoreText draws them
  otherwise, and joins "fl", which nothing does here.
- **Not seen**: Safari, Firefox, a telephone; a sound, a field, a scrolled page.

| | `small` (opt-level z) | `release` (opt-level 3) |
|---|---|---|
| `.wasm`, raw | 7.86 MB | 11.07 MB |
| gzip -9 | 2.79 MB | 4.03 MB |
| brotli 11 | **2.06 MB** | **2.83 MB** |
| Start, once loaded: compiled, page opened, first two pictures | 270 to 350 ms | 260 to 350 ms |
| A picture of the HUD, standing, 1280 x 663 | 4.4 ms | 3.1 ms |
| The same at two pixels a point | 12 ms | 8 ms |
| Walking (the whole HUD sways), 1280 x 663 | 25 ms, 36 pictures/s | 17 ms, 54 pictures/s |
| The same at two pixels a point | 65 ms, 15 pictures/s | 45 ms, 21 pictures/s |
| Memory | 11 to 31 MB | 11 to 31 MB |

Medians, layout and paint together; sending the picture to the texture takes 0.4 ms at most of the page's time. For comparison,
the whole game and its HUD as the browser draws it today weigh 86 KB (brotli, without its fonts and its photograph).
`wasm-opt -Oz` takes the raw file to 6.6 MB, but its brotli to 2.15 MB: not used.

## What holds it back

1. **Its weight.** Nearly half of the code is the HTML and CSS compiler, a fifth the host, a fifth the core.
2. **The HUD tilted at each picture while one walks.** Its pieces turn with the head, and each is painted again, tilted, on the
   processor. The same pieces flat took 2.5 ms of paint in place of 47 (both before the correction below). Here WebGL could
   tilt pieces painted flat once: to be made, `paint` gives one picture today.
3. **One `hypot` a pixel** in `lilyframe-embed/src/paint/raster.rs` (`seen_at`): WebAssembly has no fused multiply-add and the
   library's imitates one. A square root in its place made that paint 38 -> 11 ms, for the same picture. It is in `engine.patch`,
   not in the engine.
4. **`backdrop-filter`** is taken off the HUD in the test page: what is behind it is the game's, which the engine does not see.

## The scripts: what is proposed

The HUD's script asks for `querySelector`, `innerHTML`, `classList`, `style.setProperty`, `dataset`, elements made, put and
removed, clicks, timers and one `matchMedia`. Who runs it, and who keeps its DOM:

| | Added to the page (brotli) | State |
|---|---|---|
| **A. The browser runs it**, its DOM in `web/dom.js` | 6 KB with the loader | What this trial does. `dom.js` knows only what the HUD uses |
| **B. QuickJS in the WebAssembly**, with `lilyframe-jsbridge` | 223 KB for QuickJS alone (measured, `emcc -Oz`), 416 KB for the bridge's JavaScript, its Rust not measured | Not built: any page's script, no JavaScript of the browser's, about a third more weight |
| **C. Its logic in Froglet**, `frog build --target web` | A few KB (the counter's: 1.2 KB gzipped) | Not built: `logic.js` answered by the engine's own page DOM (`froglet::dom`, already in the `.wasm`), through an adapter to write |

Proposed: **C**, and A until then. The HUD would be HTML, CSS and Froglet, with no DOM outside LilyFrame and next to no weight.
