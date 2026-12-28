# The CSS control page

A page that tries every CSS property, value, unit, selector and rule we know of, in our engine, against what Edge says of the
same page; and what each one costs, in time and in memory. It is a folder of plain web files, [`css-control/`](css-control/):
open its `index.html` in any browser to see what that browser does differently from the Edge it was recorded in.

## What it shows

- **Tables**: functions (`calc()`, `var()`, `min()`…) in each property. Green: as Edge. Red: a hole, taken by Edge and not by
  the browser that shows the page. Orange: a value the browser does not know at all.
- **Generator**: every property with every value its grammar allows, some 275,000, made by the page itself. Edge takes 53,215.
- **Units, selectors, rules, cascade, animated values**: one small piece of page a case.
- **Performance**: what a box with each effect, and each property's rule, takes of the processor and of the graphics card.
- **Memory**: what each element, effect and property holds, to the byte.

Beside it, [`forms.html`](css-control/forms.html) asks what scripts are told of a wrong field, and
[`drawn.html`](css-control/drawn.html) what is drawn, compared by its picture.

`reste.md` lists the holes left, `performance.md` and `memory.md` the measures as text. What Chrome, Safari and Firefox have
of all this, and we have not, is in [css-support.md](css-support.md).

## Doing it again

Windows, with Python and Node; `froglight.exe` is any build of it. From the folder of the page:

```powershell
py reference.py                                # what Edge says: the files edge*.js
py ours.py check <folder of a build>           # the whole page in our browser, 1 minute; then reste.md
py performance.py quick                        # 5 minutes, one run; `py performance.py`: 15, three runs and Edge's drawing
py memory.py <froglight.exe> all 3             # 15 minutes, no window; 3 pages at once
py memory_edge.py <froglight.exe>              # 20 minutes: the same pages in Edge and here, by what the process of the page holds
py performance.py 2 window                     # 30 minutes: Edge in a window too, to compare its drawing
py features.py                                 # after `ours.py check`: features.json, every feature and where its answer comes from
py support.py <data.json> <folder of a build> ../css-support.md    # 10 seconds: the comparison with Chrome, Safari and Firefox
```

`data.json` is that of the npm package `@mdn/browser-compat-data`; `support.py` reads `features.json`, made just before it.

`ours.py` says at its top how it finds the build and `unbound-electron`. `performance.py` waits until nothing is being built:
its figures are worth nothing otherwise.

A hole is closed in the engine, never in the page: no case is taken out, no reference changed, no tolerance widened.

## How the memory is counted

`FROG_MEMORY_MAP=1` has FrogLight say where its private bytes are (`froglight/src/memmap.rs`): each heap, the threads' stacks,
the graphics driver's, the scripts' engine's, and the bytes its own Rust code holds, counted at each allocation.
`FROG_MEMORY_MAP_AT=20,60` says it also at those seconds, `FROG_HEAP_PROFILE=1` by the function that allocated,
`LFJS_TRACE_HEAP=1` each heap of the scripts' engine, `FROG_TRACE_MEMORY=1` what is given back and when.

What it taught on Windows (2026-12-27): of a page of 150 MB, some 30 are the graphics driver's, 40 the scripts' engine's, 70
our heap's of which 18 are holes; a box is 1.5 KB once the page rests. No property is dear by itself. What was dear was kept
for nothing: the driver's 28 MB of a WebGL context sites open only to know the graphics card, the device of a page nobody
sees, the texts of the scripts copied in each page.
