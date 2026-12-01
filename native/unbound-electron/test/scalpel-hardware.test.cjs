'use strict';
// scalpel beyond memory (tools/scalpel-hardware.cjs, and the measures in tools/scalpel-ui.cjs): rusage and task info as
// osascript gives them, ioreg's GPU clients, nettop's sockets, sysctl's machine, the rates between two reads, the
// values said; then the interface sized by each measure, the process's hardware, two trees compared on every measure,
// the list's CPU and the saved JSON. All on synthetic text, then once live on this process (macOS).

const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const scalpel = require('../tools/scalpel.cjs');
const hw = require('../tools/scalpel-hardware.cjs');
const ui = require('../tools/scalpel-ui.cjs');

const MB = 1048576;
const fixture = (name) => fs.readFileSync(path.join(__dirname, 'fixtures', name), 'utf8');

/** rusage_info_v6 (flavor 6) or v4 as proc_pid_rusage fills it: a 16-byte UUID, then u64 fields; base64. */
function rusage(fields, flavor = 6) {
  const b = Buffer.alloc(16 + (flavor >= 6 ? 45 : 35) * 8);
  for (const [i, v] of Object.entries(fields)) if (16 + Number(i) * 8 < b.length) b.writeBigUInt64LE(BigInt(v), 16 + Number(i) * 8);
  return b.toString('base64');
}
/** proc_taskinfo: 96 bytes, its threads at 84 and the running ones at 88; base64. */
function taskinfo(threads, running) {
  const b = Buffer.alloc(96);
  b.writeInt32LE(threads, 84);
  b.writeInt32LE(running, 88);
  return b.toString('base64');
}
function timebase(numer, denom) {
  const b = Buffer.alloc(8);
  b.writeUInt32LE(numer, 0);
  b.writeUInt32LE(denom, 4);
  return `timebase ${b.toString('base64')}`;
}

test('rusage and task info as osascript prints them: times in the timebase, the footprint, energy and the performance cores (v6), threads', () => {
  const text = [
    timebase(125, 3),
    `100 6 ${rusage({ 0: 3000, 1: 600, 2: 10, 3: 5, 4: 7, 7: 383 * MB, 16: 4096, 17: 8192, 29: 900, 30: 300, 36: 2400, 37: 0, 40: 5e9, 41: 4e9, 44: 2 * MB })} ${taskinfo(12, 3)}`,
    `200 4 ${rusage({ 0: 300, 1: 0, 7: 9 * MB, 16: 1, 17: 2, 29: 10, 30: 20 }, 4)} -`,
    '300 0 - -',
    'not a line',
  ].join('\n');
  const { timebase: tb, byPid } = hw.parseCounters(text);
  assert.deepEqual(tb, { numer: 125, denom: 3 });
  const a = byPid.get(100);
  assert.equal(a.cpuNs, (3600 * 125) / 3, 'user and system ticks, in nanoseconds');
  assert.equal(a.cpuPNs, (2400 * 125) / 3);
  assert.deepEqual([a.wakeups, a.pageins, a.diskRead, a.diskWritten, a.instructions, a.cycles], [15, 7, 4096, 8192, 900, 300]);
  assert.deepEqual([a.energyNj, a.energyPNj, a.neural, a.threads, a.running], [5e9, 4e9, 2 * MB, 12, 3]);
  assert.equal(a.footprint, 383 * MB, "the physical footprint: top's MEM");
  const b = byPid.get(200);
  assert.equal(b.cpuNs, 12500);
  assert.equal(b.cpuPNs, null, 'v4 has no performance cores');
  assert.equal(b.footprint, 9 * MB, 'v4 has the footprint');
  assert.equal(b.energyNj, null, 'nor energy');
  assert.equal(b.threads, null, 'no task info: no threads');
  const c = byPid.get(300);
  assert.equal(c.cpuNs, null, "another user's process: nothing read");
  assert.equal(c.footprint, null);
  assert.equal(byPid.size, 3);
  // (No timebase: ticks are nanoseconds.)
  assert.equal(hw.parseCounters(`5 6 ${rusage({ 0: 10 })} -`).byPid.get(5).cpuNs, 10);
});

const IOREG = `+-o AGXAcceleratorG13X  <class AGXAcceleratorG13X, id 0x1000>
    {
      "model" = "Apple M1 Pro"
      "gpu-core-count" = 14
      "PerformanceStatistics" = {"In use system memory"=1353711616,"Device Utilization %"=37,"Renderer Utilization %"=30}
    }
    +-o AGXDeviceUserClient  <class AGXDeviceUserClient, id 0x2000>
        {
          "IOUserClientCreator" = "pid 500, WindowServer"
          "AppUsage" = ({"API"="Metal","accumulatedGPUTime"=4000000000,"lastSubmittedTime"=1})
        }
    +-o AGXDeviceUserClient  <class AGXDeviceUserClient, id 0x2001>
        {
          "IOUserClientCreator" = "pid 600, froglight"
          "AppUsage" = ({"API"="Metal","accumulatedGPUTime"=1500000000},{"API"="Metal","accumulatedGPUTime"=500000000})
        }
    +-o AGXDeviceUserClient  <class AGXDeviceUserClient, id 0x2002>
        {
          "IOUserClientCreator" = "pid 600, froglight"
        }
`;

test("ioreg's accelerator: each pid's GPU time over its clients, the GPU's model, cores, how busy, its memory in use", () => {
  const g = hw.parseGpu(IOREG);
  assert.equal(g.byPid.get(500), 4e9);
  assert.equal(g.byPid.get(600), 2e9, 'two usages of one client, and a client without any');
  assert.deepEqual([g.model, g.cores, g.busy, g.inUse], ['Apple M1 Pro', 14, 0.37, 1353711616]);
  assert.deepEqual(hw.parseGpu(''), { byPid: new Map(), model: null, cores: null, busy: null, inUse: null });
});

test("nettop's CSV: by pid, the bytes in and out; names with dots; its header left out", () => {
  const net = hw.parseNettop([',bytes_in,bytes_out,', 'Google Chrome H.123,1000,2000,', 'com.apple.WebKit.Networking.456,10,20,', 'garbage'].join('\n'));
  assert.deepEqual([...net.entries()], [[123, { in: 1000, out: 2000 }], [456, { in: 10, out: 20 }]]);
});

test("sysctl's machine, said: the CPU, its cores of each kind, the GPU busy now, the memory", () => {
  const m = hw.parseMachine('machdep.cpu.brand_string: Apple M1 Pro\nhw.logicalcpu: 8\nhw.perflevel0.logicalcpu: 6\nhw.perflevel1.logicalcpu: 2\nhw.memsize: 17179869184\n', { model: 'Apple M1 Pro', cores: 14 });
  assert.deepEqual(m, { cpu: 'Apple M1 Pro', cores: 8, performance: 6, efficiency: 2, memory: 17179869184, gpu: 'Apple M1 Pro', gpuCores: 14 });
  assert.equal(hw.machineText(m, 0.53), 'Apple M1 Pro · 8 cores (6 performance, 2 efficiency) · 14-core GPU, 53% busy now (every app) · 16 GB of memory');
  assert.equal(hw.machineText(hw.parseMachine('hw.logicalcpu: 4\n')), '4 cores');
  assert.equal(hw.machineText(null), '');
});

/** One read as hardware.read returns it. */
const reading = (at, counters, gpu = new Map(), net = new Map()) => ({ at, counters: { timebase: { numer: 1, denom: 1 }, byPid: new Map(counters) }, gpu: { byPid: gpu, model: null, cores: null, busy: 0.4, inUse: 900 * MB }, net });
const counters = (o) => ({ cpuNs: null, cpuPNs: null, wakeups: null, pageins: null, diskRead: null, diskWritten: null, instructions: null, cycles: null, energyNj: null, energyPNj: null, neural: null, threads: null, running: null, ...o });

test('the rates between two reads: cores busy, IPC, watts, bytes per second, GPU and network even without rusage; never below nothing', () => {
  const before = reading(1000, [[1, counters({ cpuNs: 1e9, cpuPNs: 0.5e9, wakeups: 100, instructions: 1000, cycles: 1000, energyNj: 1e9, energyPNj: 0.5e9, diskRead: 0, diskWritten: 4096, threads: 9 })], [2, counters({})]], new Map([[1, 1e9]]), new Map([[1, { in: 100, out: 0 }]]));
  const after = reading(3000, [[1, counters({ cpuNs: 3e9, cpuPNs: 2e9, wakeups: 300, instructions: 7000, cycles: 3000, energyNj: 5e9, energyPNj: 3e9, diskRead: 2 * MB, diskWritten: 0, threads: 10, running: 2, neural: 3 * MB })], [2, counters({})], [3, counters({ cpuNs: 5e9 })]], new Map([[1, 2e9], [2, 4e8]]), new Map([[1, { in: 2100, out: 400 }], [2, { in: 50, out: 0 }]]));
  const r = hw.rates(before, after);
  assert.equal(r.seconds, 2);
  const a = r.byPid.get(1);
  assert.equal(a.cpu, 1, 'two seconds of CPU in two: one core');
  assert.equal(a.cpuP, 0.75);
  assert.equal(a.wakeups, 100);
  assert.equal(a.ipc, 3, '6000 instructions in 2000 cycles');
  assert.equal(a.energy, 2, '4 J in 2 s');
  assert.equal(a.energyP, 1.25);
  assert.equal(a.diskRead, MB);
  assert.equal(a.diskWrite, 0, 'a counter that went back counts as nothing');
  assert.equal(a.gpu, 0.5, 'a second of GPU time in two');
  assert.deepEqual([a.netIn, a.netOut], [1000, 200]);
  assert.deepEqual([a.threads, a.running, a.neural], [10, 2, 3 * MB]);
  assert.deepEqual(a.totals, { cpu: 3, gpu: 2, energy: 5, diskRead: 2 * MB, diskWrite: 0, netIn: 2100, netOut: 400 });
  const b = r.byPid.get(2);
  assert.equal(b.cpu, null, "another user's: no CPU");
  assert.equal(b.gpu, 0.2, 'but its GPU: a client opened since');
  assert.equal(b.netIn, 25);
  const c = r.byPid.get(3);
  assert.equal(c.cpu, null, 'a process not read before has no rate');
  assert.equal(c.gpu, 0);
  assert.deepEqual([r.gpuBusy, r.gpuInUse], [0.4, 900 * MB]);
});

test('values said in their units; differences with their sign, nothing worth saying as ·', () => {
  assert.equal(hw.format('memory', 84.4 * MB), '84.4');
  assert.equal(hw.format('cpu', 0.263), '26.3%');
  assert.equal(hw.format('gpu', 0), '0.0%');
  assert.equal(hw.format('energy', 1.6), '1.60 W');
  assert.equal(hw.format('energy', 0.494), '494 mW');
  assert.equal(hw.format('disk', 3.7 * 1024), '3.7 KB/s');
  assert.equal(hw.format('network', 0), '0 B/s');
  assert.equal(hw.format('threads', 7), '7');
  assert.equal(hw.format('cpu', null), '–');
  assert.equal(hw.perSecond(2 * MB), '2.0 MB/s');
  assert.equal(hw.bytesText(1.26 * 1024 * MB), '1.26 GB');
  assert.equal(hw.bytesText(0), '0 KB');
  assert.equal(hw.formatDelta('cpu', 0.0001), '·');
  assert.match(hw.formatDelta('cpu', 0.05), /^\+5\.0%$/);
  assert.match(hw.formatDelta('memory', -2 * MB), /^−2\.0$/);
  assert.equal(hw.formatDelta('energy', null), '·');
  // (Every measure says what it is.)
  for (const m of hw.MEASURES) assert.ok(m.about && m.about.length > 40, `${m.key} says what it is`);
});

test("GPU memory: footprint's GPU categories of a process, the unmapped, the mapped and the IOSurfaces", () => {
  const [window] = scalpel.parseFootprint(fixture('footprint-window.txt'));
  const { bytes, parts } = hw.gpuMemoryOf(window);
  assert.deepEqual(parts.map((c) => c.category).sort(), ['IOAccelerator (graphics)', 'IOSurface', 'Owned physical footprint (unmapped) (graphics)'].sort());
  assert.equal(bytes, parts.reduce((s, c) => s + c.dirty, 0));
  assert.ok(bytes > 50 * MB, `${bytes / MB} MB`);
  assert.deepEqual(hw.gpuMemoryOf({ categories: [] }), { bytes: 0, parts: [] });
});

// ---- the interface, sized by each measure

/** A FrogLight window (the fixture) and its main process, each with what it took of the machine. */
function sampleOf({ cpu = [0.25, 0.6], hardware = true } = {}) {
  const [window] = scalpel.parseFootprint(fixture('footprint-window.txt'));
  const main = { name: 'node', pid: 100, footprint: 40 * MB, categories: [{ category: 'App-Specific Tag 16', dirty: 30 * MB, clean: 0, reclaimable: 0, regions: 4 }, { category: 'Malloc Small', dirty: 10 * MB, clean: 0, reclaimable: 0, regions: 2 }] };
  const s = scalpel.dissect([{ pid: 100, role: 'main', label: 'node' }, { pid: 36884, role: 'window', label: 'froglight' }], new Map([[100, main], [36884, window]]), []);
  if (!hardware) return s;
  const h = (c, gpu, e) => ({ cpu: c, cpuP: c * 0.75, threads: 12, running: 2, wakeups: 140, ipc: 1.8, gpu, energy: e, energyP: e * 0.75, diskRead: 2048, diskWrite: 4 * MB, netIn: 900, netOut: 300, neural: 0, totals: { cpu: 12.5, gpu: 3.2, energy: 40, diskRead: 9 * MB, diskWrite: 30 * MB, netIn: MB, netOut: 2 * MB } });
  s.processes[0].hardware = h(cpu[0], 0, 0.4);
  s.processes[1].hardware = h(cpu[1], 0.12, 1.6);
  s.hardware = { seconds: 1.02, gpuBusy: 0.3, gpuInUse: 900 * MB, machine: { cpu: 'Apple M1 Pro', cores: 8, performance: 6, efficiency: 2, memory: 16 * 1024 * MB, gpu: 'Apple M1 Pro', gpuCores: 14 } };
  return s;
}
const TREES = [
  { pid: 100, kind: 'unbound-electron', name: 'unbound-electron 100', label: 'examples/hello', processes: 2, rss: 300 * MB, pids: [100, 36884] },
  { pid: 400, kind: 'electron', vscode: true, name: 'VS Code 400', label: 'data', processes: 2, rss: 900 * MB, pids: [400, 401] },
];
const AT = new Date(2026, 10, 30, 14, 5, 9).getTime();
function run(state, ...inputs) {
  const asked = [];
  for (const input of inputs) {
    state = ui.update(state, input);
    asked.push(...state.effects);
    state = { ...state, effects: [] };
  }
  return { state, asked };
}
const opened = (sample = sampleOf()) => run(ui.initial({ trees: TREES, now: AT }), 'enter', { type: 'sample', slot: 'a', pid: 100, sample, at: AT }).state;

test('the tree sized by each measure in turn (v forward, V back, or a tab), its total and every line in its unit', () => {
  let state = opened();
  assert.equal(ui.view(state).tree.measure, 'memory');
  const order = [];
  for (let i = 0; i < hw.MEASURES.length; i++) ({ state } = run(state, 'v')), order.push(ui.view(state).tree.measure);
  assert.deepEqual(order, ['cpu', 'gpu', 'vram', 'energy', 'disk', 'network', 'threads', 'memory'], 'v goes round');
  ({ state } = run(state, 'V'));
  assert.equal(ui.view(state).tree.measure, 'threads', 'V goes back');
  ({ state } = run(state, { type: 'measure', key: 'cpu' }));
  const t = ui.view(state).tree;
  assert.equal(t.measure, 'cpu');
  assert.equal(t.unit, '% CPU');
  assert.equal(t.totalText, '85.0%');
  assert.match(t.about, /100% is one core/);
  assert.equal(t.measured, true);
  // (Memory without the GPU's, its whole beside it: 363.0 MB of footprint, 85.5 MB of it the GPU's.)
  assert.deepEqual(t.measures.map((m) => m.text), ['277.5 MB', '85.0%', '12.0%', '85.5 MB', '2.00 W', '8.0 MB/s', '2.3 KB/s', '24']);
  assert.deepEqual(t.measures.map((m) => m.whole), ['363.0', null, null, null, null, null, null, null]);
  assert.equal(t.ram.toFixed(1), '277.5');
  assert.equal(t.whole.toFixed(1), '363.0');
  assert.equal(t.measures.find((m) => m.selected).key, 'cpu');
  assert.match(t.machine, /^Apple M1 Pro · 8 cores/);
  // (By role: the roles, biggest first, each its share; a process's parts are its cores.)
  assert.deepEqual(t.rows.map((r) => [r.label, r.text]), [['unbound-electron 100', '85.0%'], ['window', '60.0%'], ['main', '25.0%']]);
  assert.equal(t.rows[1].share.toFixed(3), (0.6 / 0.85).toFixed(3));
  ({ state } = run(state, 'e'));
  const parts = ui.view(state).tree.rows.filter((r) => r.kind === 'part').map((r) => r.label);
  assert.deepEqual([...new Set(parts)], ['performance cores', 'efficiency cores']);
  // (By part: the cores first, the processes under them.)
  ({ state } = run(state, 'g'));
  const byPart = ui.view(state).tree;
  assert.deepEqual(byPart.rows.filter((r) => r.depth === 1).map((r) => [r.label, r.text]), [['performance cores', '63.7%'], ['efficiency cores', '21.3%']], '(0.6375 to a tenth, as floats round it)');
  // (A tab with nothing read: none of the processes yours, or not macOS.)
  ({ state } = run(opened(sampleOf({ hardware: false })), { type: 'measure', key: 'energy' }));
  const none = ui.view(state).tree;
  assert.equal(none.measured, false);
  assert.equal(none.measures.find((m) => m.key === 'energy').text, '–');
  assert.equal(none.measures.find((m) => m.key === 'vram').text, '85.5 MB', "GPU memory is footprint's, always there");
  // (Unknown keys are left alone.)
  assert.equal(ui.view(run(state, { type: 'measure', key: 'colour' }).state).tree.measure, 'energy');
});

test('GPU memory by part: its categories, the processes holding none left out; a mark: each line its difference', () => {
  let { state } = run(opened(), { type: 'measure', key: 'vram' }, 'g');
  const t = ui.view(state).tree;
  assert.deepEqual(t.rows.filter((r) => r.depth === 1).map((r) => r.label), ['IOSurface', 'GPU memory, unmapped', 'GPU memory, mapped']);
  assert.ok(!t.rows.some((r) => r.label === 'not split'), 'main holds none: no empty bucket');
  ({ state } = run(state, { type: 'measure', key: 'cpu' }, 'g', 'm', { type: 'sample', slot: 'a', pid: 100, sample: sampleOf({ cpu: [0.35, 0.6] }), at: AT + 5000 }));
  const marked = ui.view(state).tree;
  assert.equal(marked.rows[0].deltaText, '+10.0%');
  assert.equal(marked.rows.find((r) => r.label === 'window').deltaText, '·');
});

test("a process's hardware: each line and what it is; the columns of its categories in words", () => {
  const { state } = run(opened(), { type: 'process', pid: 36884 });
  const p = ui.view(state).process;
  assert.deepEqual(p.hardware.map((h) => h.key), ['cpu', 'threads', 'gpu', 'vram', 'energy', 'disk', 'network']);
  const line = (key) => p.hardware.find((h) => h.key === key);
  assert.equal(line('cpu').text, '60.0% · performance cores 45.0%, efficiency cores 15.0% · 12.5 s so far');
  assert.match(line('threads').text, /^12, 2 running · 140 wakeups\/s · IPC 1\.80/);
  assert.match(line('energy').text, /^1\.60 W, its CPU's/);
  for (const h of p.hardware) assert.ok(h.about.length > 30, `${h.key} says what it is`);
  assert.deepEqual(p.columns.map((c) => c.key), ['dirty', 'clean', 'reclaimable', 'regions']);
  assert.match(p.columns[0].about, /footprint/);
  assert.match(p.columns[3].about, /a count, not a size/);
  // (Each line's value, said big in the window, and its details beside it.)
  assert.deepEqual([line('cpu').value, line('cpu').details], ['60.0%', ['performance cores 45.0%, efficiency cores 15.0%', '12.5 s so far']]);
  assert.deepEqual([line('threads').value, line('threads').details[0]], ['12', '2 running']);
  assert.deepEqual([line('disk').value, line('network').value, line('energy').value], ['4.0 MB/s', '1.2 KB/s', '1.60 W']);
  assert.equal(p.explain, false, 'the numbers first');
  const at = (st) => {
    const text = ui.renderText(ui.view(st), { cols: 110, rows: 80 });
    return Array.isArray(text) ? text : text.split('\n');
  };
  let lines = at(state);
  assert.ok(lines.some((l) => /^ {4}CPU {12}60\.0%/.test(l)), 'the terminal shows the line');
  assert.ok(!lines.some((l) => /pages it wrote|How busy it kept/.test(l)), 'not what each is, unasked');
  assert.ok(lines.some((l) => /\? says what each line and column means/.test(l)));
  assert.ok(ui.view(state).keys.some(([k, what]) => k === '?' && what === 'what each one means'));
  // (? : what each is, under each line; ? again hides them.)
  const explained = run(state, '?').state;
  assert.equal(ui.view(explained).process.explain, true);
  lines = at(explained);
  assert.ok(lines.some((l) => /^ {4}dirty +pages it wrote/.test(l)), 'and what dirty is');
  assert.ok(lines.some((l) => /^ {19}How busy it kept the CPU/.test(l)), 'and the CPU line');
  assert.ok(lines.some((l) => /dirty MB/.test(l)), 'the columns in their unit');
  assert.equal(ui.view(run(explained, '?').state).process.explain, false);
  assert.equal(run(opened(), '?').state.explain, false, 'only a process has them');
  // (Another user's process: said why there is nothing.)
  const other = sampleOf();
  other.processes[1].hardware = { ...other.processes[1].hardware, cpu: null, cpuP: null, threads: null, energy: null, diskRead: null };
  const q = ui.view(run(opened(other), { type: 'process', pid: 36884 }).state).process;
  assert.equal(q.hardware[0].key, 'note');
  assert.match(q.hardware[0].text, /only for your own processes/);
});

test('two trees compared on every measure: both values, the ratio, – where one is not measured; in the terminal too', () => {
  const b = sampleOf({ cpu: [0.25, 1.45] });
  const { state } = run(opened(), 'c', { type: 'trees', trees: TREES }, 'enter', { type: 'sample', slot: 'b', pid: 400, sample: b, at: AT });
  const c = ui.view(state).compare;
  const cpu = c.hardware.find((h) => h.key === 'cpu');
  assert.deepEqual([cpu.aText, cpu.bText, cpu.ratio.toFixed(2)], ['85.0%', '170.0%', '2.00']);
  assert.equal(c.hardware.find((h) => h.key === 'vram').aText, '85.5 MB');
  assert.ok(c.hardware.every((h) => h.about), 'each measure says what it is');
  assert.ok(c.lines.some((l) => /^beyond memory/.test(l)));
  assert.ok(c.lines.some((l) => /^ {2}CPU +85\.0% +170\.0% +2\.00×$/.test(l)), c.lines.join('\n'));
  const unmeasured = ui.view(run(opened(), 'c', { type: 'trees', trees: TREES }, 'enter', { type: 'sample', slot: 'b', pid: 400, sample: sampleOf({ hardware: false }), at: AT }).state).compare;
  const energy = unmeasured.hardware.find((h) => h.key === 'energy');
  assert.deepEqual([energy.bText, energy.ratio], ['–', null]);
});

test("the list's CPU: ps's %CPU summed over each tree's processes; a column only once there is one", () => {
  const withCpu = ui.withCpu(TREES, '  100  12,5\n36884 40.0\n  400   3.0\n  999 99.0\nnonsense\n');
  assert.deepEqual(withCpu.map((t) => t.cpu), [52.5, 3]);
  assert.equal(ui.withCpu(TREES, ''), TREES, 'nothing read: the trees as they were');
  let state = ui.initial({ trees: withCpu, now: AT });
  let v = ui.view(state).trees;
  assert.equal(v.cpu, true);
  assert.deepEqual(v.items.map((i) => i.cpu), [52.5, 3]);
  let text = ui.renderText(ui.view(state), { cols: 120, rows: 20 });
  text = Array.isArray(text) ? text.join('\n') : text;
  assert.match(text, / MB  CPU %/);
  assert.match(text, /300\.0 RSS   52\.5/, 'RSS, said so, until the memory is read');
  assert.match(text, /52\.5/);
  state = ui.initial({ trees: TREES, now: AT });
  v = ui.view(state).trees;
  assert.equal(v.cpu, false);
  text = ui.renderText(ui.view(state), { cols: 120, rows: 20 });
  assert.doesNotMatch(Array.isArray(text) ? text.join('\n') : text, /CPU %/);
});

test('the terminal: the measures as tabs, the selected one in brackets, what it is under them, the machine', () => {
  const { state } = run(opened(), 'v');
  let text = ui.renderText(ui.view(state), { cols: 110, rows: 40 });
  text = Array.isArray(text) ? text : text.split('\n');
  assert.ok(text.some((l) => /Memory 277\.5 MB \(363\.0\) {3}\[CPU\] 85\.0%/.test(l)), text.join('\n'));
  assert.ok(text.some((l) => /^ {2}How busy each process kept the CPU/.test(l)));
  assert.ok(text.some((l) => /^ {2}Apple M1 Pro · 8 cores/.test(l)));
  assert.ok(text.some((l) => /% CPU +share/.test(l)));
  assert.ok(text.every((l) => l.length <= 110), 'cut to the width');
  assert.ok(!text.some((l) => /t hide tables/.test(l)), 'tables are memory only');
});

test("saved: what each process took of the machine, beside --json's shape, with the units", () => {
  const { asked } = run(opened(), 's');
  const result = asked[0].result;
  const h = result.cases['unbound-electron 100'].hardware;
  assert.equal(h.seconds, 1.02);
  assert.equal(h.totals.cpu, 0.85);
  assert.equal(h.totals.vram, hw.gpuMemoryOf(sampleOf().processes[1]).bytes);
  assert.deepEqual(h.processes.map((p) => [p.pid, p.cpu]), [[100, 0.25], [36884, 0.6]]);
  assert.match(result.hardwareUnits.cpu, /cores busy/);
  assert.equal(ui.hardwareSummary(sampleOf({ hardware: false })), null);
});

test('live: this process read twice a second apart, its CPU busy and its threads', { skip: process.platform !== 'darwin' && 'macOS only' }, async () => {
  const before = await hw.read([process.pid]);
  const until = Date.now() + 400;
  while (Date.now() < until);
  const sample = { processes: [{ pid: process.pid, categories: [] }], heaps: [] };
  await hw.attach(sample, before, { least: 500 });
  const h = sample.processes[0].hardware;
  assert.ok(h, 'read');
  assert.ok(h.cpu > 0.2, `busy 400 ms of about 500: ${h.cpu}`);
  assert.ok(h.threads >= 1, `${h.threads} threads`);
  assert.ok(h.totals.cpu > 0);
  assert.ok(sample.hardware.machine.cores >= 1, 'the machine read');
});

// ---- how each measure went: the last samples as small graphs

/** The tree sampled `n` times, two seconds apart, the window's footprint growing and its CPU going round. */
function sampledTimes(n, state = opened()) {
  for (let i = 1; i < n; i++) {
    const sample = sampleOf({ cpu: [0.25, 0.6 + 0.2 * (i % 3)] });
    sample.processes[1].footprint += i * 2 * MB;
    ({ state } = run(state, { type: 'sample', slot: 'a', pid: 100, sample, at: AT + i * 2000 }));
  }
  return state;
}

test('a small graph: amounts held drawn from their lowest, rates from nothing; noise under a span stays flat; fewer than two values, none', () => {
  const held = ui.sparkOf('memory', [100 * MB, 110 * MB, null, 105 * MB]);
  assert.deepEqual(held.heights, [0, 1, null, 0.5]);
  assert.deepEqual([held.low, held.high, held.last], ['100.0 MB', '110.0 MB', '105.0 MB']);
  const rate = ui.sparkOf('cpu', [0.5, 1, 0.25]);
  assert.deepEqual(rate.heights, [0.5, 1, 0.25]);
  assert.equal(rate.low, '0.0%');
  // (A footprint moving by 0.1 MB is not a climb: drawn over a whole MB.)
  assert.ok(ui.sparkOf('memory', [100 * MB, 100.1 * MB]).heights[1] < 0.11);
  assert.equal(ui.sparkOf('cpu', [0.5]), null);
  assert.equal(ui.sparkOf('cpu', [null, 0.5, null]), null);
  assert.equal(ui.sparkText(rate, 5), '  ▅█▃');
  assert.equal(ui.sparkText(null, 3), '   ');
});

test("the tree's history: one point a sample, the last ones kept, none for a sample of nothing, a fresh one for another tree", () => {
  let state = sampledTimes(3);
  assert.equal(state.a.history.length, 3);
  ({ state } = run(state, { type: 'sample', slot: 'a', pid: 100, sample: { processes: [], heaps: [] }, at: AT + 9000 }));
  assert.equal(state.a.history.length, 3, 'a sample of nothing is no point');
  state = sampledTimes(ui.HISTORY + 5);
  assert.equal(state.a.history.length, ui.HISTORY);
  assert.equal(state.a.history[0].at, AT + 5 * 2000, 'the oldest dropped first');
  ({ state } = run(state, 'q', 'down', 'enter'));
  assert.equal(state.a.pid, 400);
  assert.deepEqual(state.a.history, [], 'another tree starts its own');
});

test('the tree view: a graph on each measure, on the tree, its roles and processes (not on their parts); the total over time', () => {
  let state = opened();
  let t = ui.view(state).tree;
  assert.equal(t.trend.spark, null);
  assert.match(t.trend.hint, /second sample/);
  assert.ok(t.rows.every((r) => r.spark === null), 'one sample: no graph yet');
  state = sampledTimes(4);
  t = ui.view(state).tree;
  assert.equal(t.trend.points, 4);
  assert.equal(t.trend.span, 'the last 6 s');
  assert.equal(t.trend.spark.heights.length, 4);
  assert.deepEqual(t.trend.spark.heights, [0, 1 / 3, 2 / 3, 1], 'memory grew 2 MB a sample');
  assert.equal(t.measures.find((m) => m.key === 'cpu').spark.heights.length, 4);
  ({ state } = run(state, 'e'));
  t = ui.view(state).tree;
  const graphed = t.rows.filter((r) => r.spark).map((r) => r.kind);
  assert.deepEqual([...new Set(graphed)], ['tree', 'role', 'process']);
  assert.ok(t.rows.filter((r) => r.kind === 'group' || r.kind === 'category').every((r) => r.spark === null));
  // (By group: memory's groups have one, their categories not.)
  ({ state } = run(state, 'g'));
  t = ui.view(state).tree;
  assert.ok(t.rows.filter((r) => r.kind === 'group').every((r) => r.spark));
  // (CPU: the window's role went round, the main process's stayed.)
  ({ state } = run(state, 'g', { type: 'measure', key: 'cpu' }));
  t = ui.view(state).tree;
  const window = t.rows.find((r) => r.label === 'window');
  assert.deepEqual(window.spark.heights.map((h) => h.toFixed(2)), ['0.60', '0.80', '1.00', '0.60']);
  assert.deepEqual(t.rows.find((r) => r.label === 'main').spark.heights.map((h) => h.toFixed(2)), ['1.00', '1.00', '1.00', '1.00'], 'from nothing to its own top: steady');
});

test("the process view: its footprint over time, each hardware line's graph and gauge; a tree of one process has no share of itself", () => {
  const state = sampledTimes(3);
  const p = ui.view(run(state, { type: 'process', pid: 36884 }).state).process;
  assert.deepEqual(p.trend.spark.heights, [0, 0.5, 1]);
  const line = (key) => p.hardware.find((h) => h.key === key);
  assert.deepEqual(line('cpu').gauge, { segments: [{ part: 'performance', share: 0.75 }, { part: 'efficiency', share: 0.25 }], whole: 'of one core' });
  assert.equal(line('cpu').spark.heights.length, 3);
  assert.deepEqual(line('threads').gauge, { segments: [{ part: 'running', share: 2 / 12 }], whole: 'running' });
  assert.equal(line('gpu').gauge.segments[0].share, 0.12);
  assert.equal(line('energy').gauge.whole, "of the tree's");
  assert.equal(line('energy').gauge.segments[0].share, 1.6 / 2);
  assert.equal(line('vram').gauge.whole, 'of its footprint');
  // (Two cores busy: the gauge is of two.)
  const busy = sampleOf({ cpu: [0.25, 1.5] });
  const q = ui.view(run(opened(busy), { type: 'process', pid: 36884 }).state).process;
  assert.equal(q.hardware.find((h) => h.key === 'cpu').gauge.whole, 'of 2 cores');
  // (One process: of the tree's is all of it.)
  const alone = sampleOf();
  alone.processes = [alone.processes[1]];
  const r = ui.view(run(opened(alone), { type: 'process', pid: 36884 }).state).process;
  assert.equal(r.hardware.find((h) => h.key === 'energy').gauge, null);
});

test('the terminal: the total over time under the measures, a column of graphs where the width leaves room', () => {
  const state = run(sampledTimes(4), 'e').state;
  const at = (cols) => {
    const text = ui.renderText(ui.view(state), { cols, rows: 80 });
    return Array.isArray(text) ? text : text.split('\n');
  };
  const wide = at(130);
  assert.ok(wide.some((l) => /^ {2}how it went, the last 6 s: ▁▃▆█ {2}now 369\.0 MB · drawn from 363\.0 MB to 369\.0 MB$/.test(l)), wide.join('\n'));
  assert.ok(wide.some((l) => /how it went$/.test(l)), 'the column, headed');
  assert.ok(wide.some((l) => /window .*[█▏▎▍▌▋▊▉] {4,}▁▃▆█$/.test(l)), 'a row ends with its graph');
  assert.ok(wide.every((l) => l.length <= 130));
  const narrow = at(100);
  assert.ok(!narrow.some((l) => /how it went$/.test(l)), 'too narrow: no column');
  assert.ok(narrow.some((l) => /^ {2}how it went, the last 6 s/.test(l)), 'the total still');
  const p = ui.renderText(ui.view(run(state, { type: 'process', pid: 36884 }).state), { cols: 120, rows: 90 });
  const lines = Array.isArray(p) ? p : p.split('\n');
  assert.ok(lines.some((l) => /^ {2}its footprint, the last 6 s: ▁▃▆█/.test(l)));
  assert.ok(lines.some((l) => /^ {4}CPU .* so far {2}[▁-█]{4}$/.test(l)), lines.join('\n'));
});

test("a tree opened by its pid is named after its program once sampled; a named one keeps its name", () => {
  let { state } = run(ui.initial({ trees: TREES, now: AT }), { type: 'open', pid: 777 });
  assert.equal(state.a.name, 'pid 777', 'not sampled yet');
  const sample = sampleOf();
  sample.processes[0].pid = 777;
  sample.processes[0].label = 'busy-target.cjs';
  ({ state } = run(state, { type: 'sample', slot: 'a', pid: 777, sample, at: AT }));
  assert.equal(state.a.name, 'busy-target.cjs 777');
  assert.deepEqual(ui.view(state).crumbs, ['running trees', 'busy-target.cjs 777']);
  assert.equal(ui.view(state).tree.rows[0].label, 'busy-target.cjs 777');
  assert.equal(opened().a.name, 'unbound-electron 100', "a tree from the list keeps the list's name");
  assert.deepEqual(ui.view(run(opened(), { type: 'process', pid: 36884 }).state).crumbs.slice(-1), ['unbound-electron (FrogLight) 36884']);
});
