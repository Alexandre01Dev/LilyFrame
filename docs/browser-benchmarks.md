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
| "main" | LilyFrame `fef0355d`, 2026-12-22 (not installed yet); later builds are named where they are measured |
| Brave | 158.1.100.58 |
| Chromium | 152.0.7977.30, headless |

**Quote** says whether a table can go on the site as it is:

- **yes**: the same machine, both sides in the same session, the method written down;
- **with its date**: true for what was measured, but the other side was measured another day or on another build;
- **no**: one run only, a busy machine, or a method found faulty. To be measured again first.

## Memory

Against Brave 158.1 and the system's WebKit (macOS 27.0) in a bare window, on real pages and the real network, 2026-12-23,
02:19 to 02:48, on mains; source checks of a few seconds ran on the machine meanwhile, no other measure. For each page and each round the browser starts with a
new profile on that one page; 15 seconds later every process of it is measured and added up, then it is closed. Three
rounds, the three browsers in turn, windows of 1280 x 800. Ours is the build of `60f56dfc`; its total includes the page
process kept ready for the next tab (31 MB, given back after 20 seconds without input). MB, median of the three
[each round], the smallest in bold:

| Page | Ours | Brave (at least) | WebKit |
|---|---|---|---|
| example.com | 135 [135, 135, 136] | 183 [181, 183, 184] | **77** [77, 77, 77] |
| news.ycombinator.com | 141 [140, 141, 142] | 181 [178, 181, 183] | **82** [81, 82, 82] |
| developer.mozilla.org | 170 [169, 170, 170] | 219 [218, 219, 221] | **110** [110, 110, 111] |
| react.dev | 205 [204, 205, 205] | 285 [284, 285, 286] | **127** [126, 127, 127] |
| en.wikipedia.org/wiki/Frog | 237 [236, 237, 246] | 275 [273, 275, 275] | **154** [154, 154, 156] |
| github.com/facebook/react | 233 [150, 233, 233] | 364 [157, 364, 372] | **190** [188, 190, 191] |
| speedtest.net, at rest | **313** [311, 313, 315] | 333 [319, 333, 334] | 327 [326, 327, 332] |
| youtube.com, home | **313** [303, 313, 322] | 342 [339, 342, 343] | 332 [332, 332, 333] |

(GitHub's first round gave ours 150 and Brave 157 where the two others gave 233 and about 368: the page was probably not whole
that time. The cause was not looked for.)

- **What is added up.** For each process, the larger of two figures: what macOS counts against it (`footprint`, Activity
  Monitor's figure) and what the map of its memory says is written or swapped (`vmmap -summary`). The first alone is too low:
  macOS leaves out memory the allocator marked as free, and goes on leaving it out when the program writes there again,
  until the Mac runs short of memory. The second alone leaves out what belongs to the graphics.
- **Brave's column is a lower bound.** The system does not let the map of Brave's page processes be read: for those only the
  first figure is known. Ours and WebKit's are read whole.
- **Result.** Against Brave: 26 % less on example.com, 22 % on Hacker News and MDN, 28 % on react.dev, 14 % on Wikipedia's
  Frog, 36 % on GitHub, 6 % on speedtest.net, 8 % on YouTube. Against WebKit: 4 to 6 % less on the two heavy pages, and 43 to
  83 MB **more** on the six others. WebKit's column is a window with a web view and nothing around it: no address bar, no
  tabs, no settings; it is not Safari.
- **The project's aims are not reached**: 100 MB for a light page (135 here) and 200 MB for speedtest.net (313 at rest, its
  peak not measured).
- Quote: **with its date**, and with the three points above.

Method: `mem4.mjs`, one JavaScript file that starts the three browsers and reads the two system tools.

### Superseded: the same measured by `footprint` alone

**The two tables that follow understate ours: do not quote them.** They were written before the fault above was found: a
small program of ours held 53 MB while the system counted 43. They are kept because figures from them were given.

Against Brave 158.1 and the system's WebKit (macOS 27.0) in a bare window, on real pages and the real network, 2026-12-23,
00:57 to 01:24, on mains. For each page and each round the browser starts with a new profile on that one page; 15 seconds
later, every process of it is measured (`footprint`: what macOS counts against a process) and added up, then it is closed.
Three rounds, the three browsers in turn, windows of 1280 x 800. Ours is the build of `3522f9e3`; its total includes the
page process kept ready for the next tab (22 to 31 MB, given back after 20 seconds without input). MB, median of the three
[each round]:

| Page | Ours | Brave | WebKit |
|---|---|---|---|
| example.com | 107 [108, 106, 107] | 180 [180, 182, 179] | **71** [70, 71, 76] |
| en.wikipedia.org/wiki/Frog | 209 [180, 209, 232] | 275 [275, 278, 272] | **142** [141, 142, 153] |
| react.dev | 196 [196, 156, 196] | 284 [284, 283, 287] | **117** [115, 117, 119] |
| github.com/facebook/react | 175 [171, 209, 175] | 362 [362, 360, 367] | **174** [172, 174, 176] |
| news.ycombinator.com | 112 [112, 112, 140] | 155 [179, 155, 154] | **76** [76, 76, 76] |
| developer.mozilla.org | 133 [156, 132, 133] | 218 [219, 218, 217] | **103** [102, 103, 104] |
| speedtest.net, at rest | **257** [257, 256, 257] | 324 [324, 315, 325] | 307 [307, 307, 311] |
| youtube.com, home | **250** [213, 259, 250] | 351 [341, 351, 378] | 310 [291, 314, 310] |

Quote: **no**, for the reason above. As counted, we use 21 to 52 % less than Brave on the eight pages. Against
WebKit, less on the two heavy ones, as much on GitHub's, and 29 to 80 MB more on the five light ones. WebKit's column
is a window with a web view and nothing around it: no address bar, no tabs, no settings; it is not Safari.

The same, 45 seconds after the page was opened instead of 15 (01:37 to 01:56, two rounds; two checks of a source file, of
two seconds each, ran on the machine meanwhile). By then the spare page process has been given back. MB, [each round]:

| Page | Ours | Brave | WebKit |
|---|---|---|---|
| example.com | 81, 100 | 178, 179 | **70, 72** |
| en.wikipedia.org/wiki/Frog | 199, 152 | 261, 265 | **142, 143** |
| react.dev | 130, 161 | 275, 272 | **115, 115** |
| news.ycombinator.com | 86, 106 | 154, 179 | **77, 76** |

Quote: **no**. Our own spread (19 to 47 MB between two rounds) is what the system left out: 47, 11, 89 and 55 MB in the first
round, 1, 213, 5 and 1 in the second.

What ours is made of, on example.com, counted the new way: the program that drives the browser 27 to 28, its window 33,
the page 43, the page process kept ready 31.

The figures below are older ones.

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

The build of that evening (rounds 8 to 11, 2026-12-22, one run each, the same method): example.com **126**, Hacker News
**121**, speedtest.net **232**, GitHub 220; but Frog 243, react.dev 217 and youtube.com 299, more than in the column
"main". Quote: **no**. One run does not tell a gain from chance: these pages' figures move by 10 to 20 MB from one run to
the next.

V8's own memory on a YouTube film's page after three scrolls of the wheel, two runs of each browser, 2026-12-22 (MB):

| | Ours | Brave |
|---|---|---|
| Used, of what V8 holds | 230 of 286 to 290 | 194 to 240 of 268 to 287 |
| After a full collection | 185 of 191 | 185 to 201 of 188 to 206 |
| The page's process | 570 (61 of them its surfaces) | 633 to 666, without its graphics process |
| The page's process at rest | 442 | 637 to 669 |

The page's own objects are what fills the heap, in both: nothing was left to win in V8's settings. Quote: **no** (two
runs).

When macOS says it is short of memory (the first level, "warn"; forced here, twice, a tenth of a second apart), a page
on screen used to give its scripts' garbage back at once, all in one stop. It now does so in small steps, and the
graphics stores give back the pictures that are not on screen. 2026-12-23, four rounds in turn in one build, median
[range]; the page's process, dirty + swapped by `vmmap -summary`, before the warning and 5 seconds after, MB; the
longest time its scripts were stopped, ms:

| Page | | Before | After | Longest stop |
|---|---|---|---|---|
| An animation by script (local) | as before | 240 [231 to 245] | 158 [156 to 167] | 113 [94 to 133] |
| | in steps | 230 [230 to 232] | 157 [156 to 171] | **2.2** [2.0 to 2.2] |
| A YouTube film's page (online) | as before | 595 [511 to 661] | 510 [478 to 577] | 274 [248 to 321] |
| | in steps | 584 [569 to 594] | 496 [476 to 526] | **25** [14 to 37] |
| | in steps, pictures too | 644 [489 to 678] | 548 [469 to 550] | **20** [15 to 25] |
| 130 pictures, scrolled down (local) | in steps | 233 [229 to 235] | 210 [202 to 217] | 0 |
| | in steps, pictures too | 234 [230 to 240] | **153** [140 to 160] | 1.1 [1.0 to 3.0] |

The same memory comes back, without the stop. Scrolled back up at once, the page of pictures decodes two of them again,
6 to 14 ms each away from the page. On YouTube the pictures' part is within the spread: nothing is claimed for it there.

A page that always moves is asked for its garbage without any warning, every 45 seconds at most, and now only when there
is enough. No difference was seen: under an animation by CSS, with 194 MB of its scripts' objects held, the longest stop
after the first ten seconds was 2.6, 2.6 and 3.3 ms when asked every time, 9.2, 2.5 and 3.3 ms with the rule.
Quote: **with its date**.

**A window nobody ever saw** (2026-12-24). A page's process sometimes kept 47 MB more at rest: 2 runs of 18, then 5 of
5 of shorter ones, 45.4 to 47.5 MB at rest before and 88.5 to 93.6 after (a page of ours that makes and drops nodes in
blocks; the build of `kit-b30`; dirty + swapped by `vmmap -summary`). It was no leak. The window had been opened out of
sight and was never seen, so its page was never told to rest; thirty seconds after its start macOS's App Nap put the
window's process aside, and with a load of 110 to 146 on eight cores it had no processor time at all: three of the
page's four surfaces, 15.2 MB each, were on their way to it and none came back. App Nap's own log agrees with every run
from 02:18 to 03:00: the windows it took and did not let go are those of the runs that jumped. Such a window now counts
as covered after 20 seconds.

The same page before and after that change, ten pairs in turn (`FROGLIGHT_OCCLUDED=0` in the same build for "before"; six
blocks of 700 nodes, five seconds of rest after each; the page's process, dirty + swapped; `kit-opt-y`, with bench switches
in the kit). App Nap put the window aside once in each of the twenty runs. The load was high, 26 to 137 on eight cores: it
is what made the jump, and no time is quoted.

| | Runs that jumped | The page at its most | The page at the end |
|---|---|---|---|
| before | 7 of 10 | **86.8 to 95.3 MB** (43.5 to 61.7 in the three others) | 42.7, 47.5 and 61.7 MB in those three |
| after | **0 of 10** | 41.4 to 47.6 MB | **25.0 to 29.8 MB** |

(A run that jumps stops there: it has no end to compare.) A comparison with a build of before has to set `FROGLIGHT_OCCLUDED=0`.

A covered window keeps the last picture of its page, for the moment it is seen again: without it there was the page's
colour alone until the next frame, 2 to 45 ms on a page of one line and 15 to 140 ms on Wikipedia's "Web browser" (ten
returns each, through another tab, load 15 to 21). That picture is lent to the system meanwhile. One surface of 2560 x
1552 held by a second process, its maker having let go of it, `footprint` of the two processes, one run:

| | The page | The window |
|---|---|---|
| Before the surface | 12 | 12 |
| Kept | 29 | 14 |
| Kept, lent (`IOSurfaceSetPurgeable`, volatile) | 14 | 14 |
| Taken back | 29, the picture whole | 14 |

What is not checked: the session was locked while this was made, so a real window covered, then seen again, was only
checked by the tests of its parts. A comparison with a build of before 2026-12-24 whose window opens out of sight needs
`FROGLIGHT_OCCLUDED=0`: from 20 seconds on, the newer one rests as a covered window does. Quote: **no** (one machine,
under load).

Against other browsers, on the same machine but on other days and with other builds of ours, before the table of
2026-12-23 above, which replaces it:

| Page (MB) | Chromium 152 | WebKit, a bare window |
|---|---|---|
| example.com | 202 to 221 | 74 |
| en.wikipedia.org/wiki/Frog | 376 | 213 |
| react.dev | 548 | 182 |
| github.com/facebook/react | 407 to 474 | 262 |
| news.ycombinator.com | not measured | 81 |
| speedtest.net, at rest | 453 | 426 |
| youtube.com, home | not measured | 510 |

Quote: **no**, the newer table instead.

## The first picture of a page

Against Brave 158 and the system's WebKit (macOS 27.0) in a bare window, on real pages and the real network, 2026-12-23,
00:43 to 00:56, on mains. Each starts with a new profile and opens seven pages one after the other in one tab (first
visit), then all of them again (second visit); each page is left 5 seconds; three rounds, the three in turn, windows of
1280 x 800. Ours is the build of `3522f9e3`. Milliseconds from the address being asked, median of the three [least to
greatest]:

| Page | Ours, HTML come | Ours, first picture | Brave, HTML come | Brave, first paint | WebKit, HTML come | WebKit, first paint |
|---|---|---|---|---|---|---|
| **First visit** | | | | | | |
| en.wikipedia.org/wiki/Frog | 272 | **419** [363 to 455] | 527 | 820 [759 to 880] | 231 | 571 [464 to 625] |
| react.dev | 110 | **312** [266 to 316] | 181 | 402 [357 to 448] | 183 | 379 [269 to 382] |
| github.com/facebook/react | 865 | 1072 [1069 to 1082] | 438 | **963** [723 to 1203] | 788 | 1048 [853 to 1557] |
| www.lemonde.fr | 230 | 429 [402 to 439] | 187 | **370** [360 to 379] | 179 | 410 [391 to 508] |
| www.apple.com | 170 | 356 [354 to 386] | 197 | 516 [385 to 647] | 166 | **262** [205 to 327] |
| developer.mozilla.org | 171 | 342 [332 to 357] | 216 | 421 [399 to 443] | 151 | **267** [224 to 287] |
| news.ycombinator.com | 586 | 784 [751 to 822] | 584 | 813 [803 to 823] | 522 | **732** [702 to 1067] |
| **Second visit** | | | | | | |
| en.wikipedia.org/wiki/Frog | 62 | **83** [71 to 208] | 54 | 285 [183 to 387] | 48 | 216 [211 to 224] |
| react.dev | 45 | 161 [138 to 190] | 46 | **150** [140 to 159] | 63 | 171 [154 to 191] |
| github.com/facebook/react | 75 | **109** [96 to 129] | 77 | 290 [280 to 299] | 83 | 179 [176 to 210] |
| www.lemonde.fr | 64 | **148** [85 to 275] | 69 | 318 [219 to 416] | 61 | 200 [199 to 202] |
| www.apple.com | 10 | **79** [66 to 92] | 17 | 153 [115 to 191] | 29 | 101 [82 to 167] |
| developer.mozilla.org | 7 | **32** [28 to 41] | 9 | 122 [119 to 126] | 14 | 47 [46 to 59] |
| news.ycombinator.com | 174 | 201 [181 to 242] | 175 | 260 [251 to 270] | 174 | **191** [182 to 219] |

The network is most of a first visit and differs from one visit to the next. The part each is answerable for, from the
HTML's arrival to the first picture (difference of the two medians above, first visit):

| Page (ms) | Ours | Brave | WebKit |
|---|---|---|---|
| en.wikipedia.org/wiki/Frog | **147** | 293 | 340 |
| react.dev | 202 | 221 | **196** |
| github.com/facebook/react | **207** | 525 | 260 |
| www.lemonde.fr | 199 | **183** | 231 |
| www.apple.com | 186 | 319 | **96** |
| developer.mozilla.org | 171 | 205 | **116** |
| news.ycombinator.com | **198** | 229 | 210 |

How to read it:

- Ours ends at the frame given to the window; the two others end at the page's own `first-contentful-paint`. None counts
  the time the screen takes. Brave has its ad blocker, as it is installed. WebKit's window has nothing around it: it is
  not Safari, and does less than the two browsers.
- On a second visit ours first shows the picture kept from the last one, when the HTML and its files are the same. The
  page that answers the user takes its place at 409 (Wikipedia), 161 (react.dev), 206 (GitHub), 275 (Le Monde), 129
  (Apple), 99 (MDN) and 223 (Hacker News): later than WebKit's first paint on the seven pages but react.dev, later than
  Brave's on Wikipedia and react.dev.
- Three rounds are few: a difference under 50 ms says nothing.

Quote: **with its date**. On a first visit we are ahead of Brave on five pages of seven, and of WebKit on two; the evening
before, with the build of `5a06d1ec`, Brave was ahead on five.

The evening before, against Brave only, 2026-12-22, 20:19 to 20:29. Both browsers start with a new profile
and open the pages one after the other in one tab (first visit), then all of them again (second visit); three rounds,
the two browsers in turn, windows of 1280 x 800. Ours is the build of `5a06d1ec`. Milliseconds, median of the three
[least to greatest]:

| Page | Ours, HTML come | Ours, first picture | Brave, HTML come | Brave, first paint |
|---|---|---|---|---|
| **First visit** | | | | |
| en.wikipedia.org/wiki/Frog | 298 | **471** [428 to 480] | 662 | 847 [783 to 1660] |
| github.com/facebook/react | 437 | **728** [693 to 791] | 860 | 1183 [846 to 1411] |
| developer.mozilla.org | 169 | 378 [362 to 413] | 171 | **343** [323 to 351] |
| www.lemonde.fr | 220 | 472 [449 to 480] | 229 | **423** [407 to 446] |
| www.apple.com | 170 | 378 [374 to 422] | 191 | **323** [283 to 335] |
| react.dev | 186 | 481 [413 to 491] | 142 | **371** [347 to 439] |
| news.ycombinator.com | 694 | 900 [818 to 921] | 561 | **795** [783 to 810] |
| **Second visit** | | | | |
| en.wikipedia.org/wiki/Frog | 56 | **79** [63 to 83] | 52 | 224 [211 to 387] |
| github.com/facebook/react | 78 | 260 [240 to 266] | 82 | 276 [227 to 291] |
| developer.mozilla.org | 2 | **23** [21 to 26] | 6 | 139 [135 to 159] |
| www.lemonde.fr | 68 | **78** [76 to 88] | 70 | 207 [206 to 220] |
| www.apple.com | 46 | **98** [51 to 135] | 13 | 158 [119 to 179] |
| react.dev | 45 | **124** [106 to 230] | 49 | 147 [143 to 159] |
| news.ycombinator.com | 167 | **174** [170 to 180] | 172 | 255 [243 to 258] |

How to read it:

- Both are counted from the address being asked. Ours ends at the frame given to the window, Brave's at its own
  `first-contentful-paint`. Neither counts the time the screen takes. Brave has its ad blocker, as it is installed.
- The network is most of a first visit, and differs from one visit to the next: Wikipedia and GitHub answered Brave
  later. From the HTML to the first picture, the part each browser is answerable for: Wikipedia 173 (ours) and 185
  (Brave), GitHub 291 and 323, Hacker News 206 and 234, MDN 209 and 172, Le Monde 252 and 194, react.dev 295 and 229,
  Apple 208 and 132.
- Wikipedia's first picture is the top of the article; the whole of it is laid out at 784.
- Our second visit first shows the picture kept from the last one, when the HTML and its files are the same. The page
  that answers the user takes its place at 440 (Wikipedia), 260 (GitHub), 112 (MDN), 250 (Le Monde), 163 (Apple), 191
  (react.dev) and 234 (Hacker News).
- Brave's largest paint, when it is later than its first: MDN 703 then 515, Apple 459 then 255, Le Monde 507, GitHub 1315.

Quote: **with its date**. On a first visit neither browser is ahead everywhere: we are on two pages of seven, Brave on
five, by 10 to 30 %. On a second visit our picture is there first on the seven pages. Three rounds are few: a
difference under 50 ms says nothing.

The figures this table replaces (0.3.10 and the builds of that afternoon, Brave measured on a busy machine) had Brave
ahead by 1.3 to 5 times on first visits: Wikipedia 842 to 934 against 197, react.dev 384 against 197, Apple 478 against
193, MDN 338 against 153, Hacker News 784 against 583, GitHub 710 to 1801 against 949. Quote: **no**.

What was changed since, each measured alone before and after:

| Change | Page | Before | After | Runs |
|---|---|---|---|---|
| The top of a long page is shown while the rest is compiled, and it is now long enough to be shown | Wikipedia | 732 to 799 | **387 to 496** | 3 |
| A page is shown before its web fonts | apple.com, from the HTML's arrival to the first frame | 336 | **248 to 309** | 1, then 4 |

"Before" in the first row is the whole page's first frame in the same three runs. Quote: **no** for the second row (one
run before).

A page is drawn before its scripts start, also when its window says how it shows it only while the first frame is being
laid out (2026-12-24). That frame was laid out for nobody and not drawn, and the page's scripts started at the next turn, before
anything was: 0.4 s on GitHub. It is a race between two programs, so it is counted, not timed. Of the 96 visits of a round of
eight sites (two builds, load 6 to 20), 12 lost it: the second visit of Hacker News 6 times out of 6, of GitHub 2 out of 6; of 135
visits with the machine under load (86 to 130), none did. In a window of ours whose word is held back until the page has begun
(`native/unbound-electron/test/first-frame.test.cjs`), 0 frames were drawn before the scripts in 8 runs out of 8 (`d291107e`,
`6908e4bb`, `12689016`), and 1 in 3 out of 3 with the change. Quote: **no**, what it gains on a real visit was not timed.

When the first frame is laid out and the window has still said nothing, a page to be seen in it waits for that before its scripts
start, 100 ms at most, and no longer than until it says anything, that nobody sees the page too. A page in the background or in no
window does not wait. With the word given only once the frame was laid out (the same test's page, changed by hand), nothing was on
screen before the scripts in 3 runs out of 3 without the wait, and the page was in 3 out of 3 with it, 11 to 30 ms after the frame
was laid out (machine under load). The price: a window that says nothing holds a page's scripts back 100 ms, once. Quote: **no**.

Open: in one visit of GitHub of those 96 (`6908e4bb`, its third round) the window's word came more than 230 ms after the page was
known, where it takes 20 to 45 ms. What held it is not known, the visit was not traced. Past 100 ms the wait above does not help:
that page's first picture still comes after its scripts.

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

The same again with a page's styles shared by the elements that have the same ones, its text measured by pairs of
letters read once, and the process of a page made ahead having drawn a frame before the page comes (builds of
`fef0355d` and `5a06d1ec`). From the HTML come whole to the first picture, median of 3 first visits in new profiles
[least to greatest], the two builds in turn, on a busy machine (load 14 to 18), 2026-12-22:

| Page (ms) | Before | After |
|---|---|---|
| developer.mozilla.org, CSS | 213 | **146** [137 to 160] |
| react.dev | 252 | **206** |
| lemonde.fr | 263 | **232** |
| fr.wikipedia.org/wiki/France (its top) | 397 | **356** |
| apple.com | 254 | 252 [189 to 347] |
| en.wikipedia.org/wiki/Frog (its top) | 170 | 173 |

The whole of a long article is there sooner too, from the press: France 1570 then 1208, Frog 767 then 675.

What a change gives alone, without the network nor the scripts: a saved page read, matched with its style sheets and
made into boxes ("made"), then laid out ("laid out"), in a process that opens it for the first time. Three builds in
turn, three rounds, the median in milliseconds; 2026-12-22, 21:55, load 8 to 10. "Before" is the build before the pages'
styles were shared by the elements alike, then the build with it (`5a06d1ec`), then the one of `644d9c49`:

| Page | Made, before | `5a06d1ec` | `644d9c49` | Laid out, before | `5a06d1ec` | `644d9c49` |
|---|---|---|---|---|---|---|
| fr.wikipedia.org/wiki/France | 724 | 512 | **499** | 389 | 329 | **327** |
| en.wikipedia.org/wiki/Frog | 312 | 251 | **251** | 186 | 162 | **154** |
| lemonde.fr | 151 | 136 | **117** | 58 | 49 | **40** |
| github.com/facebook/react | 127 | 120 | **116** | 47 | 44 | **32** |
| youtube.com, home | 114 | 108 | 112 | 1.7 | 1.3 | 1.4 |
| react.dev | 101 | 98 | **83** | 35 | 33 | **27** |
| apple.com | 67 | 59 | **57** | 17 | 16 | **12** |
| developer.mozilla.org, CSS | 51 | 36 | **35** | 41 | 38 | **27** |
| news.ycombinator.com | 14 | 11 | **11** | 22 | 20 | **14** |

(YouTube's HTML is nearly empty: its scripts make the page; reading its style sheets is what takes the time.) Command:
`FROGLIGHT_BENCH=6 froglight --batch <plan> --size 1280x800`, the plan naming the saved pages. Quote: **yes**.

The three rounds after it. A page's rules are found by the name they ask for, and a declaration is read once for all the
elements it applies to (`88e80160`); long style sheets are read in pieces on several cores (`4daf695f`). The same pages and
command, three builds in turn, five rounds, the median in milliseconds of a page made; "again" is the same page opened
once more by the same process. 2026-12-22, 23:05 to 23:09, on mains, load 6 to 13. Instructions are those of the process
for the page opened again, in millions: they do not depend on what else the machine does.

| Page | First, `644d9c49` | `88e80160` | `4daf695f` | Again, `644d9c49` | `88e80160` | `4daf695f` | Instructions, `644d9c49` | `4daf695f` |
|---|---|---|---|---|---|---|---|---|
| fr.wikipedia.org/wiki/France | 495 | 463 | **481** | 450 | 412 | **413** | 4130 | **3768** |
| en.wikipedia.org/wiki/Frog | 262 | 245 | **250** | 173 | 158 | **158** | 1636 | **1472** |
| lemonde.fr | 132 | 98 | **89** | 100 | 87 | **79** | 984 | **793** |
| github.com/facebook/react | 110 | 89 | **91** | 103 | 77 | **69** | 1447 | **909** |
| youtube.com, home | 109 | 105 | **63** | 108 | 104 | **62** | 1192 | **876** |
| react.dev | 85 | 58 | **58** | 64 | 37 | **36** | 2153 | **1431** |
| apple.com | 56 | 50 | **49** | 56 | 49 | **47** | 678 | **551** |
| developer.mozilla.org, CSS | 36 | 33 | **34** | 26 | 24 | **24** | 269 | **243** |
| news.ycombinator.com | 11.3 | 10.2 | **10.5** | 9.6 | 9.2 | **9.1** | 88 | **81** |

The last round gains on YouTube, Le Monde, GitHub and Apple, whose sheets are long; not on France, Frog, MDN and Hacker
News, within what one round differs from the next. Laying a page out did not change. The pictures of the nine pages, at
their top and 2,400 px lower, differ from those of the build before no more than two drawings of one build do (0.35 % of
the points at most, the scroll bar fading). Quote: **yes**.

Did the layout work of the same night (frames in columns, fixed boxes, baselines: `37842a76`) slow these pages down? No.
The same nine saved pages, the build before it and the build with it in turn, five rounds, on mains, the median in
milliseconds. The machine had other work (a load of about 4.5), so the two columns compare with each other only:

| Page | First opening | Second opening | Laying it out again |
|---|---|---|---|
| fr.wikipedia.org/wiki/France | 491, 502 | 411, 412 | 317.5, 314.3 |
| en.wikipedia.org/wiki/Frog | 246, 225 | 157, 159 | 110.5, 109.5 |
| www.lemonde.fr | 110, 104 | 79.9, 79.2 | 32.1, 32.3 |
| github.com/facebook/react | 84, 80 | 70.6, 70.1 | 25.0, 25.3 |
| youtube.com, no film listed | 66, 63 | 61.9, 63.0 | 1.4, 1.3 |
| react.dev | 56, 58 | 35.4, 35.5 | 22.4, 22.1 |
| www.apple.com | 48, 49 | 47.2, 46.4 | 9.0, 8.9 |
| developer.mozilla.org, CSS | 35, 34 | 24.1, 24.0 | 18.8, 18.9 |
| news.ycombinator.com | 10.8, 10.5 | 9.1, 9.1 | 9.5, 9.5 |

The instructions of the second opening differ by less than 1 %. Quote: **no** (it only shows that nothing was lost).

**Corrected on 2026-12-22.** An earlier version of this table gave far smaller times for react.dev, GitHub, Apple, MDN,
Le Monde and Hacker News (22 ms for react.dev, 22 ms for GitHub). Those saved pages had been opened without their style
sheets: `/x.css` was looked for at the root of the folder of the whole recording, not of the site it came from. The
pages are now saved with each address naming its file, and have the elements the live pages have (2,040 for react.dev,
2,144 for GitHub, 3,570 for Le Monde, 57,197 for France). The figures taken on the live pages, and the comparisons with
Brave, were never concerned.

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

Without the network (saved pages served from the machine), two builds of 2026-12-22, the time to the first frame. **Not
to quote**: these pages too were opened without their style sheets (see the correction above):

| Page (ms) | Morning's build | Evening's build |
|---|---|---|
| apple.com | 309 | 285 |
| react.dev | 263 | 243 |
| github.com/facebook/react | 512 | 328 |
| developer.mozilla.org | 221 | 223 |
| en.wikipedia.org/wiki/Frog | 645 | 619 |
| news.ycombinator.com | 223 | 234 |

Median of 4 runs, both builds in turn; the last pages did not gain.

## The letters of a first picture

macOS draws each letter the first time a page shows it, at its size and its quarter of a pixel, and a first picture has
several hundred of them. They were drawn one by one, on one core. They are now asked for together before the picture is
made: drawn on several cores, then sent to the graphics card a row at a time.

The time to make the first picture's shapes ("quads made"), on saved pages without the network, 2026-12-22, 22:50. The
three builds in turn, five rounds, the median [the least] in milliseconds, then millions of instructions of the process:

| Page | Before (`5a06d1ec`) | Rounds 8 to 10, letters one by one | Letters together |
|---|---|---|---|
| fr.wikipedia.org/wiki/France | 61.1 [55.5], 490 M | 55.9 [51.4], 488 M | **32.1** [30.5], 419 M |
| en.wikipedia.org/wiki/Frog | 58.2 [55.7], 494 M | 54.9 [52.2], 494 M | **38.0** [36.6], 618 M |
| github.com/facebook/react | 47.6 [44.8], 435 M | 46.8 [44.7], 433 M | **28.9** [27.5], 387 M |
| developer.mozilla.org | 45.4 [40.6], 317 M | 39.7 [37.6], 318 M | **25.8** [24.3], 284 M |
| www.apple.com | 40.6 [27.0], 336 M | 26.6 [26.2], 329 M | 26.1 [24.9], 457 M |
| www.lemonde.fr | 39.7 [28.9], 269 M | 28.9 [26.0], 255 M | **20.7** [19.6], 162 M |
| news.ycombinator.com | 32.0 [21.9], 142 M | 20.4 [18.6], 135 M | **10.2** [8.1], 105 M |
| react.dev | 24.5 [23.2], 439 M | 24.8 [22.1], 439 M | **14.3** [13.6], 305 M |
| youtube.com, no film listed | 0.3 | 0.3 | 0.3 |

Apple does not gain, and it and Frog take more instructions than before, spread over several cores. Laying the pages out
takes the same time in the three builds. The first build's times are the least steady (Apple 27 to 41). A check of the
code was compiled beside this measure for about a minute of its four. Quote: **with its date**, as a time of this one
step, not of a page's opening.

**Corrected on 2026-12-22.** The first version of this table (Frog 15.1 then 7.8, react.dev 12.8 then 13.0) was of the
same pages opened without their style sheets, as the table of saved pages above. The pictures of the two builds, compared
on the pages as they are, at their top and 2,400 px lower: the same but for the page's scroll bar, which is fading when
the picture is taken and differs as much between two runs of one build (99.8 % of the pixels at least).

## From one lot to the next: 55eb1441 and ab7d54bc

Between the two are about three hundred commits, most of them for the layout's fidelity: the question was what they cost.
Saved pages without the network, both builds in turn, two rounds, 2026-12-23, 17:58. Before, then after:

| Page | Opened, ms | Laid out, ms | Opened, M instructions | Laid out, M instructions |
|---|---|---|---|---|
| Wikipedia, Frog, first visit | 253.4, 229.4 | 137.7, 131.9 | 2,024, 2,016 | 1,730, 1,732 |
| the same, second visit | 160.2, 165.2 | 97.5, 97.0 | 1,508, 1,519 | 1,153, 1,161 |
| react.dev, first | 68.0, 60.1 | 25.4, 24.5 | 449, 452 | 402, 383 |
| the same, second | 37.9, 39.7 | 21.1, 20.9 | 1,187, 1,157 | 785, 711 |
| github.com/facebook/react, first | 88.7, 80.9 | 32.1, 29.8 | 2,809, 2,850 | 951, 762 |
| the same, second | 77.9, 75.8 | 24.8, 23.1 | 1,129, **1,302** | 310, 268 |
| news.ycombinator.com, first | 12.6, 11.9 | 14.2, 13.7 | 91, 90 | 196, 196 |
| www.apple.com, first | 56.3, 54.5 | 13.2, 12.8 | 575, 580 | |
| developer.mozilla.org, first | 43.5, 33.7 | 28.8, 28.1 | 296, 290 | 332, 328 |
| youtube.com, home, first | 73.3, 75.3 | | | |
| Wikipedia, France, first | 565.3, 506.1 | 295.9, 297.9 | 4,366, 4,404 | |
| www.lemonde.fr, first | 128.0, 107.3 | | | |

Laying out costs no more than before, and a fifth less on GitHub. GitHub's second visit takes 15 % more instructions to
open: not explained. Quote: **no**. Two rounds, on a machine in use (load average 124 at times): the instructions can be
compared, the times cannot.

## Laying out text

**A slowdown caught before it was pushed.** The layout batch that brought the WPT to 91.9 % (`2c40a130`) made laying out
saved pages 3 to 18 % dearer in instructions. The comparison of the two builds, run before each push, showed it, and the
batch was held. Two causes, both in the walk over a line's letters: a check for spacing and joined scripts on every
letter, and a look ahead of five letters kept by copying. Plain text now takes a short way that skips both, and the look
ahead is a ring that nothing moves. The result is cheaper than what it replaces.

Saved pages with their style sheets, no network, 1280 x 800, `kit-b14` (`60f56dfc`) against `kit-b17` (`5a6bd867`), builds in
turn, median of 3 rounds, 2026-12-23 06:02, Mac on mains but busy (load average above 30: **the milliseconds are rough,
the instructions are not**). Laying out the page once it is open, the second time in the same process:

| Page | Before, M instructions | After | |
|---|---|---|---|
| fr.wikipedia.org/wiki/France | 4,022 | 3,485 | -13 % |
| en.wikipedia.org/wiki/Frog | 1,345 | 1,131 | -16 % |
| react.dev | 1,009 | 867 | -14 % |
| www.lemonde.fr | 379 | 354 | -7 % |
| github.com/facebook/react | 257 | 246 | -4 % |
| developer.mozilla.org | 217 | 208 | -4 % |
| www.apple.com | 89 | 85 | -4 % |
| news.ycombinator.com | 109 | 108 | -1 % |
| youtube.com, no film listed | 12 | 12 | 0 |

Not everything is cheaper: the first layout of GitHub takes 3 to 13 % more (1,023 to 1,055 in one run of the comparison, 953
to 1,074 in the other), and compiling a page takes 0 to 4 % more instructions, for the properties that are now followed.

The next batch (`7d5c550b`: pages without a doctype, absolute boxes among lines) cost nothing that this comparison can see:
the same nine pages, 3 rounds, 07:22 the same day, laying out within 1 % on eight of them and 1 to 15 % less on GitHub and
react.dev, opening within 1 % but for the first opening of Frog (+3 %) and GitHub (-2 %).

The three batches after it brought the WPT from 92.5 to 94.6 %. The same comparison before each push, 2026-12-23, on a busy
Mac (load average 30 to 139), M instructions, laying out the page again once open:

| Page | `7d5c550b` to `8634659c` | `8634659c` to `14be8ef3` | `14be8ef3` to `55eb1441` |
|---|---|---|---|
| fr.wikipedia.org/wiki/France | 3,490 to 3,497 | 3,496 to 3,570 | 3,569 to 3,565 |
| en.wikipedia.org/wiki/Frog | 1,128 to 1,133 | 1,131 to 1,154 | 1,155 to 1,153 |
| react.dev | 917 to 976 | 912 to 994 | 925 to 966 |
| www.lemonde.fr | 355 to 356 | 355 to 360 | 360 to 360 |
| github.com/facebook/react | 245 to 246 | 247 to 247 | 247 to 248 |
| developer.mozilla.org | 209 to 211 | 210 to 211 | 210 to 211 |
| news.ycombinator.com | 108 to 109 | 108 to 110 | 110 to 110 |
| www.apple.com | 85 to 86 | 86 to 86 | 87 to 86 |

react.dev varies by 5 to 9 % from one run to the next with the same program: its scripts do not do the same work each time.
**The middle batch is about 2 % dearer on the long pages.** Built apart, one tree after the other with the same drawing
library, its columns and anchors account for 0.4 % (France) to 0.6 % (Frog), spread over them with no single cause;
the rest comes with the batch's other changes and was not separated. It was kept for the 334 pages of the WPT it won.
Opening a page took about 1 % more instructions with the first of the three, and the same as before with the other two.

The core alone (`cargo test --release --lib perf_tests -- --ignored`, one core, no window), 1,000 blocks of prose with
links: first layout 49.3 to 23.2 ms, a whole relayout 44.8 to 19.5 ms, 97.0 to 47.2 G instructions. Plain text: 69.0 to
44.7 ms, 0.86 to 1.00 ms, 12.9 to 10.7 G.

### A long page of which one thing changes (2026-12-24)

What a layout computes is kept for the next ones, and what a change replaces stayed in the same lists until one of them
held three times the first layout's. Then everything was dropped, and the next layout went through the whole page again:
every fifth or sixth change, on a page where one block alone had moved. Now what nothing can use any more is taken out of the
lists between two layouts, and the rest moved down.

The layout alone, without a browser (release build of `lilyframe-ui`, one process per run, one run, instructions read by
`proc_pid_rusage`). Before is `e8d84f80`, after is `d1e9a22d` with the change: other changes came between the two. One
thing is given another width at each turn. No time is quoted; the machine was busy (load above 30).

| | One turn, median | The worst turn | All the turns | Boxes computed in a turn | The lists at most |
|---|---|---|---|---|---|
| 40,000 blocks of a text, 30 turns, before | 132 M | 1,181 M | 10,234 M | 5 to 80,003 | 40.0 MB |
| after | 131 M | **224 M** | **4,668 M** | **5** | 40.0 MB |
| A table of 1,500 rows, 60 turns, before | 36 M | 495 M | 6,730 M | 1,505 to 10,503 | 9.0 MB |
| after | 36 M | **53 M** | **2,341 M** | **1,505** | 9.0 MB |
| A table of 6,000 rows, 60 turns, before | 145 M | 1,978 M | 27,000 M | 6,005 to 42,003 | 36.1 MB |
| after | 145 M | 2,060 M, once | **11,288 M** | 6,005, 42,003 once | 36.1 MB |

The large table still had one whole layout of the sixty: it was made by pieces, a thousand rows at a time, and had grown
threefold since the last one. (No longer: the next section.) What a turn costs at its median did not move: it still goes
through every row and every block, changed or not.

A first try compacted later, when the lists together held their old ceiling: as fast, but 54.9 MB instead of 36.1 on the large
table and 45.0 instead of 40.0 on the blocks. It was not kept. Quote: **with its method**, as a measure of the layout, not of a page
in the browser.

### A page that grows (2026-12-24)

What a page's layouts may keep was set by the first of them, so a page made by pieces was laid out whole again each time it
had grown threefold: at 100 comments, the 20 that came next cost the layout of the 100 too. Now a page that has more boxes than
it began with may keep more, for each of them as much as one of the first held, three times, and never more than 512 bytes and 8
entries, three times: few boxes that hold much make no room for many. Boxes taken out make none.

The same method as above, before being `04cdaecd` and after the same with the change. The comments are made boxes (18 of them
to a comment), 20 added at a time.

| | | Before | After |
|---|---|---|---|
| 20 more comments, 100 there | instructions | 150.5 M | **34.7 M** |
| | boxes computed | 1,803 | **363** |
| 20 more, 40 to 2,000 there | instructions | not measured | 31.8 to 38.1 M |
| A table of 6,000 rows made by pieces | instructions | 3,037 M | 2,763 M |
| Then one thing changed, 60 turns | the worst turn | 2,060 M | **210 M** |
| | all of them | 11,288 M | 9,963 M |
| | the lists at most | 36.1 MB | 27.9 MB |
| A table of 1,500 rows, 60 turns | the worst turn | 53 M | 52 M |
| | all of them | 2,341 M | 2,480 M |
| | the lists at most | 9.0 MB | 7.0 MB |
| 40,000 blocks made by pieces | instructions | 6,470 M | 4,736 M |
| Then one thing changed, 30 turns | the worst turn | 224 M | 223 M |
| | all of them | 4,668 M | 4,581 M |
| | the lists at most | 40.0 MB | 44.6 MB |

The price: the 40,000 blocks' lists reach 4.6 MB more before they are compacted, and the small table's turns cost 6 % more
together, compacted oftener. Quote: **with its method**, as a measure of the layout, not of a page in the browser.

### What a new box costs (2026-12-24)

How narrow and how wide a text may be was found by laying its lines out as if they were kept. Now they are only measured, and the
plain words of the narrowest width are read once, without a copy of where the reading stands for each. Two smaller things: a walk
that looks for a box's positioned children no longer works out the whole style of the others, and a margin of 0 is not rounded.

The same method and pages as above, before being the build with the section above, one run.

| | Before | After |
|---|---|---|
| 20 more comments, 40 there | 31.8 M | **24.1 M** |
| 100 | 34.7 M | **27.0 M** |
| 200 | 32.2 M | **24.3 M** |
| 400 | 32.7 M | **24.9 M** |
| 1,000 | 34.6 M | **26.7 M** |
| 2,000 | 38.1 M | **29.9 M** |
| A table of 6,000 rows made by pieces | 2,763 M | 2,482 M |
| Then one thing changed, 60 turns | 9,963 M | 9,977 M |
| 40,000 blocks made by pieces | 4,736 M | 4,528 M |
| Then one thing changed, 30 turns | 4,581 M | 4,298 M |

The boxes computed are the same (363 for 20 comments), and so is what the lists hold. Quote: **with its method**, as a measure of
the layout, not of a page in the browser.

### Rows moved in a long table (2026-12-24)

When a script put an element's children in another order, everything under that element was styled and built again: one row
moved to the top of 6,000 cost as much as the table. The same happened when rows were taken out at one end and others put in at
the other. Now as many children as are still in the order they were in keep what they have, and only the others are built.

A page of ours with a table of 6,000 rows in one body, a change each second for 12 s, then the median turn of a run. Three runs of
each build in turn, a local page, load 11 to 48. Before is `ec4179b2`, after is the same with this change alone. Instructions of
the page's process in millions (its scripts and its pictures in them), and the time from the end of the script to the second
frame after it, the median [least to greatest] of the three runs:

| | Before | After |
|---|---|---|
| The last row put first | 6,615 M [6,057 to 7,198]; 666 ms [565 to 967] | **328 M** [324 to 485]; **45 ms** [40 to 47] |
| 200 rows taken out at the start, 200 new ones at the end | 2,434 M [2,314 to 2,775]; 576 ms [287 to 586] | **647 M** [624 to 774]; **76 ms** [67 to 76] |
| 200 rows moved from the start to the end | 2,392 M [2,391 to 2,407]; 278 ms [266 to 408] | **556 M** [538 to 584]; **66 ms** [59 to 95] |

What is kept is also what the user and the page had under way on the other rows. Checked beside Chromium 152 (headless) with a
list of five items, each with a typed field, a box scrolled by 200 pixels or so and an animation of ten seconds, 1 or 2 seconds
after its start; `insertBefore` puts the fourth item first, or the second one last, the focus being in the item moved or in
another:

| | Chromium 152 | Before | After |
|---|---|---|---|
| Typed text, every item | kept | kept | kept |
| Focus, in the item moved (`document.activeElement`) | lost, with a `blur` | the same | the same |
| Focus, in another item | kept | kept | kept |
| Box scrolled and animation, in the item moved | back at 0, begun again | not so in the item put first: kept, and lost by the three it passed | as Chromium |
| Box scrolled and animation, in the others | kept | lost by the items passed | as Chromium |

Two differences from Chromium stay, both from before this change. `scrollTop` still gives a script the old number for the box of
the item moved, which is drawn from its top. And a list whose markup is written again the same (`innerHTML`) keeps its scrolled
boxes and goes on with its animations, where Chromium starts them all again.

The worst case is a little dearer. The styles and boxes alone (release build of `lilyframe-compiler`, seven changes in a row,
processor time, median [least to greatest]), for 40,000 paragraphs turned round, where only one can stay: 318 ms [307 to 330]
before, 364 ms [319 to 418] after; shuffled, 333 [324 to 342] and 351 [341 to 390]; one of them moved, 304 [296 to 330] and
**43 ms** [40 to 50]. With 10,000 and 20,000 of them turned round: 80 and 169 ms, in proportion.

Quote: **yes** for the table, with its date and its page.

### A grid of tens of thousands of items (2026-12-24)

Placing the items of a CSS grid, and giving its tracks their sizes, went through all the items or all the tracks again for each
item in some shapes: twice the items took four times the work. Five causes: the item placed last in the same row, looked for
among all of them; a free place, looked for from the first one at each item (`dense`); the tracks put in the order they share a
space in, one at a time; a grid that could pass a million cells, held against its items from the first one; the lines of a card,
looked for among those of every card. Now an item starts from the last one like it, the tracks are sorted, the cells are given
up only once there are too many, and a card looks at its own lines.

The layout alone, without a browser (release build of `lilyframe-ui` with its tests' counters, one run, instructions read by
`proc_pid_rusage`, in millions). The grid is there and not shown, then shown: what is counted is that batch, its first
layout. Before is `2008e333`, after is `41bda1e6` with the change: what other changes did between the two is in the figures. No
time is quoted; the machine was busy.

| Shape | | 5,000 items | 10,000 | 20,000 | 40,000 |
|---|---|---|---|---|---|
| 450 rows given, no column | before | 3,298 | 12,810 | 50,429 | 200,509 |
| | after | 221 | 441 | 890 | **1,800** |
| A row each, given by its line | before | 3,231 | 12,663 | 50,261 | 199,989 |
| | after | 132 | 266 | 532 | **1,074** |
| One row given to all | before | 2,697 | 10,411 | 40,895 | 162,101 |
| | after | 199 | 400 | 801 | **1,609** |
| One item across 20,000 columns, the others a column each | before | 3,515 | 13,704 | 54,046 | 51,298 |
| | after | 184 | 370 | 742 | **1,489** |
| 30 columns, items anywhere | before | 126 | 254 | 513 | 37,883 |
| | after | 125 | 252 | 505 | **1,019** |
| 100 columns, `dense`, spans | before | not finished in 3 minutes | | | |
| | after | 155 | 315 | 638 | **1,301** |
| 3 flexible columns | before | 161 | 326 | 651 | 1,305 |
| | after | 160 | 322 | 645 | 1,298 |
| The same on baselines | before | 188 | 378 | 756 | 1,524 |
| | after | 187 | 376 | 753 | 1,515 |
| 3 automatic columns, some items on two | before | 198 | 398 | 795 | 1,603 |
| | after | 197 | 395 | 791 | 1,594 |
| 3 automatic columns, some items on two rows | before | 198 | 397 | 797 | 1,607 |
| | after | 197 | 395 | 793 | 1,592 |
| One row filled by columns | before | 199 | 395 | 788 | 1,580 |
| | after | 194 | 390 | 782 | 1,569 |
| The same, flexible columns | before | 165 | 331 | 662 | 1,333 |
| | after | 164 | 328 | 656 | 1,317 |
| One cell given to all | before | 187 | 374 | 745 | 1,506 |
| | after | 184 | 370 | 742 | 1,482 |

| Subgrids | | 1,250 cards | 2,500 | 5,000 | 10,000 |
|---|---|---|---|---|---|
| Cards that share their rows | before the fifth, on `2008e333` | 566 | 1,433 | 4,049 | 12,806 |
| | after | 419 | 838 | 1,677 | **3,365** |
| Rows that share their columns | before the fifth, on `2008e333` | 385 | 772 | 1,544 | 3,099 |
| | after | 386 | 776 | 1,547 | 3,102 |

The seven ordinary shapes at the end of the first table gain nothing: they were in proportion already, and the two to three in a
hundred between their lines is not claimed. Every shape is in proportion to its items now. The items are where they were: 300 grids
made at random are held against the specification's own steps, in the three ways the places taken are kept.

Quote: **with its method**, as a measure of the layout of made grids. No page of a site with such a grid was measured.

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

A fourth surface between a page's process and the window (`644d9c49`, 2026-12-22). The page drew into one of three and
waited when the window still held two of them. The builds of `5a06d1ec` and of its change alone in turn, on mains, three
runs each, a new profile each time. Frames a second, the median [least to greatest] of three passes a run for the wheel
(375 events of 21 px, one every 8 ms, then 1.5 s of rest), of one measure of 8.2 s a run for the movements without end:

| What moves | Three surfaces | Four |
|---|---|---|
| A YouTube film's page, scrolled, **its waits over 60 ms left out** | 47 [43 to 63] | **97** [89 to 109] |
| A long list, scrolled, the same way | 70 [63 to 71] | **107** [104 to 110] |
| A CSS animation without end, every wait counted | 75 [72 to 77] | **118** [117 to 119] |
| An element moved by `requestAnimationFrame`, every wait counted | 75 [70 to 77] | **120** |
| A page scrolled by its script, every wait counted | 69 [69 to 70] | **121** [120 to 121] |

The waits left out of the first two rows are the page's long scripts, which a surface does not change, and which the user
does feel: with them counted, an earlier test of YouTube gave about 40 then 49 frames a second. Never quote 97 without
that. One run of YouTube with three surfaces was made again, its pair having been cut in two.

It costs 16 MB of surfaces while something moves (45 to 61 MB), none at rest: 30 MB on YouTube and 15 on the list, as
before. The whole process of YouTube's page was larger with it in three runs (531 then 588 MB at the end of the scroll,
416 then 445 at rest), and nearly all of the difference is in V8's heap (179 to 189 MB, then 192 to 207), which a surface
does not touch: more of the page was scrolled through, or chance. Three runs do not say which. Quote: the movements
without end, **yes**; the two scrolls, **no**; the memory, **no**.

A page nothing moves in, in five tabs open at once (Wikipedia, react.dev, GitHub, Hacker News, Apple), each page's
process in per cent of one core over 20 s, 2026-12-22: three of the five took 12.8 to 13.1 % each in the build of
`5a06d1ec` with rounds 8 to 11, and take 0.0 to 0.1 % in `644d9c49`; the window's process 0.1 to 0.3 %. A page out of
sight now sleeps until something of it is due. Quote: **with its date** (one run of each build).

A YouTube film's page left alone after three scrolls of the wheel. V8 leaves garbage behind when the page stops, and it was
collected in one stop, again and again. It is now collected in small steps, and only when there is enough of it
(`81c01870`, `0b6fcfec`, 2026-12-23). Three runs of each build in turn, on mains, the median:

| | Before | After |
|---|---|---|
| Longest stop of the page | 298 ms | **23 ms** |
| Stops over 8 ms in 30 s | 11 | **2** |
| All the stops together in 30 s | 3.0 s | **0.05 s** |
| The page's process over 20 s of rest | 8.3 s of a core (about 40 %) | **2.7 s** (about 13 %) |
| Memory 10 s after the last scroll | 505 MB | 505 MB |
| Memory 30 s after | 525 MB | **500 MB** |

Two limits. A page whose `requestAnimationFrame` never stops is never at rest, and gets none of this. A page with a CSS
animation without end is collected about every 45 s, in a stop whose length has not been measured. Quote: **yes** for the
stops and the processor, **no** for the memory (5 % of one page).

A tab behind another gives back its whole surface (`83a30c5d`, 2026-12-22): 15 MB, then 0, for react.dev. Quote: **with
its date** (one page).

## What each site's own files cost

Each site has its own entries in the caches of compiled scripts and decoded fonts, and in the HTTP cache an iframe of
another site has its own as well ([electron-compat.md](electron-compat.md), "The caches all pages share" and "The HTTP
cache"), so that none can time what another loaded. The price of the first: three sites (a local server under three
names) that use the same script of 3 MB, one after the other, 2026-12-23, commit `aa612cd1`, four rounds in turn in one
build (a switch of the measure puts all of them under one site), the time until the page has loaded, ms, median [range]:

| | One entry for all | One a site |
|---|---|---|
| The second site's first visit | 238 [227 to 364] | 285 [272 to 317] |
| The third site's | 236 [228 to 646] | 284 [277 to 312] |
| The second site's second visit | 232 [224 to 276] | 232 [230 to 240] |
| On the disk, after the three | 5.5 MB | 15.1 MB |

So a site pays about 47 ms once, and 4.8 MB, for a library as large as that, though another site has it already (the
ranges overlap: the first round of the shared one was slow). That is the price of keeping one site from timing another's
scripts, and it stays. Fonts: no difference seen.

The price of the second is a file asked again by an iframe of another site than its page's. Four pages of the web,
visited once each on the same day: YouTube's home, a film's page there, lemonde.fr and 20minutes.fr made 35, 308, 492 and
288 requests to the HTTP cache (repeats included), and no file was kept for two sites. A limit of that count: the consent
these sites ask for was not given, and most of their iframes come after it. Nor does it see a file asked for twice by one
page: a test of 2026-12-24 (a page on one server of this Mac, its pictures on another) found that an `<img>` of another
origin was, once to draw it and once to tell the page's scripts its size, where Chromium asks once. Mended the same day
(`692c6943`): asked for once ("One request for an image of another site" in browser-tests.md).

## Pictures and fonts that come after the page

A page is laid out before its pictures and fonts are there, and changed in place when they come. The work of bringing
them all in, in millions of instructions (median of 3, the three within 3 % or 2 of each other; saved copies of the
pages, their files answered from this Mac's disk; no window; what a page hides left out, as in the browser; 2026-12-24,
on `0afa3114`):

- **Before**: without the changes below.
- **Rules and paths** (`17cac8ca`, `324c5bc1`): the rules of the elements concerned are no longer matched again, and the
  folder of the site is looked at once for a change, not once for each element.
- **All** (`e9c67625`, `1653da1f`, `6e6b647b` too): a box without a text of its own has only its strut made again when its
  font comes; a list's next font is not asked for while the one before it is to come; a family's files that a text needs
  are asked for together.

| | Elements | Before | Rules and paths | All |
|---|---|---|---|---|
| Pictures of a Wikipedia article (Frog) | 595 | 535 | 168 | 169 |
| Pictures of a longer one (France) | 927 | 767 | 291 | 291 |
| Pictures of react.dev | 45 | 132 | 49 | 49 |
| Pictures of developer.mozilla.org | 43 | 71 | 46 | 47 |
| Pictures of lemonde.fr | 93 | 69 | 59 | 59 |
| Pictures of a GitHub repository | 7 | 47 | 36 | 36 |
| Pictures of Hacker News | 32 | 27 | 9 | 9 |
| Fonts of react.dev | 1,091 | 243 | 225 | 155 |
| Fonts of developer.mozilla.org | 296 | 245 | 216 | 207 |
| Fonts of lemonde.fr | 1,654 | 359 | 332 | 239 |
| Fonts of apple.com | 696 | 371 | 178 | 153 |
| 40,000 elements with one background that is missing | 40,000 | 33,271 | 10,214 | not measured |
| 40,000 `<img>` of one missing file | 40,000 | 33,550 | 10,478 | not measured |

This table replaces one whose probe built what a page hides, unlike the browser: its figures for fonts were higher. The two
pages of 40,000 elements hide nothing; theirs were taken on `b94d6126` and stand.

apple.com asks for nine fonts, of which the saved copy has seven (666 KB); with a list's next font left alone it asks for
five (638 KB), all of them there, and its first build goes from 1,844 to 1,730. YouTube is left out: the saved copy does not
have its font.

**What it costs**: a name that was missing is looked at each time it is asked for, so that a link made since cannot lead
out of the site's folder. The first build of the last two pages takes 8 % and 15 % more for it (4,118 to 4,461 and 13,584
to 15,638), that of a saved apple.com 2 % (1,804 to 1,844), eight others 0.2 % at most. It stays.

**No gain on these pages**: a family's files asked for together. All nine wait for one round of answers at most, before
and after, and their builds move by 0.4 % at most (Hacker News, 81 to 82, one unit of rounding). It is for a text whose
letters are in a second file of its family: on four pages made for it (Russian, Greek, Vietnamese, Polish), one round of
answers instead of two, and 82 elements built again instead of 163 (162 in Polish).

A long page's top, shown while the rest is compiled, goes on until 750 nodes after its first paragraph (`e26f7f1e`): the
menus of a long Wikipedia article hold as many nodes as the top did, with nothing to see. Of ten long pages looked at, one
had another top.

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

A canvas's calls, from a script on QuickJS, nanoseconds a call (median of three, 2026-12-23, the machine busy with other
work: the columns were taken in turn, their differences count, not the figures alone). A canvas may since be drawn from a
page and from its frames of the same origin, which made each call look its window up; it is now looked up once a context:

| Call | Before frames could share | Shared, looked up at each call | Looked up once |
|---|---|---|---|
| `translate`, the page's canvas | 270 | 275 | 261 |
| `fillRect`, the page's canvas | 3,183 | 3,158 | 3,092 |
| `translate`, a frame's own canvas | 254 | 533 | 514 |
| `fillRect`, a frame's own canvas | 3,128 | 3,682 | 3,353 |

Quote: **no**. A frame's own canvas is still slower than before on that small engine; the browser runs V8, not measured here.

## Kept compiled pages on Windows (2026-12-23)

What `session.setCompileCache` gives a page there. A window's own page is kept already; a view's, drawn in its window's
FrogLight (Unbound Browser's tabs), is not, and this says what keeping it would be worth. A GMKtec K12 (Ryzen 7 H 255) in a
Proxmox virtual machine, 16 GB, Windows 11; win/port 68757e42; pages made for it, of articles and rules, no script; one load
that keeps, then five that read. "Compiled" is the `compiled` event's own time, "loaded" is `loadURL`'s.

| Page | Compiled, nothing kept | Compiled, kept | Loaded, nothing kept | Loaded, kept | On the disk |
|---|---|---|---|---|---|
| 24 KB, 200 rules | 12.2 ms | 4.7 to 7 ms | 430 ms (FrogLight's start in it) | 175 to 197 ms | 24 KB |
| 310 KB, 2,500 rules | 52.7 ms | 41.5 to 49.6 ms | 278 ms | 279 to 288 ms | 161 KB |
| 1,074 KB, 6,000 rules | 212.6 ms | 180.3 to 330.9 ms | 686 ms | 660 to 897 ms | 478 KB |

Quote: **no**. One run, not in turn, on a machine in use, its load not looked at; the first picture kept (`pictures`) was not
measured. The gain is within the noise of a load: keeping a view's page compiled on Windows is not worth its code for now.

## Froglet programs with the engine, from one frog to the next (2026-12-24)

What the Froglet of 24 December (47cdcc4a6) changes for a native program that draws with FrogEngine, against the one of
23 December (055ae38ea). Both frogs are the self-compiled ones (the compiler written in Froglet, compiled by itself).

**Machine and method.** MacBook Pro M1 Pro, 16 GB, macOS 27.0, the same `libengine.dylib` (FrogEngine 4792095, Metal), a
hidden window. Four programs, `frog build --native main.flet`: *empty* does nothing; *shore* draws a scene the engine does
nearly all of; *swarm* moves 20,000 things a picture; *herd* keeps 200,000 objects and makes 20,000 small ones a picture.
Three rounds of each frog in turn, 100 then 1,100 pictures; the table has the medians, and for a picture the difference of the
two over 1,000. Instructions and peak memory are those of `/usr/bin/time -l`. The machine was not at rest (load 49 falling
to 8), so no processor time is compared.

| | before | after |
|---|---|---|
| *empty*, size of the program | 518,664 bytes | 122,584 |
| *shore* | 645,832 | 315,144 |
| *swarm* | 645,032 | 314,968 |
| *herd* | 661,704 | 315,032 |
| *shore*, M instructions a picture | 0.761 | 0.761 |
| *swarm* | 7.19 | 6.65 (-7.5 %) |
| *herd* | 15.02 | 11.48 (-24 %) |
| *shore*, peak memory | 141.4 MB | 141.4 |
| *swarm* | 139.2 | 138.4 |
| *herd* | 201.1 | 175.3 (-13 %) |

Pictures per second are the same for all, about 119: the screen's own 120 holds them, although the wait for it was asked off.
So nothing here says that a game is drawn faster; it leaves the processor more room when it handles many objects.

**Time to compile** *herd* (four jobs; three rounds in turn, medians; load 80 to 89, so orders of size):

| | before | after |
|---|---|---|
| from nothing | 7.6 s, 6.4 s of processor | 7.5 s, 8.3 s of processor (one round took 21 s) |
| after one changed line | 2.0 s, 1.8 s | 0.8 s, 0.7 s |
| peak memory of the frog | 85 MB | 166 MB |

**What is worse.** The frog takes twice the memory and more processor time from nothing. A library (`frog build --lib`) is
bigger than with the frog of the day before: the browser's own two parts, `libcore.dylib` 3,524,912 to 4,346,192 bytes and
`libwindow.dylib` 2,311,856 to 3,119,792 (the installed ones, made by frog 0.1.2, have 5,159,088 and 4,127,280). Most of it
is code (`__text` 3,202 to 3,941 KB and 1,851 to 2,527 KB).

**The compiler by itself.** 103 s from nothing with all optimisations (load 50 falling to 17), and the compiler it makes has
the same bytecode as itself (84fdf952587355d2). Its first copy, made by the frog of the day before, took 9 min 41 s under a
load of 50 to 97, nearly all of it in clang on one function of 102,878 lines: neither the load nor the mode are the same, so
the two are not to be compared.

## Rules for a new figure

1. Nothing else runs: no build, no test. `ps -axo %cpu,etime,command | sort -rn | head` shows no process above a few
   percent. The Mac is on mains (on battery its fast cores slow down).
2. Both sides in the same session, in turn (A, B, A, B), three runs each at least; give the median and the range.
3. The same probe on both sides. What cannot be probed the same way is not compared.
4. CPU percentages are not compared: macOS changes the cores' speed. Count instructions instead.
5. One clock. On macOS use `mach_absolute_time` or the wall clock on both sides, never `CLOCK_MONOTONIC` with either.
6. A result worse than before is written down too.
