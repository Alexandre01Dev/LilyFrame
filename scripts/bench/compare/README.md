# LilyFrame bench

One page, several engines, the same measures for each. macOS only for now.

```bash
node bench.mjs --list          # the engines found, the ones missing and how to get them
node bench.mjs                 # everything, on the engines that are here
node bench.mjs --open v8       # just open the window, to try it by hand
node bench.mjs --engines v8,electron --only memory,disk --runs 5 --json results.json
node bench.mjs --read results.json
```

Node 20 or later, no npm package. It downloads nothing: an engine that is missing is named, with the way to get it.
The engines are LilyFrame (a page in pure Froglet, or in JavaScript on V8 or QuickJS), Electron, Tauri and CEF. The page is a
small chat; `--page lantern` is a whole team application (rooms, 2,000 messages, search, pictures, a live chart).

## What is measured

| | How |
| --- | --- |
| **Memory** | 10 s after the first image, every process of the application, as macOS charges it (`footprint`), graphics apart. Three samples a run. The page is untouched. On Apple silicon the graphics share the machine's memory: this is not VRAM |
| **Size** | The files that have to be shipped, the page and Homebrew's libraries included. Programs are counted as they are: strip yours first |
| **Opening** | From the program's start to its window in the system's list (seen from outside, the same for every engine), and to the page's second image. The first start is not kept |
| **Response** | 30 clicks and 30 letters a run, each until the image that shows it; then 200 messages in 2 s, and how long a letter waits meanwhile |
| **Spikes** | Every image's duration, never an average: the first gesture of each sort and the next ones, 30 s of scrolling (Lantern), messages while typing, theme and width changes, and nothing at all for the tool's own noise. `--long` adds ten minutes of light use, with the memory each minute |

The engines take turns, and the order changes each run. The tool waits while the machine's load is above 8. It gives the
median, the 95th percentile (from 20 values up) and the least and greatest. A failed run is written in the notes.

## What it does not say

- Lantern's twelve pictures and a few of its words changed on 1 January 2027: a pond in place of boats. The pictures keep their
  size, 1600 by 1067, and their weight within 3 %. Figures published before were taken with the first ones.
- **Response and spikes are read inside the page**, by a script added in the same way for every engine. They leave out the
  way of a real key from the keyboard to the page, and of a finished image to the screen. The gesture is made by script. So a
  page in **pure Froglet has none**: it runs no JavaScript.
- `--outside` times real clicks and letters by watching the window, in every engine. It needs two macOS permissions for
  your terminal: **Screen & System Audio Recording** and **Accessibility**. The tool says so and never asks for them.
  This part has not been run yet.
- "Theme and page width" changes the width of the page, not of the window: no way to resize a window is common to all without
  a permission.
- "Missed" images are counted against the screen's fastest rate. A MacBook Pro's screen varies it, and an engine may choose to
  draw at 60: its median says so.
- A window that another one covers may stop drawing: leave the machine alone while it runs.
- WebKit's processes are not children of a Tauri application. Two small C programs (`probe/launch.c`, `probe/responsible.c`,
  built with clang the first time) find them through functions Apple does not document. Without them no figure is given for
  Tauri's memory: it would be false in its favour.
- The CEF host is written for CEF 127 (Chromium 127, 2024) and refuses another version.

## What it leaves behind

Nothing runs after it, even after Ctrl+C or an error: it stops the processes it started, by number, and removes its temporary
folder. Only `kill -9` on the tool itself can prevent that. The results hold no name of yours, no path and not the
machine's name.

## Windows and Linux

Not written yet. They need: the memory read by another way (private bytes and the GPU counters on Windows, `smaps` and the DRM
counters on Linux), another list of windows for the opening, FrogLight's file names, and hosts for Tauri (WebView2, WebKitGTK) and
CEF. The page's stopwatch, the options, the statistics and the report are the same.

Tests: `node --test test/bench.test.mjs`.
