# Measuring FrogLight on Windows

One program, [`scripts/bench/bench.py`](../scripts/bench/bench.py), answers the questions a change raises: is a page on the
screen as soon as before, does an animation cost more, does a script, do the two builds draw the same, and what does Edge
take for the same page. It needs Python 3 and nothing else; Edge is only needed where it is compared.

## In short

A *build* is a folder that holds `froglight.exe`, with `Engine.dll` and `lilyframe_jsbridge.dll` beside it. Give one to know
what it takes, two or more to compare them: they take turns, so what the machine does meanwhile weighs on each alike.

```powershell
py scripts/bench/bench.py pictures before after      # do they draw the same?
py scripts/bench/bench.py start    before after      # how soon is a page on the screen?
py scripts/bench/bench.py compile  before after      # how long does a long page take to compile?
py scripts/bench/bench.py animate  before after      # what does a page that moves cost?
py scripts/bench/bench.py scripts  before after      # what do styles written by scripts, and the pointer, cost?
py scripts/bench/bench.py edge     after             # and Edge, for the same page?
```

| Measure | What it does | What it says |
|---|---|---|
| `pictures` | Draws five pages in each of two builds, in hidden windows | The pixels that differ, how far the worst is, their share. Ends with code 1 and keeps the pictures when any does |
| `start` | Launches the program and looks at the screen itself for a band of one colour, from a folder and from its `.lfb` | Milliseconds from the launch to the page seen; with `--edge`, Edge's too |
| `compile` | Opens a page of 700 KB, made by the program, the same each time | Its compilation, its first picture, the processor's time over 3 seconds |
| `animate` | Shows 120 boxes that turn, and a line a script moves at each frame | Frames a second, and the processor's time: median, low quarter, least, most |
| `scripts` | Shows two pages that time themselves | Microseconds for each thing: a style written, a field asked whether it is wrong, the element under the pointer found… |
| `edge` | Shows the same page here and in Edge, in a window of its own | Frames a second, the share of a processor core and of the graphics card, memory, processes |

## Options

- `--runs N`: how many times each build is run (9 for `start` and `animate`, 5 for `compile` and `scripts`, 3 for `edge`).
  One more run of each goes first, to fill the system's caches, and is not counted.
- `--seconds N`: how long a page is shown (`animate`, `edge`).
- `--page PAGE`: another page: a name of [`scripts/bench/pages`](../scripts/bench/pages), `heavy`, a folder, an `.html` or an
  `.lfb`. Several times for `scripts` and `pictures`.
- `start --edge`: Edge too, launched on the same page with a new profile.

## Reading it

- **A difference smaller than the spread is nothing.** Two builds of the same code differ by 5 to 20 ms in `start` and by 5 %
  in `animate`. Run it again, with more `--runs`, before saying that something is slower or faster.
- **Close what is at work.** A build running beside doubles the figures of `scripts`. What is compared must be measured in the
  same run, never against a figure of the day before.
- **Leave the windows be.** `start`, `animate` and `edge` open real windows: a window that is covered or minimised is not drawn,
  and costs nothing (Edge alone is told to go on). `start` puts its own over the others.
- **`start` looks at the screen**, not at what the program says of itself: a build whose own trace said 55 ms sooner was once
  100 ms later on the screen.
- **`reserved` and `in RAM`.** `reserved` is what the processes have asked the system for; `in RAM` what is theirs alone in
  memory now, which the Task Manager shows. The second falls when a program gives pages back without needing less: quote both.
- **Edge's figures are of all its processes.** Fifteen or so for one page: it holds a whole browser, FrogLight a page. It is a fair
  measure of what one application window takes, not of what a tenth tab adds.
- **A page's clock goes by whole milliseconds.** The pages of `scripts` do each thing hundreds of times a turn, over many short
  turns, and give the mean; a median of so coarse a clock says nothing. A script that runs for seconds in one go is stopped.

## The pages

In [`scripts/bench/pages`](../scripts/bench/pages); each opens in any browser.

- `start`: a site's first screen, with the band `#13c7a5` that is looked for. A page of yours needs that band, across its
  middle, to be used by `start`; `start --page heavy` has it: a long page, whose top is to be there as soon as a short one.
- `motion`: the title and the console say `FRAMES <how many> <at what second>` twice a second, which is what `edge` reads.
- `styles`, `pointer`: they time themselves with `times.js`, and say `BENCH name number | name number` in the console. Any page that
  says such a line can be given to `scripts`.
- `layers`, `blurs`, `masks`, `turned`, `clips`: still pages for `pictures`: effects over one another, wide blurs, 200 masks, turned
  gradients, clips, an svg's markers and text along a path.

## The other tools

| To know | Tool |
|---|---|
| Which CSS we take, against Edge, value by value; what each property costs in time and memory | [the CSS control page](css-control.md) |
| Which CSS we take, beside Chrome, Safari and Firefox | [css-support.md](css-support.md), made by `docs/css-control/support.py` |
| How near a real page's boxes and pixels are to Edge's | [fidelity.md](fidelity.md), `scripts/fidelity` |
| What the same small application takes in LilyFrame, Electron, Tauri and CEF: size, memory, opening, response (macOS) | [`scripts/bench/compare`](../scripts/bench/compare/README.md) |
| What a site takes in Unbound Browser on macOS, against Brave and WebKit | [browser-benchmarks.md](browser-benchmarks.md) |
| Whether the code is right: the suites, WPT | [browser-tests.md](browser-tests.md) |
| How fast the layout is | [rust-ui-layout-speed.md](rust-ui-layout-speed.md) |
