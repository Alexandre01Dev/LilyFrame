# Scalpel reads files

Scalpel watches running processes. It also reads what a process left behind, with no access to the process: a
trace, logs, a black box report. It says what happened first, and every statement names the file and the line it
comes from.

```
node tools/scalpel.cjs --window --v3 <file or folder>…     a report pane in the window
node tools/scalpel.cjs read <file or folder> [--with <path>]… [--against <path>]…     the same report as text, or --format json
```

In the window: **o** opens files with the system's dialog, **c** on a report compares it with another, a button
beside a statement shows the line it comes from under the pane's bar, **q** goes back. **s** on a live tree saves the
pane as it is drawn; that file given back to Scalpel shows the pane again as it was, with nothing sampled. Two reports
side by side are two panes, as two live trees are.

With nothing opened yet, **o** shows an example instead of an empty pane: a small real black box report (a slow
frame, errors in its logs), read by the same reader, under a banner that says it is an example and not the person's
data. The first report read takes its place.

## Tracy

**t** opens the Tracy menu: a capture's own screen, apart from a report's. A capture given on the command line or
opened with **o** goes there by itself. With no capture yet it shows an example capture, marked as the report's is.

| View | What |
|---|---|
| 1 Time line | the zones by thread, a row a depth, the frames above them as bars (the slow ones marked), lock waits and holds in their own colours. **+** and **−** zoom, **←** and **→** move, **0** shows all. A frame's bar pressed zooms onto it; a block pressed says what it is, when, its source (the Froglet file and line) and its line in the file, and pressed again zooms onto it |
| 2 Frames | how many, median, 95 %, the slowest with what ran in each |
| 3 Zones | statistics by zone (times, total, mean, worst, source), the longest, where the time goes, the most repeated |
| 4 Plots and memory | each plot from first to last with its largest step and the zone across it; what is still allocated at the end, by place, and what grew |
| 5 Locks | each lock: waits, time waited, longest wait, time held, source |
| 6 Messages | grouped, and in order with the zone and frame each fell in |
| 7 Summary | what the reader says of it all |

The time line never holds more than the pane can show: zones narrower than a column of the pane that fall in the same
column of the same row are one block that says how many they are, and a window is at most 6,000 blocks. Each zoom or
move asks the reader for the new window; the page is sent blocks, never the capture.

**A capture in Tracy's own form** (`.tracy`) is recognised by its first bytes and handed to a converter, a program
built on Tracy's own code, which the main process runs apart from itself: `tracy-export <capture> [--from <µs>]
[--to <µs>] [--max-events <n>]`, JSON on stdout. `SCALPEL_TRACY_EXPORT` names it, else
`tools/scalpel-report/bin/tracy-export`. It is given two minutes and 32 MiB of output; past either it is stopped and
the pane says why. Without a converter the pane says the file is a Tracy capture and what to do. It is asked for
150,000 events at most; when it had to leave zones out to stay within that (it keeps the longest), each zoom asks it
again for the window alone, where they are back.

The converter is `frog-tracy-export`, in the `froglet` repository (`Tools/TracyExport/`, branch `feat/froglet-tracy`,
built on Tracy 0.14.1). It is not shipped with Scalpel yet: `SCALPEL_TRACY_EXPORT` must name it.

What the converter writes, and what a capture exported as JSON by other means must be to be read as Tracy's: Chrome
trace events with `otherData.source` = `"tracy"`; zones `ph: "X"` with `args.file` and `args.line`; frames
`cat: "frame"`; plots `ph: "C"`; messages `ph: "i"`, `cat: "log"`, `args.level`, `args.text`; a lock waited for
`ph: "X"`, `cat: "lock-wait"`, `name` the lock's, and held `cat: "lock-hold"`; and a root member `"memory": [{ zone,
file, line, bytes, count, grew }]`, the places that still hold memory at the end.

## What is read

What a file is comes from its content, never from its name.

| Kind | What |
|---|---|
| `trace` | Chrome trace events, object form (`{"traceEvents": […]}`) and array form: complete zones (`X`), zones begun and ended (`B`/`E`), instants (`i`, `I`, `R`), counters (`C`), names (`M`). The black box's `trace.json`, a browser's or Node's trace, and a Tracy capture exported as JSON (`otherData.source` is `"tracy"`) |
| `logs` | text lines that start with a time: the black box's `logs.txt` (`14:37:19.708 [W] [47318] [render] text`), and most programs' logs. A line without a time goes with the line above it (a stack trace) |
| `json-logs` | one JSON object a line, or a JSON list of objects; time, level, message and category are found under their usual names (`time`/`ts`/`timestamp`, `level`/`severity`, `msg`/`message`, `name`/`logger`…) |
| `black-box-summary`, `black-box-marker` | a black box report's `resume.md` and `.frog-trace-report` (FrogEngine-CPP's `BLACKBOX.md` documents the report) |
| `memory-map`, `heap-profile` | FrogLight's `FROG_MEMORY_MAP=1` and `FROG_HEAP_PROFILE=1` output, among the program's other lines |
| `scalpel-export` | a JSON file Scalpel wrote: `measure --json`, the window's **s**. With a `pane`, the pane is shown again |

A black box report's folder is read whole: its summary dates its logs and its trace, so that the three are on one
clock and a log line names the zone and the frame it fell in. A trace and a `logs.txt` without the summary are tied by
the log lines both hold. Files that share no clock are read apart, and a note says so.

## What is said

| Section | What |
|---|---|
| Summary | what happened (the black box's reason, a crash), when and how long, then the first statement of each section below |
| Frames | how many, median, 95 %, the longest; the slow ones (the black box's threshold, else three times the median, 16.7 ms at least); the ten slowest with what ran in each by own time, on any thread, and the markers and log lines in it |
| Zones | the longest; where the time goes (own time by name, with what was allocated); the most repeated |
| Memory | each counter from first to last with its highest, its largest step and the zone that ran across it; each memory map as a table, and what grew between the first map and the last |
| Errors and warnings | grouped by message, with how many, the first and the last |
| Time line | errors, warnings, markers, slow frames and the crash, in order, each log line with the zone and frame it fell in |
| Processes | a Scalpel export's cases, by role and by process |
| The black box's own summary | `resume.md`'s sections as written, each line with its place |
| Comparison | two reports: every figure both have, with the change |

## Bounds

A file that is cut, malformed or too large gives a note and what could be read before the fault; nothing throws.

| Bound | Value |
|---|---|
| one file | 32 MiB of text |
| one report | 64 files, 64 MiB of text together |
| JSON | 64 levels of nesting, 1,500,000 values |
| trace events | 200,000 |
| log lines | 200,000; 2,000 characters of each |
| lines numbered | 1,000,000 |
| a saved pane's view | 4,000,000 characters |

The host reads regular files only (not a device, not a folder inside a folder), and compares a file's size with the
bound before reading it.

## The pieces

- `tools/scalpel-report/`: the reader, a Froglet library. Text in, typed values out; it reaches no file, no process and
  no system call. `reader.flet` recognises and reads (`readAll(names, texts)` gives a `Bag`: files, notes, zones,
  markers, counter values, log lines, facts, memory rows, cases, panes); `interpret.flet` works out the report
  (`interpret(bag)`, `compare(a, b)`); `report.flet` holds the report's shapes and writes them as JSON;
  `scalpel_report.flet` is the entry a host that is not Froglet calls (`read(names, texts)`, `readOne`, `compare`,
  `limits`).
- `tools/scalpel-report/built/scalpel_report.mjs`: its web build, committed. `node tools/scalpel-report/build.cjs`
  rebuilds it (`FROG_CLI`), `--check` says whether it is what the sources give.
- `tools/scalpel-report.cjs`: the host's part, the only one that touches the disk.
- `tools/scalpel-window/v3/reportview.flet`: a report drawn from its JSON (statements, series, tables, a button for
  each place a statement comes from). It knows nothing of the window.
- `tools/scalpel-report/timeline.flet`: a trace's zones as a time line at the level of detail asked for
  (`window(bag, from, to, columns)`); the entry's `open(names, texts)` keeps the files read and `timeline(from, to,
  columns)` answers a window of them. `tools/scalpel-window/v3/tracyview.flet` draws it.
- `tools/scalpel-report/example/` and `example-tracy/`: what is shown where nothing is opened (40 KB and 31 KB).
- `tools/scalpel-report/samples/`: a sample of each kind, two of them real black box reports.
- `tools/scalpel-report/mutants.cjs`: mutants of the reader by hand; `shots.cjs`: off-screen pictures of the pane.

The report's JSON: `{ version: 1, title, subtitle, files: [{ name, kind, size, lines }], notes: [{ level, text, file,
line }], sections: [{ id, title, statements: [{ text, tone, refs }], tables: [{ title, columns, numeric, more, rows:
[{ cells, share, tone, depth, refs }] }], series: [{ name, first, highest, last, change, times, values, refs }] }],
metrics: [{ key, label, value, unit }], pane }`. A ref is `{ file, line }`: a place in `files` and a line from 1 (0:
the file as a whole). `tone` and `level` are `error`, `warning`, `info`, `debug`. `share` is a bar's length per
thousand, -1 for none. Times are microseconds, a series' values thousandths; a zone's length is kept in nanoseconds (a capture's zones are
often shorter than a microsecond).

## What each way of reading a capture does not read

| Way | Where | Does not read |
|---|---|---|
| the converter on Tracy's code (`frog-tracy-export`) | the desktop: the main process runs it | captures of a Tracy newer than 0.14.1 (refused, with both versions said) or older than 0.11; GPU zones, sampling, context switches; more than 150,000 events at once (it keeps the longest, and a zoom asks again for the window); more than 32 MiB of JSON for one window. The capture never enters Scalpel's process, but the converter loads it whole in its own memory, as Tracy's viewer does: nothing bounds that |
| the same converter compiled to WebAssembly | the site, which has no process | not built yet (emscripten is installed on the agents machine, the build belongs to the `froglet-tracy` work). Until it exists the site reads only a capture already exported as JSON, and says so when given a `.tracy` file. It would hold the whole capture in the page's memory, uncompressed: hundreds of megabytes are out of its reach |
| a capture exported as JSON beforehand | everywhere, today | more than 32 MiB of text or 200,000 events |

A reader of the `.tracy` format in Froglet was not written: the format is Tracy's own memory layout under LZ4 or Zstd,
it changes with each version, and Froglet has no bytes on the web.

## Not there yet

- Files dropped on the window: FrogLight does not hand a drop to the page or to the main process. The main process
  takes `{ type: 'reports', paths }` from the page, which is where a drop will arrive.
- The reader's sentences are English; the interface around them follows the window's language.
- The C backend (`frog build --lib`) does not build the reader: it has no lists of records that hold text. The
  virtual machine and the web build do. Natively Scalpel runs the web build in its main process.
- The converter shipped with Scalpel (it is found through `SCALPEL_TRACY_EXPORT` only), and its WebAssembly build
  for the site.
- In the Tracy menu: allocations one by one (only the places that still hold memory at the end), call stacks, GPU
  zones, context switches, and dragging the time line with the mouse (keys and presses only: std.dom gives the
  page a wheel but the model is asked for each window).
