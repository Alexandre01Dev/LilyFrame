'use strict';
// scalpel's command line, for scripts and AI agents (skills/scalpel/SKILL.md): the trees running now, a tree measured,
// a tree watched for what grows, two measures compared, each printed as text or as one JSON document whose shape is
// fixed (`"schema": "scalpel/1"`, docs/scalpel-cli.md). Its commands sit beside tools/scalpel.cjs's own options, which
// do not change:
//
//   node tools/scalpel.cjs list    [--processes] [--filter <text>] [--limit <n>]
//   node tools/scalpel.cjs measure --pid <pid> [--pid <pid>]… [--picked] [--samples <n>] [--interval <duration>]
//                                  [--top <n>] [--hardware] [--categories]
//   node tools/scalpel.cjs watch   --pid <pid> [--for <duration>] [--every <duration>] [--top <n>] [--hardware]
//   node tools/scalpel.cjs compare <a> <b> [--top <n>]    each a pid (measured now) or a JSON file scalpel wrote
//   node tools/scalpel.cjs unbound-web <url> --output <path.app> [--name <title>] [--width <px>] [--height <px>] [--js none|quickjs|v8] [--watch [--interval <seconds>]]
//   node tools/scalpel.cjs help    [<command>]
//
// Each takes --format text|json (text by default) and --json <file> (the JSON document written there too; `-` prints
// it on stdout, as --format json). With json, stdout holds that one document and nothing else, an error included
// ({ schema, command, error: { code, message } }); progress and diagnostics go to stderr. Exit codes: 0 done, 1 a
// measurement, file access or build failed, 2 the command line is wrong.
//
// Profiling commands only read: ps, lsof, footprint and the hardware's reads (tools/scalpel-hardware.cjs; on Windows
// and Linux tools/scalpel-proc.cjs's, a hidden PowerShell's CIM and /proc), nothing
// sent to the processes it measures. Parsing the command line and making each document are pure functions over plain
// data (what ps said, collect's samples, a saved file's JSON); only `machine` reads the machine. So the command line,
// its JSON above all, can survive a rewrite of scalpel in Froglet unchanged.

const fs = require('node:fs');
const path = require('node:path');
const { execFile } = require('node:child_process');
const scalpel = require('./scalpel.cjs');
const proc = require('./scalpel-proc.cjs');

const SCHEMA = 'scalpel/1';
const MIB = 1048576;
const MB = (bytes) => bytes / MIB;

/** What the numbers of every document are in. */
const UNITS = {
  memory:
    "MB (1 MB is 1048576 bytes) of physical footprint, as macOS's footprint charges it: what a process wrote, plus what was compressed or swapped (Activity Monitor's Memory column); on Windows its private bytes and the GPU memory it holds, on Linux its private dirty pages and swap, by smaps, and its DRM clients' memory. Every footprint, group, role, category, change and min/max/start/end is in it",
  rss: 'MB resident, from ps (list): cheap, read for every process, and not the footprint',
  cpu: "percent of one core, ps's recent average (list): 100 is one core busy",
  t: 'seconds since the first sample',
  slope: 'MB per minute: a least-squares line through the samples',
  pct: 'percent of a, for a change b − a (compare); null below 0.5 MB',
  heaps: "bytes: each V8 isolate of unbound-electron's, as lib/heap-stats.cjs writes it",
  hardware: 'as hardwareUnits says, where there is a hardware field (--hardware)',
};

/** Why a command ended: `code` for the JSON, the exit code from it (usage 2, anything else 1). */
class Failure extends Error {
  constructor(code, message) {
    super(message);
    this.code = code;
  }
}
const usage = (message) => new Failure('usage', message);

const EXIT_CODES = { 0: 'done', 1: 'measurement, file access or app build failed', 2: 'the command line is wrong' };
const ERROR_CODES = {
  usage: 'the command line is wrong (exit 2)',
  'no-process': 'no process with that pid, or none footprint could read (another user’s needs sudo)',
  gone: 'the process ended while it was watched',
  unsupported: 'the command is unavailable on this operating system',
  file: 'unreadable file, missing case or existing app destination',
  failed: 'anything else',
};

// ---- the commands, as data: parsed from it, and said by help ----

const FORMAT = { flag: 'format', value: 'text|json', default: 'text', about: 'text for people; json for one JSON document on stdout, nothing else' };
const JSON_OUT = { flag: 'json', value: 'file', about: 'write the JSON document to this file too; - prints it on stdout, as --format json' };
const PID = (about, repeat) => ({ flag: 'pid', value: 'pid', type: 'pid', required: true, ...(repeat ? { repeat: true } : {}), about });

const COMMANDS = {
  list: {
    about: 'The process trees running now that are worth measuring (unbound-electron, FrogLight, Electron and Chromium apps), each with its processes, RSS and CPU; with --processes, every process instead, to find a pid.',
    args: [],
    options: [
      { flag: 'processes', about: "every process instead of the trees: its program, role, tree, RSS and CPU, each tree's first" },
      { flag: 'filter', value: 'text', about: 'only what matches it, any case: a pid, a name, a label, a program, a role or a tree' },
      { flag: 'limit', value: 'n', type: 'count', default: 50, about: 'at most this many processes with --processes' },
    ],
  },
  measure: {
    about: 'What the memory of a running process tree is made of, now: the tree below each --pid (or, with --picked, those processes alone), by role, group (JS heap, native heap, graphics…), category and process.',
    args: [],
    options: [
      PID('the process whose tree to measure, its descendants with it; again for another tree', true),
      { flag: 'picked', about: 'the --pid processes alone, as one set, without their descendants' },
      { flag: 'samples', value: 'n', type: 'count', default: 1, about: 'how many samples; their medians are reported' },
      { flag: 'interval', value: 'duration', type: 'duration', default: '2s', about: 'between samples' },
      { flag: 'top', value: 'n', type: 'count', default: 4, about: "each role's biggest categories" },
      { flag: 'hardware', about: 'also CPU, GPU, GPU memory, energy, disk, network and threads, by process (a second longer)' },
      { flag: 'categories', about: "each process's own categories too, not only the tree's" },
    ],
  },
  watch: {
    about: 'A running tree sampled again and again: how its memory went in total, by group, role, process and category, each with its slope and whether it grows. For a leak.',
    args: [],
    options: [
      PID('the process whose tree to watch', false),
      { flag: 'for', value: 'duration', type: 'duration', default: '60s', about: 'how long to watch; Ctrl-C ends it early, and what was sampled is reported' },
      { flag: 'every', value: 'duration', type: 'duration', default: '5s', about: 'between samples' },
      { flag: 'top', value: 'n', type: 'count', default: 5, about: 'the processes and categories that changed most' },
      { flag: 'hardware', about: "also the tree's CPU, GPU and energy at each sample" },
    ],
  },
  compare: {
    about: "Two measures side by side, b against a (change is b − a): the total, groups, roles and the categories that changed most. Each is a pid, measured now, or a JSON file scalpel wrote (measure's, --json's, the window's); file.json#case for a case other than its first.",
    args: ['a', 'b'],
    options: [{ flag: 'top', value: 'n', type: 'count', default: 10, about: 'the categories that changed most' }],
  },
  read: {
    about:
      "Files read and interpreted, with no access to the process that wrote them: a trace (Chrome trace events, the black box's trace.json, a Tracy capture exported as JSON), JSON or text logs, a black box report (its folder, or resume.md, trace.json and logs.txt), FrogLight's memory map or heap profile, a JSON file scalpel wrote. What each file is comes from its content, not its name. A summary first, then the slow frames and what ran in them, the longest and most repeated zones, memory over time, the errors and warnings grouped, and a time line; every statement with the files and lines it comes from.",
    args: ['path'],
    options: [
      { flag: 'with', value: 'path', repeat: true, about: 'another file or folder of the same report; again for more' },
      { flag: 'against', value: 'path', repeat: true, about: "compare instead: the report of this path (again for more of it) against <path>'s, figure by figure" },
      { flag: 'rows', value: 'n', type: 'count', default: 12, about: 'the rows shown of each table (text)' },
    ],
  },
  'unbound-web': {
    about: 'Build a macOS app from a public HTTP(S) URL with the installed unbound-web tool. Use URLs without credentials or tokens.',
    args: ['url'],
    options: [
      { flag: 'output', value: 'path.app', required: true, about: 'create a new app here, leaving existing destinations untouched' },
      { flag: 'name', value: 'title', about: 'application and window title (defaults to the page title)' },
      { flag: 'width', value: 'px', default: 1200, about: 'window width in pixels (1 to 8192)' },
      { flag: 'height', value: 'px', default: 800, about: 'window height in pixels (1 to 8192)' },
      { flag: 'js', value: 'none|quickjs|v8', default: 'none', about: 'only enable scripts from trusted pages. The built app runs offline' },
      { flag: 'watch', about: 'check for changes and update the app until Ctrl-C' },
      { flag: 'interval', value: 'seconds', about: 'with --watch, check every 10 to 86400 seconds (default 60)' },
    ],
  },
  help: { about: 'These commands, their options, units and exit codes; with --format json, the same as data.', args: ['command?'], options: [] },
};

/**
 * Whether a command line is for these commands rather than scalpel's own options (tools/scalpel.cjs): a command, help's
 * flags, or any word not an option (a command mistyped: said so, as a usage error).
 */
const isCommand = (word) => Object.hasOwn(COMMANDS, word) || word === '--help' || word === '-h' || (typeof word === 'string' && word !== '' && !word.startsWith('-'));

/** A duration said (500ms, 5s, 2m, 1h, or a number of seconds), in ms; null when it is not one. */
function parseDuration(text) {
  const m = String(text).trim().match(/^(\d+(?:\.\d+)?)\s*(ms|s|m|min|h)?$/);
  if (!m) return null;
  const ms = Math.round(Number(m[1]) * { ms: 1, s: 1000, m: 60000, min: 60000, h: 3600000 }[m[2] || 's']);
  return ms > 0 ? ms : null;
}

function valueOf(option, text) {
  if (option.type === 'pid' || option.type === 'count') {
    const n = Number(text);
    if (!/^\d+$/.test(text) || !Number.isSafeInteger(n) || n <= 0) throw usage(`--${option.flag} needs ${option.type === 'pid' ? 'a process id' : 'a positive whole number'}, not ${text}`);
    return n;
  }
  if (option.type === 'duration') {
    const ms = parseDuration(text);
    if (ms === null) throw usage(`--${option.flag} needs a duration (500ms, 5s, 2m, 1h, or seconds), not ${text}`);
    return ms;
  }
  if (option === FORMAT && text !== 'text' && text !== 'json') throw usage(`--format takes text or json, not ${text}`);
  return text;
}

/**
 * A command line (`node tools/scalpel.cjs <command> …`'s arguments) read: { command, options, args }, every option
 * there with its default, durations in ms; a Failure with code 'usage' when it is wrong.
 */
function parseCommand(argv) {
  const [word, ...rest] = argv;
  const command = word === '--help' || word === '-h' ? 'help' : word;
  const spec = COMMANDS[command];
  if (!spec) throw usage(`unknown command ${word}: ${Object.keys(COMMANDS).join(', ')}`);
  const all = [...spec.options, FORMAT, JSON_OUT];
  const flags = new Map(all.map((o) => [o.flag, o]));
  const options = {};
  for (const o of all) {
    if (o.repeat) options[o.flag] = [];
    else if ('default' in o) options[o.flag] = o.type === 'duration' ? parseDuration(o.default) : o.default;
    else options[o.flag] = o.value ? null : false;
  }
  const args = [];
  for (let i = 0; i < rest.length; i++) {
    const a = rest[i];
    if (!a.startsWith('--')) {
      args.push(a);
      continue;
    }
    const eq = a.indexOf('=');
    const name = a.slice(2, eq < 0 ? undefined : eq);
    const o = flags.get(name);
    if (!o) throw usage(`${command} has no option --${name} (it takes ${all.map((x) => `--${x.flag}`).join(', ')})`);
    if (!o.value) {
      if (eq >= 0) throw usage(`--${name} takes no value`);
      options[name] = true;
      continue;
    }
    const text = eq >= 0 ? a.slice(eq + 1) : rest[++i];
    if (text === undefined) throw usage(`--${name} needs ${o.value === 'text|json' ? 'text or json' : `a ${o.value}`}`);
    if (o.repeat) options[name].push(valueOf(o, text));
    else options[name] = valueOf(o, text);
  }
  for (const o of spec.options) if (o.required && (o.repeat ? options[o.flag].length === 0 : options[o.flag] === null)) throw usage(`${command} needs --${o.flag} <${o.value}>`);
  const wanted = spec.args.filter((x) => !x.endsWith('?')).length;
  if (command === 'unbound-web' && options.interval !== null && !options.watch) throw usage('--interval requires --watch');
  if (command === 'unbound-web' && args.length !== 1) throw usage('unbound-web takes one public URL');
  if (args.length < wanted || args.length > spec.args.length) throw usage(spec.args.length ? `${command} takes ${spec.args.map((x) => `<${x.replace('?', '')}>`).join(' ')}${wanted < spec.args.length ? ' (optional)' : ''}, not ${args.length ? args.join(' ') : 'nothing'}` : `${command} takes no ${args[0].startsWith('-') ? 'option' : 'argument'} ${args[0]}`);
  if (command === 'help' && args.length && !Object.hasOwn(COMMANDS, args[0])) throw usage(`no command ${args[0]}: ${Object.keys(COMMANDS).join(', ')}`);
  if (command === 'watch' && options.for < options.every) throw usage('--for must be at least --every: a trend needs two samples');
  if (options.json === '-') options.format = 'json';
  return { command, options, args };
}

/** Whether a command line asked for JSON, read without parsing it (to say a parsing error as JSON). */
function jsonAsked(argv) {
  return argv.some((a, i) => a === '--format=json' || a === '--json=-' || (a === '--format' && argv[i + 1] === 'json') || (a === '--json' && argv[i + 1] === '-'));
}

// ---- the documents: pure, over plain data ----

const envelope = (command, now, body) => ({ schema: SCHEMA, command, taken: new Date(now).toISOString(), units: UNITS, ...body });

/** Every number not whole rounded to three decimals (MB to the KB): a document said in fewer, steadier digits. */
function tidy(value) {
  if (typeof value === 'number') return Number.isInteger(value) || !Number.isFinite(value) ? value : Math.round(value * 1000) / 1000;
  if (Array.isArray(value)) return value.map(tidy);
  if (value && typeof value === 'object') return Object.fromEntries(Object.entries(value).map(([k, v]) => [k, tidy(v)]));
  return value;
}

const matches = (filter, ...texts) => !filter || texts.some((t) => t !== null && t !== undefined && String(t).toLowerCase().includes(filter.toLowerCase()));

/** ps's `pid %cpu` table, by pid. */
function cpuTable(text) {
  const byPid = new Map();
  for (const line of String(text || '').split('\n')) {
    const m = line.trim().match(/^(\d+)\s+(\d+(?:[.,]\d+)?)$/);
    if (m) byPid.set(Number(m[1]), Number(m[2].replace(',', '.')));
  }
  return byPid;
}

/** list: the trees (scalpel-ui's listTrees'), those the filter matches. */
function listDoc(trees, { filter = null, now = Date.now() } = {}) {
  const shown = trees.filter((t) => matches(filter, t.pid, t.name, t.label, t.kind, t.bundle));
  return envelope('list', now, {
    view: 'trees',
    filter,
    trees: shown.map((t) => ({
      pid: t.pid,
      kind: t.kind,
      name: t.name,
      label: t.label || '',
      processes: t.processes,
      rss: MB(t.rss),
      cpu: t.cpu ?? null,
      pids: t.pids || [t.pid],
      native: t.native ?? null,
      jsBridge: t.jsBridge ?? null,
      bundle: t.bundle || null,
      vscode: Boolean(t.vscode),
      except: t.except || [],
    })),
  });
}

/** list --processes: every process (scalpel-ui's processRows'), those the filter matches, `limit` of them at most. */
function processesDoc(rows, cpuByPid, { filter = null, limit = 50, now = Date.now() } = {}) {
  const all = rows.filter((r) => matches(filter, r.pid, r.program, r.role, r.tree));
  return envelope('list', now, {
    view: 'processes',
    filter,
    total: all.length,
    shown: Math.min(limit, all.length),
    processes: all.slice(0, limit).map((r) => ({ pid: r.pid, program: r.program, role: r.role, rss: MB(r.rss), cpu: cpuByPid.has(r.pid) ? cpuByPid.get(r.pid) : null, tree: r.tree, kind: r.kind, top: Boolean(r.top) })),
  });
}

/** What a measure is called: the tree below a pid, or processes picked. */
const caseName = (pids, picked) => (picked ? `picked ${pids.join(',')}` : `pid ${pids[0]}`);

/**
 * measure: each case's samples (collect's), as tools/scalpel.cjs's --json says them (resultOf: medians, roles, heaps,
 * the last sample's processes, FrogLight's windows), with its pid, every category of the tree, and what was asked
 * beside: each process's categories, what the processes took of the machine.
 */
function measureDoc(samples, sources, { top = 4, hardware = false, categories = false, now = Date.now(), hardwareOf = null, hardwareUnits = null } = {}) {
  const { cases } = scalpel.resultOf(samples, Object.fromEntries(Object.entries(sources).map(([name, s]) => [name, s.command])), { top });
  const out = {};
  for (const [name, list] of Object.entries(samples)) {
    const last = list[list.length - 1];
    const c = { ...sources[name].who, ...cases[name], categories: scalpel.categoriesOf(list) };
    if (categories) {
      const own = new Map(last.processes.map((p) => [p.pid, p.categories]));
      c.lastProcesses = c.lastProcesses.map((p) => ({ ...p, categories: categoryList(own.get(p.pid) || []) }));
    }
    if (hardware && hardwareOf) c.hardware = hardwareOf(last);
    out[name] = c;
  }
  return envelope('measure', now, { ...(hardware && hardwareUnits ? { hardwareUnits } : {}), groups: scalpel.GROUPS.map(({ key, label }) => ({ key, label })), cases: out });
}

/** A process's categories, in MB, biggest first. */
function categoryList(categories) {
  return categories
    .filter((c) => c.dirty > 0)
    .map((c) => ({ category: c.category, group: scalpel.groupOf(c.category), mb: MB(c.dirty) }))
    .sort((a, b) => b.mb - a.mb || (a.category < b.category ? -1 : 1));
}

/** One sample's totals, in MB: the tree, each group, role, process and category; what the tree took of the machine. */
function pointOf(sample, t, hardware = null) {
  const point = { t, processes: sample.processes.length, footprint: 0, groups: Object.fromEntries(scalpel.GROUPS.map((g) => [g.key, 0])), roles: {}, pids: {}, categories: {} };
  for (const p of sample.processes) {
    const mb = MB(p.footprint);
    point.footprint += mb;
    for (const [key, bytes] of Object.entries(p.groups)) point.groups[key] += MB(bytes);
    point.roles[p.role] = (point.roles[p.role] || 0) + mb;
    point.pids[p.pid] = { role: p.role, label: p.label, mb };
    for (const c of p.categories) point.categories[c.category] = (point.categories[c.category] || 0) + MB(c.dirty);
  }
  if (hardware) point.hardware = hardware;
  return point;
}

const mean = (values) => values.reduce((s, v) => s + v, 0) / values.length;

/**
 * How a value went (points { t, v }, t in seconds, v in MB): where it started and ended, its least and most, its change,
 * a least-squares line's slope (MB a minute) and how well a line explains it (r², 0 to 1), and its trend (trendOf).
 */
function fitOf(points) {
  if (!points.length) return null;
  const values = points.map((p) => p.v);
  const base = { samples: points.length, start: values[0], end: values[values.length - 1], min: Math.min(...values), max: Math.max(...values), change: values[values.length - 1] - values[0] };
  if (points.length < 2) return { ...base, slope: null, r2: null, trend: 'unknown' };
  const xs = points.map((p) => p.t / 60);
  const mx = mean(xs);
  const my = mean(values);
  let sxx = 0;
  let sxy = 0;
  let syy = 0;
  for (let i = 0; i < xs.length; i++) {
    sxx += (xs[i] - mx) ** 2;
    sxy += (xs[i] - mx) * (values[i] - my);
    syy += (values[i] - my) ** 2;
  }
  const slope = sxx ? sxy / sxx : 0;
  const r2 = sxx && syy ? (sxy * sxy) / (sxx * syy) : syy ? 0 : 1;
  return { ...base, slope, r2, trend: trendOf(slope * (xs[xs.length - 1] - xs[0]), my, r2, points.length, base.max - base.min) };
}

/**
 * How a value went, said from its fitted change (the line's, start to end), its mean, r², samples and range: noisy when
 * it moved (5% of its mean, 1 MB at least, from its least to its most) but a line explains it badly (r² under 0.5, from
 * 4 samples); else flat when the fitted change is under 1 MB or 1% of the mean, whichever is more; else growing or
 * shrinking.
 */
function trendOf(fitted, average, r2, n, range = 0) {
  if (n >= 4 && r2 < 0.5 && range >= Math.max(1, Math.abs(average) * 0.05)) return 'noisy';
  if (Math.abs(fitted) < Math.max(1, Math.abs(average) * 0.01)) return 'flat';
  return fitted > 0 ? 'growing' : 'shrinking';
}

const mbText = (v) => `${Math.abs(v) >= 100 ? v.toFixed(0) : v.toFixed(1)} MB`;
const signedMb = (v) => `${v >= 0 ? '+' : '−'}${mbText(Math.abs(v))}`;
function spanText(seconds) {
  const s = Math.round(seconds);
  const m = Math.floor(s / 60);
  return m ? `${m} min${s % 60 ? ` ${s % 60} s` : ''}` : `${s} s`;
}

/** What a watch found, in a sentence: the tree's trend, and what moved most within it. */
function watchSummary(total, groups, processes, categories, seconds) {
  const span = spanText(seconds);
  if (total.trend === 'unknown') return `One sample, ${mbText(total.end)}: watch longer for a trend.`;
  if (total.trend === 'flat') return `The tree held at about ${mbText(total.end)} over ${span} (${signedMb(total.change)}).`;
  if (total.trend === 'noisy') return `The tree went up and down between ${mbText(total.min)} and ${mbText(total.max)} over ${span}, with no steady trend.`;
  const growing = total.trend === 'growing';
  const along = (f) => (growing ? f.change > 0 : f.change < 0);
  const group = Object.entries(groups)
    .filter(([, f]) => f && along(f))
    .sort((a, b) => Math.abs(b[1].change) - Math.abs(a[1].change))[0];
  const label = group ? scalpel.GROUPS.find((g) => g.key === group[0]).label : null;
  const category = categories.find(along);
  const process = processes.find(along);
  const parts = [`The tree ${growing ? 'grew' : 'shrank'} ${mbText(Math.abs(total.change))} in ${span} (${total.slope >= 0 ? '+' : '−'}${Math.abs(total.slope).toFixed(1)} MB/min), from ${mbText(total.start)} to ${mbText(total.end)}`];
  if (group) parts.push(`most of it ${label} (${signedMb(group[1].change)})`);
  if (category) parts.push(`the category that moved most is ${scalpel.nameOf(category.category)} (${signedMb(category.change)})`);
  if (process) parts.push(`the process ${process.role} ${process.pid} (${signedMb(process.change)})`);
  return `${parts.join('; ')}.`;
}

/**
 * watch: the points (pointOf's) fitted, the total, each group and role, the processes and categories that changed most;
 * the processes that came and went; the series, for a graph.
 */
function watchDoc(points, { pid, every, duration, ended = 'done', top = 5, hardware = false, hardwareUnits = null, now = Date.now() } = {}) {
  const along = (f) => fitOf(points.map((p) => ({ t: p.t, v: f(p) })).filter((x) => typeof x.v === 'number'));
  const keysOf = (f) => [...new Set(points.flatMap((p) => Object.keys(f(p))))];
  const byChange = (a, b) => Math.abs(b.change) - Math.abs(a.change) || b.end - a.end;
  const total = along((p) => p.footprint);
  const groups = Object.fromEntries(scalpel.GROUPS.map((g) => [g.key, along((p) => p.groups[g.key])]));
  const roles = Object.fromEntries(keysOf((p) => p.roles).map((role) => [role, along((p) => p.roles[role] || 0)]));
  const allProcesses = keysOf((p) => p.pids).map((key) => {
    const { role, label } = points.find((p) => p.pids[key]).pids[key];
    return { pid: Number(key), role, label, ...along((p) => (p.pids[key] ? p.pids[key].mb : null)) };
  });
  const processes = [...allProcesses].sort(byChange).slice(0, top);
  const categories = keysOf((p) => p.categories)
    .map((category) => ({ category, name: scalpel.nameOf(category), group: scalpel.groupOf(category), ...along((p) => p.categories[category] || 0) }))
    .filter((c) => c.max - c.min >= MOVED)
    .sort(byChange)
    .slice(0, top);
  const first = points[0];
  const last = points[points.length - 1];
  const seconds = last.t - first.t;
  return envelope('watch', now, {
    ...(hardware && hardwareUnits ? { hardwareUnits } : {}),
    pid,
    every: every / 1000,
    for: duration / 1000,
    seconds,
    ended,
    summary: watchSummary(total, groups, processes, categories, seconds),
    total,
    groups,
    roles,
    processes,
    categories,
    came: Object.keys(last.pids).filter((k) => !first.pids[k]).map(Number),
    went: Object.keys(first.pids).filter((k) => !last.pids[k]).map(Number),
    series: points.map((p) => ({ t: p.t, processes: p.processes, footprint: p.footprint, groups: p.groups, ...(p.hardware ? { hardware: p.hardware } : {}) })),
  });
}

/**
 * The case of a document scalpel wrote that compare reads: `name`'s, or its first; a Failure with code 'file' when it
 * has none (a watch's, or not scalpel's).
 */
function caseOf(doc, name = null, file = 'the file') {
  const cases = doc && typeof doc === 'object' && doc.cases && typeof doc.cases === 'object' ? doc.cases : null;
  const names = cases ? Object.keys(cases) : [];
  if (!names.length) throw new Failure('file', `${file} has no measure in it (a file of measure's, --json's or the window's has cases)`);
  if (name !== null && !Object.hasOwn(cases, name)) throw new Failure('file', `${file} has no case ${name}: ${names.join(', ')}`);
  return { name: name ?? names[0], case: cases[name ?? names[0]] };
}

/** One side of a compare: a case's totals, groups, roles and categories (every one, or each role's biggest of an older file). */
function sideOf(source, c) {
  const all = Array.isArray(c.categories);
  const categories = new Map();
  if (all) for (const x of c.categories) categories.set(x.category, x.mb);
  else for (const r of Object.values(c.roles || {})) for (const x of r.biggest || []) categories.set(x.category, (categories.get(x.category) || 0) + x.mb);
  return {
    source: { ...source, categories: all ? 'all' : "each role's biggest" },
    footprint: c.footprint || 0,
    processes: c.processes || 0,
    groups: c.groups || {},
    roles: Object.fromEntries(Object.entries(c.roles || {}).map(([role, v]) => [role, v.footprint || 0])),
    categories,
  };
}

const diffOf = (a, b) => ({ a, b, change: b - a, pct: a >= 0.5 ? ((b - a) / a) * 100 : null });

/** What moved less than this (MB) is not among the categories that changed most: 50 KB. */
const MOVED = 0.05;

/** compare: b against a, the total, each group and role, the categories that changed most; a sentence saying it. */
function compareDoc(a, b, { top = 10, now = Date.now() } = {}) {
  const total = diffOf(a.footprint, b.footprint);
  const groups = Object.fromEntries(scalpel.GROUPS.map((g) => [g.key, diffOf(a.groups[g.key] || 0, b.groups[g.key] || 0)]));
  const roles = Object.fromEntries([...new Set([...Object.keys(a.roles), ...Object.keys(b.roles)])].map((role) => [role, diffOf(a.roles[role] || 0, b.roles[role] || 0)]));
  const categories = [...new Set([...a.categories.keys(), ...b.categories.keys()])]
    .map((category) => ({ category, name: scalpel.nameOf(category), group: scalpel.groupOf(category), ...diffOf(a.categories.get(category) || 0, b.categories.get(category) || 0) }))
    .filter((c) => Math.abs(c.change) >= MOVED)
    .sort((x, y) => Math.abs(y.change) - Math.abs(x.change) || y.b - x.b)
    .slice(0, top);
  const group = Object.entries(groups).sort((x, y) => Math.abs(y[1].change) - Math.abs(x[1].change))[0];
  const pct = total.pct === null ? '' : ` (${total.pct >= 0 ? '+' : '−'}${Math.abs(total.pct).toFixed(0)}%)`;
  const summary =
    Math.abs(total.change) < 0.5
      ? `b is the same as a, ${mbText(total.b)}.`
      : `b is ${mbText(Math.abs(total.change))}${pct} ${total.change > 0 ? 'more' : 'less'} than a (${mbText(total.b)} against ${mbText(total.a)}); the group that moved most is ${scalpel.GROUPS.find((g) => g.key === group[0]).label} (${signedMb(group[1].change)})${categories.length ? `, and the category ${categories[0].name} (${signedMb(categories[0].change)})` : ''}.`;
  return envelope('compare', now, { a: a.source, b: b.source, summary, total, processes: diffOf(a.processes, b.processes), groups, roles, categories });
}

/** help: the commands, their options and arguments, the units, exit and error codes; one command's alone if named. */
function helpDoc(only = null, now = Date.now()) {
  const option = (o) => ({ flag: `--${o.flag}`, ...(o.value ? { value: o.value } : {}), ...('default' in o ? { default: o.default } : {}), ...(o.required ? { required: true } : {}), ...(o.repeat ? { repeat: true } : {}), about: o.about });
  const commands = Object.entries(COMMANDS)
    .filter(([name]) => !only || name === only)
    .map(([name, spec]) => ({ name, usage: usageOf(name), about: spec.about, args: spec.args, options: spec.options.map(option) }));
  return envelope('help', now, {
    usage: 'node tools/scalpel.cjs <command> [options]   (no command, from a terminal: the interface)',
    commands,
    common: [FORMAT, JSON_OUT].map(option),
    durations: '500ms, 5s, 2m, 1h, or a number of seconds',
    exitCodes: EXIT_CODES,
    errorCodes: ERROR_CODES,
    macOS: 'measure, watch and compare read footprint on macOS, private bytes and GPU memory on Windows, smaps on Linux; list works wherever ps does',
  });
}

function usageOf(name) {
  const spec = COMMANDS[name];
  const options = spec.options.map((o) => {
    const text = `--${o.flag}${o.value ? ` <${o.value}>` : ''}`;
    return o.required ? `${text}${o.repeat ? '…' : ''}` : `[${text}]`;
  });
  return ['node tools/scalpel.cjs', name, ...spec.args.map((x) => (x.endsWith('?') ? `[<${x.slice(0, -1)}>]` : `<${x}>`)), ...options].join(' ');
}

// ---- said as text ----

const fixed = (v, digits = 1) => (typeof v === 'number' && Number.isFinite(v) ? v.toFixed(digits) : '–');
// (A change too small to show its sign shows none: 0.0, not −0.0.)
const signed = (v, digits = 1) => {
  if (typeof v !== 'number' || !Number.isFinite(v)) return '–';
  const text = Math.abs(v).toFixed(digits);
  return Number(text) === 0 ? text : `${v > 0 ? '+' : '−'}${text}`;
};
/** Rows in columns: a column of numbers (as its first row below the head has it) to the right, the last as it is. */
const table = (rows) => {
  const widths = rows[0].map((_, i) => Math.max(...rows.map((r) => String(r[i]).length)));
  const right = rows[0].map((_, i) => rows.length > 1 && (typeof rows[1][i] === 'number' || /^[+−]?[\d.]+%?$|^–$/.test(String(rows[1][i]))));
  return rows.map((r) => `  ${r.map((cell, i) => (i === r.length - 1 ? String(cell) : right[i] ? String(cell).padStart(widths[i]) : String(cell).padEnd(widths[i]))).join('  ')}`.trimEnd()).join('\n');
};

function listText(doc) {
  if (doc.view === 'processes') {
    if (!doc.processes.length) return `No process${doc.filter ? ` matches ${doc.filter}` : ''}.\n`;
    const rows = [['pid', 'RSS MB', 'CPU %', 'role', 'program', 'tree'], ...doc.processes.map((p) => [p.pid, fixed(p.rss, 0), fixed(p.cpu), p.role, p.program, p.tree || ''])];
    return `${table(rows)}\n${doc.shown < doc.total ? `  (${doc.shown} of ${doc.total}: --limit, or --filter)\n` : ''}`;
  }
  if (!doc.trees.length) return `No tree to measure${doc.filter ? ` matches ${doc.filter}` : ''} (list --processes lists every process).\n`;
  const rows = [['pid', 'kind', 'processes', 'RSS MB', 'CPU %', 'name'], ...doc.trees.map((t) => [t.pid, t.kind, t.processes, fixed(t.rss, 0), fixed(t.cpu), `${t.name}${t.label ? ` · ${t.label}` : ''}`])];
  return `${table(rows)}\n`;
}

function measureText(doc) {
  const out = [scalpel.render({ cases: doc.cases }).trimEnd()];
  for (const [name, c] of Object.entries(doc.cases)) {
    if (!c.hardware || !c.hardware.totals) continue;
    const t = c.hardware.totals;
    out.push(`${name}, beyond memory: CPU ${fixed(t.cpu === null ? null : t.cpu * 100)}% of a core, GPU ${fixed(t.gpu === null ? null : t.gpu * 100)}%, ${fixed(t.energy, 2)} W, ${t.threads ?? '–'} threads`);
  }
  return `${out.join('\n\n')}\n`;
}

function watchText(doc) {
  const row = (label, f) => [label, fixed(f.start), fixed(f.end), signed(f.change), signed(f.slope), f.trend];
  const rows = [['', 'start MB', 'end MB', 'change', 'MB/min', 'trend'], row('tree', doc.total)];
  for (const g of scalpel.GROUPS) if (doc.groups[g.key] && Math.max(doc.groups[g.key].start, doc.groups[g.key].end) >= 0.5) rows.push(row(`  ${g.label}`, doc.groups[g.key]));
  for (const [role, f] of Object.entries(doc.roles)) rows.push(row(`role ${role}`, f));
  for (const p of doc.processes) rows.push(row(`process ${p.pid} ${p.role}`, p));
  for (const c of doc.categories) rows.push(row(c.name, c));
  const moved = [doc.came.length ? `came: ${doc.came.join(', ')}` : '', doc.went.length ? `went: ${doc.went.join(', ')}` : ''].filter(Boolean).join(' · ');
  const ended = doc.ended === 'done' ? '' : doc.ended === 'gone' ? ' (the process ended)' : ' (interrupted)';
  return `${doc.summary}\n${doc.series.length} samples over ${spanText(doc.seconds)}${ended}\n${table(rows)}\n${moved ? `  ${moved}\n` : ''}`;
}

function compareText(doc) {
  const say = (s) => (s.file ? `${s.file}${s.case ? `#${s.case}` : ''}` : `pid ${s.pid}`);
  const row = (label, d) => [label, fixed(d.a), fixed(d.b), signed(d.change), d.pct === null ? '' : `${signed(d.pct, 0)}%`];
  const rows = [['', 'a MB', 'b MB', 'change', '%'], row('total', doc.total)];
  for (const g of scalpel.GROUPS) if (Math.max(doc.groups[g.key].a, doc.groups[g.key].b) >= 0.5) rows.push(row(`  ${g.label}`, doc.groups[g.key]));
  for (const [role, d] of Object.entries(doc.roles)) rows.push(row(`role ${role}`, d));
  for (const c of doc.categories) rows.push(row(c.name, c));
  return `a: ${say(doc.a)}\nb: ${say(doc.b)}\n${doc.summary}\n${table(rows)}\n`;
}

function helpText(doc) {
  const lines = [`scalpel: what a process tree's memory is made of (macOS, Windows, Linux). ${doc.usage}`, ''];
  for (const c of doc.commands) {
    lines.push(c.usage, `    ${c.about}`);
    for (const o of c.options) lines.push(`    ${`${o.flag}${o.value ? ` <${o.value}>` : ''}`.padEnd(24)} ${o.about}${'default' in o ? ` (${o.default})` : ''}`);
    lines.push('');
  }
  lines.push('Every command:');
  for (const o of doc.common) lines.push(`    ${`${o.flag} <${o.value}>`.padEnd(24)} ${o.about}`);
  lines.push('', `Durations: ${doc.durations}. Exit codes: ${Object.entries(doc.exitCodes).map(([k, v]) => `${k} ${v}`).join('; ')}.`, `JSON: "schema": "${SCHEMA}", MB throughout (units says each); docs/scalpel-cli.md.`);
  return `${lines.join('\n')}\n`;
}

/** read's report for a terminal (tools/scalpel-report.cjs writes it). */
const readText = (doc) => `${require('./scalpel-report.cjs').textOf(doc.report, { rows: doc.rows })}\n`;

const TEXT = { list: listText, measure: measureText, watch: watchText, compare: compareText, read: readText, 'unbound-web': (doc) => doc.output + '\n', help: helpText };

// ---- the machine, read ----

const runAsync = (file, args) =>
  new Promise((resolve) => {
    execFile(file, args, { encoding: 'utf8', maxBuffer: 1 << 26 }, (error, stdout) => resolve(typeof stdout === 'string' ? stdout : ''));
  });

const elsewhere = process.platform !== 'darwin' && proc.supported;

/** What the commands read of the machine; apart from them, so the tests (and a port) can give another. */
const machine = {
  buildWeb: (settings, output, controls) => require('./scalpel-unbound-web.cjs').build(settings, () => output, controls),
  trees: () => require('./scalpel-ui.cjs').listTrees(0),
  // (Windows and Linux: scalpel-proc's tables, in ps's shape.)
  table: () => (elsewhere ? proc.table('rss') : runAsync('/bin/ps', ['-axww', '-o', 'pid=,ppid=,rss=,command='])),
  cpu: () => (elsewhere ? proc.cpu() : runAsync('/bin/ps', ['-axo', 'pid=,%cpu='])),
  running: async (pid) => (elsewhere ? proc.running(pid) : (await runAsync('/bin/ps', ['-o', 'pid=', '-p', String(pid)])).trim() === String(pid)),
  // (Scalpel's own process left out of a tree it runs inside, with what it runs: ps, footprint.)
  sample: (pids, picked, hardware) => scalpel.collectAsync(picked ? pids : pids[0], undefined, { hardware, except: [process.pid] }),
  hardwareOf: (sample) => require('./scalpel-ui.cjs').hardwareSummary(sample),
  hardwareUnits: () => require('./scalpel-ui.cjs').HARDWARE_UNITS,
  platform: process.platform,
};

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, Math.max(0, ms)));

const MEASURED_ON = ['darwin', 'win32', 'linux'];

function mustMeasure(m) {
  if (!MEASURED_ON.includes(m.platform)) throw new Failure('unsupported', `scalpel reads macOS's footprint, Windows' private bytes or Linux's smaps (here: ${m.platform}); list works, measure, watch and compare do not`);
}

/** A sample of each case, or a Failure saying which process is not there. */
async function sampled(m, pids, picked, hardware) {
  const sample = await m.sample(pids, picked, hardware);
  if (sample.processes.length) return sample;
  const missing = [];
  for (const pid of pids) if (!(await m.running(pid))) missing.push(pid);
  throw new Failure('no-process', missing.length ? `no process ${missing.join(', ')}` : `footprint could read nothing of ${pids.join(', ')} (another user's processes need sudo)`);
}

async function measure(o, m, log, now) {
  mustMeasure(m);
  const groupsOf = o.picked ? [o.pid] : o.pid.map((pid) => [pid]);
  const samples = {};
  const sources = {};
  for (const pids of groupsOf) {
    const name = caseName(pids, o.picked);
    samples[name] = [];
    sources[name] = { command: o.picked ? `the processes ${pids.join(', ')}, picked by hand` : `the tree below ${pids[0]}`, who: o.picked ? { pids } : { pid: pids[0] } };
    for (let s = 0; s < o.samples; s++) {
      if (s) await sleep(o.interval);
      const sample = await sampled(m, pids, o.picked, o.hardware);
      samples[name].push(sample);
      log(`${name} sample ${s + 1}/${o.samples}: ${sample.processes.length} processes, ${mbText(MB(sample.processes.reduce((t, p) => t + p.footprint, 0)))}`);
    }
  }
  return measureDoc(samples, sources, { top: o.top, hardware: o.hardware, categories: o.categories, now: now(), hardwareOf: m.hardwareOf, hardwareUnits: o.hardware ? m.hardwareUnits() : null });
}

async function watch(o, m, log, now, signals) {
  mustMeasure(m);
  if (!(await m.running(o.pid))) throw new Failure('no-process', `no process ${o.pid}`);
  const points = [];
  let ended = 'done';
  let wake = null;
  let interrupted = false;
  const onInterrupt = () => {
    interrupted = true;
    if (wake) wake();
  };
  // (A pause Ctrl-C cuts short: what was sampled is reported at once.)
  const pause = (ms) =>
    new Promise((resolve) => {
      const timer = setTimeout(resolve, ms);
      wake = () => (clearTimeout(timer), resolve());
    });
  signals.on('SIGINT', onInterrupt);
  try {
    const start = Date.now();
    for (let k = 0; start + k * o.every <= start + o.for; k++) {
      const left = start + k * o.every - Date.now();
      if (left > 0) await pause(left);
      if (interrupted) break;
      const begun = Date.now();
      const sample = await m.sample([o.pid], false, o.hardware);
      if (!sample.processes.length) {
        ended = 'gone';
        break;
      }
      const hardware = o.hardware ? (m.hardwareOf(sample) || {}).totals || null : null;
      points.push(pointOf(sample, (begun - start) / 1000, hardware));
      log(`watch ${o.pid}: sample ${points.length} at ${spanText((begun - start) / 1000)}, ${mbText(points[points.length - 1].footprint)}`);
      if (interrupted) break;
    }
  } finally {
    signals.removeListener('SIGINT', onInterrupt);
  }
  if (interrupted) ended = 'interrupted';
  if (!points.length) throw new Failure(ended === 'gone' ? 'gone' : 'failed', ended === 'gone' ? `process ${o.pid} ended before its first sample` : 'interrupted before the first sample');
  return watchDoc(points, { pid: o.pid, every: o.every, duration: o.for, ended, top: o.top, hardware: o.hardware, hardwareUnits: o.hardware ? m.hardwareUnits() : null, now: now() });
}

/** One side of compare from its argument: a pid measured now, or a file (file.json#case). */
async function side(arg, m, log, now) {
  if (/^\d+$/.test(arg) && !fs.existsSync(arg)) {
    const doc = await measure({ pid: [Number(arg)], picked: false, samples: 1, interval: 0, top: 4, hardware: false, categories: false }, m, log, now);
    return sideOf({ pid: Number(arg) }, Object.values(doc.cases)[0]);
  }
  const hash = arg.lastIndexOf('#');
  const [file, name] = hash > 0 && !fs.existsSync(arg) ? [arg.slice(0, hash), arg.slice(hash + 1)] : [arg, null];
  let doc;
  try {
    doc = JSON.parse(fs.readFileSync(file, 'utf8'));
  } catch (error) {
    throw new Failure('file', `${file}: ${error.code === 'ENOENT' ? 'no such file' : error.message}`);
  }
  const picked = caseOf(doc, name, file);
  return sideOf({ file: path.resolve(file), case: picked.name, ...(doc.taken ? { taken: doc.taken } : {}) }, picked.case);
}

/** A parsed command done: its document, before tidy. */
async function execute({ command, options, args }, { m = machine, log = () => {}, now = Date.now, signals = process } = {}) {
  switch (command) {
    case 'help':
      return helpDoc(args[0] || null, now());
    case 'list': {
      if (!options.processes) return listDoc(await m.trees(), { filter: options.filter, now: now() });
      const [table, cpu, trees] = await Promise.all([m.table(), m.cpu(), m.trees()]);
      return processesDoc(require('./scalpel-ui.cjs').processRows(table, trees), cpuTable(cpu), { filter: options.filter, limit: options.limit, now: now() });
    }
    case 'measure':
      return measure(options, m, log, now);
    case 'watch':
      return watch(options, m, log, now, signals);
    case 'compare': {
      mustMeasure(m);
      const a = await side(args[0], m, log, now);
      const b = await side(args[1], m, log, now);
      return compareDoc(a, b, { top: options.top, now: now() });
    }
    case 'unbound-web': {
      const { name, width, height, js, output, watch, interval } = options;
      const settings = { url: args[0], name: name ?? '', width, height, js, watch, interval: interval ?? 60 };
      const controller = new AbortController();
      const stop = () => controller.abort();
      const notify = (event) => {
        log(event.phase + ' ' + event.output);
        if (event.omitted) log('Warning: a resource, script or update could not be included.');
      };
      if (watch) signals.on('SIGINT', stop).on('SIGTERM', stop);
      try {
        const result = await m.buildWeb(settings, output, { signal: controller.signal, notify });
        if (result.error) throw new Failure(result.error, result.message);
        if (result.canceled) throw new Failure('failed', 'App creation canceled.');
        if (result.omitted && !watch) log('Warning: some resources or scripts were omitted.');
        return envelope(command, now(), { output: result.output, omitted: Boolean(result.omitted), ...(watch ? { stopped: true } : {}) });
      } finally {
        if (watch) signals.off('SIGINT', stop).off('SIGTERM', stop);
      }
    }
    case 'read': {
      const reports = require('./scalpel-report.cjs');
      const paths = [args[0], ...options.with];
      const loaded = options.against.length ? await reports.compare(paths, options.against) : await reports.load(paths);
      if (!loaded.report.files.length && !options.against.length) throw new Failure('file', loaded.report.notes.map((n) => n.text).join('; ') || `${args[0]}: nothing to read`);
      return envelope('read', now(), { paths: loaded.paths, rows: options.rows, report: loaded.report, sources: loaded.sources });
    }
    default:
      throw usage(`unknown command ${command}`);
  }
}

/**
 * A command line run: its document printed (text, or JSON alone on stdout), written to --json's file if one is named,
 * diagnostics on stderr; the exit code returned (0, 1, 2).
 */
async function main(argv, { stdout = process.stdout, stderr = process.stderr, m = machine, now = Date.now, signals = process } = {}) {
  let parsed = null;
  try {
    parsed = parseCommand(argv);
    const doc = tidy(await execute(parsed, { m, now, signals, log: (line) => stderr.write(`${line}\n`) }));
    const json = `${JSON.stringify(doc, null, 2)}\n`;
    if (parsed.options.json && parsed.options.json !== '-') fs.writeFileSync(path.resolve(parsed.options.json), json, { flag: parsed.command === 'unbound-web' ? 'wx' : 'w' });
    stdout.write(parsed.options.format === 'json' ? json : TEXT[doc.command](doc));
    return 0;
  } catch (error) {
    const code = error instanceof Failure ? error.code : 'failed';
    stderr.write(`scalpel: ${error.message}${code === 'usage' ? ' (node tools/scalpel.cjs help)' : ''}\n`);
    if (parsed ? parsed.options.format === 'json' : jsonAsked(argv)) stdout.write(`${JSON.stringify({ schema: SCHEMA, command: parsed ? parsed.command : argv[0] || null, error: { code, message: error.message } }, null, 2)}\n`);
    return code === 'usage' ? 2 : 1;
  }
}

module.exports = {
  SCHEMA,
  UNITS,
  COMMANDS,
  EXIT_CODES,
  ERROR_CODES,
  Failure,
  isCommand,
  parseDuration,
  parseCommand,
  jsonAsked,
  tidy,
  cpuTable,
  listDoc,
  processesDoc,
  measureDoc,
  pointOf,
  fitOf,
  trendOf,
  watchDoc,
  caseOf,
  sideOf,
  compareDoc,
  helpDoc,
  usageOf,
  TEXT,
  machine,
  execute,
  main,
};
