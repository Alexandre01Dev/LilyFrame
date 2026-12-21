'use strict';
// tools/scalpel-cli.cjs, scalpel's commands for scripts and agents: the command line read (defaults, durations, every
// mistake a usage error), each document's shape pinned (the JSON contract "scalpel/1", which the agent skill reads),
// a watch's fit and trend, a compare's differences, the text said; `main` driven with a machine of its own (exit codes,
// JSON alone on stdout, an error as JSON, the --json file, Ctrl-C during a watch); and, on macOS, each command run for
// real on a Node process of the test's own.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { EventEmitter } = require('node:events');
const { spawn, spawnSync } = require('node:child_process');
const cli = require('../tools/scalpel-cli.cjs');
const scalpel = require('../tools/scalpel.cjs');

const MIB = 1048576;
const SCALPEL = path.join(__dirname, '..', 'tools', 'scalpel.cjs');
const fixture = (name) => fs.readFileSync(path.join(__dirname, 'fixtures', name), 'utf8');
const tmp = () => fs.mkdtempSync(path.join(os.tmpdir(), 'scalpel-cli-test-'));
const keys = (o) => Object.keys(o);

/** A process of a sample, its categories in MB. */
function proc(pid, role, mbs) {
  const categories = Object.entries(mbs).map(([category, mb]) => ({ category, dirty: Math.round(mb * MIB), clean: 0, reclaimable: 0, regions: 1 }));
  return { pid, role, label: role, footprint: categories.reduce((s, c) => s + c.dirty, 0), groups: scalpel.groupBytes(categories), categories };
}
const sampleOf = (...processes) => ({ processes, heaps: [] });

// ---- the command line ----

test('durations: ms, s, m, min, h, or seconds; anything else is none', () => {
  assert.equal(cli.parseDuration('500ms'), 500);
  assert.equal(cli.parseDuration('5s'), 5000);
  assert.equal(cli.parseDuration('2m'), 120000);
  assert.equal(cli.parseDuration('2min'), 120000);
  assert.equal(cli.parseDuration('1h'), 3600000);
  assert.equal(cli.parseDuration('1.5'), 1500);
  assert.equal(cli.parseDuration('0'), null);
  assert.equal(cli.parseDuration('5 parsecs'), null);
  assert.equal(cli.parseDuration('-5s'), null);
});

test('each command with its defaults; options repeated, inline or spaced; --json - is JSON on stdout', () => {
  assert.deepEqual(cli.parseCommand(['list']), { command: 'list', options: { processes: false, filter: null, limit: 50, format: 'text', json: null }, args: [] });
  const m = cli.parseCommand(['measure', '--pid', '12', '--pid=34', '--samples', '3', '--interval=500ms', '--hardware', '--format', 'json']);
  assert.deepEqual(m.options, { pid: [12, 34], picked: false, samples: 3, interval: 500, top: 4, hardware: true, categories: false, format: 'json', json: null });
  const w = cli.parseCommand(['watch', '--pid', '7']);
  assert.equal(w.options.pid, 7);
  assert.equal(w.options.for, 60000);
  assert.equal(w.options.every, 5000);
  assert.equal(w.options.top, 5);
  assert.deepEqual(cli.parseCommand(['compare', 'a.json', '42', '--top', '3']).args, ['a.json', '42']);
  assert.equal(cli.parseCommand(['list', '--json', '-']).options.format, 'json');
  assert.equal(cli.parseCommand(['list', '--json', 'out.json']).options.format, 'text');
  assert.deepEqual(cli.parseCommand(['--help']), { command: 'help', options: { format: 'text', json: null }, args: [] });
  assert.deepEqual(cli.parseCommand(['help', 'watch']).args, ['watch']);
});

test('every mistake is a usage error, said with what would be right', () => {
  const usage = (argv, pattern) =>
    assert.throws(
      () => cli.parseCommand(argv),
      (e) => e instanceof cli.Failure && e.code === 'usage' && pattern.test(e.message),
      `${argv.join(' ')}`,
    );
  usage(['lst'], /unknown command lst: list, measure, watch, compare, read, unbound-web, help/);
  usage(['measure'], /measure needs --pid <pid>/);
  usage(['watch'], /watch needs --pid <pid>/);
  usage(['measure', '--pid', 'x'], /--pid needs a process id, not x/);
  usage(['measure', '--pid', '0'], /--pid needs a process id/);
  usage(['measure', '--pid', '1', '--samples', '1.5'], /--samples needs a positive whole number/);
  usage(['measure', '--pid', '1', '--deep'], /measure has no option --deep \(it takes --pid, --picked/);
  usage(['measure', '--pid'], /--pid needs a pid/);
  usage(['measure', '--pid', '1', '--picked=yes'], /--picked takes no value/);
  usage(['watch', '--pid', '1', '--every', 'soon'], /--every needs a duration/);
  usage(['watch', '--pid', '1', '--for', '1s', '--every', '2s'], /--for must be at least --every/);
  usage(['list', '--format', 'yaml'], /--format takes text or json/);
  usage(['list', 'extra'], /list takes no argument extra/);
  usage(['compare', 'a.json'], /compare takes <a> <b>/);
  usage(['compare', 'a', 'b', 'c'], /compare takes <a> <b>/);
  usage(['help', 'nope'], /no command nope/);
});

test('a command line is the commands’ when its first word is a command, help, or no option at all', () => {
  for (const w of ['list', 'measure', 'watch', 'compare', 'read', 'unbound-web', 'help', '--help', '-h', 'lst']) assert.ok(cli.isCommand(w), w);
  for (const w of ['--pid', '--case', '--menu', '--window', '--lang', '', undefined]) assert.ok(!cli.isCommand(w), String(w));
  assert.ok(cli.jsonAsked(['measure', '--format', 'json']));
  assert.ok(cli.jsonAsked(['measure', '--format=json']));
  assert.ok(cli.jsonAsked(['measure', '--json', '-']));
  assert.ok(!cli.jsonAsked(['measure', '--json', 'out.json']));
});

test('tidy: what is not whole to three decimals, whole numbers and strings as they are', () => {
  assert.deepEqual(cli.tidy({ a: 1.23456, b: [2, 0.0004, 'x'], c: { d: 64460, e: null, f: true } }), { a: 1.235, b: [2, 0, 'x'], c: { d: 64460, e: null, f: true } });
});

// ---- the documents ----

const ENVELOPE = ['schema', 'command', 'taken', 'units'];
const NOW = Date.UTC(2026, 10, 30, 12, 0, 0);

test('list: the trees, their fields fixed, filtered by pid, name, label or kind', () => {
  const trees = [
    { pid: 710, kind: 'electron', name: 'Claude 710', label: '', processes: 3, rss: 300 * MIB, cpu: 12.5, pids: [710, 711, 712], native: null, jsBridge: null, bundle: '/Applications/Claude.app', vscode: false, froglights: [] },
    { pid: 64449, kind: 'froglight', name: 'Scalpel 64449', label: 'tools/scalpel-window', processes: 3, rss: 120 * MIB, cpu: null, pids: [64449], native: null, jsBridge: true, bundle: null, vscode: false, froglights: [64460], self: true, except: [5] },
  ];
  const doc = cli.listDoc(trees, { now: NOW });
  assert.deepEqual(keys(doc), [...ENVELOPE, 'view', 'filter', 'trees']);
  assert.equal(doc.schema, 'scalpel/1');
  assert.equal(doc.taken, '2026-11-30T12:00:00.000Z');
  assert.equal(doc.view, 'trees');
  assert.deepEqual(keys(doc.trees[0]), ['pid', 'kind', 'name', 'label', 'processes', 'rss', 'cpu', 'pids', 'native', 'jsBridge', 'bundle', 'vscode', 'except']);
  assert.equal(doc.trees[0].rss, 300);
  assert.deepEqual(doc.trees[1].except, [5]);
  assert.deepEqual(cli.listDoc(trees, { filter: 'SCALPEL' }).trees.map((t) => t.pid), [64449]);
  assert.deepEqual(cli.listDoc(trees, { filter: 'window' }).trees.map((t) => t.pid), [64449]);
  assert.deepEqual(cli.listDoc(trees, { filter: '710' }).trees.map((t) => t.pid), [710]);
  assert.match(cli.TEXT.list(doc), /710\s+electron\s+3\s+300\s+12\.5\s+Claude 710/);
  assert.match(cli.TEXT.list(cli.listDoc([], { filter: 'zz' })), /No tree to measure matches zz/);
});

test('list --processes: every process with its CPU, filtered, at most --limit of them, the total said', () => {
  const rows = [
    { pid: 10, program: 'Claude', role: 'main', rss: 50 * MIB, tree: 'Claude 10', app: 'Claude', kind: 'electron', top: true },
    { pid: 11, program: 'Claude Helper', role: 'renderer', rss: 80 * MIB, tree: 'Claude 10', app: 'Claude', kind: 'electron', top: false },
    { pid: 99, program: 'node grower.cjs', role: 'node grower.cjs', rss: 20 * MIB, tree: null, app: null, kind: null, top: false },
  ];
  const cpu = cli.cpuTable(' 10  3.5\n 11 0,5\nnoise\n');
  assert.deepEqual([...cpu], [
    [10, 3.5],
    [11, 0.5],
  ]);
  const doc = cli.processesDoc(rows, cpu, { limit: 2, now: NOW });
  assert.deepEqual(keys(doc), [...ENVELOPE, 'view', 'filter', 'total', 'shown', 'processes']);
  assert.equal(doc.total, 3);
  assert.equal(doc.shown, 2);
  assert.deepEqual(keys(doc.processes[0]), ['pid', 'program', 'role', 'rss', 'cpu', 'tree', 'kind', 'top']);
  assert.deepEqual(cli.processesDoc(rows, cpu, { filter: 'grower' }).processes.map((p) => [p.pid, p.cpu]), [[99, null]]);
  assert.match(cli.TEXT.list(doc), /\(2 of 3: --limit, or --filter\)/);
});

test("measure: --json's medians with the pid and every category of the tree; each process's and the machine's on demand", () => {
  const [window] = scalpel.parseFootprint(fixture('footprint-window.txt'));
  const one = scalpel.dissect([{ pid: window.pid, role: 'window', label: 'froglight' }], new Map([[window.pid, window]]));
  const samples = { [`pid ${window.pid}`]: [one] };
  const sources = { [`pid ${window.pid}`]: { command: `the tree below ${window.pid}`, who: { pid: window.pid } } };
  const doc = cli.measureDoc(samples, sources, { now: NOW });
  assert.deepEqual(keys(doc), [...ENVELOPE, 'groups', 'cases']);
  assert.deepEqual(doc.groups.map((g) => g.key), scalpel.GROUPS.map((g) => g.key));
  const c = doc.cases[`pid ${window.pid}`];
  assert.deepEqual(keys(c), ['pid', 'command', 'samples', 'processes', 'footprint', 'groups', 'roles', 'heaps', 'lastProcesses', 'categories']);
  assert.equal(c.pid, window.pid);
  assert.equal(c.footprint, window.footprint / MIB);
  assert.equal(Math.round(c.categories.reduce((s, x) => s + x.mb, 0) * MIB), window.footprint, 'every category of the tree, every byte');
  assert.deepEqual(c.categories[0], { category: 'App-Specific Tag 16', group: 'js', mb: 116391936 / MIB });
  assert.ok(!('categories' in c.lastProcesses[0]));
  const more = cli.measureDoc(samples, sources, { categories: true, hardware: true, hardwareOf: () => ({ totals: { cpu: 0.5 } }), hardwareUnits: { cpu: 'cores' } });
  assert.deepEqual(keys(more), [...ENVELOPE, 'hardwareUnits', 'groups', 'cases']);
  const m = more.cases[`pid ${window.pid}`];
  assert.equal(m.lastProcesses[0].categories[0].category, 'App-Specific Tag 16');
  assert.deepEqual(m.hardware, { totals: { cpu: 0.5 } });
  const text = cli.TEXT.measure(cli.tidy(more));
  assert.match(text, /pid 36884: 1 process, 323 MB footprint/);
  assert.match(text, /beyond memory: CPU 50\.0% of a core/);
});

test('a fit: start, end, least and most, a least-squares slope in MB a minute, r², and the trend', () => {
  const line = cli.fitOf([0, 30, 60, 90, 120].map((t, i) => ({ t, v: 100 + 10 * i })));
  assert.deepEqual(line, { samples: 5, start: 100, end: 140, min: 100, max: 140, change: 40, slope: 20, r2: 1, trend: 'growing' });
  assert.equal(cli.fitOf([0, 60].map((t, i) => ({ t, v: 200 - 5 * i }))).trend, 'shrinking');
  assert.equal(cli.fitOf([0, 10, 20, 30].map((t) => ({ t, v: 300 }))).trend, 'flat');
  // (Under 1% of the mean: flat however steady.)
  assert.equal(cli.fitOf([0, 60].map((t, i) => ({ t, v: 500 + 2 * i }))).trend, 'flat');
  assert.equal(cli.fitOf([0, 10, 20, 30, 40, 50].map((t, i) => ({ t, v: [100, 140, 95, 150, 90, 120][i] }))).trend, 'noisy');
  // (A jitter of a few MB about a level is flat, not noise.)
  assert.equal(cli.fitOf([0, 10, 20, 30, 40, 50].map((t, i) => ({ t, v: [100, 101.5, 99, 101, 98.6, 100.4][i] }))).trend, 'flat');
  // (A climb with a GC's saw teeth is still a climb.)
  assert.equal(cli.fitOf([0, 10, 20, 30, 40, 50, 60].map((t, i) => ({ t, v: [100, 120, 110, 130, 120, 140, 130][i] }))).trend, 'growing');
  assert.deepEqual(cli.fitOf([{ t: 0, v: 42 }]), { samples: 1, start: 42, end: 42, min: 42, max: 42, change: 0, slope: null, r2: null, trend: 'unknown' });
  assert.equal(cli.fitOf([]), null);
});

/** A watch's points: a renderer whose native heap grows 10 MB every 10 s, a gpu flat, a utility that ends, one that comes. */
function growingPoints() {
  const points = [];
  for (let i = 0; i < 5; i++) {
    const processes = [proc(1, 'main', { 'App-Specific Tag 16': 20, __DATA: 2 }), proc(2, 'renderer', { 'Malloc Small': 50 + 10 * i, 'App-Specific Tag 16': 30 }), proc(3, 'gpu', { IOSurface: 40 })];
    if (i < 3) processes.push(proc(4, 'utility', { 'Malloc Small': 5 }));
    if (i >= 2) processes.push(proc(5, 'utility', { 'Malloc Small': 5 }));
    points.push(cli.pointOf(sampleOf(...processes), i * 10));
  }
  return points;
}

test('watch: what grows, in the tree, its groups, roles, processes and categories; who came and went; the series', () => {
  const doc = cli.watchDoc(growingPoints(), { pid: 1, every: 10000, duration: 40000, top: 3, now: NOW });
  assert.deepEqual(keys(doc), [...ENVELOPE, 'pid', 'every', 'for', 'seconds', 'ended', 'summary', 'total', 'groups', 'roles', 'processes', 'categories', 'came', 'went', 'series']);
  assert.equal(doc.every, 10);
  assert.equal(doc.for, 40);
  assert.equal(doc.seconds, 40);
  assert.equal(doc.ended, 'done');
  assert.deepEqual(keys(doc.total), ['samples', 'start', 'end', 'min', 'max', 'change', 'slope', 'r2', 'trend']);
  assert.equal(doc.total.trend, 'growing');
  assert.ok(Math.abs(doc.total.change - 40) < 0.01, `${doc.total.change}`);
  assert.equal(doc.groups.native.trend, 'growing');
  assert.equal(doc.groups.js.trend, 'flat');
  assert.equal(doc.groups.graphics.trend, 'flat');
  assert.deepEqual(keys(doc.groups), scalpel.GROUPS.map((g) => g.key));
  assert.equal(doc.roles.renderer.trend, 'growing');
  assert.equal(doc.roles.gpu.trend, 'flat');
  assert.deepEqual(doc.processes[0], { pid: 2, role: 'renderer', label: 'renderer', ...doc.processes[0] });
  assert.equal(doc.processes[0].change, 40);
  assert.equal(doc.processes.length, 3);
  assert.deepEqual(keys(doc.categories[0]), ['category', 'name', 'group', 'samples', 'start', 'end', 'min', 'max', 'change', 'slope', 'r2', 'trend']);
  assert.equal(doc.categories[0].category, 'Malloc Small');
  assert.ok(!doc.categories.some((c) => c.category === 'IOSurface'), 'a category that did not move is not among those that changed most');
  assert.deepEqual(doc.came, [5]);
  assert.deepEqual(doc.went, [4]);
  assert.equal(doc.series.length, 5);
  assert.deepEqual(keys(doc.series[0]), ['t', 'processes', 'footprint', 'groups']);
  assert.match(doc.summary, /^The tree grew 40\.0 MB in 40 s \(\+60\.0 MB\/min\), from 147 MB to 187 MB; most of it native heap \(\+40\.0 MB\); the category that moved most is Malloc Small \(\+40\.0 MB\); the process renderer 2 \(\+40\.0 MB\)\.$/);
  const text = cli.TEXT.watch(cli.tidy(doc));
  assert.match(text, /5 samples over 40 s/);
  assert.match(text, /native heap\s+55\.0\s+95\.0\s+\+40\.0\s+\+60\.0\s+growing/);
  assert.match(text, /came: 5 · went: 4/);
});

test("watch's sentence for a tree that held, went up and down, or was sampled once", () => {
  const flat = [0, 10, 20].map((t) => cli.pointOf(sampleOf(proc(1, 'main', { 'Malloc Small': 100 })), t));
  assert.match(cli.watchDoc(flat, { pid: 1, every: 10000, duration: 20000 }).summary, /^The tree held at about 100 MB over 20 s \(\+0\.0 MB\)\.$/);
  const noisy = [100, 140, 95, 150, 90, 120].map((mb, i) => cli.pointOf(sampleOf(proc(1, 'main', { 'Malloc Small': mb })), i * 10));
  assert.match(cli.watchDoc(noisy, { pid: 1, every: 10000, duration: 50000 }).summary, /went up and down between 90\.0 MB and 150 MB over 50 s/);
  const once = cli.watchDoc(flat.slice(0, 1), { pid: 1, every: 10000, duration: 20000, ended: 'gone' });
  assert.equal(once.total.trend, 'unknown');
  assert.equal(once.ended, 'gone');
  assert.match(once.summary, /One sample, 100 MB/);
  assert.match(cli.TEXT.watch(once), /\(the process ended\)/);
});

test("compare: b against a, the total, groups, roles and the categories that moved; an older file's categories from its roles", () => {
  const a = cli.sideOf({ file: '/x/before.json', case: 'pid 1' }, { footprint: 200, processes: 3, groups: { js: 50, native: 100, graphics: 50 }, roles: { main: { footprint: 120 }, renderer: { footprint: 80 } }, categories: [{ category: 'Malloc Small', mb: 100 }, { category: 'App-Specific Tag 16', mb: 50 }, { category: 'IOSurface', mb: 50 }] });
  const b = cli.sideOf({ pid: 2 }, { footprint: 150, processes: 2, groups: { js: 50, native: 60, graphics: 40 }, roles: { main: { footprint: 150 } }, categories: [{ category: 'Malloc Small', mb: 60 }, { category: 'App-Specific Tag 16', mb: 50 }, { category: 'IOSurface', mb: 40 }, { category: 'Malloc Tiny', mb: 0.2 }] });
  assert.deepEqual(a.source, { file: '/x/before.json', case: 'pid 1', categories: 'all' });
  const doc = cli.compareDoc(a, b, { top: 5, now: NOW });
  assert.deepEqual(keys(doc), [...ENVELOPE, 'a', 'b', 'summary', 'total', 'processes', 'groups', 'roles', 'categories']);
  assert.deepEqual(doc.total, { a: 200, b: 150, change: -50, pct: -25 });
  assert.deepEqual(doc.processes, { a: 3, b: 2, change: -1, pct: (-1 / 3) * 100 });
  assert.deepEqual(keys(doc.groups), scalpel.GROUPS.map((g) => g.key));
  assert.deepEqual(doc.groups.dom, { a: 0, b: 0, change: 0, pct: null });
  assert.deepEqual(doc.roles.renderer, { a: 80, b: 0, change: -80, pct: -100 });
  assert.deepEqual(
    doc.categories.map((c) => [c.category, c.change]),
    [
      ['Malloc Small', -40],
      ['IOSurface', -10],
      ['Malloc Tiny', 0.2],
    ],
  );
  assert.equal(doc.categories[2].pct, null, 'no percent of nothing');
  assert.equal(doc.summary, 'b is 50.0 MB (−25%) less than a (150 MB against 200 MB); the group that moved most is native heap (−40.0 MB), and the category Malloc Small (−40.0 MB).');
  const text = cli.TEXT.compare(cli.tidy(doc));
  assert.match(text, /^a: \/x\/before\.json#pid 1\nb: pid 2\n/);
  assert.match(text, /total\s+200\.0\s+150\.0\s+−50\.0\s+−25%/);
  const older = cli.sideOf({ file: 'old.json', case: 'x' }, { footprint: 10, processes: 1, groups: {}, roles: { main: { footprint: 6, biggest: [{ category: 'Malloc Small', mb: 4 }] }, gpu: { footprint: 4, biggest: [{ category: 'Malloc Small', mb: 1 }] } } });
  assert.equal(older.source.categories, "each role's biggest");
  assert.equal(older.categories.get('Malloc Small'), 5);
  assert.match(cli.compareDoc(a, a).summary, /^b is the same as a, 200 MB\.$/);
});

test("a saved file's case: the one named, or its first; none in a watch's", () => {
  const doc = { cases: { first: { footprint: 1 }, second: { footprint: 2 } } };
  assert.equal(cli.caseOf(doc).name, 'first');
  assert.equal(cli.caseOf(doc, 'second').case.footprint, 2);
  assert.throws(() => cli.caseOf(doc, 'third', 'f.json'), (e) => e.code === 'file' && /f\.json has no case third: first, second/.test(e.message));
  assert.throws(() => cli.caseOf({ schema: 'scalpel/1', command: 'watch' }), (e) => e.code === 'file' && /has no measure in it/.test(e.message));
});

test('help: every command with its usage, arguments and options, the units, exit and error codes', () => {
  const doc = cli.helpDoc(null, NOW);
  assert.deepEqual(keys(doc), [...ENVELOPE, 'usage', 'commands', 'common', 'durations', 'exitCodes', 'errorCodes', 'macOS']);
  assert.deepEqual(doc.commands.map((c) => c.name), ['list', 'measure', 'watch', 'compare', 'read', 'unbound-web', 'help']);
  assert.deepEqual(keys(doc.commands[0]), ['name', 'usage', 'about', 'args', 'options']);
  const measure = doc.commands[1];
  assert.equal(measure.usage, 'node tools/scalpel.cjs measure --pid <pid>… [--picked] [--samples <n>] [--interval <duration>] [--top <n>] [--hardware] [--categories]');
  assert.deepEqual(measure.options[0], { flag: '--pid', value: 'pid', required: true, repeat: true, about: measure.options[0].about });
  assert.deepEqual(measure.options[3], { flag: '--interval', value: 'duration', default: '2s', about: 'between samples' });
  assert.deepEqual(doc.common.map((o) => o.flag), ['--format', '--json']);
  assert.deepEqual(keys(doc.exitCodes), ['0', '1', '2']);
  assert.deepEqual(keys(doc.errorCodes), ['usage', 'no-process', 'gone', 'unsupported', 'file', 'failed']);
  assert.deepEqual(cli.helpDoc('watch').commands.map((c) => c.name), ['watch']);
  assert.match(cli.TEXT.help(doc), /node tools\/scalpel\.cjs compare <a> <b> \[--top <n>\]/);
});

// ---- main, with a machine of its own ----

const sink = () => ({ text: '', write(s) {
  this.text += s;
} });

/** A machine whose tree below 100 is `samples`' one after another (then nothing: gone), on macOS unless said. */
function fakeMachine(samples, { platform = 'darwin', onSample = () => {} } = {}) {
  let n = 0;
  return {
    platform,
    trees: async () => [{ pid: 100, kind: 'froglight', name: 'FrogLight 100', label: '', processes: 1, rss: MIB, cpu: 1, pids: [100], froglights: [100] }],
    table: async () => ' 100 1 1024 /x/froglight --site s\n 101 100 2048 /bin/node helper.cjs\n',
    cpu: async () => ' 100 1.0\n 101 2.0\n',
    running: async (pid) => pid === 100,
    sample: async (pids) => {
      onSample(n);
      if (pids[0] !== 100) return sampleOf();
      return n < samples.length ? samples[n++] : sampleOf();
    },
    hardwareOf: () => ({ totals: { cpu: 0.25 } }),
    hardwareUnits: () => ({ cpu: 'cores busy' }),
  };
}
const grows = (n) => Array.from({ length: n }, (_, i) => sampleOf(proc(100, 'main', { 'Malloc Small': 10 + 5 * i })));

test('main: the document alone on stdout with --format json, progress on stderr, exit 0; text otherwise', async () => {
  const stdout = sink();
  const stderr = sink();
  const code = await cli.main(['measure', '--pid', '100', '--format', 'json'], { stdout, stderr, m: fakeMachine(grows(1)), now: () => NOW });
  assert.equal(code, 0);
  const doc = JSON.parse(stdout.text);
  assert.equal(doc.schema, 'scalpel/1');
  assert.equal(doc.cases['pid 100'].footprint, 10);
  assert.match(stderr.text, /pid 100 sample 1\/1: 1 processes, 10\.0 MB/);
  const text = sink();
  assert.equal(await cli.main(['list'], { stdout: text, stderr: sink(), m: fakeMachine([]) }), 0);
  assert.match(text.text, /100\s+froglight/);
  const processes = sink();
  assert.equal(await cli.main(['list', '--processes', '--filter', 'helper', '--format', 'json'], { stdout: processes, stderr: sink(), m: fakeMachine([]) }), 0);
  assert.deepEqual(JSON.parse(processes.text).processes.map((p) => [p.pid, p.cpu]), [[101, 2]]);
});

test('main: exit 2 for the command line, 1 for what cannot be measured, the error as JSON only when JSON was asked', async () => {
  const run = async (argv, m = fakeMachine(grows(1))) => {
    const stdout = sink();
    const stderr = sink();
    const code = await cli.main(argv, { stdout, stderr, m });
    return { code, stdout: stdout.text, stderr: stderr.text };
  };
  const bad = await run(['measure', '--format', 'json']);
  assert.equal(bad.code, 2);
  assert.deepEqual(JSON.parse(bad.stdout), { schema: 'scalpel/1', command: 'measure', error: { code: 'usage', message: 'measure needs --pid <pid>' } });
  assert.match(bad.stderr, /^scalpel: measure needs --pid <pid> \(node tools\/scalpel\.cjs help\)\n$/);
  const quiet = await run(['measure']);
  assert.equal(quiet.code, 2);
  assert.equal(quiet.stdout, '', 'no JSON on stdout unless asked');
  const none = await run(['measure', '--pid', '7', '--format', 'json']);
  assert.equal(none.code, 1);
  assert.deepEqual(JSON.parse(none.stdout).error, { code: 'no-process', message: 'no process 7' });
  const elsewhere = await run(['watch', '--pid', '100', '--format', 'json'], fakeMachine([], { platform: 'freebsd' }));
  assert.equal(elsewhere.code, 1);
  assert.equal(JSON.parse(elsewhere.stdout).error.code, 'unsupported');
  const missing = await run(['compare', '/no/such.json', '100', '--format', 'json']);
  assert.equal(missing.code, 1);
  assert.deepEqual(JSON.parse(missing.stdout).error, { code: 'file', message: '/no/such.json: no such file' });
  const typo = await run(['lst', '--format', 'json']);
  assert.equal(typo.code, 2);
  assert.equal(JSON.parse(typo.stdout).command, 'lst');
});

test('main: --json writes the document to a file, the text still printed; compare reads it back against a pid', async () => {
  const folder = tmp();
  try {
    const file = path.join(folder, 'before.json');
    const m = fakeMachine(grows(2));
    const stdout = sink();
    assert.equal(await cli.main(['measure', '--pid', '100', '--json', file], { stdout, stderr: sink(), m }), 0);
    assert.match(stdout.text, /pid 100: 1 process, 10 MB footprint/);
    assert.equal(JSON.parse(fs.readFileSync(file, 'utf8')).cases['pid 100'].footprint, 10);
    const out = sink();
    assert.equal(await cli.main(['compare', `${file}#pid 100`, '100', '--format', 'json'], { stdout: out, stderr: sink(), m }), 0);
    const doc = JSON.parse(out.text);
    assert.deepEqual(doc.a, { file, case: 'pid 100', taken: doc.a.taken, categories: 'all' });
    assert.deepEqual(doc.b, { pid: 100, categories: 'all' });
    assert.deepEqual(doc.total, { a: 10, b: 15, change: 5, pct: 50 });
  } finally {
    fs.rmSync(folder, { recursive: true, force: true });
  }
});

test('main: a watch to its end, one cut short by Ctrl-C (what was sampled reported at once), one whose process ended', async () => {
  const run = async (argv, m, signals = new EventEmitter()) => {
    const stdout = sink();
    const code = await cli.main(argv, { stdout, stderr: sink(), m, signals });
    return { code, doc: JSON.parse(stdout.text) };
  };
  const done = await run(['watch', '--pid', '100', '--for', '60ms', '--every', '20ms', '--format', 'json'], fakeMachine(grows(10)));
  assert.equal(done.code, 0);
  assert.equal(done.doc.ended, 'done');
  assert.equal(done.doc.series.length, 4);
  assert.equal(done.doc.total.trend, 'growing');
  const signals = new EventEmitter();
  const started = Date.now();
  // (Ctrl-C in the pause after the first sample: not a wait of 30 s for the next.)
  const cut = await run(['watch', '--pid', '100', '--for', '1h', '--every', '30s', '--format', 'json'], fakeMachine(grows(10), { onSample: (n) => n === 0 && setTimeout(() => signals.emit('SIGINT'), 50) }), signals);
  assert.ok(Date.now() - started < 5000, 'not a wait for the next sample');
  assert.equal(cut.code, 0);
  assert.equal(cut.doc.ended, 'interrupted');
  assert.equal(cut.doc.series.length, 1);
  // (Ctrl-C during a sample: that sample kept, none after it.)
  const during = await run(['watch', '--pid', '100', '--for', '1h', '--every', '20ms', '--format', 'json'], fakeMachine(grows(10), { onSample: (n) => n === 1 && signals.emit('SIGINT') }), signals);
  assert.equal(during.doc.ended, 'interrupted');
  assert.equal(during.doc.series.length, 2);
  assert.equal(signals.listenerCount('SIGINT'), 0, 'its listener taken off');
  const gone = await run(['watch', '--pid', '100', '--for', '100ms', '--every', '20ms', '--format', 'json'], fakeMachine(grows(2)));
  assert.equal(gone.code, 0);
  assert.equal(gone.doc.ended, 'gone');
  assert.equal(gone.doc.series.length, 2);
  const never = await run(['watch', '--pid', '100', '--for', '40ms', '--every', '20ms', '--format', 'json'], fakeMachine([]));
  assert.equal(never.code, 1);
  assert.equal(never.doc.error.code, 'gone');
});

// ---- for real, on macOS ----

const live = { skip: process.platform !== 'darwin' && 'footprint is macOS’s' };

test('for real: list finds a process, measure, watch and compare read it, a pid not there is exit 1', live, async () => {
  const marker = `scalpel-cli-probe-${process.pid}`;
  const child = spawn(process.execPath, ['-e', `globalThis.keep = []; setInterval(() => keep.push(Buffer.alloc(1 << 20, 1)), 200); // ${marker}`], { stdio: 'ignore' });
  const folder = tmp();
  const scalpelRun = (...argv) => {
    const r = spawnSync(process.execPath, [SCALPEL, ...argv], { encoding: 'utf8', timeout: 60000 });
    return { code: r.status, stdout: r.stdout, stderr: r.stderr, doc: (() => { try { return JSON.parse(r.stdout); } catch { return null; } })() };
  };
  try {
    await new Promise((resolve) => setTimeout(resolve, 300));
    const list = scalpelRun('list', '--processes', '--filter', String(child.pid), '--format', 'json');
    assert.equal(list.code, 0, list.stderr);
    assert.ok(list.doc.processes.some((p) => p.pid === child.pid), list.stdout);
    const measured = scalpelRun('measure', '--pid', String(child.pid), '--format', 'json', '--json', path.join(folder, 'a.json'));
    assert.equal(measured.code, 0, measured.stderr);
    const c = measured.doc.cases[`pid ${child.pid}`];
    assert.equal(c.processes, 1);
    assert.ok(c.footprint > 1, `${c.footprint}`);
    assert.ok(c.categories.length > 3);
    assert.ok(Math.abs(c.categories.reduce((s, x) => s + x.mb, 0) - c.footprint) < 0.05, 'its categories make its footprint');
    const watched = scalpelRun('watch', '--pid', String(child.pid), '--for', '1s', '--every', '500ms', '--format', 'json');
    assert.equal(watched.code, 0, watched.stderr);
    assert.ok(watched.doc.series.length >= 2, watched.stdout);
    assert.equal(watched.doc.ended, 'done');
    assert.equal(watched.doc.groups.native.trend, 'growing', JSON.stringify(watched.doc.groups.native));
    const compared = scalpelRun('compare', path.join(folder, 'a.json'), String(child.pid), '--format', 'json');
    assert.equal(compared.code, 0, compared.stderr);
    assert.ok(compared.doc.total.change > 0, 'it grew since');
    child.kill('SIGKILL');
    await new Promise((resolve) => child.once('exit', resolve));
    const gone = scalpelRun('measure', '--pid', String(child.pid), '--format', 'json');
    assert.equal(gone.code, 1);
    assert.equal(gone.doc.error.code, 'no-process');
    const usage = scalpelRun('measure', '--pid', 'nope');
    assert.equal(usage.code, 2);
    assert.equal(usage.stdout, '');
  } finally {
    child.kill('SIGKILL');
    fs.rmSync(folder, { recursive: true, force: true });
  }
});

test("for real: scalpel's own options unchanged beside the commands", () => {
  const r = spawnSync(process.execPath, [SCALPEL, '--pid'], { encoding: 'utf8' });
  assert.equal(r.status, 1);
  assert.match(r.stderr, /unknown option --pid/);
  assert.deepEqual(scalpel.parse(['--pid', '42']).pid, [42]);
});
