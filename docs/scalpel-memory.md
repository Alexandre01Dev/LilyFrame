# Scalpel's memory on FrogLight

Scalpel v3 is scalpel's window (`native/unbound-electron/tools/scalpel-window`, `--v3`): a plain page whose logic is a
Froglet script (`v3/scalpel.flet`), drawn by FrogLight, its model in a Node launcher (`tools/scalpel-ui.cjs`). This page
says how its memory is measured, what each piece weighs, what was fixed, what is capped, and what is left. The user's
target is **50 MB of private bytes for the window, its peak included, in use**; Direct3D 11 alone takes 20 to 30 MB of
it.

## How it is measured

- **Private bytes** (Windows' `PagefileUsage`, Task Manager's "Commit size") of the window's process, `froglight.exe
  --site ...scalpel-window`, and their **peak** (`PeakPagefileUsage`). The working set is not used: FrogLight's trim
  at rest empties it, so it says nothing of what the process holds.
- FrogLight prints both when it exits under `--exit-after`: `exit: working set .., private ..` and
  `exit: peak private .., peak working set ..`.
- `FROG_MEMORY_MAP=1` (`froglight/src/memmap.rs`) gives the private bytes by owner at exit (the process heap with its
  busy and free bytes, thread stacks, write-combined allocations of the GPU driver, other VirtualAlloc regions, images'
  writable pages), and at the times in `FROG_MEMORY_MAP_AT`.
- `FROG_HEAP_PROFILE=1` (`froglight/src/heapprof.rs`) gives the live Rust allocations by call site (one sample per 64
  KB allocated). The binary's `.pdb` must sit beside it, or every site reads `BaseThreadInitThunk`.
- The bench (outside the repository, `C:\lf-build\perf-froglight\bench`): `run-drag.ps1` starts scalpel as the user
  does (`node tools/scalpel.cjs --window --v3`, `-AsUser`), puts the window at 1430x1270, posts keys with their scan
  codes (`-PressKeys`), drags (`-Drags`), resizes (`-Resizes`), and reads the processes' private bytes and CPU time
  every few seconds; `blank-run.ps1` opens a blank page the same size.
- The user's scenario: two panes, scalpel's own tree and Discord's, sampled every 5 s; F12 open and its edge dragged;
  the window resized; Memory and Tables shown.

## What each piece weighs

A blank page at 1430x1270, hidden window, at rest:

| | private bytes |
|---|---|
| Direct3D 11 (FrogEngine's device and swap chain) | 33.5 MB: 13.3 MB write-combined, 8 MB heap, about 12 MB of the driver |
| CPU renderer (`FROGLIGHT_RENDERER=cpu`: GDI, no device) | 11.1 MB |

So the device costs about **22 MB before any page**, then write-combined memory that grows with the surfaces (36 MB in
9 allocations with scalpel's two pages and the inspector).

Scalpel's window, Direct3D 11, two panes and F12 open, after 4 minutes (fixed loop, below): **125 MB**.

- The process heap (Rust, CRT): 77 MB, of which 65 MB are busy and 34 MB are in blocks of 256 KB or more. Its 16 MB
  segments hold no free space (0.00 MB free): they are live data plus fragmentation, not freed blocks kept.
- The driver's write-combined memory: 36 MB.
- Images' writable pages: 4.4 MB; stacks and other regions: 3 MB.

Scalpel's window, CPU renderer, two panes (scalpel's tree and Discord's), at rest: about **60 MB**. Of its 43 MB of
live Rust allocations:

| piece | MB | what it is |
|---|---|---|
| `lilyframe_host` | 14.7 | the page, its DOM as Froglet sees it, the view |
| `lilyframe_ui` | 8.9 | layout: the retained tree, flex pools, styles |
| `lilyframe_compiler` | 8.5 | the HTML/CSS compilation kept to recompile what scripts change (cascade, nodes) |
| `froglight::cpu::run` | 6.6 | the frame's pixels: 1414x1231, 4 bytes each |
| `ImageStore::image_as` | 4.7 | CSS gradients rasterised at their size (the focused pane's ring, a 135° gradient behind the whole pane; the bar's glow), held in memory by the CPU renderer where Direct3D puts them on the GPU |
| Froglet DOM calls | 3.6 | nodes and attributes the script made |

Outside the window: the Node launcher (the model, the samples) 46 to 62 MB, and scalpel's process reader
(`froglight --scalpel-proc`) 13.5 MB at its peak.

## The inspector's frame loop (fixed)

With F12 open, FrogLight drew 640 frames a second and took 125 % of a core, for good: the user saw 720 MB of private
bytes after half an hour of resizing. `Inspector::frame` lays the inspector's page out at every frame
(`ViewPages::layout`), and `layout` asked for three frames "to settle" each time, so the loop never went quiet. It now
asks only when the placements change (`lilyframe-host/src/view_pages.rs`, test
`a_page_laid_out_again_at_the_same_place_settles`). `FROGLIGHT_TRACE_INSPECTOR=1` prints which term keeps the
inspector awake.

| 4 minutes of the user's scenario, Direct3D 11 | before | after |
|---|---|---|
| frames | 94,247 | 8,304 |
| CPU at rest | 99 % | 6 % |
| private bytes at the end | 140 MB | 125 MB |
| live Rust | 59.5 MB | 51.1 MB |

F12 alone for 10 s: 9.3 s of CPU before, 0.4 s after. The 4 to 6 % left with F12 open are the inspector's overlay and
settle terms and the page's timers.

## What is capped

- **The history.** Each pane keeps the points of its last 60 samples (two minutes at 2 s), in the Node launcher, not
  in the window. Everything goes through `tools/scalpel-history.cjs`: `empty()`, `added(history, point)` (a new
  value, the oldest point dropped past the capacity), `points(history)` (oldest first) and `size(history)`. A paged
  list (frogpkg `paged-list`: the recent points in memory, the older ones in an append-only log on disk) can take its
  place without touching the rest of scalpel. Its test runs ten hours of samples and never holds more than 60.
- **Logs**: 5,000 lines (`LOG_LINES`).
- **A resize** in the CPU renderer frees the old frame before making the new one: it holds one frame, not two.
- The engine's stores lent to FrogLight's memory budget (glyphs, images, shadows, layer targets, the script heap) are
  given back between frames past the budget (`froglight/src/memory_budget.rs`).

## The budget test

`native/unbound-electron/test/scalpel-budget.test.cjs` opens scalpel v3 with two panes sampled every second and Tables
shown, for a minute. It reads the window's peak private bytes every two seconds, and fails above 50 MB
(`SCALPEL_BUDGET_MB`). It needs Windows, a FrogLight build (`SCALPEL_BUDGET_FROGLIGHT=<froglight.exe>`, with
`FROG_ENGINE` and `FROG_JSBRIDGE`), and the page's Froglet library built (`frog build --lib v3/scalpel.flet --shared -o
.lily/froglet` in `tools/scalpel-window`). Without them it is skipped. `FROGLIGHT_RENDERER` is passed on to the
window.

It fails today (2026-12-03, 8ac8ca85 and the CPU renderer's keys): the window peaks at **108.5 MB** on Direct3D 11
and **83.2 MB** on the CPU renderer; scalpel's process reader, said beside it and not counted, at 13.5 MB. See "What
is left".

## The CPU renderer for scalpel

`FROGLIGHT_RENDERER=cpu` (`froglight/src/cpu.rs`) draws the window without a device. It takes scalpel's window
from about 80 MB to 42 MB with one pane, and to about 60 MB with two. It now hears the keyboard: Windows' virtual keys
are named as GLFW names them, so the page's shortcuts (n, the arrows, Enter) work. Its limits:

- it has no inspector: F12 says so once and does nothing;
- the title bar is the system's, not the page's;
- each frame is rasterised whole on one thread: 113 ms at 1414x1231, so dragging a divider shows about 9 frames a
  second;
- blurs, masks and blend modes are folded, and dashed borders are drawn solid.

Whether scalpel should use it by default is an open question for the user (Q21 in `lf-wt\QUESTIONS-OUVERTES.md`).

## What is left, by weight

1. **The device**: 22 MB fixed, plus write-combined memory that grows with surfaces. The CPU renderer removes it, once
   it has the page's title bar and the inspector.
2. **The compilation kept in memory**: 8.5 MB. The HTML/CSS compiler stays to recompile what the script changes.
   Scalpel v4, without HTML/CSS, has no compilation.
3. **Layout and the page**: 23.6 MB for two panes. They grow with the panes' rows.
4. **Gradients as textures in the CPU renderer**: 4.7 MB. Drawing linear gradients analytically, as rectangles are,
   would remove them.
5. **The frame's pixels**: 7 MB at 1430x1270. That is the floor of a CPU-drawn window that size.
6. **Peaks**: up to 87 MB with two panes on the CPU renderer while a divider is dragged (both panes laid out again at
   each step; not attributed yet), 55 MB with one pane while the window is resized.
