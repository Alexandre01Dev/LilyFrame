#!/usr/bin/env node
'use strict';
// scalpel: what the memory of an app's processes is made of, for an app on unbound-electron and the same app on
// Electron side by side. Each process of the app's tree is given its role (main, window, renderer, gpu, extension host…,
// as tools/measure-tree.cjs gives them) and its footprint, as macOS's `footprint` charges it, is cut by what it holds:
//
//   JS heap       V8's pages (VM tag 255, "App-Specific Tag 16")
//   DOM           Blink's garbage-collected heap, Oilpan (tag 252, "App-Specific Tag 13"): Chromium's renderers only
//   native heap   malloc's zones, Chromium's PartitionAlloc (tag 253) and its other own pages (tag 254)
//   graphics      IOSurfaces (a window's drawables, a compositor's tiles), what the GPU driver maps (IOAccelerator),
//                 the textures and buffers a process owns unmapped, Core Animation and Core Graphics
//   code & data   the binaries' and libraries' written pages (__DATA, __AUTH…) and dyld's
//   mapped files  files mapped and written to
//   stacks, page tables, other
//
// With UNBOUND_ELECTRON_HEAP_STATS set for it (scalpel sets it for every case: Electron does not read it), each isolate of
// unbound-electron's Node processes says what its V8 heap holds, space by space (lib/heap-stats.cjs): the JS heap cut
// again, into old objects, code, large objects, the young generation, and how much of each is live. In the same folder
// (FROGLIGHT_STATS, set with it, which unbound-electron passes to its windows), each FrogLight window says how it
// draws: its frames, their work and gaps at percentiles, their stages, the slowest of them, its GPU textures and the JS
// bridge's heaps (readWindows).
//
//   node tools/scalpel.cjs [--window] [--lang fr]            the interface, in a LilyFrame window (tools/scalpel-ui.cjs)
//   node tools/scalpel.cjs --menu [--pid <pid>] [--every 5] [--json out.json] [--top 4] [--lang fr]   the same, in this terminal
//        either with [--user-agent <value>]: the user agent of every unbound run started from it, in place of each
//        app's "User agent" setting (UNBOUND_ELECTRON_USER_AGENT); empty, LilyFrame's own. scalpel offers no value.
//   node tools/scalpel.cjs --pid <pid>                       the tree below a running process, now
//   node tools/scalpel.cjs [--runs 1] [--at 40000] [--samples 3] [--interval 2000] [--top 4] [--json out.json]
//        --case <name> <command…> [--case <name> <command…>]…   each started, left to settle, sampled, stopped
//
// The cases take turns run after run (as measure-tree's do), and what is reported is the median over all samples. The
// collection (collect, dissect, summarize, resultOf) returns plain data, the same that --json writes, for other front
// ends. The interface is one: it lists the trees running now (unbound-electron's, FrogLight's, Electron apps' with VS
// Code's among them, Chromium apps'), samples the one picked, and opens it as spark opens a profile: the tree, its
// roles, processes, groups, categories and V8 spaces, each with its share; it marks a sample and shows the difference
// against it, compares two trees, refreshes on a timer and saves the JSON. With no argument it opens in a LilyFrame
// window (tools/scalpel-window, an app on unbound-electron) when there is a terminal to start from, and in the
// terminal with --menu or when FrogLight is not built. Without a terminal, or with the other options, nothing changes.
// For scripts and AI agents, commands (tools/scalpel-cli.cjs, docs/scalpel-cli.md): `list`, `measure --pid <pid>`,
// `watch --pid <pid>`, `compare <a> <b>`, `help`, each printing text or one JSON document (--format json).
// macOS reads with its own tools (ps, footprint, lsof, osascript); Windows and Linux through tools/scalpel-proc.cjs,
// which says the same tables: on Windows a footprint is the private bytes and the GPU's memory, dedicated and shared,
// not cut further (Windows says no more without reading each region), and no environment is read (no heap folder);
// on Linux smaps' categories (the heap, named mappings: V8's, PartitionAlloc's; stacks, libraries' data, mapped
// files, the GPU driver's) and the DRM clients' GPU memory.
// The interface speaks English, French, Spanish, German or Portuguese (--lang en|fr|es|de|pt, L to change it, the
// window's picker, which the window remembers); this printout and the JSON stay in English.

const { spawn, execFile, execFileSync } = require('node:child_process');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { tree, picked, stop } = require('./measure-tree.cjs');
// (Windows' and Linux's reads: nothing runs until asked.)
const proc = require('./scalpel-proc.cjs');
// (Its tables in the interface's language when the interface draws them; printed by scalpel itself, English.)
const { tr, trn, colon } = require('./scalpel-i18n.cjs');

/** What a footprint category is part of, in the order the tables show them. */
const GROUPS = [
  // (macOS's footprint categories first; then those tools/scalpel-proc.cjs gives on Windows and Linux.)
  { key: 'js', label: 'JS heap', test: (c) => c === 'App-Specific Tag 16' || c === 'V8 heap' },
  { key: 'dom', label: 'DOM', test: (c) => c === 'App-Specific Tag 13' },
  { key: 'native', label: 'native heap', test: (c) => /^malloc/i.test(c) || c === 'App-Specific Tag 14' || c === 'App-Specific Tag 15' || c === 'PartitionAlloc' },
  { key: 'graphics', label: 'graphics', test: (c) => /graphics|IOSurface|IOAccelerator|CoreAnimation|^CG |CoreGraphics|CoreImage|Image IO|CoreUI|ColorSync|^GPU (dedicated|shared) memory$/.test(c) },
  { key: 'code', label: 'code & data', test: (c) => /^__|dyld|^OS Alloc Once$|^Kernel Alloc Once$|^library data$/.test(c) },
  { key: 'files', label: 'mapped files', test: (c) => c === 'mapped file' },
  { key: 'stacks', label: 'stacks', test: (c) => /^Stack/.test(c) },
  { key: 'tables', label: 'page tables', test: (c) => c === 'page table' },
  { key: 'other', label: 'other', test: () => true },
];

function groupOf(category) {
  return GROUPS.find((g) => g.test(category)).key;
}

const UNITS = { B: 1, KB: 1024, MB: 1048576, GB: 1073741824 };
const bytesOf = (n, unit) => Math.round(Number(n) * UNITS[unit]);

/**
 * The processes of a `footprint` output (any `-f`): each one's name, pid, footprint and categories, each category's
 * dirty bytes (what the footprint counts), clean, reclaimable and regions. Only each process's own table: what several
 * `-p` put in "Shared with …" sections, the auxiliary data, and the categories marked (nofootprint) are left out.
 */
function parseFootprint(text) {
  const processes = [];
  let current = null;
  for (const line of text.split('\n')) {
    const head = line.match(/^(.*?) \[(\d+)\]: \d+-bit\s+Footprint: ([\d.]+) (B|KB|MB|GB)/);
    if (head) {
      current = { name: head[1].trim(), pid: Number(head[2]), footprint: bytesOf(head[3], head[4]), categories: [] };
      processes.push(current);
      continue;
    }
    if (/^(Shared with |Auxiliary data:|Summary)/.test(line)) {
      current = null;
      continue;
    }
    const row = line.match(/^\s*([\d.]+) (B|KB|MB|GB)\s+([\d.]+) (B|KB|MB|GB)\s+([\d.]+) (B|KB|MB|GB)\s+(\d+)\s+(.+?)\s*$/);
    if (current && row && row[8] !== 'TOTAL' && !/\(nofootprint\)$/.test(row[8])) {
      current.categories.push({ category: row[8], dirty: bytesOf(row[1], row[2]), clean: bytesOf(row[3], row[4]), reclaimable: bytesOf(row[5], row[6]), regions: Number(row[7]) });
    }
  }
  return processes;
}

/** A process's footprint by group, in bytes (every group present, 0 where it holds nothing). */
function groupBytes(categories) {
  const out = Object.fromEntries(GROUPS.map((g) => [g.key, 0]));
  for (const c of categories) out[groupOf(c.category)] += c.dirty;
  return out;
}

/** The heaps the isolates of `folder` wrote (lib/heap-stats.cjs), newest file per isolate. */
function readHeaps(folder) {
  if (!folder) return [];
  let names = [];
  try {
    names = fs.readdirSync(folder).filter((n) => /^\d+-\d+\.json$/.test(n));
  } catch {
    return [];
  }
  const out = [];
  for (const n of names) {
    try {
      out.push(JSON.parse(fs.readFileSync(path.join(folder, n), 'utf8')));
    } catch {}
  }
  return out.sort((a, b) => a.pid - b.pid || a.thread - b.thread);
}

/**
 * What the FrogLight windows of `folder` say they do (FROGLIGHT_STATS: `<pid>-window.json`, written every two seconds,
 * native/froglight/src/window_stats.rs): frames presented and skipped, the last interval's work and gaps at percentiles,
 * its stages, the slowest frames, what the window holds on the GPU, the JS bridge's heaps. Only FrogLight's
 * (`what: "froglight"`), by pid; a file being replaced as it is read is left for the next sample.
 */
function readWindows(folder) {
  if (!folder) return [];
  let names = [];
  try {
    names = fs.readdirSync(folder).filter((n) => /^\d+-window\.json$/.test(n));
  } catch {
    return [];
  }
  const out = [];
  for (const n of names) {
    try {
      const w = JSON.parse(fs.readFileSync(path.join(folder, n), 'utf8'));
      if (w && w.what === 'froglight' && Number.isInteger(w.pid) && w.frames) out.push(w);
    } catch {}
  }
  return out.sort((a, b) => a.pid - b.pid);
}

const PS_TREE = ['-axww', '-o', 'pid=,ppid=,command='];
const PS_ENVIRONMENTS = ['-axwwE', '-o', 'pid=,ppid=,command='];

const run = (file, args) => {
  try {
    return execFileSync(file, args, { encoding: 'utf8', stdio: ['ignore', 'pipe', 'ignore'], maxBuffer: 1 << 26 });
  } catch (e) {
    // (footprint says what it could of the processes still there, and fails for one that has gone.)
    return e && typeof e.stdout === 'string' ? e.stdout : '';
  }
};

/**
 * `footprint` of these processes, by pid, one call each: given several, footprint moves what they share (a window's
 * IOSurfaces shared with the GPU process) into sections of their own, and a process's table no longer makes its
 * footprint. A process gone meanwhile is left out.
 */
function footprints(pids) {
  const byPid = new Map();
  for (const pid of pids) {
    const [p] = parseFootprint(run('/usr/bin/footprint', ['-f', 'bytes', '-p', String(pid)]));
    if (p) byPid.set(pid, p);
  }
  return byPid;
}

/**
 * One sample of the tree below `pid`: each process with its role, label, footprint, groups and categories; the heaps
 * of the isolates in `heapFolder` that belong to it.
 */
function collect(pid, heapFolder = null) {
  const table = run('/bin/ps', PS_TREE);
  const environments = run('/bin/ps', PS_ENVIRONMENTS);
  const list = tree(table, pid, environments);
  return dissect(list, footprints(list.map((p) => p.pid)), readHeaps(heapFolder), readWindows(heapFolder));
}

const runAsync = (file, args) =>
  new Promise((resolve) => {
    execFile(file, args, { encoding: 'utf8', maxBuffer: 1 << 26 }, (error, stdout) => resolve(typeof stdout === 'string' ? stdout : ''));
  });

/**
 * The folder UNBOUND_ELECTRON_HEAP_STATS names in the environment of one of these processes (a `ps -E` table's), or
 * null: where a running tree's isolates write their heaps, when it was started with it. FROGLIGHT_STATS's too: where a
 * FrogLight window writes what it does (unbound-electron gives FrogLight the same folder).
 */
function heapFolderOf(environments, pids) {
  return heapFoldersOf(environments, pids)[0] || null;
}

/** Every such folder, once each (a hand-picked set's processes may come from several trees). */
function heapFoldersOf(environments, pids) {
  const wanted = new Set(pids);
  const folders = [];
  for (const line of environments.split('\n')) {
    const m = line.match(/^\s*(\d+)\s+\d+\s/);
    if (!m || !wanted.has(Number(m[1]))) continue;
    for (const folder of line.matchAll(/(?:^|\s)(?:UNBOUND_ELECTRON_HEAP_STATS|FROGLIGHT_STATS)=(\S+)/g)) {
      if (!folders.includes(folder[1])) folders.push(folder[1]);
    }
  }
  return folders;
}

/**
 * collect's sample without blocking: `footprint` still one call per process, several at a time. `pid` a list of pids:
 * those processes, wherever they are (a hand-picked set; measure-tree's `picked`). `heapFolder` left out:
 * the one the tree's environment names, if any. `options` (or the concurrency alone): `hardware` true for what each
 * process takes of the machine beyond memory (tools/scalpel-hardware.cjs: CPU, GPU, energy, disk, network, threads),
 * read before and after the footprint calls, a second apart at least; `except` the pids below the tree whose own trees
 * it leaves out (another tree listed apart from it: scalpel's own, run from a terminal inside it).
 */
async function collectAsync(pid, heapFolder, options = 4) {
  const { concurrency = 4, hardware = false, except = [] } = typeof options === 'number' ? { concurrency: options } : options || {};
  const elsewhere = process.platform !== 'darwin' && proc.supported;
  const [table, environments] = elsewhere ? [await proc.table('tree'), await proc.table('environments')] : await Promise.all([runAsync('/bin/ps', PS_TREE), runAsync('/bin/ps', PS_ENVIRONMENTS)]);
  const list = Array.isArray(pid) ? picked(table, pid, environments) : tree(table, pid, environments, except || []);
  const hw = hardware ? require('./scalpel-hardware.cjs') : null;
  const before = hw ? await hw.read(list.map((p) => p.pid)) : null;
  let byPid = new Map();
  const queue = list.map((p) => p.pid);
  const worker = async () => {
    for (let next = queue.shift(); next !== undefined; next = queue.shift()) {
      const [p] = parseFootprint(await runAsync('/usr/bin/footprint', ['-f', 'bytes', '-p', String(next)]));
      if (p) byPid.set(next, p);
    }
  };
  if (elsewhere) byPid = await proc.footprints(queue);
  else await Promise.all(Array.from({ length: Math.min(concurrency, queue.length) }, worker));
  const folders = heapFolder === undefined ? heapFoldersOf(environments, list.map((p) => p.pid)) : [heapFolder];
  const sample = dissect(list, byPid, folders.flatMap((folder) => readHeaps(folder)), folders.flatMap((folder) => readWindows(folder)));
  return hw ? hw.attach(sample, before) : sample;
}

/**
 * The processes of a tree (role, label, pid) with their footprints (parseFootprint's, by pid) and heaps; `windows`
 * (readWindows') those of its FrogLight windows, when it has any: only of a process read now, so that a file left by
 * a window gone is not shown (one still there but no longer written is: its `at` says how old it is).
 */
function dissect(list, byPid, heaps = [], windows = []) {
  const processes = list
    .filter((p) => byPid.has(p.pid))
    .map((p) => {
      const f = byPid.get(p.pid);
      return { pid: p.pid, role: p.role, label: p.label, footprint: f.footprint, groups: groupBytes(f.categories), categories: f.categories };
    });
  const pids = new Set(processes.map((p) => p.pid));
  const out = { processes, heaps: heaps.filter((h) => pids.has(h.pid)) };
  const seen = new Set();
  const mine = windows.filter((w) => pids.has(w.pid) && !seen.has(w.pid) && seen.add(w.pid));
  if (mine.length) out.windows = mine;
  return out;
}

const MB = (bytes) => bytes / 1048576;
function median(values) {
  const list = values.filter((v) => v !== null && v !== undefined && !Number.isNaN(v)).sort((a, b) => a - b);
  if (list.length === 0) return 0;
  return list.length % 2 ? list[(list.length - 1) / 2] : (list[list.length / 2 - 1] + list[list.length / 2]) / 2;
}

/**
 * One case's samples (each collect's) as medians, in MB: the whole tree's footprint and each group of it; each role's
 * count, footprint, groups and biggest categories; the heaps of the last sample.
 */
function summarize(samples, top = 4) {
  const sum = (processes, f) => processes.reduce((s, p) => s + f(p), 0);
  const roles = [...new Set(samples.flatMap((s) => s.processes.map((p) => p.role)))];
  const result = {
    samples: samples.length,
    processes: median(samples.map((s) => s.processes.length)),
    footprint: MB(median(samples.map((s) => sum(s.processes, (p) => p.footprint)))),
    groups: Object.fromEntries(GROUPS.map((g) => [g.key, MB(median(samples.map((s) => sum(s.processes, (p) => p.groups[g.key]))))])),
    roles: {},
    heaps: samples.length ? samples[samples.length - 1].heaps : [],
  };
  for (const role of roles) {
    const of = samples.map((s) => s.processes.filter((p) => p.role === role));
    const categories = new Map();
    for (const list of of) {
      const here = new Map();
      for (const p of list) for (const c of p.categories) here.set(c.category, (here.get(c.category) || 0) + c.dirty);
      for (const [c, b] of here) categories.set(c, [...(categories.get(c) || []), b]);
    }
    const biggest = [...categories]
      .map(([category, values]) => ({ category, group: groupOf(category), mb: MB(median([...values, ...Array(of.length - values.length).fill(0)])) }))
      .sort((a, b) => b.mb - a.mb)
      .slice(0, top);
    result.roles[role] = {
      count: median(of.map((l) => l.length)),
      footprint: MB(median(of.map((l) => sum(l, (p) => p.footprint)))),
      groups: Object.fromEntries(GROUPS.map((g) => [g.key, MB(median(of.map((l) => sum(l, (p) => p.groups[g.key]))))])),
      biggest,
    };
  }
  return result;
}

/**
 * Every category of a tree, summed over its processes, as a median over its samples (one a sample has not counts as
 * nothing there), in MB, biggest first: what a whole tree holds, category by category.
 */
function categoriesOf(samples) {
  const byCategory = new Map();
  samples.forEach((s, i) => {
    for (const p of s.processes) {
      for (const c of p.categories) {
        if (!byCategory.has(c.category)) byCategory.set(c.category, Array(samples.length).fill(0));
        byCategory.get(c.category)[i] += c.dirty;
      }
    }
  });
  return [...byCategory]
    .map(([category, values]) => ({ category, group: groupOf(category), mb: MB(median(values)) }))
    .filter((c) => c.mb > 0)
    .sort((a, b) => b.mb - a.mb || (a.category < b.category ? -1 : 1));
}

// ---- what is printed ----

const cell = (mb, width = 7) => (mb < 0.5 ? '·' : mb.toFixed(0)).padStart(width);
const widthOf = (g) => Math.max(8, tr(g.label).length + 2);

/** What a category is, said: the VM tags Chromium and V8 give their pages by what puts them there. */
const NAMES = {
  'App-Specific Tag 16': 'V8 heap [tag 16]',
  'App-Specific Tag 15': 'Chromium [tag 15]',
  'App-Specific Tag 14': 'PartitionAlloc [tag 14]',
  'App-Specific Tag 13': 'Oilpan (DOM) [tag 13]',
  'Owned physical footprint (unmapped) (graphics)': 'GPU memory, unmapped',
  'IOAccelerator (graphics)': 'GPU memory, mapped',
};
const nameOf = (category) => NAMES[category] || category;

/** A case's table: a row per role (biggest first), a column per group, the whole tree last. */
function renderCase(name, r) {
  const used = GROUPS.filter((g) => r.groups[g.key] >= 0.5);
  const head = `  ${tr('role').padEnd(18)} ${'×'.padStart(3)} ${tr('total').padStart(7)} │${used.map((g) => tr(g.label).padStart(widthOf(g))).join('')}`;
  const row = (label, count, total, groups) =>
    `  ${label.padEnd(18)} ${String(count).padStart(3)} ${cell(total)} │${used.map((g) => cell(groups[g.key], widthOf(g))).join('')}`;
  const said = `${trn(r.processes, '{n} process', '{n} processes')}, ${tr('{mb} MB footprint', { mb: r.footprint.toFixed(0) })}`;
  const lines = [`${name}${colon()}${said} (MB${r.samples > 1 ? `, ${tr('medians of {n} samples', { n: r.samples })}` : ''})`, head];
  for (const [role, v] of Object.entries(r.roles).sort((a, b) => b[1].footprint - a[1].footprint)) lines.push(row(role, v.count, v.footprint, v.groups));
  lines.push(`  ${'─'.repeat(head.length - 2)}`);
  lines.push(row(tr('all'), r.processes, r.footprint, r.groups));
  return lines.join('\n');
}

/** Each role's biggest categories. */
function renderBiggest(name, r) {
  const lines = [`${name}, the biggest categories of each role (MB):`];
  for (const [role, v] of Object.entries(r.roles).sort((a, b) => b[1].footprint - a[1].footprint)) {
    if (v.footprint < 5) continue;
    lines.push(`  ${role.padEnd(18)} ${v.biggest.filter((c) => c.mb >= 0.5).map((c) => `${nameOf(c.category)} ${c.mb.toFixed(0)}`).join(' · ')}`);
  }
  return lines.join('\n');
}

/** The cases side by side, group by group, each against the first. */
function renderSideBySide(cases) {
  const names = Object.keys(cases);
  if (names.length < 2) return '';
  const first = cases[names[0]];
  const w = Math.max(8, ...names.map((n) => n.length + 1));
  const lw = Math.max(14, ...GROUPS.map((g) => tr(g.label).length + 1), tr('total').length + 1);
  const lines = [tr('what the memory is, side by side (MB):'), `  ${''.padEnd(lw)}${names.map((n) => n.padStart(w)).join('')}   ${names.slice(1).map((n) => `${n} − ${names[0]}`).join('   ')}`];
  const line = (label, of) => {
    const values = names.map((n) => of(cases[n]));
    const diffs = values.slice(1).map((v) => {
      const d = v - values[0];
      const pct = values[0] >= 0.5 ? ` (${d >= 0 ? '+' : '−'}${Math.abs((d / values[0]) * 100).toFixed(0)}%)` : '';
      return `${d >= 0 ? '+' : '−'}${Math.abs(d).toFixed(0)}${pct}`;
    });
    return `  ${label.padEnd(lw)}${values.map((v) => cell(v, w)).join('')}   ${diffs.join('   ')}`;
  };
  for (const g of GROUPS) if (names.some((n) => cases[n].groups[g.key] >= 0.5)) lines.push(line(tr(g.label), (c) => c.groups[g.key]));
  lines.push(line(tr('total'), (c) => c.footprint));
  return lines.join('\n');
}

/** The V8 heaps unbound-electron's isolates wrote, space by space: in memory (live), MB. */
function renderHeaps(name, r, roleOfPid) {
  if (!r.heaps.length) return '';
  const short = (s) => s.replace(/_space$/, '').replace(/^new_large_object$/, 'new large').replace(/_/g, ' ');
  const lines = [`${name}, the V8 heaps of unbound-electron's isolates (UNBOUND_ELECTRON_HEAP_STATS), in memory (live), MB:`];
  for (const h of r.heaps) {
    const who = `${roleOfPid.get(h.pid) || 'process'}${h.thread ? ` thread ${h.thread}` : ''}`;
    const what = String(h.what || '').split('/').pop();
    const spaces = h.spaces
      .filter((s) => s.physical >= 262144)
      .sort((a, b) => b.physical - a.physical)
      .map((s) => `${short(s.name)} ${MB(s.physical).toFixed(1)} (${MB(s.used).toFixed(1)})`);
    lines.push(`  ${who.padEnd(18)} ${what.padEnd(22)} ${MB(h.heap.physical).toFixed(1).padStart(6)} (${MB(h.heap.used).toFixed(1)}): ${spaces.join(' · ')}`);
  }
  return lines.join('\n');
}

/**
 * What --json writes: each case's samples (lists of collect's) summarized, with its command and its last sample's
 * processes (MB).
 */
function resultOf(samples, commands, { at = null, runs = 1, top = 4 } = {}) {
  const result = { at, runs, groups: GROUPS.map(({ key, label }) => ({ key, label })), cases: {} };
  for (const [name, list] of Object.entries(samples)) {
    const last = list[list.length - 1];
    result.cases[name] = {
      command: commands[name],
      ...summarize(list, top),
      lastProcesses: last ? last.processes.map(({ pid, role, label, footprint, groups }) => ({ pid, role, label, footprint: MB(footprint), groups: Object.fromEntries(Object.entries(groups).map(([k, b]) => [k, MB(b)])) })) : [],
      // (Its FrogLight windows' files, as they were at the last sample: what each drew, and how fast.)
      ...(last && last.windows ? { windows: last.windows } : {}),
    };
  }
  return result;
}

const fixed = (v, digits) => (typeof v === 'number' && Number.isFinite(v) ? v.toFixed(digits) : '–');

/**
 * A FrogLight window's file (readWindows') in a line: its size, its last interval's frames a second, those that worked
 * longer than a 60 Hz frame lasts, its work at p50 and p99, its JS heaps. Only what the file has.
 */
function windowLine(w) {
  const out = [];
  if (w.window && typeof w.window.width === 'number') out.push(`${w.window.width}×${w.window.height}${w.window.scale && w.window.scale !== 1 ? ` @${w.window.scale}x` : ''}`);
  const i = w.interval;
  if (i && i.seconds > 0) {
    out.push(`${fixed(i.presented / i.seconds, 1)} frames/s (${i.presented} drawn, ${i.skipped} not, in ${fixed(i.seconds, 1)} s)`);
    if (typeof i.over_16_7 === 'number') out.push(`${i.over_16_7} over 16.7 ms${i.over_33 ? `, ${i.over_33} over 33.3` : ''}`);
    if (i.work_ms && i.work_ms.count) out.push(`work p50 ${fixed(i.work_ms.p50, 2)}, p99 ${fixed(i.work_ms.p99, 2)} ms`);
  } else {
    out.push(`${w.frames.presented} frames drawn, ${w.frames.skipped} not`);
  }
  const worlds = w.js && Array.isArray(w.js.worlds) ? w.js.worlds.filter((x) => x && x.heap) : [];
  if (worlds.length) out.push(`JS ${fixed(MB(worlds.reduce((sum, x) => sum + (x.heap.used || 0), 0)), 1)} MB live in ${worlds.length} world${worlds.length === 1 ? '' : 's'}`);
  return out.join(' · ');
}

/** What is printed for a result (the shape --json writes). */
function render(result) {
  const parts = [];
  for (const [name, r] of Object.entries(result.cases)) {
    parts.push(renderCase(name, r));
    parts.push(renderBiggest(name, r));
    const roleOfPid = new Map((r.lastProcesses || []).map((p) => [p.pid, p.role]));
    const heaps = renderHeaps(name, r, roleOfPid);
    if (heaps) parts.push(heaps);
    if (r.windows && r.windows.length) parts.push([`${name}: its FrogLight windows`, ...r.windows.map((w) => `  ${roleOfPid.get(w.pid) || 'window'} ${w.pid}: ${windowLine(w)}`)].join('\n'));
  }
  const side = renderSideBySide(result.cases);
  if (side) parts.push(side);
  return `${parts.join('\n\n')}\n`;
}

// ---- running it ----

function parse(argv) {
  const options = { runs: 1, at: 40000, samples: 3, interval: 2000, top: 4, json: null, pid: [], cases: [] };
  let i = 0;
  for (; i < argv.length && argv[i] !== '--case'; i++) {
    const name = argv[i].replace(/^--/, '');
    // (The interface's own options, given where it does not open: with no terminal to start from, it needs saying.)
    if (name === 'lang' || name === 'theme' || name === 'user-agent' || name.startsWith('user-agent=')) throw new Error(`${argv[i]} is the interface's: start it from a terminal, or add --window (its LilyFrame window) or --menu`);
    if (!(name in options) || name === 'cases' || i + 1 >= argv.length) throw new Error(`unknown option ${argv[i]}`);
    if (name === 'pid') options.pid.push(Number(argv[++i]));
    else options[name] = name === 'json' ? argv[++i] : Number(argv[++i]);
  }
  for (; i < argv.length; i++) {
    if (argv[i] === '--case') {
      if (i + 1 >= argv.length) throw new Error('--case needs a name and a command');
      options.cases.push({ name: argv[++i], command: [] });
    } else {
      options.cases[options.cases.length - 1].command.push(argv[i]);
    }
  }
  if (options.cases.length === 0 && options.pid.length === 0) throw new Error('nothing to measure: --pid <pid>, or --case <name> <command…>');
  for (const c of options.cases) if (c.command.length === 0) throw new Error(`case ${c.name} has no command`);
  if (options.pid.some((p) => !Number.isInteger(p) || p <= 0)) throw new Error('--pid needs a process id');
  return options;
}

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

async function main() {
  const argv = process.argv.slice(2);
  // (The commands, for scripts and agents: tools/scalpel-cli.cjs, its exit code its own.)
  if (argv.length && require('./scalpel-cli.cjs').isCommand(argv[0])) {
    process.exitCode = await require('./scalpel-cli.cjs').main(argv);
    return;
  }
  const tty = process.stdin.isTTY && process.stdout.isTTY;
  if (argv.includes('--menu') || argv.includes('--window') || ((argv.length === 0 || argv.every((a, i) => /^--(lang|theme|user-agent)$|^--user-agent=/.test(a) || /^--(lang|theme|user-agent)$/.test(argv[i - 1]))) && tty)) {
    // (The interface, tools/scalpel-ui.cjs: in a LilyFrame window unless --menu, or no FrogLight here.)
    const ui = require('./scalpel-ui.cjs');
    const options = ui.parseMenu(argv);
    const missing = options.window === false ? [] : ui.windowMissing();
    if (options.window === false || (missing.length && options.window === null && tty)) {
      if (missing.length && options.window === null) process.stderr.write(`scalpel: no LilyFrame window (${missing.join(', ')} not built): the terminal instead\n`);
      // (Quit is quit: a footprint still reading a big tree does not keep the terminal waiting.)
      return ui.runTerminal(options).then(() => process.exit(0));
    }
    if (missing.length) throw new Error(`no LilyFrame window: ${missing.join(', ')} not built (--menu runs in the terminal)`);
    return ui.openWindow(options, argv);
  }
  const options = parse(argv);
  const samples = {};
  const commands = {};
  // (macOS's footprint one process at a time, as always; elsewhere scalpel-proc's reads, which do not block.)
  const sampleOf = (pid, heapFolder = null) => (process.platform === 'darwin' ? collect(pid, heapFolder) : collectAsync(pid, heapFolder));
  for (const pid of options.pid) {
    samples[`pid ${pid}`] = [await sampleOf(pid)];
    commands[`pid ${pid}`] = `the tree below ${pid}`;
  }
  for (const c of options.cases) (samples[c.name] = []), (commands[c.name] = c.command.join(' '));
  for (let r = 0; r < options.runs && options.cases.length; r++) {
    for (const c of options.cases) {
      const heapFolder = fs.mkdtempSync(path.join(os.tmpdir(), 'scalpel-heaps-'));
      // (FrogLight's windows write how they draw there too: unbound-electron passes FROGLIGHT_STATS on.)
      const env = { ...process.env, UNBOUND_ELECTRON_QUIET: '1', UNBOUND_ELECTRON_HEAP_STATS: heapFolder, FROGLIGHT_STATS: heapFolder };
      const child = spawn(c.command[0], c.command.slice(1), { stdio: 'ignore', detached: true, env });
      await sleep(options.at);
      for (let s = 0; s < options.samples; s++) {
        const sample = await sampleOf(child.pid, heapFolder);
        samples[c.name].push(sample);
        process.stderr.write(`${c.name} run ${r + 1} sample ${s + 1}: ${sample.processes.length} processes, ${MB(sample.processes.reduce((t, p) => t + p.footprint, 0)).toFixed(0)} MB\n`);
        if (s < options.samples - 1) await sleep(options.interval);
      }
      await stop(child);
      fs.rmSync(heapFolder, { recursive: true, force: true });
      await sleep(2000);
    }
  }
  const result = resultOf(samples, commands, options);
  process.stdout.write(render(result));
  if (options.json) fs.writeFileSync(options.json, JSON.stringify(result, null, 2));
}

// (Exported before main runs: the interface, tools/scalpel-ui.cjs, requires this module back.)
module.exports = { GROUPS, groupOf, nameOf, parseFootprint, groupBytes, readHeaps, readWindows, windowLine, heapFolderOf, heapFoldersOf, collect, collectAsync, dissect, summarize, categoriesOf, resultOf, render, renderCase, renderSideBySide, renderHeaps, parse };

if (require.main === module) {
  main().catch((error) => {
    process.stderr.write(`scalpel: ${error.message}\n`);
    process.exit(1);
  });
}
