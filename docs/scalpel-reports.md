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
- `tools/scalpel-report/samples/`: a sample of each kind, two of them real black box reports.
- `tools/scalpel-report/mutants.cjs`: mutants of the reader by hand; `shots.cjs`: off-screen pictures of the pane.

The report's JSON: `{ version: 1, title, subtitle, files: [{ name, kind, size, lines }], notes: [{ level, text, file,
line }], sections: [{ id, title, statements: [{ text, tone, refs }], tables: [{ title, columns, numeric, more, rows:
[{ cells, share, tone, depth, refs }] }], series: [{ name, first, highest, last, change, times, values, refs }] }],
metrics: [{ key, label, value, unit }], pane }`. A ref is `{ file, line }`: a place in `files` and a line from 1 (0:
the file as a whole). `tone` and `level` are `error`, `warning`, `info`, `debug`. `share` is a bar's length per
thousand, -1 for none. Times are microseconds, a series' values thousandths.

## Not there yet

- Files dropped on the window: FrogLight does not hand a drop to the page or to the main process. The main process
  takes `{ type: 'reports', paths }` from the page, which is where a drop will arrive.
- The reader's sentences are English; the interface around them follows the window's language.
- The C backend (`frog build --lib`) does not build the reader: it has no lists of records that hold text. The
  virtual machine and the web build do. Natively Scalpel runs the web build in its main process.
- A `.tracy` capture in its binary form is refused with what to do: export it as JSON.
