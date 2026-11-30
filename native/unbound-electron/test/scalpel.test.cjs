'use strict';
// tools/scalpel.cjs: footprint's tables read (bytes or rounded units, one process or several), each category put in its
// group, a tree's processes dissected and summarized, the tables printed, side by side; lib/heap-stats.cjs, the V8 heap
// each isolate of unbound-electron writes when UNBOUND_ELECTRON_HEAP_STATS says where; and, on macOS, a live process
// dissected with its heap.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { spawn } = require('node:child_process');
const { Worker } = require('node:worker_threads');
const scalpel = require('../tools/scalpel.cjs');
const heapStats = require('../lib/heap-stats.cjs');

const fixture = (name) => fs.readFileSync(path.join(__dirname, 'fixtures', name), 'utf8');
const MB = 1048576;

test("a window's footprint in bytes: its categories, which make its footprint, none marked (nofootprint)", () => {
  const [p, ...more] = scalpel.parseFootprint(fixture('footprint-window.txt'));
  assert.equal(more.length, 0);
  assert.equal(p.name, 'froglight');
  assert.equal(p.pid, 36884);
  assert.equal(p.footprint, 338690048);
  assert.equal(p.categories.length, 20);
  assert.ok(!p.categories.some((c) => /nofootprint|TOTAL/.test(c.category)));
  assert.equal(p.categories.reduce((s, c) => s + c.dirty, 0), p.footprint);
  assert.deepEqual(p.categories[0], { category: 'App-Specific Tag 16', dirty: 116391936, clean: 0, reclaimable: 65536, regions: 812 });
  assert.equal(p.categories.find((c) => c.category === '__TEXT').clean, 41943040);
});

test('each category in its group, and every byte in one', () => {
  const [p] = scalpel.parseFootprint(fixture('footprint-window.txt'));
  const g = scalpel.groupBytes(p.categories);
  assert.deepEqual(g, {
    js: 116391936,
    dom: 0,
    native: 95420416 + 12582912 + 8388608 + 1572864 + 458752,
    graphics: 39321600 + 34603008 + 15728640 + 524288,
    code: 5242880 + 1048576 + 327680,
    files: 1048576,
    stacks: 2097152,
    tables: 3145728,
    other: 524288 + 262144,
  });
  assert.equal(Object.values(g).reduce((s, b) => s + b, 0), p.footprint);
  const of = scalpel.groupOf;
  assert.equal(of('App-Specific Tag 16'), 'js');
  assert.equal(of('App-Specific Tag 13'), 'dom');
  assert.equal(of('App-Specific Tag 14'), 'native', "PartitionAlloc, Chromium's malloc");
  assert.equal(of('App-Specific Tag 15'), 'native');
  assert.equal(of('MALLOC_NANO'), 'native');
  assert.equal(of('IOSurface'), 'graphics');
  assert.equal(of('Owned physical footprint (unmapped) (graphics)'), 'graphics');
  assert.equal(of('Owned physical footprint (unmapped)'), 'other');
  assert.equal(of('CG image'), 'graphics');
  assert.equal(of('__AUTH_CONST'), 'code');
  assert.equal(of('Stack Guard'), 'stacks');
  assert.equal(of('App-Specific Tag 12'), 'other');
});

test("several processes in rounded units: each one's own table, what they share left out", () => {
  const [renderer, gpu] = scalpel.parseFootprint(fixture('footprint-two.txt'));
  assert.equal(renderer.name, 'Code Helper (Renderer)');
  assert.equal(renderer.pid, 25154);
  assert.equal(renderer.footprint, 300 * MB);
  assert.equal(renderer.categories.length, 7);
  assert.ok(!renderer.categories.some((c) => c.category === 'IOSurface'), 'the Shared with section is not the renderer’s table');
  assert.equal(renderer.categories.find((c) => c.category === '__DATA').dirty, 1536 * 1024);
  const g = scalpel.groupBytes(renderer.categories);
  assert.equal(g.js, 120 * MB);
  assert.equal(g.dom, 40 * MB);
  assert.equal(g.native, (60 + 30 + 25) * MB);
  assert.equal(gpu.pid, 25150);
  assert.equal(gpu.footprint, 2.5 * 1024 * MB);
  assert.equal(scalpel.groupBytes(gpu.categories).graphics, 2.5 * 1024 * MB);
});

/** Two samples of a tree: a window and the main process, its heaps; a process footprint could not read left out. */
function samples() {
  const [window] = scalpel.parseFootprint(fixture('footprint-window.txt'));
  const main = { name: 'node', pid: 100, footprint: 40 * MB, categories: [{ category: 'App-Specific Tag 16', dirty: 30 * MB, clean: 0, reclaimable: 0, regions: 1 }, { category: 'Malloc Small', dirty: 10 * MB, clean: 0, reclaimable: 0, regions: 1 }] };
  const list = [
    { pid: 100, role: 'main', label: 'node' },
    { pid: 36884, role: 'window', label: 'froglight' },
    { pid: 555, role: 'utility', label: 'gone' },
  ];
  const heaps = [
    { pid: 100, thread: 0, what: 'main', heap: { physical: 28 * MB, used: 20 * MB }, spaces: [{ name: 'old_space', size: 22 * MB, used: 18 * MB, physical: 22 * MB }, { name: 'new_space', size: 2 * MB, used: 0.5 * MB, physical: 1 * MB }, { name: 'map_space', size: 0, used: 0, physical: 0 }] },
    { pid: 100, thread: 3, what: 'vs/workbench/api/node/extensionHostProcess', heap: { physical: 12 * MB, used: 9 * MB }, spaces: [{ name: 'code_space', size: 4 * MB, used: 3 * MB, physical: 4 * MB }] },
    { pid: 999, thread: 0, what: 'not in the tree', heap: { physical: 1, used: 1 }, spaces: [] },
  ];
  const byPid = new Map([[100, main], [36884, window]]);
  return [scalpel.dissect(list, byPid, heaps), scalpel.dissect(list, byPid, heaps)];
}

test("a tree dissected: each process's groups, and only its own isolates' heaps", () => {
  const [s] = samples();
  assert.deepEqual(s.processes.map((p) => p.role), ['main', 'window']);
  assert.equal(s.processes[1].groups.graphics, 90177536);
  assert.deepEqual(s.heaps.map((h) => `${h.pid}-${h.thread}`), ['100-0', '100-3']);
});

test('samples summarized: the whole tree and each role by group, the biggest categories', () => {
  const r = scalpel.summarize(samples(), 3);
  assert.equal(r.samples, 2);
  assert.equal(r.processes, 2);
  assert.equal(Math.round(r.footprint), Math.round((338690048 + 40 * MB) / MB));
  assert.equal(Math.round(r.groups.js), Math.round((116391936 + 30 * MB) / MB));
  assert.equal(r.roles.window.count, 1);
  assert.deepEqual(r.roles.window.biggest.map((c) => [c.category, c.group]), [
    ['App-Specific Tag 16', 'js'],
    ['Malloc Small', 'native'],
    ['IOSurface', 'graphics'],
  ]);
  assert.equal(r.roles.window.biggest[2].mb, 37.5);
  assert.equal(r.heaps.length, 2);
});

test('the tables: a row per role, the whole tree, side by side with the difference, the heaps space by space', () => {
  const unbound = { ...scalpel.summarize(samples()), lastProcesses: [{ pid: 100, role: 'main' }, { pid: 36884, role: 'window' }] };
  const [renderer] = scalpel.parseFootprint(fixture('footprint-two.txt'));
  const electron = scalpel.summarize([scalpel.dissect([{ pid: 25154, role: 'renderer', label: 'r' }], new Map([[25154, renderer]]))]);
  const text = scalpel.render({ cases: { vscode: electron, unbound } });
  assert.match(text, /^vscode: 1 process, 300 MB footprint \(MB\)$/m);
  assert.match(text, /^unbound: 2 processes, 363 MB footprint \(MB, medians of 2 samples\)$/m);
  assert.match(text, /^\s+window\s+1\s+323 │/m);
  assert.match(text, /^\s+all\s+2\s+363 │/m);
  // (DOM only where a case has it: the renderer's table has the column, the window's has not.)
  assert.match(text.split('\n\n')[0], /DOM/);
  assert.doesNotMatch(text.split('\n\n').find((p) => p.startsWith('unbound:')), /DOM/);
  assert.match(text, /^\s+window\s+V8 heap \[tag 16\] 111 · Malloc Small 91 · IOSurface 38 · GPU memory, unmapped 33$/m);
  assert.match(text, /^\s+main\s+main\s+28\.0 \(20\.0\): old 22\.0 \(18\.0\) · new 1\.0 \(0\.5\)$/m);
  assert.match(text, /^\s+main thread 3\s+extensionHostProcess\s+12\.0 \(9\.0\): code 4\.0 \(3\.0\)$/m);
  assert.match(text, /side by side \(MB\):\n\s+vscode\s+unbound\s+unbound − vscode\n/);
  assert.match(text, /^\s+DOM\s+40\s+·\s+−40 \(−100%\)$/m);
  assert.match(text, /^\s+graphics\s+·\s+86\s+\+86$/m);
  assert.match(text, /^\s+total\s+300\s+363\s+\+63 \(\+21%\)$/m);
});

test('options: --pid, or cases each with its command', () => {
  assert.deepEqual(scalpel.parse(['--pid', '42']).pid, [42]);
  const o = scalpel.parse(['--samples', '1', '--top', '6', '--case', 'real', 'Code', '--a', '--case', 'unbound', 'sh', 'run.sh']);
  assert.equal(o.samples, 1);
  assert.equal(o.top, 6);
  assert.deepEqual(o.cases.map((c) => c.command), [['Code', '--a'], ['sh', 'run.sh']]);
  assert.throws(() => scalpel.parse([]), /nothing to measure/);
  assert.throws(() => scalpel.parse(['--pid', 'x']), /--pid needs a process id/);
  assert.throws(() => scalpel.parse(['--case', 'a']), /case a has no command/);
  assert.throws(() => scalpel.parse(['--deep', '1', '--pid', '2']), /unknown option --deep/);
});

const tmp = () => fs.mkdtempSync(path.join(os.tmpdir(), 'scalpel-test-'));

test("heap stats: nothing without the variable; with it, this isolate's heap by space, and a thread's apart", async () => {
  assert.equal(heapStats.start('x', {}), null);
  const folder = tmp();
  try {
    const timer = heapStats.start('probe', { UNBOUND_ELECTRON_HEAP_STATS: folder });
    clearInterval(timer);
    const mine = JSON.parse(fs.readFileSync(path.join(folder, `${process.pid}-0.json`), 'utf8'));
    assert.equal(mine.what, 'probe');
    assert.equal(mine.pid, process.pid);
    assert.ok(mine.spaces.some((s) => s.name === 'old_space' && s.physical > 0), JSON.stringify(mine.spaces));
    assert.ok(mine.heap.physical > 0 && mine.heap.used > 0 && mine.heap.limit > mine.heap.used);
    const code = `const t = require(${JSON.stringify(require.resolve('../lib/heap-stats.cjs'))}).start('worker'); clearInterval(t);`;
    await new Promise((resolve, reject) => new Worker(code, { eval: true, env: { UNBOUND_ELECTRON_HEAP_STATS: folder } }).on('exit', resolve).on('error', reject));
    const heaps = scalpel.readHeaps(folder);
    assert.deepEqual(heaps.map((h) => h.what), ['probe', 'worker']);
    assert.ok(heaps[1].thread > 0);
    assert.deepEqual(scalpel.readHeaps(path.join(folder, 'none')), []);
  } finally {
    fs.rmSync(folder, { recursive: true, force: true });
  }
});

test('a live process dissected: its groups make its footprint, its heap read beside it', { skip: process.platform !== 'darwin' && 'footprint is macOS’s' }, async () => {
  const folder = tmp();
  const script = `require(${JSON.stringify(require.resolve('../lib/heap-stats.cjs'))}).start('live'); globalThis.keep = new Array(200000).fill('x'); setInterval(() => {}, 1000);`;
  const child = spawn(process.execPath, ['-e', script], { env: { ...process.env, UNBOUND_ELECTRON_HEAP_STATS: folder }, stdio: 'ignore' });
  try {
    for (let i = 0; i < 50 && !fs.existsSync(path.join(folder, `${child.pid}-0.json`)); i++) await new Promise((r) => setTimeout(r, 100));
    const s = scalpel.collect(child.pid, folder);
    assert.equal(s.processes.length, 1);
    const [p] = s.processes;
    assert.equal(p.role, 'main');
    assert.ok(p.footprint > 1 * MB, `${p.footprint}`);
    assert.equal(Object.values(p.groups).reduce((t, b) => t + b, 0), p.categories.reduce((t, c) => t + c.dirty, 0));
    assert.ok(p.groups.js > 0, 'V8 pages, tag 255');
    assert.deepEqual(s.heaps.map((h) => h.what), ['live']);
  } finally {
    child.kill('SIGKILL');
    fs.rmSync(folder, { recursive: true, force: true });
  }
});
