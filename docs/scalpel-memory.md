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

- the inspector is the Direct3D path's (`inspector::Panel`, drawn through the same draw list): F12, Ctrl+Shift+I and
  Ctrl+Shift+C open it beside the page;
- a page that draws its own title bar gets a frameless window, as the engine's (`engine_window_chrome.cpp`): the
  page's buttons and drag regions answer WM_NCHITTEST, the edges resize, the buttons are captured and run as
  WM_SYSCOMMAND; WM_PRINTCLIENT gives PrintWindow the frame (a frameless window off every monitor has no compositor
  surface to copy);
- it rasterises on one thread. A frame that changed is drawn again only where its quads changed
  (`froglight/src/damage.rs`): each quad is marked by what it paints and the pixels it may touch, and the areas of the
  quads one frame has and the other has not are drawn again as rows of 32 px tiles, and only those are shown again
  (as Chromium's damage tracker does with layers). A rectangle's core is filled a run of pixels at a time. On the
  bench below (scalpel, two panes, F12 pressed, 20 divider drags, 60 window sizes in 110 s), 378 of the 671 frames
  drawn were partial (12 ms on average, 0.1 ms when nothing moved), and a whole frame took 71 ms instead of 113 ms
  (lot 4). The window's CPU time went from 41.3 s (each frame whole, `FROGLIGHT_CPU_FULL=1`) to 33.5 s; at rest,
  from 0.55 s to 0.25 s in 5 s. While a divider is dragged both panes move, so those frames stay whole (about 14 a
  second). `FROGLIGHT_CPU_CHECK=1` draws each frame whole beside the partial one and says any pixel that differs
  (none in 338 frames of that bench); `FROGLIGHT_CPU_STATS=1` prints each frame's rectangles and time;
- blurs, masks and blend modes are folded, and dashed borders are drawn solid.

Scalpel v3's window used it by default on Windows from the user's answer to Q21 (2026-12-03) to their choice of
2026-12-04: Direct3D 11, aiming at 70 MB. It is now asked with `SCALPEL_RENDERER=cpu`: `scalpel-ui.cjs:cpuArgs`
gives FrogLight `--renderer cpu`, for that window alone (the apps scalpel starts keep their renderer), unless
`FROGLIGHT_RENDERER` is set (`FROGLIGHT_RENDERER=d3d11` brings the device back), and only to a FrogLight that takes the
argument. It cost CPU time at first: 15.1 s instead of 5.8 s over the 56 s bench below (two panes, eleven divider
drags). The view animates nearly all the time, and no swap chain paced the CPU renderer's loop: it laid out some 240
frames a second at rest (13,294 of 13,427 for `animating`, 703 drawn). A frame that animates now takes 16 ms at least
(main.rs's `UNCHANGED_FRAME_PACE`), and the same bench, on main 2829c8fd merged (lot 7, 2026-12-04, two runs each):

| | private at 18 s (MB) | peak (MB) | CPU at 52 s | frames drawn a second while dragging |
|---|---|---|---|---|
| main e264fb02, Direct3D 11 | 105.9-106.4 | 105.9-106.4 | 2.6-3.0 s | 15.8-16.1 |
| the branch, Direct3D 11 | 102.1 | 102.1 | 2.9 s | 15.9 |
| the branch, CPU renderer, unpaced | 53.1-54.3 | 55.3-55.5 | 13.8-14.0 s | 16.4-17.4 |
| the branch, CPU renderer, paced (`SCALPEL_RENDERER=cpu`) | 53.1-53.3 | 55.7-56.4 | 3.7 s | 15.9-17.3 |

`FROGLIGHT_CPU_STATS=1` says when each frame was rasterised and, at exit, why the frames were laid out.

## What is left, by weight

1. **The device**: 22 MB fixed, plus write-combined memory that grows with surfaces. The CPU renderer removes it, once
   it has the page's title bar and the inspector.
2. **The compilation kept in memory**: 8.5 MB. The HTML/CSS compiler stays to recompile what the script changes.
   Scalpel v4, without HTML/CSS, has no compilation.
3. **Layout and the page**: 23.6 MB for two panes. They grow with the panes' rows.
4. **Gradients as textures in the CPU renderer**: 4.7 MB. Drawing linear gradients analytically, as rectangles are,
   would remove them.
5. **The frame's pixels**: 7 MB at 1430x1270. That is the floor of a CPU-drawn window that size.
6. **Peaks**: up to 87 MB with two panes on the CPU renderer while a divider is dragged, 55 MB with one pane while
   the window is resized. What makes them is below.

## Where to cut next (analysis of 2026-12-03)

Measured on Direct3D 11 and on the CPU renderer with the same two panes. RX 7800 XT, a discrete card: textures and the
swap chain sit in video memory and are not private bytes. What is private is the driver's write-combined memory
(its upload pools, the staging texture) and the heap. "Measured" figures come from runs; the others are read from the
code.

| cut | where | MB | risk |
|---|---|---|---|
| F12 open on Sources keeps every face ever drawn, rescales continuously ("Fit 63 %") and lays out all 2,995 lines of `scalpel.flet` | `froglight/src/main.rs` (`keep_fonts … \|\| inspector.is_open()`), `inspect_device.rs:scale_for`, the Sources panel | measured 91 → 300-384 MB (743 faces, 12 atlas pages, 41 MB of video memory); the split between the three is read from the code | medium |
| the CPU renderer instead of the device (Q21) | | measured: rest 87-94 → 52-60, peak 128.4 → 83.8 | known |
| the divider drag restyles the whole document twice (`body.dragging * { user-select: none }`) and the whole pane when it crosses 820 or 600 px | `scalpel-window/v3/scalpel.css`, `scalpel.flet` (`dragStart`, `dragEnd`, `place`) | 10 to 20 at the peak (Rust +10-17 measured; the cause read from the code) | low |
| gradients rasterised again at each pane size, uploaded through a staging texture sized to the largest width times the largest height | `lilyframe-host/src/images.rs:gradient_image`; the engine's `d3d11_backend.cpp:stagingFor` | 10 to 15 at the peak on Direct3D (staging 0.25 → 15.25 MB measured), 4.7 at rest on the CPU renderer | medium (dither) |
| the AMD driver's write-combined pool: 13 MB on a blank page, 23-29 MB with scalpel; not the glyphs' format (R8 atlases leave it at 28.5) | `UpdateSubresource` on `DEFAULT` buffers (instances, uniforms) is the suspect | 5 to 15 (a guess) | low to medium |
| heap fragmentation: committed heap minus live Rust is 13-20 MB | try the segment heap (`<heapType>SegmentHeap</heapType>` in froglight.exe's manifest) | 5 to 15 (a guess) | low |
| the compiler's node array doubled by a restyle (new nodes appended, then truncated) and never shrunk | `lilyframe-compiler/src/compiler/structure.rs:rebuild_reconciling_uncached` | 2.3 at rest, 4.6 at the peak (a 4,669 KB block measured) | low |
| all of a restyle's records held at once | `lilyframe-host/src/live.rs:LiveStates::records` | 3 to 6 at the peak | medium |
| up to 10,000 detached Froglet nodes kept; its node table never shrunk | `lilyframe-host/src/froglet/dom.rs` (`DETACHED_KEEP`) | 1.5 to 3.5 | medium |
| flex layout pools never given back | `lilyframe-ui/src/flex/pass.rs:Pool` | 1.2 to 3 | low |

Other facts:

- Of the 9 write-combined allocations of 16 and 32 MB, 6 commit nothing: they are the driver's reservations. One holds
  its pool, one the staging texture (released 1.5 s after the last frame), one 0.07 MB.
- `memory_budget.rs` gives nothing back below its budget (1,024 MB by default): at 128 MB scalpel never released
  anything. It counts glyphs by estimate (0.3 MB for 5.25 MB of atlas pages) and a Direct3D 11 layer target once
  where the backend makes two textures.
- One page node exists six times: the Froglet DOM, its changes as JSON, the HTML DOM, the states' copy of it, the
  compiler's tree, and the page's nodes with the UI document.
- The drag's peak lives inside a frame (a second tree while the compiler restyles, every record at once, page nodes
  made again, arrays doubled), and the heap keeps its commitment afterwards: 10 to 13 MB more.
- `FROG_MEMORY_MAP_AT` is read by the Direct3D loop only; on the CPU renderer the map is made at exit.

## The sixteen cuts (lot 6, 2026-12-03)

The analysis's cuts, the largest first. Bench: `lot6-cuts.ps1` (scalpel v3, two panes, the window resized to 1430x1270
at 1 s, eleven divider drags from 20 s), FrogLight's private bytes at 18 s, the run's peak, and its CPU time over
56 s. One run each; two runs of the same binary differ by up to 5 MB at a moment and 4 MB at the peak.

| run | at 18 s | peak | CPU |
|---|---|---|---|
| before, F12 at 15 s (Direct3D 11) | 260.2 | 331.5 | 16.1 s |
| cut 1, F12 at 15 s | 165.2-167.8 | 194.4-201.1 | 11.0-11.5 s |
| cut 1, no F12 | 105.9 | 130.6 | 7.7 s |
| cuts 1 and 3 | 109.3 | 113.4 | 4.6 s |
| cuts 1, 3, 6, 7, 9, 10, 15 | 110.1 | 111.8 | 5.8 s |
| all the host cuts (also 8, 11, 14) | 104.0 | 114.3 | 5.9 s |
| the same on the CPU renderer (cut 2) | 53.4 | 69.7 | 15.1 s |
| the CPU renderer, F12 at 15 s | 103.9 | 119.6 | 19.4 s |

What each cut became:

1. **F12**: fonts kept per view, the device's fit scale in 32nds, Sources by 400 lines: -95 MB at 18 s, -130 MB at
   the peak with the inspector open.
2. **The device**: the CPU renderer has the page's title bar and the inspector, and is scalpel v3's default
   (above): about -55 MB.
3. **The drag's restyles**: a cover element instead of body classes, the size classes at the drop: -17 MB at the
   peak, -40 % CPU.
4. **Gradients**: the engine's staging capped at 1 MB, large images uploaded by bands of rows (engine branch
   `perf/froglight-memory-cuts`, ee66567): write-combined -1 MB while dragging. Not done: gradients drawn by the
   shader instead of textures sized to the pane. Scalpel's are at 135 degrees, and a stretched small texture would
   lose the per-pixel dither Edge has; it is engine work of its own.
5. **The driver's pool**: dynamic buffers measured no better (patch kept beside the engine bench, not committed). Each
   DEFAULT, IMMUTABLE or STAGING texture commits about its size of write-combined memory on this AMD driver, kept in
   its pool once released; MISC_SHARED textures commit none (not followed).
6. **Heap fragmentation**: froglight.exe already asks for the segment heap (froglight.manifest); `paint_glyphs` keeps
   its buffers from one text to the next (155-216 MB allocated a minute while dragging).
7. **The compiler's node array**: a restyling pass's room kept, the array shrunk past twice that.
8. **A restyle's records**: made one at a time as the page assigns them (`LiveStates::record_of`), not all held.
9. **Detached Froglet nodes**: 2,000 kept, the tables shrunk after a collection.
10. **Flex pools**: `Pool::trim` gives back the chunks past an era's room.
11. **The cascade's per-element cache**: (rule, declaration index), 8 bytes, instead of a cloned `Found` of 72; a
    cache naming a rule that is no longer there is not served.
12. **Fat nodes** and 13. **the DOM's second copy**: not done. `page::Node`'s rare fields are public and read across
    the host, FrogLight and the compiler's twin node; the states' copy of the DOM would have two owners across epochs.
    Each is a refactor of its own for 1 to 2.5 MB.
14. **GPOS**: not kept when it has no kerning lookup (three readers: host, compiler, svg). Segoe UI kerns, so it stays
    for scalpel's main face; one face shared by the readers was not done.
15. **The budget**: counts atlas pages and both of a layer target's textures (`TEXTURES_PER_TARGET`, 2 until the
    engine's cut 16 is in the Engine.dll FrogLight loads).
16. **Layer targets**: drawn bottom-up and sampled as they are, no flipped copy (engine 33f918c, ANGLE's way): 8.5 to
    4.25 MB per 1024x1024 target; scalpel's layers are small, no change there.

Cuts 6 to 15 are within the noise of this bench one by one; their allocations were measured in the analysis. The WPT
bench of the Rust host (every domain of the Edge cache, 22,481 pages tried) passes 17,648 pages before the lot
(3da5e7a6) and after (fb285462): none lost, none won.
