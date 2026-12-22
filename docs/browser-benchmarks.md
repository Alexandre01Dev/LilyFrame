# Unbound Browser on macOS: what was measured, and how

Every figure here comes from a run whose log was kept. Each table says what was compared, how, how many times, and
whether it can be quoted. Bad results are kept beside the good ones. The tests (right or wrong, not fast or slow) are in
[browser-tests.md](browser-tests.md).

| | |
|---|---|
| Machine | MacBook Pro, Apple M1 Pro, 8 cores, 16 GB, 3024 x 1964 screen at 120 Hz |
| System | macOS 27.0 (26A428), on mains unless said |
| Ours | Unbound Browser: LilyFrame (Rust), V8, one process for the window, one for each page, one Node process |
| "0.3.10" | the version installed on 2026-12-22 |
| "main" | LilyFrame `fef0355d`, 2026-12-22 (not installed yet) |
| Brave | 158.1.100.58 |
| Chromium | 152.0.7977.30, headless |

**Quote** says whether a table can go on the site as it is:

- **yes**: the same machine, both sides in the same session, the method written down;
- **with its date**: true for what was measured, but the other side was measured another day or on another build;
- **no**: one run only, a busy machine, or a method found faulty. To be measured again first.

## Memory

The sum of `footprint` (what macOS counts against a process) over all the processes of the browser, 21 s after it
started on one tab. Our total includes the page process kept ready for the next tab (27 to 36 MB). One run each,
2026-12-22, 17:53 to 17:56.

| Page (MB) | 0.3.10 | main | of which the page |
|---|---|---|---|
| example.com | 150 | **137** | 56 → 45 |
| en.wikipedia.org/wiki/Frog | 276 | **223** | 147 → 127 |
| react.dev | 287 | **201** | 184 → 107 |
| github.com/facebook/react | 272 | **222** | 159 → 127 |
| news.ycombinator.com | 157 | **140** | 59 → 48 |
| speedtest.net, at rest | 307 | **269** | 196 → 172 |
| youtube.com, home | 330 | **296** | 219 → 195 |

Quote: **no** (one run each). A core of the machine was also kept busy by a forgotten test during these runs; it changes
times, hardly memory.

The aims set for the project are not reached: 100 MB for light pages, 200 MB at the peak of a speed test.

Against other browsers, on the same machine but on other days and with other builds of ours:

| Page (MB) | Chromium 152 | WebKit, a bare window |
|---|---|---|
| example.com | 202 to 221 | 74 |
| en.wikipedia.org/wiki/Frog | 376 | 213 |
| react.dev | 548 | 182 |
| github.com/facebook/react | 407 to 474 | 262 |
| news.ycombinator.com | not measured | 81 |
| speedtest.net, at rest | 453 | 426 |
| youtube.com, home | not measured | 510 |

Quote: **with its date**. WebKit's column is a window with a web view and nothing around it, so it is not Safari. We use
less than Chromium on every page measured. We use more than bare WebKit on example.com, Wikipedia, react.dev and Hacker
News.

## The first picture of a page

Milliseconds from the press on a link to the first frame of the new page on the screen. A first visit has nothing kept
from the page; the network is the real one, so a figure moves by tens of milliseconds from one run to the next.

| Page (ms) | Ours, first | Brave, first | Ours, again | Brave, again |
|---|---|---|---|---|
| en.wikipedia.org/wiki/Frog | 842 to 934 | 197 | 71 | 58 |
| react.dev | 384 to 387 | 197 | 330 | 75 |
| github.com/facebook/react | 710 to 1801 | 949 | 99 | 109 |
| apple.com | 478 to 489 | 193 | 77 | 70 |
| developer.mozilla.org | 338 to 365 | 153 | 24 | 45 |
| news.ycombinator.com | 784 to 785 | 583 | 689 | 200 |

Quote: **no**. Brave was measured on a busy machine with another probe (the page's own paint times) than ours (the
frame's presentation). Brave is ahead on first visits, by 1.3 to 5 times. "Ours, again" is a picture kept from the last
visit; the page that answers the user comes 130 to 560 ms after the press.

What was changed since, each measured alone before and after:

| Change | Page | Before | After | Runs |
|---|---|---|---|---|
| The top of a long page is shown while the rest is compiled, and it is now long enough to be shown | Wikipedia | 732 to 799 | **387 to 496** | 3 |
| A page is shown before its web fonts | apple.com, from the HTML's arrival to the first frame | 336 | **248 to 309** | 1, then 4 |

"Before" in the first row is the whole page's first frame in the same three runs. Quote: **no** for the second row (one
run before).

A page is shown before its iframes' documents have come. Until `dc8d76f0` its first frame waited for each of them, one
after the other: an advertisement's slow server held the whole page. From the page opened to its first picture, median of
3 first visits each, builds of `6d112ab1` and `4e79c071` in turn (2026-12-22):

| Page (ms) | Waited for its iframes | Does not |
|---|---|---|
| lemonde.fr | 414 | **135** |
| 20minutes.fr | 181 | **90** |
| developer.mozilla.org, CSS | 91 | **62** |
| en.wikipedia.org/wiki/Frog | 241 | 219 |
| apple.com | **66** | 81 |

From the press to the first picture the network's own time adds to it and varies much: lemonde.fr 826 [703 to 967] then
722 [427 to 988], 20minutes.fr 652 then 555, apple.com 584 then 445, MDN 339 then 310, Wikipedia 793 then 776.

The same with the browser's window heard before its size is asked of macOS, and with a long page's top made again twice as
long when it is too short to be shown (builds of `6d112ab1` and `59085d5a`). From the HTML come whole to the first
picture, median of 3 first visits in new profiles [least to greatest], the two builds in turn:

| Page (ms) | Before | After |
|---|---|---|
| lemonde.fr | 617 [518 to 821] | **336** [285 to 360] |
| 20minutes.fr | 343 [254 to 365] | **286** [260 to 293] |
| apple.com | 381 [330 to 473] | **336** [259 to 422] |
| developer.mozilla.org, CSS | 341 [157 to 341] | **205** [201 to 392] |
| en.wikipedia.org/wiki/Frog (its top) | 215 [169 to 224] | 189 [168 to 230] |
| fr.wikipedia.org/wiki/France (its top; before, the whole page) | 1511 [1342 to 1728] | **610** [444 to 993] |

A long article shown by its top is whole later than when it is laid out at once: Wikipedia's Frog 969 against 820, France
2033 against 1804.

Tried and not kept: not waiting for the fonts at all while a page is compiled (it waits for them 40 ms at most, all
together). From the HTML to the first picture, median of 4 each: lemonde.fr 245 against 300, apple.com 236 against 263,
react.dev 245 against 265, but MDN 280 against 228 and GitHub 378 against 343, whose elements set in a late font are built
twice.

Tried and not kept: giving a long page to its process at the first 2,400 tags, before the rest of its HTML has come.
The page is known 10 to 90 ms sooner, and its first frame is not. From the press to the first frame, median of 3 first
visits each, the two ways in turn (2026-12-22, build of `509e2754`):

| Page (ms) | Whole HTML first | Begun at its top |
|---|---|---|
| en.wikipedia.org/wiki/Frog | **773** (its top shown at 422) | 794 (its top not shown) |
| fr.wikipedia.org/wiki/France | **1430** | 1493 |
| lemonde.fr | 714 | 704 |
| developer.mozilla.org, CSS | **298** | 336 |

A page's HTML came whole 5 to 95 ms after its 3,000th tag on this connection, which leaves too little to gain. A slow
connection was not measured.

Without the network (saved pages served from the machine), two builds of 2026-12-22, the time to the first frame:

| Page (ms) | Morning's build | Evening's build |
|---|---|---|
| apple.com | 309 | 285 |
| react.dev | 263 | 243 |
| github.com/facebook/react | 512 | 328 |
| developer.mozilla.org | 221 | 223 |
| en.wikipedia.org/wiki/Frog | 645 | 619 |
| news.ycombinator.com | 223 | 234 |

Quote: **with its date** (median of 4 runs, both builds in turn; the last pages did not gain).

## Scrolling

The page scrolls itself by 24 px a frame for 2.5 s, twice, and counts its own frames with `requestAnimationFrame`. The
screen draws 120 a second at most. Frames a second for the first and second pass, and the longest wait of the two.

| Page | 0.3.10 | main |
|---|---|---|
| en.wikipedia.org/wiki/Frog | 120, 117; 72 ms | 120, 119; **19 ms** |
| react.dev | 108, 120; 142 ms | 115, 120; **34 ms** |
| github.com/facebook/react | **120, 120; 20 ms** | 116, 116; 73 ms |
| youtube.com, results | 117, 102; 124 ms | 115, 102; 99 ms |

Quote: **no** (one run each). GitHub was worse on main in this run.

A YouTube film's page (52,000 elements once its comments are there), turned by the mouse wheel four times in a row, two
runs of each build:

| Build | Frames a second, scrolls 1 to 4 |
|---|---|
| 0.3.10 | 51, 46, 49, 40 and 54, 40, 38, 42 |
| main | 51, 28, 39, 38 and 42, 40, 38, 34 |

Quote: **no**. This is our weakest result. Half of the time lost is one script of 425 to 581 ms each time the scroll
reaches the end and the page adds comments; in a sample of the page's scripts, 58 % of the time was the page's own
JavaScript and 37 % our work for it. Brave has not been measured the same way yet.

Withdrawn: every earlier figure for this page (78 to 83 frames a second, 31 to 47, "0 frames", waits of 2.5 s). The tool
read two clocks that differ by 9 seconds on this machine (`CLOCK_MONOTONIC` goes on while the Mac sleeps,
`mach_absolute_time` does not).

## Scripts, WebGL, films, network

| What | Ours | Others | When | Quote |
|---|---|---|---|---|
| A list as Discord's, scrolled: instructions a frame | 64.4 M in 0.3.8, **18.7 to 19.0 M** in 0.3.10 | not measured | 21 or 22 December 2026 | with its date |
| WebGL aquarium, frames a second | 113 to 120 | not measured | kit 0.3.9, 21 or 22 December 2026 | with its date |
| Babylon.js, MapLibre and dreamnetwork.cloud's globe | 120 | not measured | kit 0.3.9, 21 or 22 December 2026 | with its date |
| PixiJS example | 63 | not measured | kit 0.3.9, 21 or 22 December 2026 | with its date |
| three.js examples | 49 to 74 | not measured | kit 0.3.9, 21 or 22 December 2026 | with its date |
| A 1080p film, instructions a second | 126 M | Brave 127 M | 21 or 22 December 2026 | with its date |
| The same, memory | 144 to 171 MB | Brave 198 to 203 MB | 21 or 22 December 2026 | with its date |
| 20 files of 1 MB with `fetch` | 1355 to 1477 ms in 0.3.9, **49 to 84** in 0.3.10 | Brave 46 to 65 | 21 or 22 December 2026 | with its date |
| Longest frame during that `fetch` | **8.8 to 10.1 ms** | Brave 9.3 to 38.8 ms | 21 or 22 December 2026 | with its date |
| speedtest.net while it runs, frames a second | 102 to 118 | Brave 124 to 132 | 21 or 22 December 2026 | with its date |

## Rules for a new figure

1. Nothing else runs: no build, no test. `ps -axo %cpu,etime,command | sort -rn | head` shows no process above a few
   percent. The Mac is on mains (on battery its fast cores slow down).
2. Both sides in the same session, in turn (A, B, A, B), three runs each at least; give the median and the range.
3. The same probe on both sides. What cannot be probed the same way is not compared.
4. CPU percentages are not compared: macOS changes the cores' speed. Count instructions instead.
5. One clock. On macOS use `mach_absolute_time` or the wall clock on both sides, never `CLOCK_MONOTONIC` with either.
6. A result worse than before is written down too.
