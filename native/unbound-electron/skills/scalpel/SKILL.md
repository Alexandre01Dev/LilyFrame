---
name: scalpel
description: Measure what the memory of a running macOS process tree is made of (JS heap, native heap, graphics, code… by role, process and category), watch it to find what grows (leaks), and compare two measures (before/after a change, or two apps), with LilyFrame's Scalpel command line and its JSON. Use when asked why an app or process uses so much memory, whether something leaks or keeps growing, which process or kind of memory grew, or how memory changed between two runs, on macOS. Read-only; it never touches the processes it measures.
---

# Scalpel: what a process tree's memory is made of

Scalpel reads macOS's `footprint` (the memory Activity Monitor shows) for every process of a tree and sorts each byte
into a group: `js` (V8's heap), `dom` (Chromium's Oilpan), `native` (malloc, PartitionAlloc), `graphics` (IOSurfaces,
GPU memory), `code` (libraries' written pages), `files`, `stacks`, `tables` (page tables), `other`. Each process gets a
role (main, renderer, gpu, utility, extension host, froglight…), and for unbound-electron's own processes the V8 heap is
cut by space. It also reads CPU, GPU, energy, disk and network per process (`--hardware`).

## How to run it

Run the script beside this file with Node (22 or later):

```bash
node <this skill's folder>/scalpel.cjs <command> --format json
```

From the LilyFrame repository, `node native/unbound-electron/tools/scalpel.cjs <command>` is the same thing.

**Always pass `--format json`**: stdout is then exactly one JSON document, `"schema": "scalpel/1"`, and nothing else;
progress lines go to stderr. Exit codes: `0` done, `1` it could not measure (no such process, the process ended, not
macOS, a file unreadable), `2` the command line is wrong. On an error, stdout still holds one JSON document:
`{ "schema", "command", "error": { "code", "message" } }`, codes `usage`, `no-process`, `gone`, `unsupported`, `file`,
`failed`. `help --format json` lists every command and option as data.

Durations: `500ms`, `5s`, `2m`, `1h`, or a number of seconds. Every memory number is **MB** of physical footprint
(1 MB = 1048576 bytes), rounded to the KB; each document's `units` says what every field is in.

## The commands

| Command | What it answers | Time it takes |
| --- | --- | --- |
| `list` | Which app trees run now (unbound-electron, FrogLight, Electron, Chromium), their pid, processes, RSS, CPU | instant |
| `list --processes --filter <text>` | The pid of any process, by name, program, role, tree or pid | instant |
| `measure --pid <pid>` | What the tree below `pid` is made of, now: groups, roles, categories, each process | ~1 s, more for big trees |
| `watch --pid <pid> --for 2m --every 10s` | What grows: slope and trend for the tree, each group, role, process and category | `--for` |
| `compare <a> <b>` | b against a: each a pid (measured now) or a JSON file scalpel wrote | ~1 s a pid |

Useful options: `measure --samples 3 --interval 2s` (medians, steadier), `--hardware` (CPU, GPU, energy, disk, network,
threads; one second longer), `--categories` (each process's own categories), `--picked` (only the `--pid` processes,
without their descendants), `--top <n>` (how many categories, processes), `--json <file>` (also save the document).

## Recipes

**Why does this app use so much memory?**
1. `list --format json`, or `list --processes --filter <name> --format json`, to find the pid of the app's top process.
2. `measure --pid <pid> --format json`. Read `cases["pid N"]`: `footprint` (the whole tree), `groups` (by kind),
   `roles` (by role, each with `biggest` categories), `categories` (every category of the tree, biggest first),
   `lastProcesses` (each process's footprint and groups).
3. Report the biggest group and role, then the categories behind them (see "Reading categories" below).

**Does it leak?**
1. `watch --pid <pid> --for 2m --every 10s --format json` (longer for slow leaks; at least 4 samples so a trend can be
   told from noise).
2. Read `summary` first: one sentence with the tree's trend, the group, category and process that moved most.
3. Then `total.trend` (`growing`, `shrinking`, `flat`, `noisy`, `unknown`), `total.slope` (MB per minute), `groups`,
   `roles`, `processes` and `categories` (the `--top` that changed most), each with `start`, `end`, `min`, `max`,
   `change`, `slope`, `r2`, `trend`. `came` and `went` list processes that appeared or ended. `series` has each
   sample's totals, for a graph. `ended` is `done`, `gone` (the process ended) or `interrupted`.
4. A trend is `noisy` when the value moved (5% of its mean, 1 MB at least, from its least to its most) but a line
   explains it badly (r² under 0.5, from 4 samples): memory that goes up and down is not a leak by itself. Otherwise
   it is `flat` when the fitted change is under 1 MB or 1% of the mean, and `growing` or `shrinking` beyond that.

**Did my change help?**
1. Before: `measure --pid <pid> --samples 3 --format json --json before.json`.
2. Make the change, start the app again, let it settle the same way, then `compare before.json <new pid> --format json`
   (or save `after.json` and `compare before.json after.json`). `file.json#<case>` picks a case other than the first.
3. Read `summary`, then `total`, `groups`, `roles` and `categories`, each `{ a, b, change, pct }` (change is b − a,
   `pct` of a, null when a is under 0.5 MB).

## Reading categories

- `App-Specific Tag 16` (named "V8 heap [tag 16]"): V8's JavaScript heap. `App-Specific Tag 13`: Blink's DOM (Oilpan).
  `App-Specific Tag 14`: PartitionAlloc, Chromium's malloc. `App-Specific Tag 15`: Chromium's own pages.
- `Malloc Small`, `Malloc Large`, `Malloc Tiny`, `Malloc Metadata` and the other `Malloc…`: the C/C++/Rust heap (malloc's
  zones). A native heap that grows steadily in a process whose JS heap is flat points at native code (renderer,
  textures held in RAM, caches, a leak in a native module).
- `IOSurface`, `IOAccelerator (graphics)`, `Owned physical footprint (unmapped) (graphics)`: window surfaces and GPU
  memory (on Apple silicon the same RAM, already counted).
- `__DATA`, `__AUTH`, `dyld…`: libraries' written pages, roughly constant.
- `heaps` (unbound-electron processes only, when its trees were started with `UNBOUND_ELECTRON_HEAP_STATS`): each
  isolate's V8 heap by space, in **bytes**. `windows` (FrogLight only): frames, their timing, GPU textures.

## Rules

- **macOS only** for `measure`, `watch` and `compare` (`footprint` is macOS's); `list` works wherever `ps` does.
- **Read-only.** Scalpel runs `ps`, `lsof`, `footprint` and, with `--hardware`, `osascript`, `ioreg` and `nettop`.
  Never kill, signal, restart or attach a debugger to a process you were asked to measure, and do not start the user's
  apps to measure them unless asked.
- Only the user's own processes can be read without `sudo`; another user's give `no-process`. Do not use `sudo`
  unless the user asks.
- `rss` in `list` is resident memory from `ps` (cheap, a first look). `footprint` from `measure` is the number that
  matters: it counts compressed and swapped memory too, and is what Activity Monitor shows.
- A tree includes every descendant of its pid. Scalpel leaves its own process out of a tree it runs inside (an agent's
  shell under Claude's app, for instance). `--picked` measures exactly the listed pids.
- One sample is a snapshot: right after a start, memory is still settling. Wait, or take `--samples 3`.
- Keep the documents you save in a scratch folder, not in the user's project.
