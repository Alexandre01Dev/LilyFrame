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

Then <http://127.0.0.1:8437/web/?stats> (`&lang=fr`, `&still` the game stopped, `&calm` no CSS animation, `&whole` one picture for all, as before the pieces). It needs the game's files
(branch `design-composants-3665cc` until it is merged).

## How it is made

- **Target**: `wasm32-unknown-unknown`, no emscripten. `lilyframe-ui`, `-compiler`, `-html`, `-css-color`, `-truetype`, `-svg` and
  `-host` whole (without its C ABI, `frog-memory`, WebGL and the inspector), and of `lilyframe-embed` its painter, its glyphs
  and its pictures.
- **What the engine asks of the system** is answered by `web-std/`, which takes `std`'s name in each crate: files in memory, the
  page's clock, threads whose work is done at once.
- **The engine is not changed here**: `build.sh` copies it to `target/engine` and applies `engine.patch` there. What the patch
  does: `std` replaced, exported C names left out, `Path::exists` and `is_file` asked of `std::fs`, no `dlopen`, one `hypot` a
  pixel replaced by a square root (below), and each clip of a draw list kept as it was pushed (`DrawList::clip_spaces`).
- **`src/`**: a page opened, given input, laid out, drawn (`page.rs`); its picture in pieces (`pieces.rs`); the exports (`abi.rs`); scripts run by somebody else
  (`world.rs`, the host's `JsWorld`).
- **`web/`**: `lilyframe.js` loads the engine and sends the changed rectangles to the texture; `dom.js` is the HUD's DOM, kept in
  JavaScript, whose changes go to the engine as records; `game.js` is the test page.
- **The pieces**: what the page draws on one plane seen in depth is painted flat, in a texture of its own, and WebGL lays it down
  through its plane; a large layer that fades is faded by WebGL too. When only the plane or the opacity moves, nothing is painted
  again. A flat piece is painted twice as fine as a screen of one pixel a point, or its letters blur; a busy or a large one is not. What
  cannot be told apart (a layer over two planes, a backdrop, a blend) is painted as it is seen, as before.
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

- **In pieces or in one picture**: the same to the eye. At rest, tilted, cold, in water, with a message: 0.04 to 0.16 of 255 apart on average
  at one pixel a point, under 0.05 % of the values by more than 40.

The `small` build (opt-level z): 7.89 MB, 2.80 with gzip -9, **2.07 with brotli 11**. Once loaded it starts in 0.3 s (compiled, page
opened, first two pictures) and takes 11 to 20 MB of memory.

| A picture of the HUD, 1280 x 663, layout and paint | One picture for all | In pieces | In pieces, planes turned directly |
|---|---|---|---|
| Standing | 5.1 ms | 5.5 ms | 5.5 ms |
| Walking (the whole HUD sways) | 25.8 ms, 34 pictures/s | **17 ms, 51 pictures/s** | 10.9 ms, 60 pictures/s |
| Standing, two pixels a point | 7.6 ms | 7.1 ms | 7.1 ms |
| Walking, two pixels a point | 39.4 ms, 23 pictures/s | **21 ms, 42 pictures/s** | 14.8 ms, 56 pictures/s |

Medians, on an M1 Pro busy with other builds (load 45 to 95), in Brave without a window. At two pixels a point the game draws no more
than 1.6 million pixels, and the HUD is now painted as finely as that and no more: it took 65 ms walking before. `release` (opt-level 3)
weighed 2.83 MB and was a third faster before the pieces; it was not built again. For comparison, the whole game and its HUD as the browser
draws it today weigh 86 KB (brotli, without its fonts and its photograph).

## What holds it back

1. **The style worked out again at each picture while one walks**: 6 ms of the 11 of layout. `hud.js` writes how far the head turned in
   variables of the root, and the engine then compiles the whole page again. The last column is the same HUD whose script turns its two
   planes itself (`transform` of `.middle` and `.near`): tried from outside, not in the HUD's files.
2. **Its weight.** Nearly half of the code is the HTML and CSS compiler, a fifth the host, a fifth the core.
3. **What does move is painted**: the waves of the health and of the task, the map: 4 to 6 ms.
4. **One `hypot` a pixel** in `lilyframe-embed/src/paint/raster.rs` (`seen_at`): WebAssembly has no fused multiply-add and the
   library's imitates one. A square root in its place made that paint 38 -> 11 ms, for the same picture. It is in `engine.patch`,
   not in the engine.
5. **`backdrop-filter`** is taken off the HUD in the test page: what is behind it is the game's, which the engine does not see.

## The scripts: what is proposed

The HUD's script asks for `querySelector`, `innerHTML`, `classList`, `style.setProperty`, `dataset`, elements made, put and
removed, clicks, timers and one `matchMedia`. Who runs it, and who keeps its DOM:

| | Added to the page (brotli) | State |
|---|---|---|
| **A. The browser runs it**, its DOM in `web/dom.js` | 6 KB with the loader | What this trial does. `dom.js` knows only what the HUD uses |
| **B. QuickJS in the WebAssembly**, with `lilyframe-jsbridge` | 223 KB for QuickJS alone (measured, `emcc -Oz`), 416 KB for the bridge's JavaScript, its Rust not measured | Not built: any page's script, no JavaScript of the browser's, about a third more weight |
| **C. Its logic in Froglet**, `frog build --target web` | A few KB (the counter's: 1.2 KB gzipped) | Not built: `logic.js` answered by the engine's own page DOM (`froglet::dom`, already in the `.wasm`), through an adapter to write |

Proposed: **C**, turning the planes directly, and A until then. The HUD would be HTML, CSS and Froglet, with no DOM outside LilyFrame and next to no weight.
