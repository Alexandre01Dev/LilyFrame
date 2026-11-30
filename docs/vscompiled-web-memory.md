# VsCompiled web's memory on FrogLight

VsCompiled web is VS Code's web workbench on FrogLight (`~/RiderProjects/VsCompiled/lilyframe/launch.sh`), with its
extension host in node. This page says how its memory was measured, what it went to, what was cut, and what is left.
The first target was 400 MB or less (about 300 MB if possible), FrogLight and node together, from 532 MB. The goal
after it: at least 80 % less than the real VS Code desktop (Electron), measured under the same conditions ("Against
VS Code desktop" below).

## How it is measured

- `footprint -p <pid>` (macOS's phys_footprint: dirty and compressed pages; clean file-backed pages are not counted),
  summed over froglight and every process it starts (the node extension host).
- launch.sh's arguments, not resident: `--app --size 1300x820`, the vscode_exthost plugin, a small folder (a copy of
  `native/unbound-electron`), the six extensions of `~/.vscompiled/extensions`, `LFJS_MEMORY_MB=0 LFJS_BUDGET_MS=0`.
- VsCompiled's state (`~/.vscompiled/state`) put back before every run. A run that opens a folder writes that
  workspace's editors and panels there, and the next run would start with them open: measuring the welcome page
  against an editor and a terminal is a 50 MB difference.
- Samples at 20, 40 and 120 s at rest; and a "use" run: three files opened from quick open, each scrolled, typing,
  undo, the terminal opened and a command run, the Explorer and the Extensions view; samples at 20, 40, 95 (after use)
  and 125 s.
- The configurations of a comparison run interleaved, two rounds each, on the same machine state. One sample of one
  run can be 40 to 80 MB off its neighbours (where V8's last collection fell); compare rounds, not single numbers.
- The machine: an M1 Pro, 16 GB, after a reboot (swap 1.8 of 3 GB used, load average 5 to 10). The first 532 MB was
  taken before that reboot, with 8.6 GB of swap in use; the "base" rows below are origin/main measured again under the
  same conditions as the rest.

The configurations: **base** is origin/main (f2356c84); **reuse** adds the layer targets' reuse (FrogLight);
**esc** adds the sources given to V8 as Latin-1; **all** adds the mapped sources. The escaping and the mapping are the
bridge's, turned off for base and reuse with `LFJS_ESCAPE_SOURCES=0 LFJS_MAP_SOURCES=0`. V8's pages confined to
4 GB was measured afterwards in a series of its own: **noconf** (`LFJS_CONFINE_V8_PAGES=0`, the same as all above)
against **confined**. Pointer compression came last, in a third series, and replaced the confinement (its module and
its switch are gone).

## Where it went

froglight at rest at 40 s, by `footprint`'s categories (one run of each, `MEM_DETAIL=1`), before (base, 452 MB) and
after (all, 298 MB):

| What | Before (MB) | After (MB) | Note |
|---|---|---|---|
| V8 ("App-Specific Tag 16") | 159 | 92 | Heaps of the workbench (132 MB before, 74 after, by V8's own report) and its workers; the workbench bundle's source was held twice over (two-byte) |
| Graphics, "owned unmapped" | 118 | 27 | Layer targets: ten editor-sized (1888 x 1506) render targets each frame before |
| Malloc Small | 56 | 65 | The core document (about 6.8 KB a node), fonts, glyphs, images |
| IOSurface | 49 | 49 | The window's three drawables (2600 x 1640) |
| IOAccelerator (graphics) | 23 | 21 | Metal buffers and textures |
| Page tables | 17 | 17 | See "What is left" |
| Owned unmapped (not graphics) | 13 | 13 | |
| The rest | 17 | 14 | Libraries' data, stacks, `Malloc Large` |

node (the extension host): about 70 MB until VS Code's extension host settles, then about 50 MB (from 120 s), the
same before and after.

## What was cut

| Change | Where | Saved (froglight, at rest) |
|---|---|---|
| Layer targets shared between layers that are never open at the same time | `native/froglight/src/renderer.rs` (bfa4fab5) | about 100 MB idle; about 250 MB in use |
| Sources given to V8 as Latin-1, characters above U+00FF escaped | `native/lilyframe-jsbridge/src/latin1.rs` (5a0ef849) | about 30 MB |
| Sources of 256 KB or more read from a mapped file, not from a heap copy | `native/lilyframe-jsbridge/src/code_cache.rs` (18c53e8e) | about 30 to 40 MB |
| V8's pages mapped inside one 4 GB range (ARM64 macOS), so their page tables are shared | `native/lilyframe-jsbridge/src/v8_pages.rs` (26927e22) | page tables 14 to 15 MB at rest, 18 to 24 MB after use; replaced by the next row |
| V8 with pointer compression (ARM64 macOS): 32-bit tagged fields, every heap in one 4 GB cage | `native/lilyframe-jsbridge/Cargo.toml`, `src/v8world.rs` (1f340c24) | about 40 MB at rest, 45 to 50 MB after use, against the row above |
| No mask for a box rounded twice (VS Code's editor part, 7 then 8 pixels); mask layers' targets cut to their picture; targets taken largest first and shared within a frame | `native/lilyframe-host/src/draw.rs`, `native/froglight/src/renderer.rs` (2026-11-30) | VS Code desktop's window at rest: 327 → 276 MB (layer targets kept 26.8 → 0.2 MB, owned unmapped graphics 33 → 6 MB; one run) |

How each works is in the commits, in [froglight.md](froglight.md) ("Memory") for the targets and in the bridge's
[README](../native/lilyframe-jsbridge/README.md) ("Sources in V8's memory", "Pointer compression") for the
bridge's.

### Results

At rest (MB, froglight / node / **total**, one cell per round; each round runs the four configurations one after the
other):

| Config | 20 s | 40 s | 120 s |
|---|---|---|---|
| base | 459 / 70 / **529**; 483 / 70 / **553** | 453 / 72 / **525**; 415 / 70 / **485** | 455 / 51 / **506**; 451 / 51 / **502** |
| reuse | 351 / 70 / **421**; 352 / 70 / **422** | 323 / 70 / **393**; 323 / 70 / **393** | 332 / 49 / **381**; 323 / 49 / **372** |
| esc | 358 / 71 / **429**; 316 / 71 / **387** | 290 / 71 / **361**; 288 / 71 / **359** | 290 / 49 / **339**; 323 / 50 / **373** |
| all | 308 / 70 / **378**; 302 / 70 / **372** | 271 / 71 / **342**; 256 / 70 / **326** | 271 / 50 / **321**; 256 / 48 / **304** |

In use (three files opened and scrolled, typing, the terminal, the Extensions view):

| Config | 20 s | 40 s | 95 s (after use) | 125 s |
|---|---|---|---|---|
| base | 578 / 65 / **643**; 584 / 71 / **655** | 722 / 52 / **774**; 727 / 71 / **798** | 853 / 54 / **910**; 709 / 71 / **780** | 663 / 51 / **717**; 620 / 51 / **671** |
| reuse | 341 / 72 / **413**; 373 / 71 / **444** | 466 / 73 / **539**; 466 / 64 / **530** | 541 / 75 / **616**; 480 / 65 / **545** | 549 / 53 / **602**; 479 / 65 / **544** |
| esc | 308 / 72 / **380**; 361 / 65 / **426** | 438 / 73 / **511**; 429 / 65 / **494** | 455 / 73 / **528**; 451 / 66 / **517** | 455 / 50 / **505**; 468 / 51 / **519** |
| all | 313 / 71 / **384**; 307 / 72 / **379** | 397 / 71 / **468**; 393 / 72 / **465** | 416 / 72 / **488**; 404 / 73 / **477** | 416 / 50 / **466**; 403 / 51 / **454** |

V8's pages confined, a later series (two rounds, interleaved, same machine; see "Malloc" under "What is left" for
why its totals sit above the table above's):

| Config | 20 s | 40 s | 120 s |
|---|---|---|---|
| noconf | 287 / 71 / **358**; 277 / 74 / **351** | 299 / 73 / **372**; 296 / 74 / **370** | 300 / 51 / **351**; 297 / 51 / **348** |
| confined | 274 / 70 / **344**; 263 / 70 / **333** | 231 / 70 / **301**; 248 / 70 / **318** | 248 / 48 / **296**; 285 / 50 / **335** |

| Config | 20 s | 40 s | 95 s (after use) | 125 s |
|---|---|---|---|---|
| noconf | 504 / 73 / **577**; 526 / 73 / **599** | 443 / 74 / **517**; 458 / 74 / **532** | 474 / 75 / **549**; 481 / 75 / **556** | 476 / 52 / **528**; 482 / 52 / **534** |
| confined | 301 / 75 / **376**; 469 / 77 / **546** | 434 / 76 / **510**; 427 / 78 / **505** | 461 / 76 / **537**; 462 / 78 / **540** | 462 / 53 / **515**; 464 / 53 / **517** |

froglight's page tables (`footprint`, every sample of both rounds): noconf 17 to 18 MB at rest, 21 to 27 MB in use;
confined 2.8 to 2.9 MB at rest, 2.9 to 3.2 MB in use. Everything else moves with the noise.

Pointer compression, a later series again (two rounds, interleaved; the machine under load: swap 7.0 to 7.3 of 8 GB,
load average 3 to 16, 2.8 GB of disk free). **full** is the branch before it (full pointers, V8's pages confined);
**ptrcomp** the pointer-compression build with the confinement still in; **ptrcomp-noconf** the same without it, which
is the branch as it is now (`src/v8_pages.rs` removed). Each has a code cache of its own:

| Config | 20 s | 40 s | 120 s |
|---|---|---|---|
| full | 274 / 70 / **344**; 318 / 72 / **390** | 285 / 72 / **357**; 275 / 72 / **347** | 287 / 50 / **337**; 278 / 51 / **329** |
| ptrcomp | 232 / 72 / **304**; 278 / 72 / **350** | 254 / 72 / **326**; 252 / 72 / **324** | 256 / 51 / **307**; 253 / 51 / **304** |
| ptrcomp-noconf | 206 / 70 / **276**; 229 / 70 / **299** | 242 / 73 / **315**; 206 / 70 / **276** | 242 / 51 / **293**; 243 / 50 / **293** |

| Config | 20 s | 40 s | 95 s (after use) | 125 s |
|---|---|---|---|---|
| full | **517**; **387** | **469**; **491** | 462 / 75 / **537**; 441 / 75 / **516** | 464 / 52 / **516**; 453 / 52 / **505** |
| ptrcomp | **340**; **307** | **423**; **402** | 377 / 75 / **452**; 407 / 75 / **482** | 401 / 52 / **453**; 408 / 52 / **460** |
| ptrcomp-noconf | **340**; **435** | **435**; **460** | 409 / 75 / **484**; 401 / 75 / **476** | 410 / 52 / **462**; 412 / 52 / **464** |

In the cage V8's pages are together whatever their hints (froglight's page tables 1.1 MB), so the confinement has
nothing left to do; with it the cage measured 10 to 14 MB worse at rest, and it was removed.

### Latency

Typing and scrolling, three runs each of base and all (`lat.sh` in the notes): a 2,745-line TypeScript file
(VS Code's `textModel.ts`) opened from quick open, 40 keys typed 250 ms apart, five undos, then two trackpad scrolls
(down, up), with `FROGLIGHT_TRACE_TIMES=1`. "Busy" is the main thread's work (input, steps, scripts, view, draw,
present) in the frames from one key to the next; the longest frame bounds the key's time to paint.

| | base (three runs) | all (three runs) |
|---|---|---|
| Longest frame per key, median | 83.8, 88.4, 79.3 ms | 78.8, 79.6, 79.2 ms |
| Busy per key, median | 209, 306, 314 ms | 229, 276, 345 ms |
| Frames drawn per scroll | 19 to 22 | 18 to 23 |
| Busy per scroll frame, median | 1.9 to 5.4 ms | 1.7 to 5.6 ms |

No difference rises above the spread between runs of the same configuration. The window's pixels are the same in
both (captures at rest and with a file opened, compared pixel by pixel: none differ).

V8's pages confined, the same scenario, three runs each, interleaved (noconf against confined):

| | noconf (three runs) | confined (three runs) |
|---|---|---|
| Longest frame per key, median | 99.0, 92.3, 80.0 ms | 86.7, 82.5, 80.2 ms |
| Busy per key, median | 299, 349, 267 ms | 232, 226, 228 ms |
| Frames drawn per scroll | 16 to 24 | 20 to 23 |
| Busy per scroll frame, median | 2.0 to 4.6 ms | 1.9 to 2.9 ms |

Not slower; the busy time per key is lower in all three runs, which fewer page-table walks would explain, but three
runs do not prove it. Captures with and without, at rest and with a file opened: no pixel differs.

Pointer compression, the same scenario. First three runs each, interleaved, of **full** (26927e22's build, full
pointers) and **ptrcomp**, on a machine under load (another session's froglight at 130 % of a core: every time is
two to three times the series above); then two runs each, interleaved, of ptrcomp and **full HEAD** (this branch built
with full pointers: the code path of every other target) on a quieter machine (23:48 to 23:55, swap 5.7 of 8 GB, load
average 3.7 to 4.6), with the runs made long enough (`LAT_EXIT=100`) for both scrolls:

| | full (three runs, loaded) | ptrcomp (three runs, loaded) | full HEAD (two runs) | ptrcomp (two runs) |
|---|---|---|---|---|
| Longest frame per key, median | 427, 529, 394 ms | 325, 353, 352 ms | 65.6, 69.0 ms | 63.2, 67.3 ms |
| Busy per key, median | 778, 866, 752 ms | 606, 608, 579 ms | 186, 266 ms | 186, 217 ms |
| Frames drawn per scroll | not reached | 6 (one scroll reached) | 15 to 28 | 18 to 21 |
| Busy per scroll frame, median | | 73 ms | 1.8 to 4.4 ms | 1.5 to 4.0 ms |

Not slower: under load pointer compression was faster in every run (smaller objects, less memory for the collector
to walk, would explain it; three runs under load do not prove it), and on the quieter machine the two are within the
spread between runs of the same build.

**Captures, pointer compression against full pointers.** `lib/froglight.cjs` opened from quick open, captured 14 s
later: the pointer-compression build and HEAD built with full pointers (the bridge without the target-specific
dependency, the code path of every other target) give the same pixels; the build of 26927e22 differs by the caret
only (144 pixels, 4 x 36). A trap on the way: froglight takes a capture as soon as the last step has run, so a
trailing `--wait 14000` waits for nothing. Ended that way, the full-pointer builds showed an empty editor and the
pointer-compression build the file's text, which looked like a regression and was only how far the file had come by
then. End a capture's steps with `--wait N --wait 0`. The "file opened" captures of the two series above were ended
the old way: they compare the moment right after Enter, not the file drawn.

## Against VS Code desktop

The real VS Code (1.148.0, Electron), measured by the same rules: an instance of its own with fresh folders
(`--user-data-dir`, `--extensions-dir`, and `--shared-data-dir`, since 1.148 also keeps a storage shared by all its
instances in `~/.vscode-shared`), the same folder, the same six extensions copied into its extensions folder, a window
of 1300 x 820 points like VsCompiled web's, its state put back from one warm-up run before every run, and `footprint` of
every process in its tree (main, GPU, network, renderer, its node services, the extension host, language servers). The
user's own VS Code and its folders are not used. Outside these folders, VS Code reads `~/.vscode/argv.json`, which
these runs did not change (`VSCODE_PORTABLE`, set in the script since, keeps it out too); and macOS keeps one
preferences domain for the application (`com.microsoft.VSCode`), shared by every instance of it whatever its folders,
which no option of VS Code's separates. In both, the folder is not trusted (VsCompiled's Restricted Mode; VS Code's
trust prompt left unanswered) and the welcome page is the one editor at rest.

VS Code as shipped also shows its chat in the secondary side bar and runs an agent host (with a `copilot-runtime`
process), which VsCompiled web does not have; **VS Code, AI off** is the same with the user setting
`chat.disableAIFeatures: true`, the closest to VsCompiled web's features. **files** opens the same three files (about
18, 24 and 30 s; quick open in VsCompiled, `code --reuse-window <file>` in VS Code), nothing else.

One series, interleaved (VsCompiled, VS Code, VS Code AI off, two rounds of each scenario; 23:01 to 23:28; swap 6.0 to
6.1 of 8 GB, load average 4 to 12, 5 to 6.5 GB of disk free; other sessions' work running). MB, one cell per round:

| At rest | 20 s | 40 s | 120 s |
|---|---|---|---|
| VsCompiled web (froglight + node) | 318; 314 | 300; 329 | **291; 309** |
| VS Code 1.148 as shipped | 1237; 1173 | 760; 1243 | **711; 1806** |
| VS Code 1.148, AI off | 981; 939 | 614; 572 | **578; 539** |

| files | 20 s | 40 s | 95 s | 125 s |
|---|---|---|---|---|
| VsCompiled web | 377; 316 | 451; 420 | 494; 421 | **475; 399** |
| VS Code 1.148 as shipped | 1356; 1370 | 1065; 878 | 1027; 836 | **1027; 840** |
| VS Code 1.148, AI off | 1026; 985 | 897; 771 | 860; 732 | **859; 730** |

VsCompiled web uses, round by round:

| Less than | at rest, 40 s | at rest, 120 s | files, 125 s |
|---|---|---|---|
| VS Code as shipped | 61 %; 74 % | 59 %; 83 % | 54 %; 52 % |
| VS Code, AI off | 51 %; 42 % | 50 %; 43 % | 45 %; 45 % |

The 1806 MB is VS Code's renderer running away at rest: its V8 heap grew from 485 to 1192 MB between 20 and 120 s with
nothing happening. It did so in two of the three runs at rest of VS Code as shipped (the other was a first run, not
counted in the tables, with the state of a warm-up that had left an editor open: 2185 MB at 120 s), never with AI
off. Without it, VS Code as shipped sits at 711 MB at rest, and VsCompiled web uses 59 % less.

Where each one's memory is, at rest at 120 s (round 1; `footprint` by category):

| VsCompiled web | MB | VS Code, AI off | MB |
|---|---|---|---|
| froglight: Malloc Small (the core document, fonts, glyphs) | 65 | renderer: V8 (heaps, code; pointer compression) | 121 |
| froglight: V8 (workbench and workers, pointer compression) | 62 | renderer: PartitionAlloc (Blink's DOM, styles, layout) | 73 |
| froglight: IOSurface (three drawables) | 49 | renderer: the rest | 22 |
| froglight: graphics (Metal textures and buffers) | 38 | GPU process (IOSurface 26, textures 10, the rest 19) | 55 |
| froglight: the rest | 27 | main process (V8 24, PartitionAlloc 37, the rest 15) | 75 |
| node, the extension host (V8 26, malloc 17, page tables 5) | 50 | extension host (V8 52, PartitionAlloc 30) | 87 |
| | | shared process (by its size: the larger node service) | 91 |
| | | another node service (pty host or file watcher) | 27 |
| | | JSON language server | 19 |
| | | network service | 8 |
| **total** | **291** | **total** | **578** |

froglight does the work of VS Code's renderer, GPU and main processes, 241 MB against 346. The processes VsCompiled web
has no counterpart for at rest (the shared process, the second node service, the network service, and the JSON
language server VS Code starts at rest: 145 MB), and an extension host 37 MB smaller, make the rest. As shipped, VS
Code adds its agent host (110 MB) and `copilot-runtime` (15 MB).

## What is left

FrogLight and node at rest, the branch as it is (pointer compression): 291 to 309 MB at 120 s (froglight 241 to 259,
node about 50), against 502 to 506 MB before. After real use: 453 to 464 MB at 125 s (the pointer-compression series),
against 670 to 910 MB before; with three files opened and nothing else, 399 to 475 MB. The 400 MB target is met at
rest; after use the total is 50 to 65 MB over it, about what Malloc Small's high state adds ("Malloc" below). The
items, largest first (froglight after use, 95 s; measured before pointer compression, which took about 45 MB off V8):

| What | MB | What could take it down |
|---|---|---|
| V8 | ~205 before pointer compression; 155 to 167 with it | Heaps ~140 before pointer compression, two WebAssembly memories of VS Code's tokenizer ~70 to 88 (below) |
| Malloc Small | 36 to 100 | Counted at 36 or at 100 MB for the same allocations (below) |
| IOSurface | 49 to 66 | Three or four drawables of 17 MB; one at rest would give 32 to 49 MB back (`drawableCount()` in the engine). lily-electron's (FrogLight's GPU memory) |
| Graphics (owned unmapped + IOAccelerator) | ~50; 16 on VS Code desktop's window at rest since 2026-11-30 | The layer targets were most of it: VS Code's editor masked at each caret blink (cut, "What was cut"). Left: glyph atlases (1.25 MB), images, the engine's own buffers |
| Page tables | ~1 | Done (pointer compression's cage) |
| node | 50 to 78 | VS Code's extension host itself |

**Malloc.** The same scenario's runs fall in one of two states, and a series' runs mostly in the same one:
`footprint` counts Malloc Small at 30 to 37 MB with 85 to 134 MB "reclaimable", or at 64 to 100 MB with almost none.
In the first state vmmap still shows 123 MB allocated in 520,000 blocks after use, so the difference is not what is
allocated but which of malloc's pages the system counts. FrogLight's at-rest trim already calls
`malloc_zone_pressure_relief` (and the engine calls it after a burst); runs with `--trim off` and `--trim on` are in
the same state (65 to 69 MB). The first series (the tables at the top) ran in the first state, the last one (V8's pages
confined) mostly in the second: that is the 60 MB between their totals after use. What decides it was not found.

**V8.** Of the 205 MB, after use and at rest (125 s, `vmmap` of froglight, App-Specific Tag 16):

- the heaps, about 140 MB after the idle collection (by V8's report): the workbench 96 MB (old space 68, code 10,
  trusted 10, large objects 6), three workers 9 to 20 MB each;
- two WebAssembly memories of 40 and 48 MB, written to the last page: vscode-oniguruma, the regular expressions
  of VS Code's TextMate tokenizer, once in the workbench and once in its tokenizer's worker. Emscripten starts them at
  16 MB and grows them by a fifth at a time (`e*(1+.2/i)` in `vscode-oniguruma/release/main.js`), inside a 2 GB
  reservation; a WebAssembly memory never shrinks. They appear when the first file is opened. This is VS Code's own
  memory, the same in its desktop build;
- the code ranges' written pages (four of 256 MB reserved, about 3 MB written each), and V8's tables.

V8's flags tried in use, two rounds each against a control: `--max-semi-space-size=4` and `=2` made no difference
that rises above the noise; `--optimize-for-size` made FrogLight end without a message 40 to 95 s in. On the
pointer-compression build (a later series, 23:56 to 00:09, swap 5.6 to 5.7 of 8 GB, load average 2.8 to 4.7; each
flagged configuration with a code cache of its own, warmed by one run first, since V8's flags are part of what a
code cache is checked against), `--bytecode-old-age=2 --flush-baseline-code` (bytecode and baseline code thrown away
after two collections without a call instead of six) and `--max-lazy` (eager compilation hints ignored) left V8 where
it was: 165 to 167 MB after use in every run of the three (totals at 125 s: control 452 and 463 MB, the first 447
and 458, the second 469 and 462): little of what stays is code waiting to be flushed. None is kept.

**Pointer compression (done, ARM64 macOS).** The v8 crate's `v8_enable_pointer_compression` feature takes its
ptrcomp prebuilt (`librusty_v8_ptrcomp_release_aarch64-apple-darwin.a.gz`), downloaded by the crate's build like the
other one, or named on disk with `RUSTY_V8_ARCHIVE` and `RUSTY_V8_SRC_BINDING_PATH`. It is on for macOS on ARM64 only
(a target-specific dependency in the bridge's Cargo.toml): rusty_v8 152.2.0 publishes no ptrcomp prebuilt for Windows
(x64, ARM64) or for Linux on ARM64, and the two targets that have one (macOS on x86_64, Linux on x86_64) are not
measured. The code cache's files carry `-ptrcomp` in their name: V8 refuses the other build's cache (a different
read-only snapshot), and two builds sharing a folder would remove each other's files at every start.

**Page tables (done).** Without pointer compression V8 places each 256 KB page of its heaps at a random address over
46 bits (`OS::GetRandomMmapAddr`, `MemoryAllocator::AllocateUninitializedChunkAt`). On x64 macOS V8 confines that to
a 4 GB range, because Darwin does not free the page tables of a region once it is unmapped (crbug.com/700928), but
not on ARM64. After use, V8's 530 regions were spread over 505 different 32 MB spans and 368 different 64 GB spans,
and froglight's page tables grew from 19 to 27 MB. The bridge did on ARM64 what V8 does on x64 for a while
(`src/v8_pages.rs`: 3 MB of page tables, at rest and after use); pointer compression's cage does it now (1.1 MB), and
that module is gone.

## What 80 % would take

80 % less than VS Code means, from the series above: at rest (120 s) 142 MB or less against VS Code as shipped (711 MB
when its renderer does not run away), 112 MB or less against VS Code with AI off (539 to 578); with three files open
(125 s) 187 MB or less against VS Code as shipped (840 to 1027), 159 MB or less with AI off (730 to 859). VsCompiled web
is at 291 to 309 MB at rest and 399 to 475 MB with the files open. The current design does not get there. What would
come closest, at rest, largest first:

| What | Now (MB) | Could be (MB) | Where |
|---|---|---|---|
| Malloc Small in its low state (see "Malloc") | 65 to 68 | 30 to 37 | Not understood; the same allocations are counted at either level |
| One drawable at rest instead of three or four | 49 to 66 | 17 | The C++ engine (`drawableCount()`). lily-electron's (FrogLight's GPU memory): not touched here |
| The extension host in froglight, an isolate of the bridge's V8, instead of a node process | 50 | about 18 | The vscode_exthost plugin and the jsbridge: node's own heap (26 MB, full pointers) shrinks under pointer compression as froglight's did (V8 91 to 62 MB at rest); its malloc and page tables (22 MB) go with the process. The plugin would have to give the extension host what it takes from node (files, processes, sockets) |
| Metal textures and buffers kept at rest | 38 | about 10 | FrogLight: release them at the at-rest trim and upload again on the next frame (VS Code's GPU process keeps 10 MB besides its surfaces). lily-electron's (FrogLight's GPU memory) |

All four together: about 150 to 170 MB at rest, 76 to 79 % less than VS Code as shipped and 70 to 73 % less than VS Code
with AI off. Past that, what is left is mostly VS Code's own: its workbench's heap and workers (V8, 62 MB at rest) and
its document. The core document (about 6.8 KB a node in froglight's malloc) is the one item of that in the host; how
much of the 65 MB it is was not measured. With files open it is further: the two WebAssembly memories of VS Code's
tokenizer (about 88 MB) and the workbench's heaps (about 70 MB) are VS Code's code and data, as large in its own build.
