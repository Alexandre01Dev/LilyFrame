# Rust UI core: layout speed against Taffy

How fast the core lays a document out, against Taffy 0.15 on the same commit and the same documents, and what made
it faster. No result changed: every Rust test, the shared fixtures and the Chromium bench (Taffy fixtures 816 of 848
compiled, WPT css-flexbox 302 of 328) give the same boxes before and after, and a warm workspace still allocates
nothing.

## The timing

`src/retained/perf_tests.rs`, ignored by default:

```sh
cargo test --offline --release perf_tests -- --ignored --nocapture --test-threads=1
cargo test --offline --release --features taffy perf_tests -- --ignored --nocapture --test-threads=1
```

Six documents of 9,000 to 9,800 nodes, each timed as a whole batch (staging, layout, placement, commit; the parts
other than layout are the same code for both engines) and reported as the median of seven runs:

- **page**: the study's 1,500 wrapping rows of five cells (fixed and growing widths, gaps, padding, margins, borders);
- **text**: 1,500 cards of a title and four paragraphs that wrap (7,500 measured text leaves);
- **deep**: 90 chains of 100 nested auto-sized boxes, rows and columns in turn;
- **blocks**: 1,500 sections of five blocks whose vertical margins collapse;
- **wrapping**: 300 rows of 30 growing items that wrap at the page's width;
- **absolute**: 1,400 rows whose badge, inside a static wrapper, is laid out in its row.

Each gives three times: **first**, building the document and its first layout; **whole**, a relayout where the root's
width changes (every box can move); **one**, a leaf's size changes.

Taffy runs behind the `taffy` feature (`src/retained/taffy_layout.rs`, Taffy vendored in `native/vendor/taffy`, MIT,
not in the default build). Its view outlives the batch, as the core's workspace does: converted styles, children and
Taffy's per-node caches are kept, and a batch converts again and clears only the slots it invalidated. Its times
include that conversion, and a write-back that visits every node (Taffy does not say which boxes moved).

## Results

Windows, release, ms (medians of 7). The core at `lily/ui-rust-positioning` (`eb972ae`, the start) and at the end of
`lily/ui-rust-layout-perf`; Taffy on the same commit:

| scenario | first: start | end | Taffy | whole: start | end | Taffy | one: start | end | Taffy |
|---|---|---|---|---|---|---|---|---|---|
| page | 19.14 | **12.25** | 12.45 | 6.367 | **4.058** | 4.677 | 0.314 | **0.340** | 0.599 |
| text | 41.50 | **30.45** | 40.48 | 7.005 | **0.538** | 4.321 | 0.717 | 0.889 | 0.800 |
| deep | 77.03 | **27.32** | 51.49 | 0.244 | **0.125** | 0.453 | 0.524 | **0.260** | 0.834 |
| blocks | 11.91 | **9.14** | 10.09 | 1.618 | **1.751** | 1.964 | 0.561 | 0.569 | 0.482 |
| wrapping | 21.46 | **12.12** | 13.60 | 7.745 | **4.227** | 4.670 | 0.088 | **0.079** | 0.424 |
| absolute | 33.46 | **17.41** | 21.89 | 14.713 | **6.321** | 9.309 | 0.325 | **0.339** | 0.682 |

In bold, the core's end time where it is ahead of Taffy: 16 of the 18 times. Runs vary by about 5 % on this machine (two rounds of each engine
were within it). Behind: **one change in text** (0.89 against 0.80) and **in blocks** (0.57 against 0.48). In both,
the change moves most of the page: in blocks, placing the 9,000 shifted boxes takes 0.27 ms of the core's 0.41 ms
(its pass alone 0.14 ms), where Taffy's whole layout and write-back take 0.32 ms; in text, the line breaks after the
changed card move, and every card whose line height changes is laid out again at its stretched height.

## Real pages: the bench's own documents

The six documents above are large. The pages of the Chromium bench are small: 339 WPT css-flexbox pages of 22 boxes on
average (text, Arial and Times metrics), 850 Taffy fixtures of 5. They are timed as the bench gave them to the core:
the library built with `--features record` (not in the default build) appends what a host gives each document (its
fonts, its committed batches as the ABI's raw records with their text, its destruction) to the file
`LILYFRAME_RECORD` names (`src/ffi/document/record.rs`), and `src/ffi/document/replay_tests.rs` replays recordings
through the decoder and the retained document, with the core or Taffy:

```sh
cargo build --offline --release --features record        # then copy target/release/lilyframe_ui.dll aside
LILYFRAME_RUST_UI_LIBRARY=<the copy> LILYFRAME_RECORD=wpt.rec LilyFrameConformance --wpt <wpt> --taffy <taffy> ...
LILYFRAME_REPLAY="wpt.rec;taffy.rec" cargo test --offline --release replay_tests -- --ignored --nocapture --test-threads=1
```

Each recording gives the three times summed over its documents (all kept alive, as pages a host keeps open), and the
bytes a document allocates. `LILYFRAME_PERF_ONLY=page,text` limits `perf_tests` to some scenarios.

They showed what the large documents hid: **every document held 3.2 MB**, a six-box page as much as a hundred-box
one, and the core lost to Taffy on WPT pages (first layout 37.9 against 17.1 ms, relayout 3.20 against 2.15, one
change 3.23 against 2.03). Each pool of the pass took a whole chunk of 4,096 entries at its first push (512 KB of box
records alone), and the room an era reserves held a slack of 1,024 entries a pool, variants of 448 bytes included.
Now the first chunk starts at 16 entries and doubles up to a whole one (whole chunks still never move), and the era's
slack follows the tree: as many entries as it has nodes, from 4 to 1,024 (an eighth of it for variants). Large
documents keep the same chunks and slack, and no allocation came back in their timed loops.

Medians of rotated rounds, ms summed over the pages (Windows, release; the machine had a core and a half of
background load, so runs vary by up to 20 %):

| pages | first: before | after | Taffy | relayout: before | after | Taffy | one change: before | after | Taffy | KB a page: before | after | Taffy |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| WPT css-flexbox (339 pages, 7,442 boxes) | 22.1 | **19.7** | 16.3 | 2.22 | 2.32 | 2.22 | 1.91 | **1.81** | 2.04 | 3,239 | **104** | 83 |
| Taffy fixtures (850 pages, 3,965 boxes) | 33.4 | **12.5** | 10.4 | 0.94 | **0.92** | 2.43 | 2.33 | **2.01** | 3.20 | 3,195 | **26** | 16 |

Time each recording in a process of its own (`LILYFRAME_REPLAY` with one file): a recording replayed after another
runs on the heap the first one left, and its times drift. The core now leads Taffy on the fixtures' relayouts and
small changes and on the WPT pages' small changes, ties on their relayouts, and is behind on building them: its
documents still hold a third more than Taffy's (an era's room is about four times what its first layout wrote).

## What changed, one commit each

| commit | change | effect |
|---|---|---|
| `3605a15` | the timing and the `taffy` comparison build | the core unchanged |
| `350cff0` | a given size drops its limit from the layout cache's key | a stretched item reuses the layout its line was sized with: rows of a column laid out twice, not three times (whole relayouts −20 %) |
| `a88d027` | no content size under a definite contribution | a cell with a height no longer walks its subtree for its contribution |
| `1d36174` | a layout keyed by its containing block only when it reads it | a box without percentages has one cache entry for every containing block: deep 70 → 40 ms, text's whole relayout 5.9 → 0.58 ms |
| `c734a95` | intrinsic caches keyed by what they read | the same for contributions and content sizes (in the block axis, the inline space counts for boxes without a fixed width) |
| `0e3d5f6` | records and cache entries in chunks that never move | growing during the first layout and reserving the era (5×) no longer copy: first layouts −15 to −30 % |
| `5b16d7a` | box records of 128 bytes instead of 168 | a NaN baseline, margin sets in their own pool: every placement writes 40 bytes less |
| `335a7de` | the bench's pages recorded and replayed | the core unchanged; it showed 3.2 MB a document |
| `4926de5` | a small document holds little memory | first chunks that double, an era slack that follows the tree: 3,239 → 104 KB a WPT page, first layout of the Taffy fixtures 33.4 → 12.5 ms |

Each commit's message holds the core's six times before and after it.

## What remains

- **One change that moves most of the page.** Placement visits every moved box and reads its record again; a pure
  translation cannot shift absolute boxes by a delta without changing their last bits, so the exact path stays. The
  next step is relative positions in the retained nodes (absolute ones computed when read), which is a change to the
  document, the display list and hit-testing.
- **Stretched items laid out again.** An item stretched to its line is laid out again even when the stretched size
  equals its natural one, because its children's percentages become definite (Flexbox §9.8); skipping it needs the
  knowledge that no descendant reads that size.
- Taffy's caches return a layout computed without a known size when the known size equals its result; the core does
  not, since its definite and indefinite layouts can differ.

## Memory of a large document (2026-11-23)

`memory_of_a_large_document` (an ignored test: `cargo test -- --ignored --nocapture memory_of_a_large_document`) builds
a page of 2,401 nodes (400 paragraphs of five words) in one batch and reports what each store holds
(`UiDocument::heap_report`, test-only). Before: 10.9 MB, 4.6 KB a node, of which the styles 5.1 MB (808 bytes, kept
twice: committed and staged), the slots 1.1 MB (twice too), the layout's records 2 MB (the era's reservation, 350 KB
used), and pools reserved for an era as large as the tree whatever they held (9 times the layout entries used, 270 KB
of flex variants and 320 KB of measures for none).

- Each pool's era slack is now its own size (within 4 and the tree's), not the tree's: 10.9 to 10.1 MB, every
  zero-allocation test unchanged (an era still reserves its threshold and one more full layout).
- A batch's outputs (inserted ids, scene commands) past 1,024 entries and four times the next batch's need shrink to
  it: 9.5 MB once a second batch comes.

- One copy of the slots and styles: a batch edits them in place and journals each committed slot it touches and style
  it restyles, the first time; a commit forgets the journal, a rollback puts it back (the tests keep a second copy and
  check every rollback against it). The arena grows by doubling: at a batch's start, past a quarter of spare room (and
  what the host reserved), it gives the rest back past an eighth. 10.1 to 7.8 MB after the first batch, 9.5 to 6.0 MB
  once a second batch comes (2,542 bytes a node), every zero-allocation test unchanged.

Left: the styles, 808 bytes each, most of them the defaults; the records' era reservation (2 MB, 350 KB used).
