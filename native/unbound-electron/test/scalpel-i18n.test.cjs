'use strict';
// scalpel's languages (tools/scalpel-i18n.cjs, the rows of tools/scalpel-strings.cjs): every row whole, its
// placeholders kept in each language, French's spaces before its punctuation unbreakable; every text the sources pass
// to tr() and trn() has its row, and every row is a text the sources use; then every screen, in every language, viewed
// and drawn for the terminal with no text left without its translation; L and the window's event changing the
// language, said in the new one; --lang. Then, when FrogLight, the engine and the JS bridge are built (macOS), the
// LilyFrame window started in French, its picker opened, L pressed, a language chosen from the picker.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { spawn, spawnSync } = require('node:child_process');
const scalpel = require('../tools/scalpel.cjs');
const ui = require('../tools/scalpel-ui.cjs');
const i18n = require('../tools/scalpel-i18n.cjs');

const MB = 1048576;
const TOOLS = path.join(__dirname, '..', 'tools');
const fixture = (name) => fs.readFileSync(path.join(__dirname, 'fixtures', name), 'utf8');
/** The files whose words are the interface's: the model, the hardware's, the window's page and its main process. */
const SOURCES = ['scalpel-ui.cjs', 'scalpel-hardware.cjs', 'scalpel-window/index.html', 'scalpel-window/main.cjs'].map((f) => ({ file: f, text: fs.readFileSync(path.join(TOOLS, f), 'utf8') }));
/** Texts translated by way of a table, including the shared Windows memory labels used by v4. */
const TABLES = [
  'scalpel.cjs', 'scalpel-run-settings.cjs', 'scalpel-unbound-web.cjs',
  'scalpel-window/v4/src/model/hardware.flet', 'scalpel-window/v4/src/panes/tree.fletx', 'scalpel-window/v4/src/panes/trees.fletx',
].map((f) => fs.readFileSync(path.join(TOOLS, f), 'utf8')).join('\n');

// ---- the sources read: each call to tr() or trn(), its arguments ----

/** Just past the string literal that opens at `i` (a template's ${} code skipped as code). */
function pastString(src, i) {
  const q = src[i];
  for (let j = i + 1; j < src.length; j++) {
    if (src[j] === '\\') j++;
    else if (q === '`' && src[j] === '$' && src[j + 1] === '{') j = pastCode(src, j + 2, '}');
    else if (src[j] === q) return j + 1;
  }
  return src.length;
}
/** The index of the `closer` that ends the code starting at `i`; brackets and strings in it skipped. */
function pastCode(src, i, closer) {
  for (let j = i; j < src.length; j++) {
    const c = src[j];
    if (c === "'" || c === '"' || c === '`') j = pastString(src, j) - 1;
    else if (c === '(' || c === '[' || c === '{') j = pastCode(src, j + 1, { '(': ')', '[': ']', '{': '}' }[c]);
    else if (c === closer) return j;
  }
  return src.length;
}
/** A call's arguments, as source, its open parenthesis at `open`. */
function argsAt(src, open) {
  const args = [];
  let from = open + 1;
  for (let j = from; j < src.length; j++) {
    const c = src[j];
    if (c === "'" || c === '"' || c === '`') j = pastString(src, j) - 1;
    else if (c === '(' || c === '[' || c === '{') j = pastCode(src, j + 1, { '(': ')', '[': ']', '{': '}' }[c]);
    else if (c === ',' || c === ')') {
      args.push(src.slice(from, j).trim());
      from = j + 1;
      if (c === ')') return args;
    }
  }
  return args;
}
/** The plain string literals of an argument that are what it says, not what it compares with (=== 'role'). */
function literalsIn(arg) {
  const out = [];
  for (let j = 0; j < arg.length; j++) {
    const c = arg[j];
    if (c === '`') j = pastString(arg, j) - 1;
    else if (c === "'" || c === '"') {
      const end = pastString(arg, j);
      const before = arg.slice(0, j).trimEnd();
      const after = arg.slice(end).trimStart();
      if (!/[=!]==?$/.test(before) && !/^[=!]==?/.test(after)) out.push(c === '"' ? JSON.parse(arg.slice(j, end)) : arg.slice(j + 1, end - 1).replace(/\\(.)/g, '$1'));
      j = end - 1;
    }
  }
  return out;
}
/** Every text a source passes to tr() (its first argument) or trn() (its second and third), where it was written. */
function texts() {
  const out = [];
  for (const { file, text } of SOURCES) {
    for (const m of text.matchAll(/\b(trn?)\(/g)) {
      const args = argsAt(text, m.index + m[1].length);
      const said = m[1] === 'tr' ? args.slice(0, 1) : args.slice(1, 3);
      for (const t of said.flatMap(literalsIn)) out.push({ file, text: t });
    }
  }
  return out;
}

const ROWS = i18n.ROWS;
const ENGLISH = new Set(ROWS.map((r) => r[0]));
const holes = (t) => [...t.matchAll(/\{(\w+)\}/g)].map((m) => m[1]).sort();

test('every row: the English and each language, none empty; one row a text; its placeholders in every language', () => {
  assert.deepEqual(i18n.LANGS, ['en', 'fr', 'es', 'de', 'pt']);
  assert.ok(ROWS.length > 400, `${ROWS.length} rows`);
  for (const row of ROWS) {
    assert.equal(row.length, i18n.LANGS.length, JSON.stringify(row));
    for (const t of row) assert.ok(typeof t === 'string' && t.trim() !== '' && t === t.trim(), JSON.stringify(row));
    for (const t of row.slice(1)) assert.deepEqual(holes(t), holes(row[0]), `${JSON.stringify(row[0])} → ${JSON.stringify(t)}`);
  }
  assert.equal(ENGLISH.size, ROWS.length, 'no English text twice');
  // (Each language's translations, by English text, as the window's page gets them; none for English.)
  assert.deepEqual(i18n.dictionary('en'), {});
  for (const lang of i18n.LANGS.slice(1)) assert.equal(Object.keys(i18n.dictionary(lang)).length, ROWS.length);
});

test("French's spaces before : ; ? ! and inside « » are unbreakable, and so is every language's before a %", () => {
  const fr = i18n.LANGS.indexOf('fr');
  for (const row of ROWS) {
    // (A key named in the text, such as "? says…", starts it: there is no space before it.)
    assert.doesNotMatch(row[fr], / [:;?!»]|« /, `${JSON.stringify(row[fr])}: a breakable space`);
    for (const t of row.slice(1)) assert.doesNotMatch(t, /\d %/, `${JSON.stringify(t)}: a breakable space before %`);
  }
});

test('every text the sources pass to tr() or trn() has its row, and every row is a text the sources use', () => {
  const said = texts();
  assert.ok(said.length > 300, `${said.length} texts found`);
  const missing = said.filter((t) => !ENGLISH.has(t.text));
  assert.deepEqual(missing, [], 'texts with no row');
  // (A row's text written in a source, by itself or in a table translated by way of its key: none left over.)
  const written = [...SOURCES.map((s) => s.text), TABLES].join('\n');
  const inSource = (t) => [t, t.replace(/'/g, "\\'"), JSON.stringify(t).slice(1, -1)].some((v) => written.includes(v));
  assert.deepEqual(ROWS.map((r) => r[0]).filter((t) => !inSource(t)), [], 'rows no source uses');
});

// ---- every screen, in every language ----

/** A tree's sample: a FrogLight window (the footprint fixture, its frames the window fixture), node's main and its isolates, the hardware. */
function sampleOf({ grow = 0, heaps = true, windows = true, hardware = true } = {}) {
  const [window] = scalpel.parseFootprint(fixture('footprint-window.txt'));
  const main = {
    name: 'node',
    pid: 100,
    footprint: (40 + grow) * MB,
    categories: [
      { category: 'App-Specific Tag 16', dirty: (30 + grow) * MB, clean: 0, reclaimable: 0, regions: 4 },
      { category: 'Malloc Small', dirty: 10 * MB, clean: 0, reclaimable: 0, regions: 2 },
    ],
  };
  const isolates = [
    { pid: 100, thread: 0, what: 'main', heap: { physical: 20 * MB, used: 15 * MB }, spaces: [{ name: 'old_space', size: 16 * MB, used: 12 * MB, physical: 16 * MB }, { name: 'new_space', size: 4 * MB, used: 3 * MB, physical: 4 * MB }] },
  ];
  const list = [
    { pid: 100, role: 'main', label: 'node' },
    { pid: 36884, role: 'window', label: 'froglight' },
  ];
  const s = scalpel.dissect(list, new Map([[100, main], [36884, window]]), heaps ? isolates : [], windows ? [JSON.parse(fixture('froglight-window.json'))] : []);
  if (!hardware) return s;
  const h = (c, gpu, e) => ({ cpu: c, cpuP: c * 0.75, threads: 12, running: 2, wakeups: 140, ipc: 1.8, gpu, energy: e, energyP: e * 0.75, diskRead: 2048, diskWrite: 4 * MB, netIn: 900, netOut: 300, neural: 0, totals: { cpu: 12.5, gpu: 3.2, energy: 40, diskRead: 9 * MB, diskWrite: 30 * MB, netIn: MB, netOut: 2 * MB } });
  s.processes[0].hardware = h(0.25, 0, 0.4);
  s.processes[1].hardware = h(0.6, 0.12, 1.6);
  s.hardware = { seconds: 1.02, gpuBusy: 0.3, gpuInUse: 900 * MB, machine: { cpu: 'Apple M1 Pro', cores: 8, performance: 6, efficiency: 2, memory: 16 * 1024 * MB, gpu: 'Apple M1 Pro', gpuCores: 14 } };
  return s;
}
const EMPTY = { processes: [], heaps: [] };
const VSC = '/Applications/Visual Studio Code.app/Contents';
const PS = [
  '  PID  PPID   RSS COMMAND',
  '  100     1 50000 /opt/node /x/bin/unbound-electron.js /apps/hello',
  '  101   100 80000 /x/froglight --site /apps/hello/site --page index.html',
  `  400     1 90000 ${VSC}/MacOS/Electron --user-data-dir /tmp/u`,
  `  401   400 60000 ${VSC}/Frameworks/Code Helper (Renderer).app/Contents/MacOS/Code Helper (Renderer) --type=renderer`,
  '  700     1  5000 /usr/local/bin/redis-server *:6379',
].join('\n');
const SLACK = { pid: 500, kind: 'electron', name: 'Slack 500', label: '', processes: 3, rss: 400 * MB, native: null, bundle: '/Applications/Slack.app', froglights: [], jsBridge: null };
const TREES = [
  { pid: 100, kind: 'unbound-electron', name: 'unbound-electron 100', label: 'examples/hello', processes: 2, rss: 300 * MB, native: null, bundle: null, froglights: [36884], jsBridge: true, cpu: 0.4 },
  { pid: 400, kind: 'electron', vscode: true, name: 'VS Code 400', label: 'data tmp/u', processes: 9, rss: 900 * MB, native: null, bundle: null, froglights: [], jsBridge: null },
  SLACK,
];
const PROBE = { kind: 'asar', path: '/Applications/Slack.app/Contents/Resources/app.asar', resources: '/Applications/Slack.app/Contents/Resources', files: 1234, bytes: 96 * MB, free: 4000 * MB, problem: null };
const AT = new Date(2026, 10, 30, 14, 5, 9).getTime();

/** Inputs applied one after the other, effects dropped. */
function run(state, ...inputs) {
  for (const input of inputs) state = { ...ui.update(state, input), effects: [] };
  return state;
}
const start = (lang) => ui.initial({ trees: TREES, now: AT, lang });
const opened = (lang, sample = sampleOf()) => run(start(lang), 'enter', { type: 'sample', slot: 'a', pid: 100, sample, at: AT });

/** Every screen and what changes on it, in `lang`, each state with the name it is checked by. */
function screens(lang) {
  const out = [];
  const at = (name, state) => out.push([name, state]);
  at('trees, before the list', ui.initial({ lang }));
  at('trees, none', run(ui.initial({ trees: [], lang }), { type: 'trees', trees: [] }));
  at('trees', start(lang));
  at('trees, a pid typed', run(start(lang), 'p', '4', '2'));
  at('a pid that is gone', run(start(lang), 'p', '4', '2', 'enter', { type: 'sample', slot: 'a', pid: 42, sample: EMPTY, at: AT }));
  at('tree, loading', run(start(lang), 'enter'));
  const tree = opened(lang);
  at('tree', tree);
  for (const key of ['g', 't', 'v', 'e']) at(`tree, ${key}`, run(tree, key));
  at('tree, by group and by every measure', run(tree, 'g', 'v', 'v', 'v', 'v'));
  for (const m of ['cpu', 'gpu', 'vram', 'energy', 'disk', 'network', 'threads']) at(`tree, ${m}`, run(tree, { type: 'measure', key: m }));
  at('tree, marked and grown', run(tree, 'm', { type: 'sample', slot: 'a', pid: 100, sample: sampleOf({ grow: 5 }), at: AT + 5000 }));
  at('tree, auto', run(tree, '+', 'a'));
  at('tree, gone', run(tree, 'a', { type: 'sample', slot: 'a', pid: 100, sample: EMPTY, at: AT + 5000 }));
  at('tree, nothing to refresh', run(tree, 'a', { type: 'sample', slot: 'a', pid: 100, sample: EMPTY, at: AT + 5000 }, 'a'));
  at('tree, a failed sample', run(tree, 'r', { type: 'error', effect: 'sample', message: 'sample: footprint failed' }));
  at('tree, saved', run(tree, 's', { type: 'saved', file: '/tmp/x.json' }));
  at('tree, no hardware', opened(lang, sampleOf({ hardware: false })));
  at('process', run(tree, 'down', 'i'));
  at('process, marked', run(tree, 'm', { type: 'sample', slot: 'a', pid: 100, sample: sampleOf({ grow: 5 }), at: AT + 5000 }, 'down', 'i'));
  at('process, explained', run(tree, 'down', 'i', '?'));
  at('process, a measure', run(tree, { type: 'measure', key: 'cpu' }, 'down', 'i', '?'));
  at('heaps', run(tree, 'h'));
  at('heaps, none', run(opened(lang, sampleOf({ heaps: false })), 'h'));
  at('frames', run(tree, 'f'));
  at('frames, explained', run(tree, 'f', '?'));
  at('frames, none', run(opened(lang, sampleOf({ windows: false })), 'f'));
  at('compare, to pick', run(tree, 'c', { type: 'trees', trees: TREES }));
  at('compare, loading', run(tree, 'c', { type: 'trees', trees: TREES }, 'enter'));
  const compared = run(tree, 'c', { type: 'trees', trees: TREES }, 'enter', { type: 'sample', slot: 'b', pid: 400, sample: sampleOf({ grow: 20 }), at: AT });
  at('compare', compared);
  at('compare, a measure', run(compared, { type: 'measure', key: 'cpu' }));
  at('split', run(compared, 'w'));
  at('split, the other side, by group, a measure', run(compared, 'w', 'tab', 'down', 'right', 'g', { type: 'measure', key: 'cpu' }));
  at('split, a side loading', run({ ...compared, b: { ...compared.b, sample: null } }, 'w'));
  const paned = run(ui.initial({ trees: TREES, now: AT, lang, panes: true }), 'enter', { type: 'sample', slot: 'a', pid: 100, sample: sampleOf(), at: AT });
  at('tree, panes', paned);
  at('tree, a new pane asked', run(paned, 'n'));
  at('trees, one opened in a new pane', run(ui.initial({ trees: TREES, now: AT, lang, panes: true }), 'n'));
  at('trees, panes', ui.initial({ trees: TREES, now: AT, lang, panes: true }));
  at('split, panes', run(paned, 'c', { type: 'trees', trees: TREES }, 'enter', { type: 'sample', slot: 'b', pid: 400, sample: sampleOf({ grow: 20 }), at: AT }, 'w'));
  at('adopted', run(ui.initial({ now: AT, lang, panes: true }), { type: 'adopt', slot: paned.a }));
  at('compare, a second tree gone', run(tree, 'c', { type: 'trees', trees: TREES }, 'enter', { type: 'sample', slot: 'b', pid: 400, sample: EMPTY, at: AT }));
  at('pick, listing', run(start(lang), 's'));
  const rows = ui.processRows(PS, ui.findTrees(PS, 900), 900);
  const pick = run(start(lang), 's', { type: 'processes', rows });
  at('pick', pick);
  at('pick, ticked', run(pick, 'space', 'down', 'space'));
  at('pick, filtered', run(pick, '/', 'h', 'e', 'l', 'p'));
  at('pick, nothing matches', run(pick, '/', 'z', 'z', 'z', 'enter'));
  at('pick, to compare', run(tree, 'c', { type: 'trees', trees: TREES }, 's', { type: 'processes', rows }));
  at('pick, sampled', run(pick, 'space', 'down', 'space', 'enter', { type: 'sample', slot: 'a', pid: 'picked:100,101', sample: sampleOf(), at: AT }));
  at('pick, gone', run(pick, 'space', 'enter', { type: 'sample', slot: 'a', pid: 'picked:100', sample: EMPTY, at: AT }));
  at('unbound, probing', run(start(lang), { type: 'unbound', pid: 500 }));
  at('unbound, probed', run(start(lang), { type: 'unbound', pid: 500 }, { type: 'unbound-probe', pid: 500, probe: PROBE }));
  at('unbound, a problem', run(start(lang), { type: 'unbound', pid: 500 }, { type: 'unbound-probe', pid: 500, probe: null, problem: 'no app.asar and no app folder' }, 'enter'));
  at('unbound, too big', run(start(lang), { type: 'unbound', pid: 500 }, { type: 'unbound-probe', pid: 500, probe: { ...PROBE, problem: 'unpacking it needs 96.0 MB' } }, 'enter'));
  const started = run(start(lang), { type: 'unbound', pid: 500 }, { type: 'unbound-probe', pid: 500, probe: PROBE }, 'enter');
  at('unbound, starting', started);
  at('unbound, unpacking', run(started, { type: 'sample', slot: 'a', pid: 500, sample: sampleOf(), at: AT }, { type: 'unbound-log', id: 1, lines: ['unpacking Resources/app.asar: 1234 files'] }));
  const running = run(started, { type: 'sample', slot: 'a', pid: 500, sample: sampleOf(), at: AT }, { type: 'unbound-started', id: 1, pid: 900, dir: '/tmp/scalpel-unbound-x' }, { type: 'sample', slot: 'b', pid: 900, sample: sampleOf({ grow: 3 }), at: AT });
  at('unbound, running', running);
  at('unbound, ended', run(running, { type: 'unbound-exit', id: 1, code: 1, signal: null }));
  at('unbound, stopped', run(running, 'q'));
  at('unbound, failed', run(started, { type: 'unbound-failed', id: 1, message: 'unbound-electron: the JS bridge is older than this unbound-electron' }));
  at('unbound, gone before its sample', run(started, { type: 'sample', slot: 'a', pid: 500, sample: sampleOf(), at: AT }, { type: 'unbound-started', id: 1, pid: 901 }, { type: 'sample', slot: 'b', pid: 901, sample: EMPTY, at: AT }, { type: 'unbound-exit', id: 1, code: 1 }));
  // (Its settings: some changed, the more arguments typed, ones that do not read, a run with them, FrogLight refusing.)
  const set = run(start(lang), { type: 'unbound', pid: 500 }, { type: 'unbound-probe', pid: 500, probe: PROBE }, 'right', 'down', 'down', 'space', { type: 'setting', id: 'zoom', value: '125' }, { type: 'setting', id: 'locale', value: 'fr-FR' });
  at('unbound, settings changed', set);
  at('unbound, typing more arguments', run(set, 'end', 'enter', '-', '-', 's'));
  at('unbound, more arguments that do not read', run(set, { type: 'setting-text', text: '[1' }, 'x'));
  const withSettings = run(set, 'x', { type: 'sample', slot: 'a', pid: 500, sample: sampleOf(), at: AT }, { type: 'unbound-started', id: 1, pid: 900, dir: '/tmp/scalpel-unbound-x' });
  at('unbound, running with settings', withSettings);
  at('unbound, FrogLight refused', run(withSettings, { type: 'unbound-log', id: 1, lines: ['froglight: --wheel chromium|instant|<px>|<pct>%', 'usage: froglight <page.lfb> [--size WxH] …'] }));
  // (Files read in place of a running tree: a report, its example, a line shown, a comparison; a Tracy capture's
  // screen, its example, its views. REPORTS is read once, before the tests.)
  const report = run(start(lang), { type: 'report', loaded: REPORTS.report });
  at('report', report);
  at('report, a line shown', run(report, { type: 'report-ref', file: 0, line: 1 }));
  at('report, the example', run(start(lang), { type: 'report', loaded: REPORTS.example, example: true }));
  at('report, compared', run(report, { type: 'report', loaded: REPORTS.compared, compared: true }));
  at('report, not one', run(start(lang), { type: 'report', loaded: {} }));
  const tracy = run(start(lang), { type: 'report', loaded: REPORTS.tracy, example: true });
  at('tracy', tracy);
  at('tracy, a block pressed', run(tracy, { type: 'tracy-block', index: 0 }));
  at('tracy, its zones', run(tracy, '3'));
  at('tracy, opened', run(start(lang), { type: 'report', loaded: REPORTS.tracy }));
  return out;
}

/** A report, the example, a comparison and a Tracy capture, read once (tools/scalpel-report.cjs). */
const REPORTS = {};
test.before(async () => {
  const reports = require('../tools/scalpel-report.cjs');
  REPORTS.report = await reports.load([path.join(TOOLS, 'scalpel-report', 'samples', 'logs-text.log')]);
  REPORTS.example = await reports.example();
  REPORTS.compared = await reports.compare([reports.EXAMPLE], [reports.EXAMPLE]);
  REPORTS.tracy = await reports.exampleTracy();
});

/** Each screen viewed and drawn, wide and narrow. */
function drawn(state) {
  const v = ui.view(state);
  return { v, lines: [...ui.renderText(v, { cols: 120, width: 120, height: 40 }), ...ui.renderText(v, { cols: 70, width: 70, height: 30 })] };
}

test('every screen in every language: no text it asks for left without its translation', () => {
  const askedInAll = new Set();
  for (const lang of i18n.LANGS) {
    const { asked, missed } = i18n.record(() => {
      for (const [name, state] of screens(lang)) {
        assert.equal(state.lang, lang, name);
        drawn(state);
      }
    });
    assert.deepEqual([...missed], [], `${lang}: texts with no translation`);
    for (const t of asked) askedInAll.add(t);
  }
  // (Most rows are the model's: the screens above ask for them; the rest are the window page's and main's.)
  const model = ROWS.filter((r) => [SOURCES[0], SOURCES[1]].some((s) => s.text.includes(r[0]) || s.text.includes(r[0].replace(/'/g, "\\'"))));
  const unasked = model.map((r) => r[0]).filter((t) => !askedInAll.has(t));
  assert.ok(askedInAll.size > 250 && unasked.length < model.length / 4, `${askedInAll.size} asked; the model's not asked: ${unasked.length} of ${model.length}`);
});

test("French, drawn: the screens' own words in it, the names in their own (roles, categories, units, programs)", () => {
  const text = (state) => drawn(state).lines.join('\n');
  const tree = opened('fr');
  let t = text(tree);
  assert.match(t, /arbres en cours/);
  assert.match(t, /unbound-electron 100/);
  assert.match(t, /\bmain\b/, 'a role keeps its name');
  assert.doesNotMatch(t, /running trees/);
  t = text(run(tree, 'down', 'i', '?'));
  assert.match(t, /Malloc Small|App-Specific Tag 16/, "macOS's categories keep theirs");
  assert.match(t, /\bMB\b/);
  t = text(run(tree, 'h'));
  assert.match(t, /^ +old +16\.0 MB/m, "V8's spaces keep theirs");
  t = text(run(start('fr'), 's', { type: 'processes', rows: ui.processRows(PS, ui.findTrees(PS, 900), 900) }));
  assert.match(t, /redis-server/);
  // (German too, Spanish and Portuguese: not the English.)
  for (const lang of ['es', 'de', 'pt']) assert.doesNotMatch(text(opened(lang)), /running trees/, lang);
});

test('L: the next language, said in it, round to English; not while a pid or a filter is typed; the window sets one', () => {
  let s = opened('en');
  const seen = [];
  for (let i = 0; i < i18n.LANGS.length; i++) {
    s = run(s, 'L');
    seen.push([s.lang, s.message]);
  }
  assert.deepEqual(seen, [
    ['fr', 'langue : Français'],
    ['es', 'idioma: Español'],
    ['de', 'Sprache: Deutsch'],
    ['pt', 'idioma: Português'],
    ['en', 'language: English'],
  ]);
  assert.equal(ui.view(run(opened('en'), 'L')).lang, 'fr', 'the view says its language');
  assert.ok(ui.view(opened('fr')).keys.some(([k, what]) => k === 'L' && what === '→ Español'), 'its key says the next one');
  // (Typed: a letter like any other.)
  assert.equal(run(start('en'), 'p', 'L').lang, 'en');
  const rows = ui.processRows(PS, ui.findTrees(PS, 900), 900);
  assert.equal(run(start('en'), 's', { type: 'processes', rows }, '/', 'L').lang, 'en');
  // (The window's picker: one by its code; one it does not know, nothing.)
  s = run(opened('en'), { type: 'lang', lang: 'de' });
  assert.deepEqual([s.lang, s.message], ['de', 'Sprache: Deutsch']);
  assert.equal(run(opened('en'), { type: 'lang', lang: 'xx' }).lang, 'en');
  // (initial: an unknown one is English.)
  assert.equal(ui.initial({ lang: 'klingon' }).lang, 'en');
});

test('within: the language for a call and the one before put back, on a throw too; outside the model, English', () => {
  assert.equal(i18n.current(), 'en');
  assert.equal(i18n.within('fr', () => i18n.tr('all')), 'tous');
  assert.equal(i18n.tr('all'), 'all');
  assert.throws(() => i18n.within('de', () => { throw new Error('x'); }));
  assert.equal(i18n.current(), 'en');
  assert.equal(i18n.within('fr', () => i18n.within('es', () => i18n.current()) + i18n.current()), 'esfr');
  // (A text with no row: the English, its placeholders filled; trn's one and many.)
  assert.equal(i18n.within('fr', () => i18n.tr('nothing like it {x}', { x: 3 })), 'nothing like it 3');
  assert.equal(i18n.within('fr', () => i18n.trn(1, '{n} process', '{n} processes')), '1 processus');
  assert.equal(i18n.within('de', () => i18n.trn(2, '{n} process', '{n} processes')), '2 Prozesse');
  assert.equal(i18n.fill('{a} and {b}', { a: 1 }), '1 and {b}');
  assert.deepEqual([i18n.nextLang('pt'), i18n.nextLang('nope'), i18n.langOf('es'), i18n.langOf(undefined)], ['en', 'fr', 'es', 'en']);
  // (A view made outside the model's language, as a test calling it: English.)
  assert.match(ui.renderText(ui.view(opened('en')), { cols: 100 }).join('\n'), /running trees/);
});

test('--lang with no terminal to start from: scalpel says how to open the interface, not "unknown option"', () => {
  const run = spawnSync(process.execPath, [path.join(TOOLS, 'scalpel.cjs'), '--lang', 'fr'], { stdio: ['ignore', 'pipe', 'pipe'], encoding: 'utf8', timeout: 20000 });
  assert.equal(run.status, 1);
  assert.match(run.stderr, /--lang is the interface's: start it from a terminal, or add --window \(its LilyFrame window\) or --menu/);
  assert.doesNotMatch(run.stderr, /unknown option/);
});

test('--lang: one of the five, else said which', () => {
  assert.equal(ui.parseMenu(['--lang', 'pt']).lang, 'pt');
  assert.equal(ui.parseMenu([]).lang, null);
  assert.throws(() => ui.parseMenu(['--lang', 'it']), /--lang takes en, fr, es, de, pt/);
  assert.throws(() => ui.parseMenu(['--lang']), /--lang takes/);
});

// ---- live, the window ----

const { froglightPath, enginePath, bridgePath } = require('../lib/froglight.cjs');
const missing = [process.platform !== 'darwin' && 'macOS', !froglightPath() && 'FrogLight', process.platform === 'darwin' && !enginePath() && 'the engine', !bridgePath() && 'the JS bridge'].filter(Boolean);

test("the LilyFrame window in French: its page, title and picker in it; L the next one; the picker's choice", { skip: missing.length ? `${missing.join(', ')} not built` : false, timeout: 90000 }, async () => {
  const ROOT = path.join(__dirname, '..');
  // (Reported once the list is drawn; then with the picker open; then after L; then after a choice the picker sends.)
  const steps = [{ page: 'lang-menu' }, { inputs: ['L'] }, { inputs: [{ type: 'lang', lang: 'de' }] }];
  const child = spawn(process.execPath, [path.join(ROOT, 'bin', 'unbound-electron.js'), path.join(TOOLS, 'scalpel-window'), '--lang', 'fr'], {
    env: { ...process.env, SCALPEL_WINDOW_TEST: JSON.stringify(steps), UNBOUND_ELECTRON_QUIET: '1', UNBOUND_ELECTRON_BRIDGE_CHECK: '0', UNBOUND_ELECTRON_FROGLIGHT_ARGS: '--hidden' },
    stdio: ['ignore', 'pipe', 'pipe'],
  });
  let stdout = '';
  let stderr = '';
  child.stdout.on('data', (c) => (stdout += c));
  child.stderr.on('data', (c) => (stderr += c));
  const code = await new Promise((resolve) => child.on('exit', resolve));
  const line = stdout.split('\n').find((l) => l.startsWith('SCALPEL-WINDOW '));
  assert.ok(line, `no report; stdout:\n${stdout}\nstderr:\n${stderr}`);
  const [fr, open, es, de] = JSON.parse(line.slice('SCALPEL-WINDOW '.length));
  assert.deepEqual([fr.screen, fr.lang.lang, fr.lang.html, fr.lang.code, fr.lang.open, fr.lang.checked], ['trees', 'fr', 'fr', 'FR', false, ['fr']], JSON.stringify(fr.lang));
  assert.equal(fr.title, 'Scalpel — arbres en cours');
  assert.match(fr.text, /^Arbres en cours/);
  assert.deepEqual(fr.themes, ['Auto', 'Clair', 'Sombre']);
  assert.ok(fr.keys.includes('qquitter'), JSON.stringify(fr.keys));
  // (The picker: the five, each in its own words, the one in use ticked.)
  assert.equal(open.lang.open, true);
  assert.deepEqual(open.lang.options, ['ENEnglish', 'FRFrançais✓', 'ESEspañol', 'DEDeutsch', 'PTPortuguês']);
  assert.deepEqual([es.lang.lang, es.lang.html, es.title], ['es', 'es', 'Scalpel — árboles en ejecución']);
  assert.deepEqual(es.themes, ['Auto', 'Claro', 'Oscuro']);
  assert.deepEqual([de.lang.lang, de.lang.checked, de.title], ['de', ['de'], 'Scalpel — laufende Bäume']);
  assert.match(de.text, /^Laufende Bäume/);
  assert.equal(code, 0, stderr);
});
