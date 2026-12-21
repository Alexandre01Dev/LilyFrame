'use strict';
// tools/scalpel-ui.cjs, scalpel's interface, without a terminal or a window: the running trees found in a `ps` table,
// a sample as spark's tree (by role and by group, the isolates' V8 spaces), the model driven key by key (the list, a
// tree opened, drilled into, a process, the V8 heaps, a mark and the difference against it, two trees compared, a save,
// auto refresh, back and quit, a pid that is gone, a tree that goes), the terminal's lines. Then, when FrogLight, the
// engine and the JS bridge are built (macOS), the LilyFrame window itself on a live tree, driven by its test steps.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { spawn } = require('node:child_process');
const scalpel = require('../tools/scalpel.cjs');
const ui = require('../tools/scalpel-ui.cjs');

const ROOT = path.join(__dirname, '..');
const MB = 1048576;
const fixture = (name) => fs.readFileSync(path.join(__dirname, 'fixtures', name), 'utf8');

/** A tree's sample: a FrogLight window (the fixture) and its main process, which grows by `grow` MB of JS heap. */
function sampleOf({ grow = 0, heaps = true } = {}) {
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
    { pid: 100, thread: 0, what: 'main', heap: { physical: 20 * MB, used: 15 * MB }, spaces: [{ name: 'old_space', size: 16 * MB, used: 12 * MB, physical: 16 * MB }, { name: 'new_space', size: 4 * MB, used: 3 * MB, physical: 4 * MB }, { name: 'map_space', size: 0, used: 0, physical: 0 }] },
    { pid: 100, thread: 3, what: 'vs/workbench/api/node/extensionHostProcess', heap: { physical: 8 * MB, used: 6 * MB }, spaces: [{ name: 'code_space', size: 8 * MB, used: 6 * MB, physical: 8 * MB }] },
  ];
  const list = [
    { pid: 100, role: 'main', label: 'node' },
    { pid: 36884, role: 'window', label: 'froglight' },
  ];
  return scalpel.dissect(list, new Map([[100, main], [36884, window]]), heaps ? isolates : []);
}
const EMPTY = { processes: [], heaps: [] };
const TREES = [
  { pid: 100, kind: 'unbound-electron', name: 'unbound-electron 100', label: 'examples/hello', processes: 2, rss: 300 * MB },
  { pid: 400, kind: 'electron', vscode: true, name: 'VS Code 400', label: 'data tmp/u', processes: 9, rss: 900 * MB },
];
const AT = new Date(2026, 10, 30, 14, 5, 9).getTime();

/** Inputs applied one after the other; the effects asked for on the way kept in `asked`. */
function run(state, ...inputs) {
  const asked = [];
  for (const input of inputs) {
    state = ui.update(state, input);
    asked.push(...state.effects);
    state = { ...state, effects: [] };
  }
  return { state, asked };
}

/** The interface on the list, the first tree opened and sampled. */
function opened(options = {}) {
  const { state } = run(ui.initial({ trees: TREES, now: AT, ...options }), 'enter', { type: 'sample', slot: 'a', pid: 100, sample: sampleOf(), at: AT });
  return state;
}
const rowsOf = (state) => ui.view(state).tree.rows;
const selected = (state) => rowsOf(state).find((r) => r.selected);

test('the running trees in a ps table: unbound, FrogLight, Electron apps (VS Code one of them), Chromium apps; nothing inside another, no launchd, itself last, as Scalpel', () => {
  const table = [
    '    1     0  1000 /sbin/launchd',
    '  200     1  5000 /opt/node /x/bin/unbound-electron.js /apps/foo/myapp --flag',
    '  201   200  3000 /x/froglight --site /a/b/site --page index.html',
    '  202   200  2000 /opt/node /x/lib/utility-child.cjs',
    '  203   200   100 /bin/sh -c sleep 5',
    '  300     1  8000 /x/froglight --site /s/web --page app.html?x=1',
    '  400     1 10000 /Applications/Visual Studio Code.app/Contents/MacOS/Electron --user-data-dir /tmp/s/u',
    '  401   400  4000 /Applications/Visual Studio Code.app/Contents/Frameworks/Code Helper (Renderer).app/Contents/MacOS/Code Helper (Renderer) --type=renderer',
    '  500     1  7000 /Applications/Slack.app/Contents/MacOS/Slack',
    '  501   500  2000 /Applications/Slack.app/Contents/Frameworks/Slack Helper.app/Contents/MacOS/Slack Helper --type=gpu-process',
    '  600     1  9000 /Applications/Brave Browser.app/Contents/MacOS/Brave Browser',
    '  601   600  1000 /Applications/Brave Browser.app/Contents/Frameworks/Brave Helper.app/Contents/MacOS/Brave Helper --type=renderer',
    '  700     1   100 /usr/bin/login -pf me',
    '  701   700   100 /Applications/Other.app/Contents/Frameworks/Other Helper.app/Contents/MacOS/Other Helper --type=renderer',
    '  801     1   100 /Applications/Stray.app/Contents/Frameworks/Stray Helper --type=utility',
    '  900     1  4000 /opt/node /y/bin/unbound-electron.js /x/tools/scalpel-window',
    '  901   900  4000 /x/froglight --site /x/tools/scalpel-window',
    'not a row',
  ].join('\n');
  const trees = ui.findTrees(table, 900, (bundle) => bundle.includes('Slack'));
  assert.deepEqual(
    trees.map((t) => [t.kind, t.name, t.label, t.processes, t.rss / 1024]),
    [
      ['unbound-electron', 'unbound-electron 200', 'foo/myapp', 3, 10000],
      ['froglight', 'FrogLight 300', 's/web · app.html', 1, 8000],
      ['electron', 'Visual Studio Code 400', 'data s/u', 2, 14000],
      ['electron', 'Slack 500', '', 2, 9000],
      ['chromium', 'Brave Browser 600', '', 2, 10000],
      ['froglight', 'Scalpel 900', 'tools/scalpel-window', 2, 8000],
    ],
  );
  // (VS Code an Electron app like Slack, though no bundle test said so: the one told apart, for x alone.)
  assert.deepEqual(trees.map((t) => [t.name, t.vscode]).slice(2, 4), [['Visual Studio Code 400', true], ['Slack 500', false]]);
  assert.equal(trees[2].bundle, '/Applications/Visual Studio Code.app');
  assert.equal(ui.bundleOf('/Applications/Visual Studio Code.app/Contents/MacOS/Electron --inspect'), '/Applications/Visual Studio Code.app');
  assert.equal(ui.bundleOf('/opt/bin/thing --x'), '/opt/bin');
  // (Where each tree's GPU memory is: its main process, Chromium's GPU process, its FrogLights; the others hold none.)
  assert.deepEqual(trees.map((t) => [t.pid, t.gpuPids]), [[200, [200, 201]], [300, [300]], [400, [400]], [500, [500, 501]], [600, [600]], [900, [900, 901]]]);
});

test("a tree's memory: its known processes' footprint, the GPU's part of it from its GPU processes, the rest; none before a read", () => {
  const tree = { pid: 1, pids: [1, 2, 3], gpuPids: [1, 2] };
  const memory = { footprint: { 1: 500 * MB, 2: 300 * MB, 3: 100 * MB }, gpu: { 1: 80 * MB, 2: 20 * MB, 3: 999 * MB }, at: AT };
  assert.deepEqual(ui.memoryOf(tree, memory), { total: 900 * MB, gpu: 100 * MB, ram: 800 * MB }, "3 is no GPU process: what it says is not the tree's GPU memory");
  assert.equal(ui.memoryOf(tree, null), null, 'not read yet');
  assert.equal(ui.memoryOf({ pid: 7, pids: [7], gpuPids: [7] }, memory), null, 'none of its processes known');
  // (A process gone since the read: the others counted; the GPU's part never more than the whole.)
  assert.deepEqual(ui.memoryOf({ pid: 2, pids: [2, 9], gpuPids: [2, 9] }, { footprint: { 2: 10 * MB }, gpu: { 2: 30 * MB } }), { total: 10 * MB, gpu: 10 * MB, ram: 0 });
});

test("the list reads its trees' memory: asked with the list, every MEMORY_EVERY seconds at most, the GPU's part every GPU_EVERY; each tree without the GPU's first, the whole beside it, the biggest first", () => {
  const trees = [
    { pid: 10, kind: 'electron', name: 'Spotify 10', label: '', processes: 3, rss: 131 * MB, pids: [10, 11, 12], gpuPids: [10, 11] },
    { pid: 20, kind: 'electron', name: 'Slack 20', label: '', processes: 2, rss: 120 * MB, pids: [20, 21], gpuPids: [20] },
  ];
  let state = ui.initial({ now: AT });
  let asked;
  ({ state, asked } = run(state, { type: 'trees', trees }));
  assert.deepEqual(asked.filter((e) => e.kind === 'memory'), [{ kind: 'memory', trees: [{ pids: [10, 11, 12], gpuPids: [10, 11] }, { pids: [20, 21], gpuPids: [20] }], gpu: [10, 11, 20] }]);
  // (Before the read: RSS, said so, in ps's order.)
  let v = ui.view(state).trees;
  assert.deepEqual(v.items.map((i) => [i.pid, i.ram, i.total]), [[10, null, null], [20, null, null]]);
  let text = ui.renderText(ui.view(state), { cols: 120, rows: 20 }).join('\n');
  assert.match(text, /131\.0 RSS/);
  assert.match(text, /Read every 10 s; RSS until the first read\./);
  // (A list again while the read runs: no second read.)
  ({ state, asked } = run(state, { type: 'trees', trees }));
  assert.deepEqual(asked.filter((e) => e.kind === 'memory'), []);
  // (Read: Spotify's footprint is mostly the GPU's, Slack's is not; Slack goes first, the selection stays on Spotify.)
  ({ state } = run(state, { type: 'memory', footprint: { 10: 700 * MB, 11: 228.9 * MB, 12: 0, 20: 400 * MB, 21: 100 * MB }, gpu: { 10: 600 * MB, 11: 28.9 * MB, 20: 10 * MB } }));
  v = ui.view(state).trees;
  assert.deepEqual(v.items.map((i) => [i.pid, Number(i.ram.toFixed(1)), Number(i.total.toFixed(1)), i.selected]), [[20, 490, 500, false], [10, 300, 928.9, true]]);
  text = ui.renderText(ui.view(state), { cols: 120, rows: 20 }).join('\n');
  assert.match(text, /^ +1 Electron +20 +2 +490\.0 \(500\.0\) +Slack$/m);
  assert.match(text, /^› +2 Electron +10 +3 +300\.0 \(928\.9\) +Spotify$/m);
  assert.match(text, /MB: each tree's footprint without GPU memory; in parentheses, with it \(the same RAM on a Mac\)\./);
  // (The next list before MEMORY_EVERY seconds: no read; after, one.)
  ({ state, asked } = run(state, { type: 'tick', now: AT + (ui.MEMORY_EVERY - 1) * 1000 }, { type: 'trees', trees }));
  assert.deepEqual(asked.filter((e) => e.kind === 'memory'), []);
  assert.deepEqual(ui.view(state).trees.items.map((i) => i.pid), [20, 10], 'the new list sorted by the last read');
  // (After, one: the footprints, and the GPU's part of none, all three read less than GPU_EVERY seconds ago.)
  ({ state, asked } = run(state, { type: 'tick', now: AT + ui.MEMORY_EVERY * 1000 }, { type: 'trees', trees }));
  assert.deepEqual(asked.filter((e) => e.kind === 'memory').map((e) => e.gpu), [[]]);
  // (A GPU process new since: its part read, the others' kept; one gone: forgotten.)
  const grown = [{ ...trees[0], pids: [10, 11, 12, 13], gpuPids: [10, 11, 13] }, trees[1]];
  ({ state } = run(state, { type: 'memory', footprint: { 10: 700 * MB, 11: 228.9 * MB, 12: 0, 20: 400 * MB } }));
  ({ state, asked } = run(state, { type: 'tick', now: AT + 2 * ui.MEMORY_EVERY * 1000 }, { type: 'trees', trees: grown }));
  assert.deepEqual(asked.filter((e) => e.kind === 'memory').map((e) => e.gpu), [[13]]);
  ({ state } = run(state, { type: 'memory', footprint: { 10: 700 * MB, 12: 0, 13: 50 * MB, 20: 400 * MB }, gpu: { 13: 40 * MB } }));
  assert.deepEqual(state.memory.gpu, { 10: 600 * MB, 13: 40 * MB, 20: 10 * MB }, '11 gone (not in the read): its part forgotten');
  assert.equal(state.memory.gpuAt, AT, 'not all read again');
  assert.deepEqual(ui.view(state).trees.items.map((i) => [i.pid, Number(i.ram.toFixed(1)), Number(i.total.toFixed(1))]), [[20, 390, 400], [10, 110, 750]]);
  // (GPU_EVERY seconds after the last whole read: every GPU process read again.)
  ({ state, asked } = run(state, { type: 'tick', now: AT + ui.GPU_EVERY * 1000 }, { type: 'trees', trees: grown }));
  assert.deepEqual(asked.filter((e) => e.kind === 'memory').map((e) => e.gpu), [[10, 11, 13, 20]]);
  ({ state } = run(state, { type: 'memory', footprint: { 10: 700 * MB, 11: 228.9 * MB, 12: 0, 13: 50 * MB, 20: 400 * MB, 21: 100 * MB }, gpu: { 10: 1 * MB, 20: 2 * MB } }));
  assert.deepEqual(state.memory.gpu, { 10: 1 * MB, 20: 2 * MB }, 'a whole read replaces the parts');
  assert.equal(state.memory.gpuAt, AT + ui.GPU_EVERY * 1000);
  ({ state, asked } = run(state, { type: 'tick', now: AT + (ui.GPU_EVERY + ui.MEMORY_EVERY) * 1000 }, { type: 'trees', trees: grown }));
  // (A read that failed: said, the last one kept, the next one MEMORY_EVERY seconds later.)
  ({ state } = run(state, { type: 'error', effect: 'memory', message: 'memory: osascript failed' }));
  assert.equal(ui.view(state).message, 'memory: osascript failed');
  assert.deepEqual(ui.view(state).trees.items.map((i) => [i.pid, Number(i.ram.toFixed(1))]), [[10, 977.9], [20, 498]], 'the last read kept');
  ({ state, asked } = run(state, { type: 'trees', trees }));
  assert.deepEqual(asked.filter((e) => e.kind === 'memory'), [], 'not again at once');
  // (A list with no trees: nothing to read.)
  assert.deepEqual(run(ui.initial({ now: AT }), { type: 'trees', trees: [] }).asked.filter((e) => e.kind === 'memory'), []);
  // (The first read failed: the next asks every GPU process, MEMORY_EVERY seconds later.)
  ({ state } = run(ui.initial({ now: AT }), { type: 'trees', trees }, { type: 'error', effect: 'memory', message: 'memory: no' }));
  assert.deepEqual(run(state, { type: 'trees', trees }).asked.filter((e) => e.kind === 'memory'), []);
  ({ state, asked } = run(state, { type: 'tick', now: AT + ui.MEMORY_EVERY * 1000 }, { type: 'trees', trees }));
  assert.deepEqual(asked.filter((e) => e.kind === 'memory').map((e) => e.gpu), [[10, 11, 20]]);
});

test("the memory read, for real: this process's footprint from rusage, its GPU memory from footprint", { skip: process.platform !== 'darwin' }, async () => {
  const m = await ui.readMemory([{ pids: [process.pid, 999999], gpuPids: [process.pid, 999999] }]);
  assert.ok(m.footprint[process.pid] > MB, JSON.stringify(m));
  assert.equal(m.footprint[999999], undefined, 'no such process');
  assert.equal(typeof m.gpu[process.pid], 'number');
  assert.ok(m.gpu[process.pid] <= m.footprint[process.pid]);
  assert.deepEqual(Object.keys(m.gpu), [String(process.pid)], 'footprint asked only for the processes rusage knows');
  // (Only the GPU processes asked for.)
  assert.deepEqual((await ui.readMemory([{ pids: [process.pid], gpuPids: [process.pid] }], { gpu: [] })).gpu, {});
});

test("scalpel's own tree: from its launcher down to its window, listed last as FrogLight (self), cut out of the app whose terminal started it; an app it started on unbound-electron listed apart", () => {
  const CLAUDE = '/Applications/Claude.app/Contents';
  const table = [
    '    1     0  1000 /sbin/launchd',
    `  710     1 90000 ${CLAUDE}/MacOS/Claude`,
    `  711   710 40000 ${CLAUDE}/Frameworks/Claude Helper (Renderer).app/Contents/MacOS/Claude Helper (Renderer) --type=renderer`,
    '  720   710   500 /bin/zsh -il',
    '  730   720 34000 /opt/node tools/scalpel.cjs --lang fr',
    '  740   730 17000 /opt/node --max-semi-space-size=1 /y/bin/unbound-electron.js /y/tools/scalpel-window --lang fr',
    '  741   740 105000 /x/froglight --site /y/tools/scalpel-window --electron 740',
    '  750   740 30000 /opt/node /y/bin/unbound-electron.js /tmp/scalpel-unbound-x/Slack.app/Contents/Resources/app',
    '  751   750 20000 /x/froglight --site /tmp/s --electron 750',
    '  760   740  1200 /bin/ps -axww -o pid=,ppid=,rss=,command=',
    '  761   740  1500 /usr/sbin/lsof -a -p 741 -d txt -Fpn',
    '  762   740   700 (ps)',
  ].join('\n');
  const trees = ui.findTrees(table, 740, () => true);
  assert.deepEqual(
    trees.map((t) => [t.kind, t.name, t.label, t.processes, t.rss / 1024, t.pids, t.except ?? null, t.self ?? false]),
    [
      ['unbound-electron', 'unbound-electron 750', 'Resources/app', 2, 50000, [750, 751], null, false],
      ['electron', 'Claude 710', '', 2, 130000, [710, 711], [730], false],
      ['froglight', 'Scalpel 730', 'tools/scalpel-window', 3, 156000, [730, 740, 741], [750], true],
    ],
  );
  // (Started by a shell's command line, which names scalpel.cjs too: still the launcher, not the shell.)
  const fromShell = table.replace('  720   710   500 /bin/zsh -il', "  720   710   500 /bin/zsh -c 'cd /y && node tools/scalpel.cjs --lang fr'");
  assert.equal(ui.findTrees(fromShell, 740, () => true)[2].name, 'Scalpel 730');
  // (Without its launcher, its main process is its root; with no main process given, it is a tree like the others.)
  const alone = table.replace('  740   730', '  740     1');
  assert.deepEqual(ui.findTrees(alone, 740, () => true).map((t) => [t.name, t.processes, t.self ?? false]), [
    ['unbound-electron 750', 2, false],
    ['Claude 710', 3, false],
    ['Scalpel 740', 2, true],
  ]);
  assert.equal(ui.findTrees(alone, 0, () => true).find((t) => t.pid === 740).name, 'unbound-electron 740');
  // (Said as FrogLight, self and its bridge; the badge FrogLight's, not unbound's.)
  const state = ui.initial({ trees: ui.withBridges(trees, new Set([741])), now: AT });
  const item = ui.view(state).trees.items[2];
  assert.deepEqual([item.kindLabel, item.tags, item.native, item.self], ['FrogLight', ['self', 'JS bridge'], true, true]);
  assert.equal(ui.view(state).trees.items[1].self, false);
  assert.match(ui.renderText(ui.view(state), { width: 120, height: 30 }).join('\n'), /3 FrogLight +730 +3 +152\.3 RSS +\[self, JS bridge\] Scalpel · tools\/scalpel-window\n/);
  assert.equal(ui.frogLightAs(ui.withBridges(trees, new Set([741]))[2]), 'FrogLight · self · JS bridge');
  // (Opened, each tree's sample leaves out the trees counted apart below it.)
  assert.deepEqual(run(state, '2').asked, [{ kind: 'sample', slot: 'a', pid: 710, except: [730] }]);
  assert.deepEqual(run(state, '3').asked, [{ kind: 'sample', slot: 'a', pid: 730, except: [750] }]);
  assert.deepEqual(run(state, '1').asked, [{ kind: 'sample', slot: 'a', pid: 750 }]);
  assert.equal(run(state, '3').state.a.self, true);
  const { tree } = require('../tools/measure-tree.cjs');
  const plain = table.split('\n').map((l) => l.replace(/^(\s*\d+\s+\d+)\s+\d+/, '$1')).join('\n');
  assert.deepEqual(tree(plain, 710, '', [730]).map((p) => p.pid), [710, 711]);
  // (Its reads still in the table a sample takes are gone before footprint reads them, and a process unread is dropped.)
  assert.deepEqual(tree(plain, 730, '', [750]).map((p) => p.pid).sort(), [730, 740, 741, 760, 761, 762]);
  assert.deepEqual(tree(plain, 710).map((p) => p.pid).sort(), [710, 711, 730, 740, 741, 750, 751, 760, 761, 762], 'nothing left out unless asked');
  // (Picked by hand, its processes are Scalpel's.)
  const rows = ui.processRows(table, trees);
  assert.deepEqual(rows.filter((r) => r.tree === 'Scalpel 730').map((r) => r.pid), [730, 741, 740]);
});

test("a sample as spark's tree, by role: roles, processes, groups, categories, and the V8 pages' isolates and spaces", () => {
  const root = ui.buildTree(sampleOf(), 'role', 'mine');
  assert.equal(root.label, 'mine');
  assert.equal(root.bytes, 338690048 + 40 * MB);
  assert.deepEqual(root.children.map((n) => [n.id, n.label]), [['r:window', 'window'], ['r:main', 'main']]);
  const main = root.children[1].children[0];
  assert.equal(main.id, 'r:main/p:100');
  assert.deepEqual(main.children.map((n) => [n.label, n.bytes / MB]), [['JS heap', 30], ['native heap', 10]]);
  const v8 = main.children[0].children[0];
  assert.equal(v8.id, 'r:main/p:100/g:js/c:App-Specific Tag 16');
  // (28 MB in the isolates' heaps, 30 MB of V8 pages: 2 MB no heap holds.)
  assert.deepEqual(v8.children.map((n) => [n.label, n.bytes / MB, n.note]), [
    ['main', 20, '15.0 live'],
    ['extensionHostProcess (thread 3)', 8, '6.0 live'],
    ['V8 pages no heap holds', 2, 'reserved, or not given back yet'],
  ]);
  assert.deepEqual(v8.children[0].children.map((n) => [n.id.split('/').pop(), n.label]), [['s:old_space', 'old'], ['s:new_space', 'new']], 'an empty space left out');
  // (Every level biggest first, and what a node holds is its children's sum.)
  const window = root.children[0].children[0];
  const sizes = window.children.map((n) => n.bytes);
  assert.deepEqual(sizes, [...sizes].sort((x, y) => y - x));
  assert.equal(sizes.reduce((s, b) => s + b, 0), window.bytes);
  // (Opening a role with one process opens the process too.)
  const rows = ui.flatten(root, ['', 'r:window', 'r:window/p:36884']);
  assert.deepEqual(rows.slice(0, 3).map((r) => [r.depth, r.node.id, r.open]), [[0, '', true], [1, 'r:window', true], [2, 'r:window/p:36884', true]]);
  assert.equal(rows.filter((r) => r.depth === 3).length, window.children.length);
});

test('by group: the groups, their categories, the processes holding each, the isolates under their V8 pages', () => {
  const root = ui.buildTree(sampleOf(), 'group');
  assert.equal(root.children[0].id, 'g:js');
  assert.equal(root.children[0].bytes, 116391936 + 30 * MB);
  const v8 = root.children[0].children[0];
  assert.deepEqual(v8.children.map((n) => [n.id, n.label]), [
    ['g:js/c:App-Specific Tag 16/p:36884', 'window · 36884 froglight'],
    ['g:js/c:App-Specific Tag 16/p:100', 'main · 100 node'],
  ]);
  assert.equal(v8.children[1].children.length, 3);
  assert.equal(root.children.reduce((s, g) => s + g.bytes, 0), root.bytes);
  const ids = ui.bytesById(root);
  assert.equal(ids.get('g:js/c:App-Specific Tag 16/p:100/i:3'), 8 * MB);
});

test('the list: listed, moved through, opened by Enter or by its number; a tree sampled, its tree on screen', () => {
  let { state, asked } = run(ui.initial({ now: AT }), 'r');
  assert.deepEqual(asked, [{ kind: 'list' }]);
  assert.equal(ui.view(state).trees.listed, false);
  ({ state } = run(state, { type: 'trees', trees: TREES }, 'down', 'down', 'down'));
  let v = ui.view(state).trees;
  assert.deepEqual(v.items.map((i) => [i.n, i.name, i.rss, i.selected]), [[1, 'unbound-electron 100', 300, false], [2, 'VS Code 400', 900, false]]);
  assert.equal(v.promptSelected, true, 'below the trees: type a pid');
  ({ state, asked } = run(state, 'up', 'up', 'enter'));
  assert.deepEqual(asked, [{ kind: 'sample', slot: 'a', pid: 100 }]);
  v = ui.view(state);
  assert.equal(v.screen, 'tree');
  assert.deepEqual(v.crumbs, ['running trees', 'unbound-electron 100']);
  assert.equal(v.status.busy, true);
  assert.equal(v.tree.loading, true);
  ({ state } = run(state, { type: 'sample', slot: 'a', pid: 100, sample: sampleOf(), at: AT }));
  v = ui.view(state);
  assert.equal(v.status.busy, false);
  assert.equal(v.status.at, '14:05:09');
  assert.equal(v.tree.processes, 2);
  assert.equal(v.tree.total.toFixed(1), '363.0');
  assert.deepEqual(v.tree.rows.map((r) => [r.depth, r.label, r.open, r.shortcut]), [[0, 'unbound-electron 100', true, null], [1, 'window', false, 1], [2 - 1, 'main', false, 2]]);
  assert.equal(v.tree.rows[0].selected, true);
  assert.equal(v.tree.rows[1].share.toFixed(3), (338690048 / (338690048 + 40 * MB)).toFixed(3));
  assert.deepEqual(v.tree.table.rows.map((r) => r.role), ['window', 'main']);
  assert.equal(v.tree.groups[0].key, 'js');
  // (By its number: the second tree, straight away.)
  ({ state, asked } = run(ui.initial({ trees: TREES }), '2'));
  assert.deepEqual(asked, [{ kind: 'sample', slot: 'a', pid: 400 }]);
});

test("drilled into: a role by its number, a line opened and closed, back to its parent, all of it opened, the pivot", () => {
  let state = opened();
  ({ state } = run(state, '2'));
  assert.equal(selected(state).id, 'r:main');
  assert.deepEqual(rowsOf(state).map((r) => r.id).slice(2, 5), ['r:main', 'r:main/p:100', 'r:main/p:100/g:js'], 'one process: opened with its role');
  ({ state } = run(state, 'down', 'down', 'right'));
  assert.equal(selected(state).id, 'r:main/p:100/g:js');
  // (Its one category opened with it, down to the isolates.)
  const isolates = (st) => rowsOf(st).filter((r) => r.depth === 5).map((r) => r.label);
  assert.deepEqual(isolates(state), ['main', 'extensionHostProcess (thread 3)', 'V8 pages no heap holds']);
  ({ state } = run(state, 'right'));
  assert.equal(selected(state).id, 'r:main/p:100/g:js/c:App-Specific Tag 16', 'right on an open line: its first child');
  ({ state } = run(state, 'enter'));
  assert.deepEqual(isolates(state), [], 'Enter closes it');
  ({ state } = run(state, 'enter', 'left'));
  assert.deepEqual(isolates(state), [], 'left on an open line closes it');
  assert.equal(selected(state).id, 'r:main/p:100/g:js/c:App-Specific Tag 16');
  ({ state } = run(state, 'left'));
  assert.equal(selected(state).id, 'r:main/p:100/g:js', 'left on a closed line: its parent');
  ({ state } = run(state, 'left'));
  assert.ok(!rowsOf(state).some((r) => r.id.startsWith('r:main/p:100/g:js/')));
  ({ state } = run(state, 'home', 'e'));
  assert.ok(rowsOf(state).some((r) => r.id.endsWith('/i:0/s:old_space')), 'e opens everything below');
  ({ state } = run(state, 'end', 'pageup', 'up', 'k', 'j'));
  assert.equal(rowsOf(state).filter((r) => r.selected).length, 1);
  ({ state } = run(state, { type: 'toggle', id: 'r:window' }));
  assert.equal(selected(state).id, 'r:window');
  assert.equal(rowsOf(state).find((r) => r.id === 'r:window').open, false, 'a click toggles a line');
  ({ state } = run(state, 'g'));
  assert.equal(ui.view(state).tree.pivot, 'group');
  assert.deepEqual(rowsOf(state).slice(1, 3).map((r) => r.id), ['g:js', 'g:native']);
  ({ state } = run(state, 't'));
  assert.equal(ui.view(state).tree.tables, false);
});

test("a process's categories, all of them biggest first, with their heaps; back with q, then the list, then quit", () => {
  let { state } = run(opened(), 'down', 'i');
  assert.equal(ui.view(state).screen, 'process', 'i on a role with one process: that process');
  let p = ui.view(state).process;
  assert.equal(p.pid, 36884);
  assert.equal(p.rows.length, 20);
  assert.deepEqual(p.rows.slice(0, 2).map((r) => [r.name, r.groupLabel]), [['V8 heap [tag 16]', 'JS heap'], ['Malloc Small', 'native heap']]);
  assert.deepEqual(p.rows.map((r) => r.dirty), [...p.rows.map((r) => r.dirty)].sort((x, y) => y - x));
  assert.equal(p.rows[0].selected, true);
  ({ state } = run(state, 'down', 'down', 'end'));
  assert.equal(ui.view(state).process.rows[19].selected, true);
  ({ state } = run(state, 'q', 'down', 'down', 'i'));
  p = ui.view(state).process;
  assert.equal(p.pid, 100);
  assert.equal(p.heaps.length, 2);
  assert.deepEqual(ui.view(state).crumbs, ['running trees', 'unbound-electron 100', 'node 100'], "a process by its program's name and pid");
  // (i on the tree's top line: no process.)
  ({ state } = run(state, 'q', 'home', 'i'));
  assert.equal(ui.view(state).screen, 'tree');
  assert.match(ui.view(state).message, /select one/);
  let asked;
  ({ state, asked } = run(state, 'q'));
  assert.equal(ui.view(state).screen, 'trees');
  assert.equal(state.quit, false);
  ({ state, asked } = run(state, 'q'));
  assert.equal(state.quit, true);
  assert.deepEqual(asked, [{ kind: 'quit' }]);
  // (Ctrl-C from anywhere; Esc too; a breadcrumb goes back to its screen.)
  assert.equal(run(opened(), 'down', 'i', 'ctrl-c').state.quit, true);
  assert.equal(run(opened(), 'escape').state.screens.length, 1);
  assert.equal(run(opened(), 'down', 'i', { type: 'back', depth: 0 }).state.screens.length, 1);
  assert.equal(run(opened(), 'down', 'i', { type: 'back', depth: 1 }).state.screens.at(-1).name, 'tree');
});

test('the V8 heaps: each isolate and its spaces; without them, how to get them', () => {
  let { state } = run(opened(), 'h');
  let h = ui.view(state).heaps;
  assert.equal(h.hint, null);
  assert.deepEqual(h.isolates.map((i) => [i.who, i.name, i.physical, i.spaces.length]), [['main 100', 'main', 20, 2], ['main 100', 'extensionHostProcess (thread 3)', 8, 1]]);
  ({ state } = run(state, 'down', 'down', 'down', 'down', 'down'));
  assert.equal(ui.view(state).heaps.sel, 4, 'five lines: two isolates, three spaces');
  ({ state } = run(ui.initial({ trees: TREES }), 'enter', { type: 'sample', slot: 'a', pid: 100, sample: sampleOf({ heaps: false }), at: AT }, 'h'));
  h = ui.view(state).heaps;
  assert.match(h.hint, /UNBOUND_ELECTRON_HEAP_STATS/);
  assert.equal(ui.view(state.screens.length ? run(state, 'q').state : state).tree.heaps, 0);
});

test('a mark: every line its difference against it, a line that was not there new, the groups since; then cleared', () => {
  let { state } = run(opened(), 'm');
  assert.match(ui.view(state).message, /marked at 14:05:09/);
  assert.equal(ui.view(state).status.mark, '14:05:09');
  let asked;
  ({ state, asked } = run(state, 'r'));
  assert.deepEqual(asked, [{ kind: 'sample', slot: 'a', pid: 100 }]);
  assert.deepEqual(run(state, 'r').asked, [], 'no second sample while one is running');
  const grown = sampleOf({ grow: 5 });
  grown.processes[0].categories.push({ category: 'IOAccelerator', dirty: 3 * MB, clean: 0, reclaimable: 0, regions: 1 });
  grown.processes[0].groups = scalpel.groupBytes(grown.processes[0].categories);
  grown.processes[0].footprint += 3 * MB;
  ({ state } = run(state, { type: 'sample', slot: 'a', pid: 100, sample: grown, at: AT + 7000 }, '2'));
  const t = ui.view(state).tree;
  const row = (id) => t.rows.find((r) => r.id === id);
  assert.equal(row('').delta.toFixed(1), '8.0');
  assert.equal(row('r:main').delta.toFixed(1), '8.0');
  assert.equal(row('r:window').delta, 0);
  assert.equal(row('r:main/p:100/g:graphics').isNew, true);
  assert.equal(row('r:main/p:100/g:js').isNew, false);
  assert.equal(t.since.at, '14:05:09');
  assert.equal(t.since.total.toFixed(1), '8.0');
  assert.deepEqual(t.since.groups.filter((g) => g.delta).map((g) => [g.key, g.delta]), [['js', 5], ['graphics', 3]]);
  assert.match(t.since.lines[0], /^since the mark \(14:05:09\), MB:$/);
  assert.ok(t.since.lines.some((l) => /total\s+363\s+371\s+\+8/.test(l)), t.since.lines.join('\n'));
  // (The process screen shows the difference too.)
  const p = ui.view(run(state, 'down', 'i').state).process;
  assert.equal(p.marked, true);
  assert.equal(p.rows.find((r) => r.category === 'App-Specific Tag 16').delta, 5);
  assert.equal(p.rows.find((r) => r.category === 'IOAccelerator').delta, 3);
  ({ state } = run(state, 'u'));
  assert.equal(ui.view(state).tree.since, null);
  assert.equal(ui.view(state).tree.rows[0].delta, null);
});

test('a pid typed that is gone: back to the list, said, the list asked for again', () => {
  let { state, asked } = run(ui.initial({ trees: TREES }), 'p', '4', 'x', '2', 'backspace', '2', 'enter');
  assert.deepEqual(asked, [{ kind: 'sample', slot: 'a', pid: 42 }]);
  assert.deepEqual(ui.view(state).crumbs, ['running trees', 'pid 42']);
  ({ state, asked } = run(state, { type: 'sample', slot: 'a', pid: 42, sample: EMPTY, at: AT }));
  const v = ui.view(state);
  assert.equal(v.screen, 'trees');
  assert.equal(v.trees.typing, null);
  assert.match(v.message, /^pid 42: nothing to read/);
  assert.deepEqual(asked, [{ kind: 'list' }]);
  assert.equal(state.a, null);
  // (Esc leaves the typing; a pid sent by the window opens straight away.)
  assert.equal(ui.view(run(ui.initial({ trees: TREES }), 'p', '7', 'escape').state).trees.typing, null);
  assert.deepEqual(run(ui.initial(), { type: 'open', pid: 77 }).asked, [{ kind: 'sample', slot: 'a', pid: 77 }]);
  assert.deepEqual(run(ui.initial(), { type: 'open', pid: -1 }).asked, []);
});

test('auto refresh: on once a tree is opened, a sample when it is due and none is running, a turns it off; a tree that goes keeps its last sample, auto off', () => {
  assert.equal(ui.view(opened()).status.auto, true, 'on from the start');
  assert.equal(ui.view(run(opened(), 'a').state).status.auto, false, 'a turns it off');
  assert.deepEqual(run(opened(), 'a', { type: 'tick', now: AT + 60000 }).asked, [], 'off: no sample');
  let { state } = run(opened(), '+');
  assert.equal(state.every, 10);
  assert.equal(ui.view(state).status.auto, true);
  let asked;
  ({ asked } = run(state, { type: 'tick', now: AT + 9000 }));
  assert.deepEqual(asked, [], 'not due yet');
  ({ state, asked } = run(state, { type: 'tick', now: AT + 10000 }));
  assert.deepEqual(asked, [{ kind: 'sample', slot: 'a', pid: 100 }]);
  ({ asked } = run(state, { type: 'tick', now: AT + 30000 }));
  assert.deepEqual(asked, [], 'one sample at a time');
  ({ state } = run(state, { type: 'sample', slot: 'a', pid: 100, sample: EMPTY, at: AT + 11000 }));
  const v = ui.view(state);
  assert.equal(v.screen, 'tree');
  assert.equal(v.status.gone, true);
  assert.equal(v.status.auto, false);
  assert.match(v.message, /unbound-electron 100 is gone: its last sample \(14:05:09\) is shown/);
  assert.equal(v.tree.processes, 2);
  assert.match(ui.view(run(state, 'a').state).message, /nothing to refresh/);
  assert.deepEqual(run(state, { type: 'tick', now: AT + 99000 }).asked, []);
  // (The interval's steps, at both ends.)
  assert.equal(run(opened(), '-', '-', '-', '-').state.every, 1);
  assert.equal(run(opened(), '=', '+', '+', '+', '+').state.every, 60);
  // (A sample that failed: said, and no longer running.)
  ({ state } = run(opened(), 'r', { type: 'error', effect: 'sample', message: 'sample: footprint failed' }));
  assert.equal(state.busy, 0);
  assert.equal(ui.view(state).message, 'sample: footprint failed');
});

test('the running trees list themselves again on their own: each `every` seconds (two at least), one list at a time, not while a pid is typed, the selection kept on its tree', () => {
  let state = ui.initial({ trees: TREES, now: AT });
  let asked;
  ({ asked } = run(state, { type: 'tick', now: AT + 4000 }));
  assert.deepEqual(asked, [], 'not due yet');
  ({ state, asked } = run(state, { type: 'tick', now: AT + 5000 }));
  assert.deepEqual(asked, [{ kind: 'list' }]);
  assert.deepEqual(run(state, { type: 'tick', now: AT + 9000 }).asked, [], 'one list at a time');
  // (The second tree selected; the new list has it first, as the memory read next would sort it: the selection follows it.)
  ({ state } = run(state, 'down'));
  const second = TREES[1];
  const swapped = TREES.map((t) => (t === second ? { ...t, kind: TREES[0].kind, rss: TREES[0].rss + 1 } : t));
  ({ state } = run(state, { type: 'trees', trees: [swapped[1], ...swapped.filter((t) => t.pid !== second.pid)] }));
  assert.equal(ui.view(state).trees.items.findIndex((it) => it.selected), 0, 'the selection stays on its tree');
  assert.equal(ui.view(state).trees.items[0].pid, second.pid);
  // (The next list `every` seconds after the last one came, by the clock then: 5 s, 10 s.)
  assert.deepEqual(run(state, { type: 'tick', now: AT + 9000 }).asked, []);
  assert.deepEqual(run(state, { type: 'tick', now: AT + 10000 }).asked, [{ kind: 'list' }]);
  // (A pid typed: no list under it.)
  const typing = run(state, 'p').state;
  assert.deepEqual(run(typing, { type: 'tick', now: AT + 99000 }).asked, [], 'not while a pid is typed');
  // (A list that failed: said, and another one asked for next time.)
  ({ state } = run(state, { type: 'tick', now: AT + 99000 }, { type: 'error', effect: 'list', message: 'list: ps failed' }));
  assert.equal(state.listing, false);
  assert.deepEqual(run(state, { type: 'tick', now: AT + 99000 }).asked, [{ kind: 'list' }]);
  // (Every 30 s: lists that far apart; every 1 s: two seconds apart.)
  assert.deepEqual(run(ui.initial({ trees: TREES, now: AT, every: 30 }), { type: 'tick', now: AT + 29000 }).asked, []);
  assert.deepEqual(run(ui.initial({ trees: TREES, now: AT, every: 1 }), { type: 'tick', now: AT + 1000 }).asked, []);
  assert.deepEqual(run(ui.initial({ trees: TREES, now: AT, every: 1 }), { type: 'tick', now: AT + 2000 }).asked, [{ kind: 'list' }]);
  // (Not on another screen: a tree's own Auto there.)
  assert.ok(!run(opened(), { type: 'tick', now: AT + 5000 }).asked.some((e) => e.kind === 'list'));
});

test('two trees compared: the other one picked from a list without the first, both sampled, side by side', () => {
  let { state, asked } = run(opened(), 'c');
  assert.deepEqual(asked, [{ kind: 'list' }]);
  assert.deepEqual(ui.view(state).crumbs, ['running trees', 'unbound-electron 100', 'compare unbound-electron 100 with…']);
  ({ state } = run(state, { type: 'trees', trees: TREES }));
  const items = ui.view(state).trees.items;
  assert.deepEqual(items.map((i) => i.pid), [400], 'the first tree is not offered');
  assert.equal(ui.view(state).trees.forCompare, 'unbound-electron 100');
  ({ state, asked } = run(state, 'enter'));
  assert.deepEqual(asked, [{ kind: 'sample', slot: 'b', pid: 400 }]);
  assert.equal(ui.view(state).compare.loading, true);
  const other = sampleOf({ grow: 20 });
  ({ state } = run(state, { type: 'sample', slot: 'b', pid: 400, sample: other, at: AT }));
  const c = ui.view(state).compare;
  assert.deepEqual(c.names, ['unbound-electron 100', 'VS Code 400']);
  assert.equal(c.total.delta.toFixed(1), '20.0');
  assert.equal(c.rows.find((r) => r.key === 'js').delta.toFixed(1), '20.0');
  assert.deepEqual(c.roles.map((r) => r.label), ['window', 'main']);
  assert.ok(c.lines.some((l) => /side by side/.test(l)));
  ({ asked } = run(state, 'r'));
  assert.deepEqual(asked, [{ kind: 'sample', slot: 'a', pid: 100 }, { kind: 'sample', slot: 'b', pid: 400 }]);
  // (Saved here: both trees.)
  ({ asked } = run(state, 's'));
  assert.deepEqual(Object.keys(asked[0].result.cases), ['unbound-electron 100', 'VS Code 400']);
  ({ state } = run(state, 'q'));
  assert.equal(ui.view(state).screen, 'tree');
  assert.equal(state.b, null);
  // (A second tree that is gone: said, and back to the first.)
  ({ state } = run(opened(), 'c', { type: 'trees', trees: TREES }, 'enter', { type: 'sample', slot: 'b', pid: 400, sample: EMPTY, at: AT }));
  assert.equal(ui.view(state).screen, 'tree');
  assert.match(ui.view(state).message, /^pid 400: nothing to read/);
});

/** Two trees compared, both sampled: the first as `opened` leaves it, VS Code 400 20 MB bigger. */
function compared(options = {}) {
  return run(opened(options), 'c', { type: 'trees', trees: TREES }, 'enter', { type: 'sample', slot: 'b', pid: 400, sample: sampleOf({ grow: 20 }), at: AT }).state;
}
const paneOf = (state, slot) => ui.view(state).split.panes.find((p) => p.slot === slot);
const selectedIn = (state, slot) => paneOf(state, slot).tree.rows.find((r) => r.selected);

test('the split: both trees side by side, each its own lines and selection, Tab or a click between them; the pivot and the measure both share; w or q back to the table', () => {
  let state = compared();
  assert.ok(ui.view(state).keys.some(([k, what]) => k === 'w' && what === 'split view'), 'offered on the comparison');
  ({ state } = run(state, 'w'));
  let v = ui.view(state);
  assert.equal(v.screen, 'split');
  assert.deepEqual(v.crumbs.slice(-1), ['split view']);
  assert.deepEqual(v.tint, ['unbound', 'electron'], "the glow: the first tree's colour, then the second's");
  assert.deepEqual(v.split.panes.map((p) => [p.slot, p.focused, p.tint, p.tree.name]), [['a', true, 'unbound', 'unbound-electron 100'], ['b', false, 'electron', 'VS Code 400']]);
  assert.equal(paneOf(state, 'b').tree.total.toFixed(1), (paneOf(state, 'a').tree.total + 20).toFixed(1));
  // (The keys move the side in focus only.)
  ({ state } = run(state, 'down', 'down'));
  const aSel = selectedIn(state, 'a').id;
  assert.equal(selectedIn(state, 'b').id, '', "b's selection where it started, on its tree");
  ({ state } = run(state, 'tab'));
  assert.equal(ui.view(state).split.focus, 'b');
  ({ state } = run(state, 'down', 'right'));
  assert.equal(selectedIn(state, 'a').id, aSel, "a's selection kept");
  const bRow = selectedIn(state, 'b');
  assert.ok(bRow.open, "b's line opened");
  assert.ok(paneOf(state, 'b').tree.rows.length > paneOf(state, 'a').tree.rows.length - 1);
  assert.equal(paneOf(state, 'a').tree.rows.filter((r) => r.depth === 2).length, 0, "a's lines as they were");
  // (A click on a line of the other side: that side in focus, the line selected and opened or closed.)
  const aRow = paneOf(state, 'a').tree.rows.find((r) => r.depth === 1 && !r.leaf);
  ({ state } = run(state, { type: 'toggle', pane: 'a', id: aRow.id }));
  assert.equal(ui.view(state).split.focus, 'a');
  assert.equal(selectedIn(state, 'a').id, aRow.id);
  assert.ok(selectedIn(state, 'a').open);
  ({ state } = run(state, { type: 'select', pane: 'b', id: '' }, { type: 'focus', pane: 'a' }));
  assert.equal(selectedIn(state, 'b').id, '');
  assert.equal(ui.view(state).split.focus, 'a');
  // (Its number opens a first-level line of the side in focus.)
  ({ state } = run(state, 'tab', '1'));
  assert.equal(ui.view(state).split.focus, 'b');
  // (The pivot is both sides': both start again from their trees.)
  ({ state } = run(state, 'g'));
  v = ui.view(state);
  assert.deepEqual(v.split.panes.map((p) => p.tree.pivot), ['group', 'group']);
  assert.deepEqual(v.split.panes.map((p) => p.tree.rows.find((r) => r.selected).id), ['', '']);
  ({ state } = run(state, { type: 'measure', key: 'cpu' }));
  assert.deepEqual(ui.view(state).split.panes.map((p) => p.tree.measure), ['cpu', 'cpu']);
  // (Both sampled again, by r and on their own.)
  let asked;
  ({ asked } = run(state, 'r'));
  assert.deepEqual(asked, [{ kind: 'sample', slot: 'a', pid: 100 }, { kind: 'sample', slot: 'b', pid: 400 }]);
  ({ asked } = run(state, { type: 'tick', now: AT + 60000 }));
  assert.deepEqual(asked.filter((e) => e.kind === 'sample').map((e) => e.slot), ['a', 'b']);
  // (A side not sampled yet: a click only puts it in focus.)
  const waiting = { ...state, b: { ...state.b, sample: null } };
  assert.equal(paneOf(waiting, 'b').tree.loading, true);
  ({ state: v } = run(waiting, { type: 'toggle', pane: 'b', id: '' }, 'down'));
  assert.equal(ui.view(v).split.focus, 'b');
  // (The terminal: both sides, a column each, the one in focus marked.)
  const text = ui.renderText(ui.view(state), { cols: 120 }).join('\n');
  assert.match(text, /\n {4}unbound-electron 100 .*│ ▶ VS Code 400 /);
  assert.match(text, /\n {2}·▾ unbound-electron 100 .*│ ›▾ VS Code 400 /, "each side's selection, the one in focus ›");
  // (What would leave the tree screen does nothing here; w or q back to the table, the trees kept.)
  ({ state: v } = run(state, 'i'));
  assert.equal(ui.view(v).screen, 'split');
  ({ state: v } = run(state, 'w'));
  assert.equal(ui.view(v).screen, 'compare');
  ({ state: v } = run(state, 'q'));
  assert.equal(ui.view(v).screen, 'compare');
  assert.equal(v.b.pid, 400);
});

test('new panes: n asks for a pane of its own, only where panes open (not the terminal): from a tree, on the running trees (as the split buttons open one); from the list, the tree selected; from the split, the side in focus; a pane adopting a tree shows it at once, Auto on, the list behind it', () => {
  let { state, asked } = run(opened(), 'n');
  assert.deepEqual(asked, [], 'the terminal opens no pane');
  assert.ok(!ui.view(state).keys.some(([k]) => k === 'n'));
  // (From a tree: a pane on the running trees, not a second copy of this tree.)
  ({ state, asked } = run(opened({ panes: true }), 'n'));
  assert.deepEqual(asked, [{ kind: 'pane' }], 'no tree given: the new pane lists the running trees');
  assert.equal(ui.view(state).screen, 'tree', 'this pane stays where it is');
  assert.equal(ui.view(state).message, null);
  assert.ok(ui.view(state).keys.some(([k, what]) => k === 'n' && what === 'new pane'));
  // (From the list: the tree selected, not sampled yet.)
  ({ state, asked } = run(ui.initial({ trees: TREES, now: AT, panes: true }), 'down', 'n'));
  assert.deepEqual(asked.map((e) => [e.kind, e.slot.pid, e.slot.sample]), [['pane', 400, null]]);
  assert.equal(ui.view(state).message, 'VS Code 400 opened in a new pane');
  assert.ok(ui.view(state).keys.some(([k, what]) => k === 'n' && what === 'open in a new pane'));
  const listed = asked[0].slot;
  // (From the split: the side in focus, its sample with it.)
  ({ asked } = run(compared({ panes: true }), 'w', 'tab', 'n'));
  assert.deepEqual(asked.map((e) => [e.kind, e.slot.pid]), [['pane', 400]]);
  ({ asked } = run(compared({ panes: true }), 'w', 'n'));
  assert.deepEqual(asked.map((e) => [e.kind, e.slot.pid, Boolean(e.slot.sample)]), [['pane', 100, true]], 'the tree as it is, its sample with it');
  const sampled = asked[0].slot;
  assert.ok(ui.view(run(compared({ panes: true }), 'w').state).keys.some(([k]) => k === 'n'));
  // (Adopted: shown at once if it has a sample, sampled if not; again on its own, Auto on; q back to the list.)
  const fresh = ui.initial({ now: AT, panes: true });
  ({ state, asked } = run(fresh, { type: 'adopt', slot: sampled }));
  assert.deepEqual(asked, []);
  let v = ui.view(state);
  assert.equal(v.screen, 'tree');
  assert.deepEqual(v.crumbs, ['running trees', 'unbound-electron 100']);
  assert.equal(v.tree.name, 'unbound-electron 100');
  assert.equal(state.auto, true);
  assert.deepEqual(v.tint, ['unbound']);
  ({ state, asked } = run(fresh, { type: 'adopt', slot: listed }));
  assert.deepEqual(asked, [{ kind: 'sample', slot: 'a', pid: 400 }]);
  assert.equal(ui.view(state).tree.loading, true);
  ({ state } = run(state, 'q'));
  assert.equal(ui.view(state).screen, 'trees');
  assert.deepEqual(ui.view(state).tint, ['accent']);
  ({ state, asked } = run(fresh, { type: 'adopt', slot: null }));
  assert.equal(ui.view(state).screen, 'trees');
});

test("saved: --json's shape, the mark beside the sample, the file named after the tree and the time, or --json's", () => {
  let { asked } = run(opened(), 'm', 's');
  const [effect] = asked;
  assert.equal(effect.kind, 'save');
  assert.equal(effect.file, 'scalpel-unbound-electron-100-20261130-140509.json');
  assert.deepEqual(Object.keys(effect.result.cases), ['unbound-electron 100', 'unbound-electron 100 at the mark']);
  assert.equal(effect.result.cases['unbound-electron 100'].processes, 2);
  assert.equal(effect.result.cases['unbound-electron 100'].command, 'the tree below 100, at 14:05:09');
  assert.equal(effect.result.taken, new Date(AT).toISOString());
  assert.ok(effect.result.groups.length > 0);
  ({ asked } = run(opened({ json: 'out.json' }), 's'));
  assert.equal(asked[0].file, 'out.json');
  assert.deepEqual(run(ui.initial({ trees: TREES }), 's').asked, [{ kind: 'processes' }], 'nothing to save on the list: s picks processes there');
});

test('a save done: the file written where the driver says, and said', async () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'scalpel-ui-'));
  try {
    const seen = [];
    const done = new Promise((resolve) => ui.perform({ kind: 'save', file: 'a.json', result: { at: 1 } }, (e) => resolve(seen.push(e)), { cwd: dir }));
    await done;
    assert.deepEqual(seen, [{ type: 'saved', file: path.join(dir, 'a.json') }]);
    assert.deepEqual(JSON.parse(fs.readFileSync(path.join(dir, 'a.json'), 'utf8')), { at: 1 });
    // (The window's dialog cancelled: nothing said.)
    const quiet = [];
    ui.perform({ kind: 'save', file: 'b.json', result: {} }, (e) => quiet.push(e), { cwd: dir, write: async () => false });
    await new Promise((resolve) => setImmediate(resolve));
    assert.deepEqual(quiet, []);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

test("the terminal's lines: a title with the status, the selected line marked, cut to the height around it and to the width", () => {
  let state = run(opened(), 'e', 'end').state;
  const all = ui.renderText(ui.view(state));
  assert.match(all[0], /^scalpel › running trees › unbound-electron 100   sampled 14:05:09 · auto 5 s$/);
  assert.ok(all.some((l) => /^unbound-electron 100: 2 processes, 363 MB footprint/.test(l)), 'the role table');
  const marked = all.filter((l) => l.startsWith('› '));
  assert.equal(marked.length, 1);
  assert.match(marked[0], /^›\s+Malloc Small\s+10\.0\s+2\.8%\s+▌\s*$/, "the last line: the main process's native heap");
  const cut = ui.renderText(ui.view(state), { height: 14, cols: 72 });
  assert.equal(cut.length, 14);
  assert.ok(cut.every((l) => l.length < 72), cut.find((l) => l.length >= 72));
  assert.equal(cut.filter((l) => l.startsWith('› ')).length, 1, 'the selected line kept');
  const list = ui.renderText(ui.view(ui.initial({ trees: TREES })), { cols: 120 });
  assert.match(list.find((l) => l.startsWith('› ')), /^›\s+1 unbound-electron \(FrogLight\)\s+100\s+2\s+300\.0 RSS\s+examples\/hello$/);
  assert.ok(list.some((l) => /type a pid/.test(l)));
  const tree = ui.renderText(ui.view(state), { cols: 120 }).find((l) => /^\s+▾ 1 window/.test(l));
  assert.ok(tree, 'a role with its number');
  assert.match(tree, /\d+\.\d%\s+█+/);
  assert.equal(ui.bar(0.5, 8), '████    ');
  assert.equal(ui.bar(1 / 16, 2), '▏ ');
});

test('keys from readline, and the options of the interface', () => {
  assert.equal(ui.keyName('\u0003', { name: 'c', ctrl: true }), 'ctrl-c');
  assert.equal(ui.keyName('\r', { name: 'return' }), 'enter');
  assert.equal(ui.keyName(undefined, { name: 'up' }), 'up');
  assert.equal(ui.keyName('\u001b', { name: 'escape' }), 'escape');
  assert.equal(ui.keyName('q', { name: 'q' }), 'q');
  assert.equal(ui.keyName('+', { name: undefined }), '+');
  assert.deepEqual(ui.parseMenu([]), { window: null, pid: null, every: 5, json: null, top: 4, theme: null, lang: null, userAgent: null, reports: [] });
  assert.deepEqual(ui.parseMenu(['--menu', '--pid', '42', '--every', '2.5', '--json', 'o.json', '--top', '6', '--theme', 'dark']), { window: false, pid: 42, every: 2.5, json: 'o.json', top: 6, theme: 'dark', lang: null, userAgent: null, reports: [] });
  assert.throws(() => ui.parseMenu(['--theme', 'blue']), /--theme takes auto, light or dark/);
  assert.equal(ui.parseMenu(['--window']).window, true);
  assert.throws(() => ui.parseMenu(['--pid', 'x']), /--pid needs a positive number/);
  assert.throws(() => ui.parseMenu(['--json']), /--json needs a file/);
  assert.throws(() => ui.parseMenu(['--case', 'a']), /unknown option --case/);
});

test('--user-agent <value>: the runs\' user agent this session, the value as given (on one line, trimmed); empty, LilyFrame\'s own', () => {
  assert.equal(ui.parseMenu(['--user-agent', 'Example/1.0 (mine)']).userAgent, 'Example/1.0 (mine)');
  assert.equal(ui.parseMenu(['--menu', '--user-agent=Example/2.0 (x=y)', '--lang', 'fr']).userAgent, 'Example/2.0 (x=y)');
  assert.equal(ui.parseMenu(['--user-agent', ' A\r\nB ']).userAgent, 'AB');
  assert.equal(ui.parseMenu(['--user-agent', '']).userAgent, '', 'given empty: LilyFrame\'s own, whatever the app has');
  assert.equal(ui.parseMenu(['--user-agent=']).userAgent, '');
  assert.throws(() => ui.parseMenu(['--user-agent']), /--user-agent needs a value/);
  assert.throws(() => ui.parseMenu(['--user-agent', '--lang', 'fr']), /--user-agent needs a value/);
  assert.throws(() => ui.parseMenu(['--agent', 'x']), /unknown option --agent \(the interface takes .*--user-agent, and the paths of files to read as a report\)/);
  // (To the window as two arguments: its own unbound-electron, which reads Chromium's --user-agent=, keeps its own.)
  assert.deepEqual(ui.windowArgs(['--window', '--user-agent=Example/1.0 (a b)', '--lang', 'fr']), ['--user-agent', 'Example/1.0 (a b)', '--lang', 'fr']);
  assert.deepEqual(ui.windowArgs(['--user-agent', 'Example/1.0']), ['--user-agent', 'Example/1.0']);
  // (The interface's state: every run's, the window's and the terminal's alike.)
  assert.equal(ui.initial({ userAgent: 'Example/1.0' }).userAgent, 'Example/1.0');
  assert.equal(ui.initial({}).userAgent, null);
});

test("the window's main process: this one on Windows (no Node left waiting for it), a child elsewhere or when asked", () => {
  assert.equal(ui.windowInProcess('win32', {}), true);
  assert.equal(ui.windowInProcess('win32', { SCALPEL_WINDOW_SPAWN: '1' }), false, 'SCALPEL_WINDOW_SPAWN=1: a child, as before');
  assert.equal(ui.windowInProcess('win32', { SCALPEL_WINDOW_SPAWN: '0' }), true);
  // (macOS and Linux restart the launcher with its V8 flags by execve: a child keeps them off the interface's process.)
  assert.equal(ui.windowInProcess('darwin', {}), false);
  assert.equal(ui.windowInProcess('linux', {}), false);
});

test("scalpel v3's window drawn on the CPU when SCALPEL_RENDERER=cpu asks, on Windows, by an argument, for a FrogLight that takes it", () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'scalpel-cpu-'));
  const takes = path.join(dir, 'new.exe');
  const old = path.join(dir, 'old.exe');
  fs.writeFileSync(takes, 'x --renderer {other}: opengl, vulkan, metal, d3d11, d3d12 or cpu x');
  fs.writeFileSync(old, 'x --renderer {other}: opengl, vulkan, metal, d3d11 or d3d12 x');
  try {
    const cpu = { SCALPEL_RENDERER: 'cpu' };
    assert.deepEqual(ui.cpuArgs(takes, 'win32', {}), [], 'Direct3D 11 unless the CPU renderer is asked');
    assert.deepEqual(ui.cpuArgs(takes, 'win32', cpu), ['--renderer', 'cpu']);
    assert.deepEqual(ui.cpuArgs(old, 'win32', cpu), [], 'an older FrogLight would refuse the argument and the window not open');
    assert.deepEqual(ui.cpuArgs(takes, 'win32', { ...cpu, FROGLIGHT_RENDERER: 'd3d11' }), [], 'the variable decides when it is set');
    assert.deepEqual(ui.cpuArgs(takes, 'darwin', cpu), [], 'the CPU renderer is Windows only');
    assert.deepEqual(ui.cpuArgs(path.join(dir, 'none.exe'), 'win32', cpu), []);
    assert.deepEqual(ui.cpuArgs(null, 'win32', cpu), []);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

const { froglightPath, enginePath, bridgePath } = require('../lib/froglight.cjs');
const missing = [process.platform !== 'darwin' && 'macOS (footprint)', !froglightPath() && 'FrogLight', process.platform === 'darwin' && !enginePath() && 'the engine', !bridgePath() && 'the JS bridge'].filter(Boolean);

test('the LilyFrame window on a live tree: the list drawn, a tree opened by pid, drilled into, marked, a process, explained', { skip: missing.length ? `${missing.join(', ')} not built` : false, timeout: 90000 }, async () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'scalpel-window-'));
  const heaps = path.join(dir, 'heaps');
  fs.mkdirSync(heaps);
  // (A tree to dissect: a Node process holding 40 MB of numbers in its V8 heap, the heap written to the folder.)
  const target = spawn(process.execPath, ['-e', "globalThis.k = new Array(5e6).fill(0.5); require(process.argv[1]).start('target'); setInterval(() => {}, 1000)", path.join(ROOT, 'lib', 'heap-stats.cjs')], {
    env: { ...process.env, UNBOUND_ELECTRON_HEAP_STATS: heaps },
    stdio: 'ignore',
  });
  try {
    // (Sampled once it holds what it holds: its first heap file written.)
    for (let i = 0; i < 200 && !fs.readdirSync(heaps).some((f) => f.endsWith('.json')); i++) await new Promise((resolve) => setTimeout(resolve, 50));
    // (The page reports each view it has drawn once it is settled; each step is sent after the one before it.)
    const steps = [{ inputs: ['1'] }, { inputs: ['down', 'down', 'enter', 'm'] }, { inputs: ['i'] }, { inputs: ['?'] }];
    const child = spawn(process.execPath, [path.join(ROOT, 'bin', 'unbound-electron.js'), path.join(ROOT, 'tools', 'scalpel-window'), '--pid', String(target.pid)], {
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
    const reports = JSON.parse(line.slice('SCALPEL-WINDOW '.length));
    assert.equal(reports.length, 5, line);
    const [first, role, marked, proc, explained] = reports;
    assert.equal(first.screen, 'tree', JSON.stringify(first));
    // (Opened by its pid, named once sampled after its program.)
    assert.deepEqual(first.crumbs, ['running trees', `node ${target.pid}`]);
    assert.ok(parseFloat(first.total) > 30, `${first.total} MB`);
    // (No system title bar: the header is the bar, its first row clear of the window's buttons the overlay says;
    // a FrogLight from before title bars keeps the system's, and the row starts at the edge.)
    if (first.titleBar.overlay && process.platform === 'darwin') assert.ok(parseFloat(first.titleBar.inset) >= 60, JSON.stringify(first.titleBar));
    if (!first.titleBar.overlay) assert.equal(first.titleBar.inset, '0px', JSON.stringify(first.titleBar));
    assert.ok(first.rows >= 2, 'the tree and its roles');
    assert.ok(role.rows > first.rows, `a role opened: ${role.labels}`);
    assert.ok(marked.deltas >= marked.rows, `the mark: a difference on each line (${marked.deltas} for ${marked.rows})`);
    assert.equal(proc.screen, 'process', JSON.stringify(proc));
    assert.ok(proc.categories > 5, `${proc.categories} categories`);
    // (What it takes of the machine as tiles, their meaning only once asked.)
    assert.deepEqual(proc.hardware.slice(0, 2), ['CPU', 'Threads'], JSON.stringify(proc.hardware));
    assert.equal(proc.explained, 0);
    assert.equal(explained.explained, proc.hardware.length, JSON.stringify(explained));
    assert.equal(code, 0, stderr);
  } finally {
    target.kill();
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

test('the LilyFrame window tiled: a tree split into panes side by side and one above the other, a divider moved by dragging and from the keyboard, the keys from pane to pane, panes dragged onto each other, closed back to one', { skip: missing.length ? `${missing.join(', ')} not built` : false, timeout: 90000 }, async () => {
  // (A tree to split: a Node process of this test's own, never someone's app.)
  const target = spawn(process.execPath, ['-e', 'setInterval(() => {}, 1000)'], { stdio: 'ignore' });
  try {
    const tiles = (input) => ({ type: 'tiles', ...input });
    const steps = [
      { inputs: [tiles({ op: 'split', dir: 'row' })], wait: 2500 },
      { inputs: [tiles({ op: 'split', dir: 'column' })], wait: 2500 },
      { inputs: [tiles({ op: 'resize', path: '', ratio: 0.7 })], wait: 600 },
      // (The same divider dragged as a hand would, the pointer every few milliseconds, let go at 0.4.)
      { page: { drag: { path: '', to: 0.4, ms: 300 } }, wait: 900 },
      { inputs: [tiles({ op: 'nudge', direction: 'down' })], wait: 600 },
      { inputs: [tiles({ op: 'move', direction: 'left' })], wait: 600 },
      // (1 dragged by its grip to the middle of 3, held there; let go; then 2 let go near 3's left edge.)
      { page: { move: { pane: 1, target: 3, at: [0.5, 0.5], release: false } }, wait: 600 },
      { page: 'move-end', wait: 1200 },
      { page: { move: { pane: 2, target: 3, at: [0.08, 0.5] } }, wait: 1200 },
      { inputs: [tiles({ op: 'close', pane: 3 })], wait: 600 },
      { inputs: [tiles({ op: 'close', pane: 2 })], wait: 600 },
      // (Its back button pressed: back to the running trees.)
      { page: { back: 1 }, wait: 800 },
    ];
    const child = spawn(process.execPath, [path.join(ROOT, 'bin', 'unbound-electron.js'), path.join(ROOT, 'tools', 'scalpel-window'), '--pid', String(target.pid)], {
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
    const reports = JSON.parse(line.slice('SCALPEL-WINDOW '.length));
    assert.equal(reports.length, 13, line);
    const [alone, sides, three, dragged, pulled, nudged, moved, lifted, swapped, inserted, closed, back, home] = reports.map((r) => r.tiling);
    const zone = (t, id) => t.zones.find((z) => z.id === id);
    const right = ([x, , w]) => x + w;
    const bottom = ([, y, , h]) => y + h;
    // (One pane: the whole window, unframed, its crumbs in the window's bar; no divider, no keys for panes.)
    assert.equal(alone.single, true, JSON.stringify(alone));
    assert.equal(alone.shape, '1');
    assert.equal(alone.gutters, 0);
    assert.equal(zone(alone, 1).head, false, "a pane alone has the window's bar");
    assert.deepEqual(zone(alone, 1).rect.slice(0, 2), [0, 0]);
    assert.ok(!reports[0].keys.some((k) => k.includes('another pane')), reports[0].keys.join(' / '));
    // (Split side by side: the running trees in the new pane, given the keys, the tree kept in the pane split; a gap
    // around and between, half each.)
    assert.equal(sides.shape, 'row(1,2)', JSON.stringify(sides));
    assert.equal(sides.focused, 2);
    assert.equal(sides.gutters, 1);
    assert.equal(zone(sides, 2).screen, 'trees', 'the new pane on the running trees, not a copy of the tree');
    assert.equal(zone(sides, 2).crumb, 'running trees');
    assert.equal(zone(sides, 1).crumb, `node ${target.pid}`, 'the pane split keeps its tree');
    assert.ok(zone(sides, 1).head && zone(sides, 2).head, 'each pane its own head');
    // (Back, in each head where there is somewhere to go back to: saying where.)
    assert.equal(zone(alone, 1).back, 'Back to running trees (q)', JSON.stringify(zone(alone, 1)));
    assert.equal(zone(sides, 1).back, 'Back to running trees (q)', JSON.stringify(zone(sides, 1)));
    assert.equal(zone(sides, 2).back, null, 'nowhere to go back to from the list');
    assert.deepEqual(zone(sides, 1).rect.slice(0, 2), [8, 8], 'the gap around');
    assert.equal(zone(sides, 2).rect[0] - right(zone(sides, 1).rect), 8, 'the gap between');
    // (The divider: 14 pixels wide, in the gap's middle, with no line under it: the tree's .row rules are not its own.)
    const [divider] = sides.dividers;
    assert.equal(divider.width, 14, JSON.stringify(sides.dividers));
    assert.ok(Math.abs(divider.left + divider.width / 2 - (right(zone(sides, 1).rect) + zone(sides, 2).rect[0]) / 2) <= 1, JSON.stringify(sides.dividers));
    assert.equal(divider.line, '0px', JSON.stringify(sides.dividers));
    assert.ok(Math.abs(zone(sides, 1).rect[2] - zone(sides, 2).rect[2]) <= 1, 'half each');
    assert.ok(['another pane', '⌥⇧←↑↓→size', '⌃drag to move'].every((hint) => reports[1].keys.some((k) => k.includes(hint))), reports[1].keys.join(' / '));
    // (The pane with the keys split one above the other: the new one under it.)
    assert.equal(three.shape, 'row(1,column(2,3))', JSON.stringify(three));
    assert.equal(three.focused, 3);
    assert.equal(three.gutters, 2);
    assert.equal(three.grips, 3, 'a grip in each head');
    assert.equal(zone(three, 3).rect[1] - bottom(zone(three, 2).rect), 8);
    assert.equal(zone(three, 3).rect[0], zone(three, 2).rect[0]);
    // (A divider let go at 0.7 of the window, as a drag ends; then moved from the keyboard: 3's top edge down.)
    const share = zone(dragged, 1).rect[2] / (zone(dragged, 1).rect[2] + zone(dragged, 2).rect[2]);
    assert.ok(Math.abs(share - 0.7) < 0.01, `${share}`);
    // (Dragged to 0.4: the tree laid out holds it, so do the boxes; the new share sent on to the main process, as the
    // next layout's tree says.)
    assert.deepEqual(pulled.ratios[0], ['', 0.4], JSON.stringify(pulled.ratios));
    const pulledShare = zone(pulled, 1).rect[2] / (zone(pulled, 1).rect[2] + zone(pulled, 2).rect[2]);
    assert.ok(Math.abs(pulledShare - 0.4) < 0.01, `${pulledShare}`);
    assert.deepEqual(nudged.ratios[0], ['', 0.4], 'kept by the main process');
    assert.ok(zone(nudged, 3).rect[3] < zone(nudged, 2).rect[3], `${zone(nudged, 3).rect} under ${zone(nudged, 2).rect}`);
    // (⌥←: the keys to the pane on the left; the pane closed, what was beside it takes its place, the keys stay.)
    assert.equal(moved.focused, 1);
    assert.equal(zone(moved, 1).focused, true);
    assert.equal(zone(moved, 3).focused, false);
    // (1 dragged to the middle of 3: nothing moved yet, the drop shown over all of 3, saying it swaps; let go, the two
    // in each other's place, the keys with the one moved. 2 let go near 3's left edge: 3 shares its place with it, 2 on
    // the left.)
    assert.deepEqual(lifted.drop && [lifted.drop.pane, lifted.drop.target, lifted.drop.side], [1, 3, 'center'], JSON.stringify(lifted));
    assert.equal(lifted.drop.chip, 'Swap the two panes');
    assert.ok(lifted.drop.box, 'the drop drawn');
    assert.equal(lifted.drop.chipUnder, 0, `what the drop says, never under the pane carried (${lifted.drop.chipAt})`);
    assert.equal(lifted.shape, 'row(1,column(2,3))');
    // (1 carried: following the pointer, smaller; the others laid out at once as the drop would leave them, 3 in 1's
    // place; where 1 would land drawn in 3's.)
    assert.ok(Number(zone(lifted, 1).carried) > 0 && Number(zone(lifted, 1).carried) < 1, JSON.stringify(zone(lifted, 1)));
    assert.equal(zone(lifted, 3).carried, false);
    assert.deepEqual(zone(lifted, 3).rect, zone(moved, 1).rect, '3 makes room at once, in 1\'s place');
    const was3 = zone(moved, 3).rect;
    const slot = /left:(-?\d+)px;top:(-?\d+)px;width:(\d+)px;height:(\d+)px/.exec(lifted.drop.box).slice(1).map(Number);
    assert.deepEqual(slot, [was3[0] + 2, was3[1] + 2, was3[2] - 4, was3[3] - 4], "1's place, in 3's");
    assert.equal(zone(swapped, 1).carried, false, 'let go');
    assert.equal(swapped.shape, 'row(3,column(2,1))', JSON.stringify(swapped));
    assert.equal(swapped.drop, null);
    assert.equal(swapped.focused, 1);
    // (Its place with the keys on 1, as now: the foot's hints are the screen's under the keys, and may take a second line.)
    assert.deepEqual(zone(swapped, 1).rect, was3, "1 in 3's place");
    assert.equal(inserted.shape, 'row(row(2,3),1)', JSON.stringify(inserted));
    assert.equal(inserted.focused, 2);
    assert.ok(right(zone(inserted, 2).rect) < zone(inserted, 3).rect[0], '2 on the left of 3');
    assert.equal(closed.shape, 'row(2,1)', JSON.stringify(closed));
    assert.equal(closed.focused, 2);
    assert.equal(bottom(zone(closed, 2).rect), bottom(zone(closed, 1).rect), '2 as tall as the window again');
    // (Back to one: unframed, the window's bar its again.)
    assert.equal(back.single, true, JSON.stringify(back));
    assert.equal(back.gutters, 0);
    assert.equal(zone(back, 1).head, false);
    assert.equal(reports[11].crumbs.at(-1), `node ${target.pid}`, "the first pane's tree, as it was");
    // (Its back button, in the window's bar now, pressed: the running trees, nothing left to go back to.)
    assert.equal(zone(back, 1).back, 'Back to running trees (q)', JSON.stringify(zone(back, 1)));
    assert.equal(zone(home, 1).screen, 'trees', JSON.stringify(home));
    assert.deepEqual(reports[12].crumbs, ['running trees']);
    assert.equal(zone(home, 1).back, null);
    // (Closed panes gone once they have popped out: none left behind, the dividers as many as the splits.)
    for (const t of [closed, back]) assert.equal(t.leaving, 0, JSON.stringify(t));
    // (Each pane fitting its box, however narrow or low: its size classes as wide as it is; nothing wider than it,
    // the tables scrolling in their cards; a new pane's screen at its top, its summary first; its last crumb whole.)
    const sizes = (w, h) => [w < 820 && 'narrow', w < 600 && 'compact', w < 400 && 'tiny', h < 440 && 'short'].filter(Boolean);
    for (const t of reports.map((r) => r.tiling)) {
      for (const z of t.zones) {
        if (!t.single) assert.deepEqual(z.sizes, sizes(z.rect[2], z.rect[3]), `${t.shape} pane ${z.id}: ${JSON.stringify(z)}`);
        assert.equal(z.wider, 0, `${t.shape} pane ${z.id} wider than itself: ${JSON.stringify(z)}`);
      }
    }
    assert.equal(zone(sides, 2).top, 0, 'a new pane at its top');
    assert.equal(zone(three, 3).top, 0, 'a new pane at its top');
    assert.ok(zone(three, 1).sizes.includes('compact') && zone(three, 3).sizes.includes('short'), JSON.stringify(three.zones));
    // (A compact pane shows its last crumb alone: its back button stays, the way back when the earlier crumbs are gone.)
    assert.equal(zone(three, 1).back, 'Back to running trees (q)', JSON.stringify(zone(three, 1)));
    const tiny = dragged.zones.filter((z) => z.sizes.includes('tiny'));
    assert.ok(tiny.length >= 1, `a pane under 400 pixels: ${JSON.stringify(dragged.zones)}`);
    for (const z of tiny) {
      assert.equal(z.crumbCut, false, `its crumb whole: ${JSON.stringify(z)}`);
      assert.ok(z.toolRows <= 3, `its tools on three lines at most: ${JSON.stringify(z)}`);
    }
    assert.equal(code, 0, stderr);
  } finally {
    target.kill();
  }
});

test("the window's bar drags the window but on what does something: its buttons, its fields, a crumb going back, the language's menu", () => {
  const page = fs.readFileSync(path.join(ROOT, 'tools', 'scalpel-window', 'index.html'), 'utf8');
  const css = page.slice(page.indexOf('<style>'), page.indexOf('</style>')).replace(/\/\*[\s\S]*?\*\//g, '');
  // (Each rule saying app-region: its selectors, drag or no-drag. FrogLight takes the last region under the pointer, in
  // the page's order: a no-drag one over something that does nothing keeps the press from the window, for nothing.)
  const rules = [...css.matchAll(/([^{}]+)\{([^{}]*)\}/g)]
    .map((m) => ({ selectors: m[1].split(',').map((x) => x.trim()), region: (/(?:^|[;\s])app-region:\s*([\w-]+)/.exec(m[2]) || [])[1] }))
    .filter((r) => r.region);
  const of = (region) => rules.filter((r) => r.region === region).flatMap((r) => r.selectors);
  assert.deepEqual(of('drag'), ['header', 'header .crumbs .crumb.last']);
  assert.deepEqual(of('no-drag').sort(), ['#webpanel', '.langmenu', 'header .crumb', 'header .langmenu', 'header button', 'header input']);
  assert.ok(!of('no-drag').some((x) => /status|pill|brand|topgap|tools/.test(x)), 'what only says something drags the window');
});

test("the language's menu over everything: nothing in the bar clips it, its row drawn above the tools' row, the bar above the panes", () => {
  const page = fs.readFileSync(path.join(ROOT, 'tools', 'scalpel-window', 'index.html'), 'utf8');
  const css = page.slice(page.indexOf('<style>'), page.indexOf('</style>')).replace(/\/\*[\s\S]*?\*\//g, '');
  const rules = [...css.matchAll(/([^{}]+)\{([^{}]*)\}/g)].map((m) => ({ selectors: m[1].split(',').map((x) => x.trim()), body: m[2] }));
  const decl = (selector, prop) => {
    let value = null;
    for (const r of rules) {
      if (!r.selectors.includes(selector)) continue;
      const m = new RegExp(`(?:^|[;\\s])${prop}:\\s*([^;]+)`).exec(r.body);
      if (m) value = m[1].trim();
    }
    return value;
  };
  // (The menu hangs below the bar: a bar clipping what overflows it would cut it to its first line, as it once did.)
  assert.equal(decl('header', 'overflow'), null, 'the bar clips nothing');
  assert.equal(decl('.langmenu', 'position'), 'absolute');
  // (The menu is in the bar's top row; the tools' row comes after it in the page, so it would be drawn over the menu
  // but for the top row's higher z-index; the bar's own above the panes', for the menu to be over them.)
  assert.ok(Number(decl('header > .top', 'z-index')) > Number(decl('header > .tools', 'z-index')), 'the top row over the tools');
  assert.ok(Number(decl('header', 'z-index')) > 0, 'the bar over the panes');
  assert.ok(page.indexOf('<div class="langmenu"') > page.indexOf('<div class="top">') && page.indexOf('<div class="langmenu"') < page.indexOf('<div class="tools"'), 'the menu in the top row');
});

test('a pane however narrow: its size classes by its width and height, each with its rules; the window bar slim and thin', () => {
  const page = fs.readFileSync(path.join(ROOT, 'tools', 'scalpel-window', 'index.html'), 'utf8');
  const css = page.slice(page.indexOf('<style>'), page.indexOf('</style>')).replace(/\/\*[\s\S]*?\*\//g, '');
  // (The thresholds, in the page's script, and a rule for each class: none left without what it means.)
  const value = (name) => Number((new RegExp(`const ${name} = (\\d+);`).exec(page) || [])[1]);
  assert.deepEqual([value('NARROW'), value('COMPACT'), value('TINY'), value('SHORT')], [820, 600, 400, 440]);
  for (const cls of ['narrow', 'compact', 'tiny', 'short']) assert.ok(css.includes(`.zone.${cls} `), `rules for .zone.${cls}`);
  for (const cls of ['slim', 'thin']) assert.ok(css.includes(`body.${cls} `), `rules for body.${cls}`);
  // (What a narrow pane must keep: its names in the tree (the bars and histories go, not the label), its list on two
  // lines, the tables scrolling in their cards rather than squeezed.)
  assert.match(css, /\.zone\.compact \.col-bar, \.zone\.compact \.col-trend \{ display: none; \}/);
  assert.match(css, /\.zone\.compact \.card \.body \{[^}]*overflow-x: auto/);
  assert.match(css, /\.zone\.narrow \.list \.br \{ display: block; flex: 0 0 100%/);
  assert.ok(!/\.zone\.[a-z]+ \.row \.what \{[^}]*display: none/.test(css), "a tree's names never left out");
});
