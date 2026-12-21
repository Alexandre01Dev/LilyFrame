# Scalpel's command line

Scalpel (`native/unbound-electron/tools/scalpel.cjs`) says what the memory of a macOS process tree is made of: every
process's footprint, as macOS's `footprint` charges it, cut into groups (JS heap, DOM, native heap, graphics, code &
data, mapped files, stacks, page tables, other), by role and category ([What the memory is made of](electron-compat.md#what-the-memory-is-made-of-toolsscalpelcjs)).
Its interface is a window or a terminal menu. Its **commands**, in `tools/scalpel-cli.cjs`, are for scripts and AI
agents: each prints text for people, or one JSON document whose shape is fixed, `"schema": "scalpel/1"`.

```bash
node native/unbound-electron/tools/scalpel.cjs help
```

The agent skill, `native/unbound-electron/skills/scalpel/SKILL.md`, tells an agent when and how to use them; the
`scalpel.cjs` beside it runs them from wherever the skill's folder is linked (a Claude Code skills folder, for one).
`package.json` names `tools/scalpel.cjs` as the `scalpel` bin.

## Commands

| Command | What it does |
| --- | --- |
| `list [--processes] [--filter <text>] [--limit <n>]` | The trees running now that are worth measuring (unbound-electron, FrogLight, Electron and Chromium apps): pid, kind, name, processes, RSS, CPU. With `--processes`, every process (program, role, tree, RSS, CPU), tree by tree, each tree's main process first then by RSS, at most `--limit` (50) |
| `measure --pid <pid>… [--picked] [--samples <n>] [--interval <d>] [--top <n>] [--hardware] [--categories]` | The tree below each pid, now: one case each (or, `--picked`, the pids alone as one case), medians of `--samples` (1) taken `--interval` (2s) apart. `--hardware` adds CPU, GPU, GPU memory, energy, disk, network and threads by process (a second longer); `--categories` each process's own categories |
| `watch --pid <pid> [--for <d>] [--every <d>] [--top <n>] [--hardware]` | The tree sampled every `--every` (5s) for `--for` (60s): a least-squares line through the tree's total, each group, role, process and category, the `--top` (5) processes and categories that changed most. Ctrl-C ends it and reports what was sampled |
| `compare <a> <b> [--top <n>]` | b against a. Each is a pid, measured now, or a JSON file scalpel wrote (`measure`'s, `--json`'s, the window's); `file.json#case` picks a case other than the first |
| `read <path> [--with <path>]… [--against <path>]… [--rows <n>]` | files read and interpreted, with no access to the process that wrote them: a trace, logs, a black box report (its folder or its files), a memory output, a JSON file scalpel wrote. `--with` adds files to the same report; `--against` compares another report with it. See [scalpel-reports.md](scalpel-reports.md) |
| `unbound-web <url> --output <path.app> [--name <title>] [--width <px>] [--height <px>] [--js <engine>] [--watch [--interval <seconds>]]` | Build an offline macOS app from a public page with `unbound-web`. |
| `help [<command>]` | The commands, options, units, exit and error codes; as data with `--format json` |

Every command takes `--format text|json` (text by default) and `--json <file>`, which writes the JSON document there
as well (`--json -` prints it on stdout, as `--format json`). Durations are `500ms`, `5s`, `2m`, `1h`, or a number of
seconds. Any first word that is not an option goes to the commands, so a mistyped one is a usage error; scalpel's own
options (`--pid`, `--case`, `--menu`, `--window`, `--v3`…) are unchanged.

`measure`, `watch` and `compare` read `footprint`, which is macOS's; `list` works wherever `ps` does.

## Build an app from a public web page

Open the standard macOS window with `node native/unbound-electron/tools/scalpel.cjs --window`.
Choose **unbound-web** in the top bar and enter a public HTTP or HTTPS address. Pick **Choose destination…**
and select a new `.app` path. The panel reports completion, omissions or errors. Scalpel stays available
during the build. Open the saved app yourself when ready.

- **App name** defaults to the page title. The initial window size defaults to 1200 × 800 pixels.
  Both dimensions accept whole numbers from 1 to 8192.
- **JavaScript engine** defaults to **None** (`--js none`). QuickJS (`--js quickjs`) and V8 (`--js v8`)
  run the downloaded scripts in the offline app. Enable scripting only for a trusted site.
- **Watch for changes** (`--watch`) is off by default. When enabled, Scalpel checks the source online
  every 60 seconds and rebuilds the app if the source changes. The interval accepts 10 to 86400 seconds.
  Closing the panel keeps monitoring active. Reopen **unbound-web** and choose **Stop watching**,
  or quit Scalpel, to keep the last saved app and end monitoring. In the CLI, press Ctrl-C.
  Watch progress goes to stderr and the final text or JSON report is printed at shutdown.

From the repository root, the equivalent command is

```bash
node native/unbound-electron/tools/scalpel.cjs unbound-web https://example.com/ --output "$HOME/Desktop/Example.app" \\
  --name "Example" --width 1200 --height 800 --js none
```

Scalpel looks for `~/.frog/bin/unbound-web` first, then searches absolute directories on `PATH`.
The tool fetches the page without browser cookies or login state. It creates a local snapshot.
Dynamic sites may lose interactions or resources. Only enter public URLs, as process listings can include
arguments. Scalpel rejects embedded credentials and common authentication parameters and omits the fragment.
Existing destinations, including symbolic links, are refused. Text output gives the absolute destination
and JSON includes `output` plus `omitted` for resource or update warnings. A JSON side file for this command must also be new.

## Output and exit codes

With `--format json`, stdout holds exactly one JSON document and nothing else; progress lines ("pid 123 sample 1/1:
4 processes, 210 MB") go to stderr. Exit codes:

| Code | When |
| --- | --- |
| 0 | done (a watch cut short by Ctrl-C, or whose process ended after its first sample, too: its `ended` says so) |
| 1 | measurement, file access or app build failed |
| 2 | the command line is wrong |

A failure is a document too, when JSON was asked: `{ "schema": "scalpel/1", "command": "measure", "error": { "code":
"no-process", "message": "no process 123" } }`. Its codes: `usage`, `no-process` (none, or none `footprint` could read:
another user's processes need `sudo`), `gone`, `unsupported`, `file`, `failed`.

## The documents

Every document starts with:

| Field | |
| --- | --- |
| `schema` | `"scalpel/1"` |
| `command` | `list`, `measure`, `watch`, `compare`, `read` or `help` |
| `taken` | when, ISO 8601 |
| `units` | what each kind of number is in, in words |

Numbers that are not whole are rounded to three decimals. **Memory is in MB** (1 MB is 1048576 bytes) of physical
footprint: what a process wrote, plus what was compressed or swapped, Activity Monitor's Memory column. Except: `rss`
(list) is MB resident from `ps`; `cpu` (list) is `ps`'s percent of one core; `heaps` are in bytes, as
`lib/heap-stats.cjs` writes them; `hardware` fields are in `hardwareUnits`' units (CPU in cores busy, the GPU as a share
of its time, energy in watts, disk and network in bytes a second); times in seconds; slopes in MB a minute.

**list** — `view` (`trees` or `processes`), `filter`, then:
- `trees`: each `{ pid, kind, name, label, processes, rss, cpu, pids, native, jsBridge, bundle, vscode, except }`.
  `kind` is `unbound-electron`, `froglight`, `electron` or `chromium`; `pids` every process of the tree; `except` the
  roots of trees running below it but listed apart.
- or `total`, `shown` and `processes`: each `{ pid, program, role, rss, cpu, tree, kind, top }` (`top`: the main
  process of its tree).

**measure** — `groups` (each `{ key, label }`, in order), `hardwareUnits` with `--hardware`, and `cases`, by name
(`pid 123`, or `picked 1,2,3`). A case is what `--json` writes for one (`tools/scalpel.cjs`'s `resultOf`), and more:

| Field | |
| --- | --- |
| `pid` (or `pids`) | what was measured |
| `command` | it, said |
| `samples`, `processes` | how many samples; the median number of processes |
| `footprint`, `groups` | the tree's, medians: MB in all, and by group key (`js`, `dom`, `native`, `graphics`, `code`, `files`, `stacks`, `tables`, `other`) |
| `roles` | by role: `{ count, footprint, groups, biggest: [{ category, group, mb }] }`, `--top` categories each |
| `heaps` | unbound-electron's isolates' V8 heaps, space by space (bytes), when its tree was started with `UNBOUND_ELECTRON_HEAP_STATS` |
| `lastProcesses` | the last sample's processes: `{ pid, role, label, footprint, groups }`, with `categories` (`--categories`) |
| `windows` | FrogLight windows' frames, their stages, GPU textures (`FROGLIGHT_STATS`), when there are |
| `categories` | every category of the tree, summed over its processes, medians: `{ category, group, mb }`, biggest first |
| `hardware` | with `--hardware`: `{ seconds, machine, gpuBusy, gpuInUse, totals, processes }`, as the window's saved JSON has it |

**watch** — `pid`, `every` and `for` (seconds asked), `seconds` (from the first sample to the last), `ended` (`done`,
`gone`: the process ended, or `interrupted`), `summary` (a sentence: the tree's trend and what moved most), then fits:

| Field | |
| --- | --- |
| `total` | the tree's footprint |
| `groups` | by group key |
| `roles` | by role (a role with no process at a sample counts 0 there) |
| `processes` | the `--top` that changed most: `{ pid, role, label, …fit }`, over the samples each was in |
| `categories` | the `--top` that changed most, moved by 50 KB at least: `{ category, name, group, …fit }` |
| `came`, `went` | pids in the last sample and not the first, and the other way |
| `series` | each sample: `{ t, processes, footprint, groups }`, and `hardware` (the tree's totals) with `--hardware` |

A fit is `{ samples, start, end, min, max, change, slope, r2, trend }`: `change` is end − start, `slope` a least-squares
line's in MB a minute, `r2` how well that line explains the samples (0 to 1). `trend` is:
- `noisy` when the value moved (from its least to its most, 5% of its mean and 1 MB at least) but a line explains it
  badly (r² under 0.5, from 4 samples): up and down, no steady way;
- else `flat` when the line's change over the watch is under 1 MB or 1% of the mean, whichever is more;
- else `growing` or `shrinking`; `unknown` with one sample.

**read** — `paths` as given, `rows` (the rows the text shows of each table), `report` (the reader's report:
`title`, `subtitle`, `files`, `notes`, `sections` of `statements`, `tables` and `series`, `metrics`, `pane`; every
statement and row with `refs`, each `{ file, line }`), and `sources`: the text of every line the report points to, by
`"file:line"`. [scalpel-reports.md](scalpel-reports.md) says the shape in full. It reads files only, and works on
every system.

**compare** — `a` and `b`, where each came from (`{ pid }` or `{ file, case, taken }`, and `categories`: `all`, or
`each role's biggest` for a file written before cases had every category), `summary`, then `{ a, b, change, pct }` for
`total`, `processes`, each group key and each role, and `categories`: the `--top` (10) that changed most, by 50 KB at
least, `{ category, name, group, a, b, change, pct }`. `change` is b − a; `pct` is in percent of a, null when a is
under 0.5 MB.

**help** — `usage`, `commands` (each `{ name, usage, about, args, options: [{ flag, value, default, required, repeat,
about }] }`), `common` (`--format`, `--json`), `durations`, `exitCodes`, `errorCodes`, `macOS`.

`name` beside a category is how scalpel says it (`App-Specific Tag 16` is `V8 heap [tag 16]`); `category` is
`footprint`'s own.

## What stays

`scalpel/1` changes only by adding: a new field, command or option. Renaming or removing one, or changing a unit, is
`scalpel/2`. `test/scalpel-cli.test.cjs` pins every document's keys, so such a change cannot pass unnoticed. The
parsing and the documents are pure functions over plain data (what `ps` said, collect's samples, a saved file's JSON),
and only `machine` reads the machine: Scalpel's JavaScript is to be written again in Froglet, and the commands, their
JSON above all, are to come through unchanged.

Scalpel only reads: `ps`, `lsof`, `footprint` and, with `--hardware`, `osascript`, `ioreg` and `nettop`. Nothing is sent
to a process it measures. It leaves its own process (and what it runs) out of a tree it runs inside, such as an agent's
shell below its app.
