# VsCompiled web's memory on FrogLight

VsCompiled web is VS Code's web workbench on FrogLight (`~/RiderProjects/VsCompiled/lilyframe/launch.sh`), with its
extension host in node. This page says how its memory was measured, what it went to, what was cut, and what is left.
The target was 400 MB or less (about 300 MB if possible), FrogLight and node together, from 532 MB.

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
bridge's, turned off for base and reuse with `LFJS_ESCAPE_SOURCES=0 LFJS_MAP_SOURCES=0`. The last change, V8's pages
confined to 4 GB, was measured afterwards in a series of its own: **noconf** (`LFJS_CONFINE_V8_PAGES=0`, the same as
all above) against **confined** (this branch as it is).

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
| V8's pages mapped inside one 4 GB range (ARM64 macOS), so their page tables are shared | `native/lilyframe-jsbridge/src/v8_pages.rs` (26927e22) | page tables 14 to 15 MB at rest, 18 to 24 MB after use |

How each works is in the commits, in [froglight.md](froglight.md) ("Memory") for the targets and in the bridge's
[README](../native/lilyframe-jsbridge/README.md) ("Sources in V8's memory", "V8's pages on ARM64 macOS") for the
bridge's three.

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

## What is left

FrogLight and node at rest: 296 to 335 MB at 120 s (froglight 248 to 285, node about 50), against 502 to 506 MB
before. After real use: 515 to 540 MB in the last series, 454 to 488 MB in the first (froglight 400 to 465, node 50 to
78), against 670 to 910 MB before. The 400 MB target is met at rest, not after use. The items, largest first
(froglight after use, 95 s):

| What | MB | What could take it down |
|---|---|---|
| V8 | ~205 | Heaps ~140, two WebAssembly memories of VS Code's tokenizer ~70 (below) |
| Malloc Small | 36 to 100 | Counted at 36 or at 100 MB for the same allocations (below) |
| IOSurface | 49 | Three drawables of 17 MB; two would give 17 MB back (`drawableCount()` in the engine) |
| Graphics (owned unmapped + IOAccelerator) | ~50 | Glyph atlases, images, the remaining layer targets |
| Page tables | ~3 | Done (V8's pages confined) |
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
that rises above the noise; `--optimize-for-size` made FrogLight end without a message 40 to 95 s in. None is kept.

**Pointer compression.** The bridge's V8 is built without it. The v8 crate's `v8_enable_pointer_compression`
feature (a different prebuilt library, downloaded by the crate's build) halves every tagged field and usually takes 30
to 40 % off a heap's size: maybe 40 to 55 MB of the heaps' 140 here. It was not tried: it needs that download. (The code
cache's files would survive the switch: V8 refuses a cache written by a build with other flags, and compiles again.)

**Page tables (done).** Without pointer compression V8 places each 256 KB page of its heaps at a random address over
46 bits (`OS::GetRandomMmapAddr`, `MemoryAllocator::AllocateUninitializedChunkAt`). On x64 macOS V8 confines that to
a 4 GB range, because Darwin does not free the page tables of a region once it is unmapped (crbug.com/700928), but
not on ARM64. After use, V8's 530 regions were spread over 505 different 32 MB spans and 368 different 64 GB spans,
and froglight's page tables grew from 19 to 27 MB. The bridge now does on ARM64 what V8 does on x64
(`src/v8_pages.rs`, the bridge's README): 3 MB of page tables, at rest and after use.
