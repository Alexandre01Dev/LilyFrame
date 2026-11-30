'use strict';
// Processes picked by hand in scalpel's interface (tools/scalpel-ui.cjs), on a `ps` table: every process listed with
// its program, role and tree, the interface's own as Scalpel's; a filter by name, role, tree or pid; ticks by space, all
// shown by `a`, a click; Enter opens the pick as a tree, sampled as those pids, each process keeping its tree's role;
// a pick that reads nothing goes back to its ticks; a tree compared with a pick, two picks told apart, the categories
// side by side. And what the collection takes for a pick: measure-tree's `picked`, scalpel's heap folders.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const scalpel = require('../tools/scalpel.cjs');
const ui = require('../tools/scalpel-ui.cjs');
const { picked } = require('../tools/measure-tree.cjs');

const MB = 1048576;
const AT = new Date(2026, 10, 30, 14, 5, 9).getTime();
const VSC = '/Applications/Visual Studio Code.app/Contents';
const PS = [
  '    1     0  1000 /sbin/launchd',
  '  100     1 50000 /opt/node /x/bin/unbound-electron.js /apps/hello',
  '  101   100 80000 /x/froglight --site /apps/hello/site --page index.html',
  '  102   100 20000 /opt/node /x/lib/utility-child.cjs /x/lib/worker.cjs',
  '  103   100   100 /bin/sh -c sleep 5',
  `  400     1 90000 ${VSC}/MacOS/Electron --user-data-dir /tmp/u`,
  `  401   400 60000 ${VSC}/Frameworks/Code Helper (Renderer).app/Contents/MacOS/Code Helper (Renderer) --type=renderer`,
  `  402   400 30000 ${VSC}/Frameworks/Code Helper (Plugin).app/Contents/MacOS/Code Helper (Plugin) --type=utility`,
  '  700     1  5000 /usr/local/bin/redis-server *:6379',
  '  701     1   100 /usr/bin/env node',
  '  900     1  4000 /opt/node /y/bin/unbound-electron.js /x/tools/scalpel-window',
  '  901   900  4000 /x/froglight --site /x/tools/scalpel-window',
].join('\n');
const TREES = ui.findTrees(PS, 900);
const ROWS = ui.processRows(PS, TREES, 900);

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

/** On the pick screen, every process listed; then `inputs`, the effects they ask for in `asked`. */
function picking(...inputs) {
  return run(run(ui.initial({ trees: TREES, now: AT }), 's', { type: 'processes', rows: ROWS }).state, ...inputs);
}

/** A process of a sample: `categories` as { name: MB dirty }; `role` the one its tree gives it. */
const processOf = (pid, name, categories, role = null) => ({
  name,
  pid,
  role,
  footprint: Object.values(categories).reduce((a, b) => a + b, 0) * MB,
  categories: Object.entries(categories).map(([category, mb]) => ({ category, dirty: mb * MB, clean: 0, reclaimable: 0, regions: 1 })),
});
/** A sample of these processes, each with its role, else the collection's on its own (`main` for the first). */
const sampleOf = (...processes) =>
  scalpel.dissect(
    processes.map((p, i) => ({ pid: p.pid, role: p.role || (i === 0 ? 'main' : 'other'), label: p.name })),
    new Map(processes.map((p) => [p.pid, p])),
    [],
  );

test("every process to pick from: its program, its role and tree; trees first, each main first; shells and env left out, the interface's own as Scalpel's", () => {
  assert.deepEqual(
    TREES.map((t) => t.name),
    ['unbound-electron 100', 'Visual Studio Code 400', 'Scalpel 900'],
  );
  assert.deepEqual(
    ROWS.map((r) => [r.pid, r.program, r.role, r.rss / 1024, r.tree]),
    [
      [100, 'node unbound-electron.js', 'main', 50000, 'unbound-electron 100'],
      [101, 'froglight', 'window', 80000, 'unbound-electron 100'],
      [102, 'node worker.cjs', 'utility', 20000, 'unbound-electron 100'],
      [400, 'Electron', 'main', 90000, 'Visual Studio Code 400'],
      [401, 'Code Helper (Renderer)', 'renderer', 60000, 'Visual Studio Code 400'],
      [402, 'Code Helper (Plugin)', 'extension host', 30000, 'Visual Studio Code 400'],
      [900, 'node unbound-electron.js', 'main', 4000, 'Scalpel 900'],
      [901, 'froglight', 'window', 4000, 'Scalpel 900'],
      [700, 'redis-server', 'redis-server', 5000, null],
    ],
  );
  // (A filter: by pid, program, role or tree, any case; nothing for nothing.)
  const pids = (filter) => ui.pickMatches(ROWS, filter).map((r) => r.pid);
  assert.deepEqual(pids(''), ROWS.map((r) => r.pid));
  assert.deepEqual(pids('40'), [400, 401, 402]);
  assert.deepEqual(pids('HELPER'), [401, 402]);
  assert.deepEqual(pids('window'), [101, 901]);
  assert.deepEqual(pids('scalpel'), [900, 901]);
  assert.deepEqual(pids('visual studio'), [400, 401, 402]);
  assert.deepEqual(pids('nothing like it'), []);
});

test("the pick: s on the list asks for every process; moved through, ticked by space, by a, by a click; its view", () => {
  let { state, asked } = run(ui.initial({ trees: TREES, now: AT }), 's');
  assert.deepEqual(asked, [{ kind: 'processes' }]);
  assert.equal(ui.view(state).screen, 'pick');
  assert.equal(ui.view(state).pick.listed, false);
  assert.deepEqual(ui.view(state).crumbs, ['running trees', 'pick processes']);
  ({ state } = run(state, { type: 'processes', rows: ROWS }, 'down', 'space', 'down', 'down', 'space'));
  let p = ui.view(state).pick;
  assert.equal(p.listed, true);
  assert.equal(p.total, 9);
  assert.equal(p.forCompare, null);
  assert.deepEqual(p.rows.filter((r) => r.ticked).map((r) => r.pid), [101, 400]);
  assert.equal(p.rows.find((r) => r.selected).pid, 400);
  assert.deepEqual(p.picked, { count: 2, rss: (80000 + 90000) / 1024, names: ['froglight 101', 'Electron 400'] });
  // (Space again unticks; a click ticks and selects; the ticks keep their order.)
  ({ state } = run(state, 'space', { type: 'check', pid: 700 }));
  p = ui.view(state).pick;
  assert.deepEqual(p.picked.names, ['froglight 101', 'redis-server 700']);
  assert.equal(p.rows.find((r) => r.selected).pid, 700);
  assert.deepEqual(run(state, { type: 'check', pid: 12345 }).state, state, 'a pid not shown: nothing');
  // (a: every process shown ticked, then unticked.)
  ({ state } = run(state, 'a'));
  assert.equal(ui.view(state).pick.picked.count, 9);
  ({ state } = run(state, 'a'));
  assert.equal(ui.view(state).pick.picked.count, 0);
  // (Moved to the ends; r lists again; q back to the list.)
  assert.equal(ui.view(run(state, 'end').state).pick.rows.find((r) => r.selected).pid, 700);
  assert.equal(ui.view(run(state, 'end', 'home').state).pick.rows.find((r) => r.selected).pid, 100);
  assert.deepEqual(run(state, 'r').asked, [{ kind: 'processes' }]);
  assert.equal(ui.view(run(state, 'q').state).screen, 'trees');
  // (Its keys, said.)
  assert.ok(ui.view(state).keys.some(([k]) => k === 'space'));
});

test('the filter: / then typed, space and backspace in it; Enter or an arrow leaves it, ticks kept; Esc clears it, then goes back', () => {
  let { state } = picking('/', 'h', 'e', 'l', 'p');
  let p = ui.view(state).pick;
  assert.equal(p.typing, true);
  assert.equal(p.filter, 'help');
  assert.deepEqual(p.rows.map((r) => r.pid), [401, 402]);
  assert.equal(p.matching, 2);
  assert.deepEqual(ui.view(state).keys.map(([k]) => k), ['type', '⏎', 'esc']);
  // (Typed keys are the filter's, not commands: q and a are letters here.)
  ({ state } = run(state, 'backspace', 'backspace', 'backspace', 'backspace', 'c', 'o', 'd', 'e', 'space', 'h'));
  assert.equal(ui.view(state).pick.filter, 'code h');
  assert.equal(ui.view(state).screen, 'pick');
  // (An arrow leaves the typing and moves; space then ticks.)
  ({ state } = run(state, 'down', 'space'));
  p = ui.view(state).pick;
  assert.equal(p.typing, false);
  assert.deepEqual(p.picked.names, ['Code Helper (Plugin) 402']);
  // (The window's field sends the whole text.)
  ({ state } = run(state, { type: 'filter', text: 'redis' }));
  assert.deepEqual(ui.view(state).pick.rows.map((r) => r.pid), [700]);
  assert.deepEqual(ui.view(state).pick.picked.names, ['Code Helper (Plugin) 402'], 'ticks outlive the filter');
  // (Esc clears the filter, a second one goes back to the list.)
  ({ state } = run(state, 'escape'));
  assert.equal(ui.view(state).pick.filter, '');
  assert.equal(ui.view(state).pick.rows.length, 9);
  assert.equal(ui.view(run(state, 'escape').state).screen, 'trees');
  // (Esc while typing clears it and stops; nothing matching, said.)
  ({ state } = picking('/', 'z', 'z', 'escape'));
  assert.equal(ui.view(state).pick.typing, false);
  assert.equal(ui.view(state).pick.filter, '');
  ({ state } = picking('/', 'z', 'z', 'z', 'enter'));
  assert.equal(ui.view(state).pick.rows.length, 0);
  assert.match(ui.renderText(ui.view(state), { width: 100, height: 30 }).join('\n'), /nothing matches/);
  // (A filter is 40 characters at most.)
  ({ state } = picking({ type: 'filter', text: 'x'.repeat(99) }));
  assert.equal(ui.view(state).pick.filter.length, 40);
});

test('Enter opens the pick as a tree: sampled as those pids, each keeping its role; nothing ticked takes the selected one', () => {
  let { state, asked } = picking('space', 'down', 'space', 'enter');
  assert.deepEqual(asked, [{ kind: 'sample', slot: 'a', pid: 'picked:100,101', pids: [100, 101] }]);
  assert.equal(state.a.kind, 'picked');
  assert.equal(state.a.name, '2 processes picked');
  assert.deepEqual(state.a.roles, { 100: 'main', 101: 'window' });
  assert.deepEqual(ui.view(state).crumbs, ['running trees', 'pick processes', '2 processes picked']);
  // (The sample comes back with the collection's roles; the pick's are put back.)
  const got = sampleOf(processOf(101, 'froglight', { 'IOSurface': 30, 'Malloc Small': 10 }), processOf(100, 'node', { 'App-Specific Tag 16': 20 }));
  ({ state } = run(state, { type: 'sample', slot: 'a', pid: 'picked:100,101', sample: got, at: AT }));
  assert.deepEqual(state.a.sample.processes.map((p) => [p.pid, p.role]), [[101, 'window'], [100, 'main']]);
  const t = ui.view(state).tree;
  assert.deepEqual(t.picked, { asked: 2, read: 2 });
  assert.equal(t.processes, 2);
  // (Refreshed as the same pids; saved as them.)
  assert.deepEqual(run(state, 'r').asked, [{ kind: 'sample', slot: 'a', pid: 'picked:100,101', pids: [100, 101] }]);
  const saved = run(state, 's').asked[0];
  assert.equal(saved.kind, 'save');
  assert.match(JSON.stringify(saved.result), /picked by hand/);
  // (Back: the pick again, its ticks kept.)
  ({ state } = run(state, 'q'));
  assert.equal(ui.view(state).screen, 'pick');
  assert.deepEqual(ui.view(state).pick.picked.names, ['node unbound-electron.js 100', 'froglight 101']);
  // (Nothing ticked: the selected process alone, named after its program.)
  ({ state, asked } = picking('down', 'down', 'down', 'down', 'enter'));
  assert.deepEqual(asked, [{ kind: 'sample', slot: 'a', pid: 'picked:401', pids: [401] }]);
  assert.equal(state.a.name, 'Code Helper (Renderer) 401');
  assert.equal(state.a.label, 'Visual Studio Code');
  // (A process no role names, from one app: the collection's role kept, the main one for the first, as a tree's.)
  ({ state } = picking('end', 'enter'));
  assert.equal(state.a.name, 'redis-server 700');
  assert.deepEqual(state.a.roles, {});
  ({ state } = run(state, { type: 'sample', slot: 'a', pid: 'picked:700', sample: sampleOf(processOf(700, 'redis-server', { 'Malloc Small': 3 })), at: AT }));
  assert.deepEqual(state.a.sample.processes.map((p) => p.role), ['main']);
  // (Nothing to take: said, nothing asked.)
  ({ state, asked } = picking('/', 'z', 'z', 'z', 'enter', 'enter'));
  assert.deepEqual(asked.filter((e) => e.kind === 'sample'), []);
  assert.match(ui.view(state).message, /nothing picked/);
});

test('a pick from two apps says each role with its app; a pick that reads nothing goes back to its ticks', () => {
  const rows = ROWS.filter((r) => [101, 401, 700].includes(r.pid));
  assert.deepEqual(ui.processRows(PS, TREES, 900).filter((r) => r.pid === 101)[0].app, 'unbound-electron');
  const slot = ui.update(picking(...rows.map((r) => ({ type: 'check', pid: r.pid }))).state, 'enter').a;
  assert.deepEqual(slot.roles, { 101: 'unbound-electron · window', 401: 'Visual Studio Code · renderer', 700: 'other · redis-server' });
  assert.equal(slot.label, 'unbound-electron, Visual Studio Code, other processes');
  // (Read nothing: gone, or not ours to read.)
  let { state } = picking('space', 'enter');
  ({ state } = run(state, { type: 'sample', slot: 'a', pid: 'picked:100', sample: { processes: [], heaps: [] }, at: AT }));
  assert.equal(ui.view(state).screen, 'pick');
  assert.equal(state.a, null);
  assert.match(ui.view(state).message, /^node unbound-electron\.js 100: nothing to read \(gone, or footprint may not read them: only your own processes\)/);
  assert.deepEqual(ui.view(state).pick.picked.names, ['node unbound-electron.js 100']);
  // (A sample for another slot's pid: not this one's.)
  ({ state } = picking('space', 'enter'));
  const before = state.a;
  ({ state } = run(state, { type: 'sample', slot: 'a', pid: 100, sample: sampleOf(processOf(100, 'node', { 'Malloc Small': 1 })), at: AT }));
  assert.equal(state.a, before);
});

test('a tree compared with a pick, then two picks told apart: groups, roles and categories side by side, the difference in MB and %', () => {
  // (A tree opened, then c, then s on the trees to compare with: the pick, for comparing.)
  let { state, asked } = run(ui.initial({ trees: TREES, now: AT }), 'enter', { type: 'sample', slot: 'a', pid: 100, sample: sampleOf(processOf(100, 'node', { 'App-Specific Tag 16': 30, 'Malloc Small': 10 }), processOf(101, 'froglight', { 'IOSurface': 40 }, 'window')), at: AT }, 'c', { type: 'trees', trees: TREES }, 's');
  assert.deepEqual(asked.at(-1), { kind: 'processes' });
  assert.deepEqual(ui.view(state).crumbs, ['running trees', 'unbound-electron 100', 'compare unbound-electron 100 with…', 'processes to compare']);
  ({ state } = run(state, { type: 'processes', rows: ROWS }));
  assert.equal(ui.view(state).pick.forCompare, 'unbound-electron 100');
  assert.match(ui.renderText(ui.view(state), { width: 100, height: 30 }).join('\n'), /processes to compare unbound-electron 100 with/);
  ({ state, asked } = run(state, { type: 'check', pid: 400 }, { type: 'check', pid: 401 }, 'enter'));
  assert.deepEqual(asked, [{ kind: 'sample', slot: 'b', pid: 'picked:400,401', pids: [400, 401] }]);
  assert.deepEqual(ui.view(state).crumbs, ['running trees', 'unbound-electron 100', 'with 2 processes picked'], 'the pick and the list to compare with are left behind');
  const other = sampleOf(processOf(400, 'Electron', { 'App-Specific Tag 16': 45, 'Malloc Small': 10 }), processOf(401, 'Code Helper (Renderer)', { 'IOSurface': 20, 'IOAccelerator': 8 }));
  ({ state } = run(state, { type: 'sample', slot: 'b', pid: 'picked:400,401', sample: other, at: AT }));
  const c = ui.view(state).compare;
  assert.deepEqual(c.names, ['unbound-electron 100', '2 processes picked']);
  assert.equal(c.total.delta.toFixed(1), '3.0');
  assert.deepEqual(c.roles.map((r) => r.label).sort(), ['main', 'renderer', 'window']);
  // (Every category summed over its processes, the biggest first, each in its group, its difference and share.)
  assert.deepEqual(
    c.categories.map((r) => [r.a, r.b, Number(r.delta.toFixed(1)), r.pct === null ? null : Math.round(r.pct)]),
    [
      [30, 45, 15, 50],
      [40, 20, -20, -50],
      [10, 10, 0, 0],
      [0, 8, 8, null],
    ],
  );
  assert.equal(c.categories[0].key, scalpel.groupOf('App-Specific Tag 16'));
  assert.ok(c.categories.every((r) => typeof r.group === 'string' && r.label));
  const text = c.lines.join('\n');
  assert.match(text, /the categories side by side/);
  assert.match(text, /\+15\.0 \(\+50%\)/);
  assert.match(text, /−20\.0 \(−50%\)/);
  // (Refreshed: both, the pick as its pids.)
  assert.deepEqual(run(state, 'r').asked, [{ kind: 'sample', slot: 'a', pid: 100 }, { kind: 'sample', slot: 'b', pid: 'picked:400,401', pids: [400, 401] }]);
  // (Two picks of the same size: the second one named apart.)
  ({ state } = picking({ type: 'check', pid: 100 }, { type: 'check', pid: 101 }, 'enter', { type: 'sample', slot: 'a', pid: 'picked:100,101', sample: sampleOf(processOf(100, 'node', { 'Malloc Small': 5 })), at: AT }, 'c'));
  assert.equal(ui.view(state).screen, 'trees');
  ({ state } = run(state, { type: 'trees', trees: TREES }, 's', { type: 'processes', rows: ROWS }, { type: 'check', pid: 400 }, { type: 'check', pid: 401 }, 'enter'));
  assert.equal(state.b.name, '2 processes picked (2)');
});

test("the pick in the terminal: the filter, what is ticked, each tree's processes under it, the others last", () => {
  const { state } = picking({ type: 'check', pid: 101 });
  const lines = ui.renderText(ui.view(state), { width: 110, height: 40 });
  const text = lines.join('\n');
  assert.match(text, /picked: 1, 78\.1 MB RSS: froglight 101/);
  assert.match(text, /\[x\].*101.*froglight/);
  assert.match(text, /\[ \].*100.*node/);
  assert.ok(text.indexOf('unbound-electron 100') < text.indexOf('Visual Studio Code 400'), 'trees in order');
  assert.ok(text.indexOf('Visual Studio Code 400') < text.indexOf('redis-server'), 'the others last');
  assert.ok(lines.every((l) => l.length <= 110));
});

test("what a pick is collected as: measure-tree's picked processes, wherever they are; the heap folders of all of them", () => {
  const table = PS.split('\n').map((l) => l.replace(/^(\s*\d+\s+\d+)\s+\d+/, '$1')).join('\n');
  assert.deepEqual(
    picked(table, [401, 101, 102]).map((p) => [p.pid, p.role]),
    [
      [101, 'window'],
      [102, 'utility'],
      [401, 'renderer'],
    ],
  );
  // (The first picked process with no picked ancestor is a main process: its tree's main, picked.)
  assert.deepEqual(
    picked(table, [100, 102, 400]).map((p) => [p.pid, p.role]),
    [
      [100, 'main'],
      [102, 'utility'],
      [400, 'main'],
    ],
  );
  assert.deepEqual(picked(table, [55555]), []);
  const environments = [
    '  100     1 /opt/node /x/bin/unbound-electron.js /apps/hello HOME=/u UNBOUND_ELECTRON_HEAP_STATS=/tmp/h1 TMPDIR=/t',
    '  101   100 /x/froglight --site /apps/hello/site UNBOUND_ELECTRON_HEAP_STATS=/tmp/h1',
    '  400     1 /x/node /y/bin/unbound-electron.js /apps/two UNBOUND_ELECTRON_HEAP_STATS=/tmp/h2',
    '  700     1 /usr/local/bin/redis-server HOME=/u',
  ].join('\n');
  assert.deepEqual(scalpel.heapFoldersOf(environments, [101, 100, 400, 700]), ['/tmp/h1', '/tmp/h2']);
  assert.deepEqual(scalpel.heapFoldersOf(environments, [700]), []);
  assert.equal(scalpel.heapFolderOf(environments, [400]), '/tmp/h2');
  assert.equal(scalpel.heapFolderOf(environments, [700]), null);
});

test('the pick screen in the window: its toolbar, its field and its rows', () => {
  const html = fs.readFileSync(path.join(__dirname, '..', 'tools', 'scalpel-window', 'index.html'), 'utf8');
  assert.match(html, /function drawPick\(/);
  assert.match(html, /id="filter"/);
  assert.match(html, /data-tick=/);
  assert.match(html, /type: 'check'/);
  assert.match(html, /type: 'filter'/);
  assert.match(html, /By category/);
});
