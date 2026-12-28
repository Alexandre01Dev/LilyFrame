# LilyFrame inside a web page: a trial

The page engine compiled to WebAssembly lays out and paints a page of HTML and CSS in memory; the page around it shows that
picture as a WebGL 2 texture. The browser gives WebAssembly, WebGL and the input. The trial's page is the example game (Five
Lamps) with its interface drawn by LilyFrame: the style and the pictures of `site/home/sections/game/pc/frogs/hud/`, its logic
written in Froglet (`web/hud/hud.flet`). Nothing of the site uses this folder.

Figures: 2026-12-27 and 28, Apple M1 Pro, Chromium 158, on a machine busy with other work.

## Run it

```bash
bash native/lilyframe-wasm/build.sh small
```

```bash
node native/lilyframe-wasm/web/serve.mjs native/lilyframe-wasm/target/lilyframe_wasm.small.wasm site
```

Then <http://127.0.0.1:8437/web/?stats> (`&lang=fr`, `&still` the game stopped, `&calm` no CSS animation, `&whole` one picture for all, as before the pieces). It needs the game's files
(branch `design-composants-3665cc` until it is merged).

A press on the game takes the mouse, which then looks around, and Escape gives it back, as on the site.

After a change of `web/hud/hud.flet`, `hud.js` is built again (`FROG` names the frog; one with `--direct-js` writes 29 KB):

```bash
node native/lilyframe-wasm/web/hud/build.mjs
```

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
- **`web/`**: `lilyframe.js` loads the engine and sends the changed rectangles to the texture; `game.js` is the test page.
- **`web/hud/`**: the HUD's page. `hud.html` is the site's with the pieces its logic copies as `<template>`s; `hud.flet` is the logic,
  an ordinary Froglet page script (`std.dom`), and `hud.js` what `frog build --target web` makes of it, given its page by `build.mjs`.
  The game tells it what changed (`hear(channel, json)`) and hears back `answer`, `again` and `leave`.
- **`web/dom.js`**: the page as that logic sees it, a copy in JavaScript whose changes go to the engine as records.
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
- **Input**: the answers, the keys F and G, the way back, playing again, a blow, the lamps called on the map, the messages that push
  each other and leave: all heard. A press at 126 places of the screen: the four on the bag are the bag's, the 122 others turn the
  view. (A browser without a window does not give the mouse away: that was tried with a stand-in.)
- **In Froglet or in JavaScript** (`hud.js` and `alone.js` of the site): the same picture to the last pixel, in 13 states, at 1280 and
  500 pixels wide.
- **Against the engine without WebAssembly** (1280 x 800, animations stopped, the same glyph drawer): the same boxes and
  colours, the same nine elements under nine points. Letters differ at their edges, by a few levels; on macOS CoreText draws them
  otherwise, and joins "fl", which nothing does here.
- **Not seen**: Safari, Firefox, a telephone; a sound, a field, a scrolled page. `hud.flet` also builds with `frog build --lib`, for
  LilyFrame's own window; it was not run there.

- **In pieces or in one picture**: the same to the eye. At rest, tilted, cold, in water, with a message: 0.04 to 0.16 of 255 apart on average
  at one pixel a point, under 0.05 % of the values by more than 40.

The `small` build (opt-level z): 7.89 MB, 2.80 with gzip -9, **2.07 with brotli 11**. Once loaded it starts in 0.3 s (compiled, page
opened, first two pictures) and takes 11 to 20 MB of memory.

| A picture of the HUD, 1280 x 663, layout and paint | One picture for all | In pieces, logic in JavaScript | In pieces, logic in Froglet |
|---|---|---|---|
| Standing | 5.1 ms | 5.2 ms | 5.2 ms |
| Walking (the whole HUD sways) | 25.8 ms, 34 pictures/s | 15.8 ms, 56 pictures/s | **9.3 ms, 59 pictures/s** |
| Standing, two pixels a point | 7.6 ms | 7.7 ms | 7.7 ms |
| Walking, two pixels a point | 39.4 ms, 23 pictures/s | 20.1 ms, 44 pictures/s | **14 ms, 58 pictures/s** |

Medians, on an M1 Pro, in Brave without a window. The last two columns were measured in turn, twice, under the same load (6); the first
the day before, under a load of 45 to 95. What the last one gains is not the language: `hud.flet` writes what moves on the piece that
moves (the `transform` of the two planes, of the ground), where `hud.js` writes variables of the page's root, for which the engine works
out the whole page's style again. At two pixels a point the game draws no more than 1.6 million pixels, and the HUD is painted as finely
as that. `release` (opt-level 3) weighed 2.83 MB and was a third faster before the pieces; it was not built again. For comparison, the whole game and its HUD as the browser
draws it today weigh 86 KB (brotli, without its fonts and its photograph).

## What holds it back

1. **Its weight.** Nearly half of the code is the HTML and CSS compiler, a fifth the host, a fifth the core.
2. **What does move is painted**: the waves of the health and of the task, the map: 4 to 6 ms.
3. **One `hypot` a pixel** in `lilyframe-embed/src/paint/raster.rs` (`seen_at`): WebAssembly has no fused multiply-add and the
   library's imitates one. A square root in its place made that paint 38 -> 11 ms, for the same picture. It is in `engine.patch`,
   not in the engine.
4. **`backdrop-filter`** is taken off the HUD in the test page: what is behind it is the game's, which the engine does not see.

## The scripts: what is done, what is left

| | Added to the page (brotli) | State |
|---|---|---|
| **A page's own JavaScript**, run by the browser over `dom.js` | 7.4 KB (and 3.3 for the loader, as below) | The first form of this trial, `7352b8bc` |
| **QuickJS in the WebAssembly**, with `lilyframe-jsbridge` | 223 KB for QuickJS alone (measured, `emcc -Oz`), 416 KB for the bridge's JavaScript, its Rust not measured | Not built: any page's script, about a third more weight |
| **The logic in Froglet**, over `dom.js` | 13.4 KB: 10.4 for `hud.js`, 3 for `dom.js` | This one |
| **The logic in Froglet, over the engine's own page DOM** (`froglet::dom`) | less: no `dom.js` | Left to do. The engine reaches a page's logic by a table of functions (`Library`, `dom_attach`, `dom_dispatch`): `src/` gives it one that calls out to `hud.js`, and a small adapter answers `document` and `Element` by `DomCall`s. No change of the engine but a door in `engine.patch`. It needs a Rust build |

Also left for that build: the engine knows the cursor of every element (`View::cursor`), and `game.js` guesses it from the button under the
mouse until `abi.rs` tells it; `lf_read` and `parse`, which read HTML for the old script, have no caller any more.
