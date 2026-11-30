'use strict';
// scalpel's Frames: what a FrogLight window says it draws (FROGLIGHT_STATS, native/froglight/src/window_stats.rs),
// read beside the heaps (tools/scalpel.cjs readWindows), kept only for a process read now, and shown by the model
// (tools/scalpel-ui.cjs): a line a window on the tree, then the Frames screen — frames a second, those over 16.7 ms,
// work and gaps at percentiles, where the work went, the slowest frames with their stages, the GPU, the JS heaps beside
// the footprint — with every part after `frames` allowed to be missing. The fixture is a file a real FrogLight wrote
// (a VS Code window on unbound-electron), its pid set to the footprint fixture's window.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const scalpel = require('../tools/scalpel.cjs');
const ui = require('../tools/scalpel-ui.cjs');

const MB = 1048576;
const fixture = (name) => fs.readFileSync(path.join(__dirname, 'fixtures', name), 'utf8');
const WINDOW = JSON.parse(fixture('froglight-window.json'));
const AT = WINDOW.at + 1500;

/** The smallest file FrogLight writes: who, when, the window and its frames, nothing after. */
const BARE = { pid: 36884, what: 'froglight', at: WINDOW.at, started: WINDOW.started, frames: { presented: 12, skipped: 3 } };

function sampleOf(windows = [WINDOW]) {
  const [window] = scalpel.parseFootprint(fixture('footprint-window.txt'));
  const main = { name: 'node', pid: 100, footprint: 40 * MB, categories: [{ category: 'Malloc Small', dirty: 40 * MB, clean: 0, reclaimable: 0, regions: 2 }] };
  const list = [
    { pid: 100, role: 'main', label: 'node' },
    { pid: 36884, role: 'window', label: 'froglight' },
  ];
  return scalpel.dissect(list, new Map([[100, main], [36884, window]]), [], windows);
}

function run(state, ...inputs) {
  for (const input of inputs) state = { ...ui.update(state, input), effects: [] };
  return state;
}

const TREES = [{ pid: 100, kind: 'unbound-electron', name: 'unbound-electron 100', label: 'examples/vscode', processes: 2, rss: 300 * MB }];
const opened = (sample = sampleOf(), at = AT) => run(ui.initial({ trees: TREES, now: at }), 'enter', { type: 'sample', slot: 'a', pid: 100, sample, at });

test('readWindows: only FrogLight window files, by pid; a heap file, a stranger, a torn file and a missing folder left out', () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'scalpel-frames-'));
  try {
    fs.writeFileSync(path.join(dir, '36884-window.json'), JSON.stringify(WINDOW));
    fs.writeFileSync(path.join(dir, '200-window.json'), JSON.stringify(BARE).replace('36884', '200'));
    fs.writeFileSync(path.join(dir, '100-3.json'), JSON.stringify({ pid: 100, thread: 3, heap: {}, spaces: [] }));
    fs.writeFileSync(path.join(dir, '300-window.json'), JSON.stringify({ pid: 300, what: 'something else', frames: {} }));
    fs.writeFileSync(path.join(dir, '400-window.json'), '{"pid":400,"what":"froglight","fra');
    fs.writeFileSync(path.join(dir, 'x-window.json'), JSON.stringify(BARE));
    fs.writeFileSync(path.join(dir, '36884-window.json.tmp'), JSON.stringify(BARE));
    const read = scalpel.readWindows(dir);
    assert.deepEqual(read.map((w) => w.pid), [200, 36884]);
    assert.equal(read[1].interval.presented, 5);
    assert.deepEqual(scalpel.readHeaps(dir).map((h) => h.pid), [100], 'the heaps are read as before, the window files not among them');
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
  assert.deepEqual(scalpel.readWindows(path.join(os.tmpdir(), 'scalpel-frames-none')), []);
  assert.deepEqual(scalpel.readWindows(null), []);
});

test('the folders a tree writes to: FROGLIGHT_STATS as well as UNBOUND_ELECTRON_HEAP_STATS, each once', () => {
  const environments = [
    '  100     1 /opt/node unbound-electron.js app UNBOUND_ELECTRON_HEAP_STATS=/tmp/s/heaps PATH=/bin',
    '  101   100 /x/froglight --site s UNBOUND_ELECTRON_HEAP_STATS=/tmp/s/heaps FROGLIGHT_STATS=/tmp/s/heaps',
    '  300     1 /x/froglight --site t FROGLIGHT_STATS=/tmp/t/frames',
    '  400     1 /x/froglight --site u FROGLIGHT_STATS=/tmp/u/frames',
  ].join('\n');
  assert.deepEqual(scalpel.heapFoldersOf(environments, [100, 101, 300]), ['/tmp/s/heaps', '/tmp/t/frames']);
  assert.equal(scalpel.heapFolderOf(environments, [300]), '/tmp/t/frames');
});

test("dissect keeps a window only for a process it read, once; with none, the sample's shape is as before", () => {
  const sample = sampleOf([WINDOW, { ...BARE, pid: 999 }, { ...WINDOW, interval: null }]);
  assert.deepEqual(sample.windows.map((w) => w.pid), [36884]);
  assert.equal(sample.windows[0], WINDOW, 'the first file for a pid is the one kept');
  const none = sampleOf([]);
  assert.deepEqual(Object.keys(none), ['processes', 'heaps']);
  assert.deepEqual(Object.keys(sampleOf([{ ...BARE, pid: 999 }])), ['processes', 'heaps'], "a window of a process not in the tree: no windows at all");
});

test("a window as the Frames view shows it: the interval's rate, misses, percentiles, stages, slowest frames, GPU, JS beside the footprint", () => {
  const s = opened();
  const p = s.a.sample.processes.find((x) => x.pid === 36884);
  const w = ui.windowOf(WINDOW, p, AT);
  assert.equal(w.who, 'window 36884');
  assert.equal(w.size, '1440 × 852 @2x');
  assert.ok(Math.abs(w.up - 53.907) < 1e-9);
  assert.equal(w.age, 1.5);
  assert.equal(w.stale, false);
  assert.deepEqual([w.presented, w.skipped], [506, 860]);
  const i = w.interval;
  assert.ok(Math.abs(i.fps - 5 / 2.001) < 1e-9, 'frames a second: those presented over the interval');
  assert.deepEqual([i.over60, i.over30], [0, 0]);
  assert.deepEqual(i.work, { count: 10, p50: 0.52, p90: 1.78, p99: 14.46, max: 14.46 });
  assert.equal(i.gap.p50, 500.3);
  assert.deepEqual(i.stages.map((st) => st.key), ['input', 'steps', 'scripts', 'view', 'draw', 'present'], "FrogLight's order");
  assert.ok(Math.abs(i.stages.reduce((sum, st) => sum + st.share, 0) - 1) < 1e-9, 'the shares make the whole work');
  assert.ok(Math.abs(i.worked - 21.2 / 2001) < 1e-6, 'how much of the interval it worked');
  assert.ok(i.stages.every((st) => st.about), 'each stage says what it is');
  assert.equal(i.slowest.length, 8);
  assert.deepEqual(i.slowest[0], {
    frame: 1359,
    at: 52.225,
    work: 14.46,
    events: 0,
    drawn: true,
    missed: 0,
    stages: [
      { key: 'input', ms: 0, share: 0 },
      { key: 'steps', ms: 0, share: 0 },
      { key: 'scripts', ms: 13.23, share: 13.23 / 14.46 },
      { key: 'view', ms: 0.95, share: 0.95 / 14.46 },
      { key: 'draw', ms: 0.24, share: 0.24 / 14.46 },
      { key: 'present', ms: 0.03, share: 0.03 / 14.46 },
    ],
  });
  assert.deepEqual(i.slowest.filter((f) => !f.drawn).map((f) => f.frame), [1360, 1358, 1364], 'the frames laid out, not drawn');
  assert.deepEqual(w.slowest.map((f) => f.missed), [30, 30, 30, 30, 30, 30, 30, 30], 'the slowest since the start all missed a 30 Hz frame');
  assert.equal(w.slowest[0].work, 314.45);
  assert.deepEqual(w.gpu, { layerTargets: 2, layerMB: 0.25, images: 0, imageMB: 0, glyphFaces: 6, glyphs: 151 });
  assert.equal(w.js.engine, 'v8');
  assert.deepEqual(w.js.worlds.map((x) => x.name), ['page', 'worker · editorWorkerService', 'worker · TextMateWorker']);
  const used = WINDOW.js.worlds.reduce((sum, x) => sum + x.heap.used, 0);
  assert.equal(w.js.used, used / MB);
  assert.equal(w.footprint, p.footprint / MB, "the footprint scalpel read, not the file's");
  assert.equal(w.jsShare, used / p.footprint);
  assert.equal(w.resident, WINDOW.process.resident / MB);
});

test('a window file with nothing after its frames (an older FrogLight), or one no longer written: what is there, said', () => {
  const bare = ui.windowOf(BARE, null, BARE.at + 10000);
  assert.equal(bare.interval, null);
  assert.equal(bare.gpu, null);
  assert.equal(bare.js, null);
  assert.deepEqual(bare.slowest, []);
  assert.equal(bare.size, null);
  assert.equal(bare.who, 'window 36884');
  assert.equal(bare.stale, true, 'ten seconds old: three files missed');
  // (Each part missing alone.)
  const noJs = { ...WINDOW };
  delete noJs.js;
  delete noJs.process;
  const w = ui.windowOf(noJs, null, AT);
  assert.equal(w.js, null);
  assert.equal(w.footprint, null);
  assert.equal(w.jsShare, null);
  assert.ok(w.interval && w.gpu);
  const partial = ui.windowOf({ ...BARE, interval: { seconds: 2, presented: 3 } }, null, AT);
  assert.equal(partial.interval.fps, 1.5);
  assert.equal(partial.interval.work, null);
  assert.deepEqual(partial.interval.stages, []);
  assert.equal(partial.interval.worked, null);
  // (On the screen and in the terminal: nothing missing is drawn as a number.)
  const s = run(opened(sampleOf([{ ...BARE, at: AT - 9000 }])), 'f');
  const v = ui.view(s);
  assert.equal(v.frames.windows.length, 1);
  const text = ui.renderText(v, { cols: 120 }).join('\n');
  assert.match(text, /since it started: 12 frames drawn, 3 not/);
  assert.match(text, /its file is 9\.0 s old: the window no longer writes it/);
  assert.doesNotMatch(text, /NaN|undefined|null/);
});

test('the tree says its windows in a line each and offers f; f opens the Frames, its crumb, its keys; q goes back', () => {
  let s = opened();
  const t = ui.view(s).tree;
  assert.equal(t.windows.length, 1);
  assert.equal(t.windows[0].fps.toFixed(1), '2.5');
  assert.equal(t.windows[0].worst, 314.45);
  assert.equal(t.framesOffered, true);
  assert.ok(ui.view(s).keys.some(([k, what]) => k === 'f' && what === 'frames'));
  const lines = ui.renderText(ui.view(s), { cols: 100 });
  assert.ok(lines.some((l) => /^ {2}frames of window 36884 unbound-electron \(FrogLight\) · 2\.5 frames\/s/.test(l)), lines.join('\n'));
  assert.ok(lines.some((l) => /slowest 314 ms · JS 78\.5 MB of \d+\.\d · f for more/.test(l)), lines.join('\n'));
  assert.ok(lines.every((l) => l.length < 100));
  s = run(s, 'f');
  const v = ui.view(s);
  assert.equal(v.screen, 'frames');
  assert.deepEqual(v.crumbs, ['running trees', 'unbound-electron 100', 'Frames']);
  assert.deepEqual(v.keys.map(([k]) => k).slice(0, 2), ['↑↓', '?']);
  s = run(s, 'q');
  assert.equal(ui.view(s).screen, 'tree');
});

test("the Frames' selection moves through the interval's slowest then all of them, clamped; ? says what each number means", () => {
  let s = run(opened(), 'f');
  assert.equal(ui.view(s).frames.sel, 0);
  s = run(s, 'down', 'down');
  assert.equal(ui.view(s).frames.sel, 2);
  s = run(s, 'end');
  assert.equal(ui.view(s).frames.sel, 15, 'eight of the interval, eight since the start');
  s = run(s, 'pagedown');
  assert.equal(ui.view(s).frames.sel, 15);
  let lines = ui.renderText(ui.view(s), { cols: 120 });
  const marked = lines.filter((l) => l.startsWith('  › '));
  assert.equal(marked.length, 1);
  assert.match(marked[0], /^ {2}› +24 +3\.35 +98\.8 .* 30 Hz$/, 'the last of the slowest since the start');
  assert.ok(!lines.some((l) => l.startsWith('  input:')));
  s = run(s, '?');
  lines = ui.renderText(ui.view(s), { cols: 120 });
  for (const what of ['work:', 'gap:', 'over 16.7 ms:', 'scripts:', 'present:']) assert.ok(lines.some((l) => l.startsWith(`  ${what}`)), what);
  assert.ok(ui.view(s).keys.some(([k, what]) => k === '?' && /hide/.test(what)));
  s = run(s, 'home');
  assert.equal(ui.view(s).frames.sel, 0);
});

test('the Frames screen in the terminal: the interval, percentiles, stages biggest first, GPU, JS, both tables', () => {
  const text = ui.renderText(ui.view(run(opened(), 'f')), { cols: 120 }).join('\n');
  assert.match(text, /\nwindow 36884 unbound-electron \(FrogLight\) · 1440 × 852 @2x · up 54 s\n/);
  assert.match(text, /the last 2\.0 s: 2\.5 frames\/s · 5 drawn, 5 not · 0 over 16\.7 ms · working 1\.1% of the time/);
  assert.match(text, /work, ms {3}p50 {3}0\.52 {2}p90 {3}1\.78 {2}p99 {3}14\.5 {2}max {3}14\.5 {3}\(10 frames\)/);
  assert.match(text, /gap, ms {4}p50 {4}500/);
  assert.match(text, /stages, ms scripts 16\.2 \(76\.4%\) · view 3\.67 \(17\.3%\) · draw 1\.17/);
  assert.match(text, /GPU {8}2 layer targets 0\.3 MB · 0 images 0\.0 MB · 151 glyphs in 6 faces/);
  assert.match(text, /JS heaps {3}78\.5 MB live of 80\.6 MB in 3 worlds \(v8\) · \d+\.\d% of its \d+\.\d MB footprint/);
  assert.match(text, /page 56\.3 · worker · editorWorkerService 10\.4 · worker · TextMateWorker 11\.7/);
  assert.match(text, /the slowest of the last 2\.0 s\n +frame +at s +work ms +input +steps +scripts +view +draw +present events +missed/);
  assert.match(text, /1360 +52\.23 +0\.52 .* not drawn/);
  assert.match(text, /the slowest since it started/);
  assert.match(text, / 4 +2\.16 +314 +0\.00 +0\.00 +314 .* 30 Hz/);
});

test('live: each sample adds the interval to the history, and the window draws how its rate and its p99 went', () => {
  let s = opened();
  const next = { ...WINDOW, at: WINDOW.at + 2000, interval: { ...WINDOW.interval, presented: 60, seconds: 2, over_16_7: 3, work_ms: { ...WINDOW.interval.work_ms, p99: 22 } } };
  s = run(s, 'r', { type: 'sample', slot: 'a', pid: 100, sample: sampleOf([next]), at: AT + 2000 });
  s = run(s, 'f');
  const w = ui.view(s).frames.windows[0];
  assert.equal(w.interval.fps, 30);
  assert.equal(w.trend.fps.last, '30.0 frames/s');
  assert.equal(w.trend.fps.heights.length, 2);
  assert.equal(w.trend.p99.last, '22.0 ms');
  assert.equal(w.trend.span, 'the last 2 s');
  assert.match(ui.renderText(ui.view(s), { cols: 120 }).join('\n'), /frames\/s {3}\S+ +now 30\.0 frames\/s, the last 2 s/);
});

test('no window file: a FrogLight tree offers the Frames and says how to get them; a tree of other processes does not offer them', () => {
  const s = run(opened(sampleOf([])), 'f');
  const v = ui.view(s);
  assert.equal(v.frames.hint, ui.FRAMES_HINT);
  assert.match(ui.renderText(v, { cols: 100 }).join('\n'), /FROGLIGHT_STATS=<folder>/);
  assert.equal(ui.view(opened(sampleOf([]))).tree.framesOffered, true, 'unbound-electron runs FrogLight');
  const other = run(ui.initial({ trees: [{ ...TREES[0], kind: 'pid', name: 'process 100' }], now: AT }), 'enter', { type: 'sample', slot: 'a', pid: 100, sample: sampleOf([]), at: AT });
  assert.equal(ui.view(other).tree.framesOffered, false);
  assert.ok(!ui.view(other).keys.some(([k]) => k === 'f'));
});

test("the JSON keeps the windows' files, and scalpel's printout says each window in a line", () => {
  const result = scalpel.resultOf({ app: [sampleOf()] }, { app: 'the tree below 100' });
  assert.deepEqual(result.cases.app.windows, [WINDOW]);
  assert.equal('windows' in scalpel.resultOf({ app: [sampleOf([])] }, { app: 'x' }).cases.app, false);
  const text = scalpel.render(result);
  assert.match(text, /app: its FrogLight windows\n {2}window 36884: 1440×852 @2x · 2\.5 frames\/s \(5 drawn, 5 not, in 2\.0 s\) · 0 over 16\.7 ms · work p50 0\.52, p99 14\.46 ms · JS 78\.5 MB live in 3 worlds/);
  assert.equal(scalpel.windowLine(BARE), '12 frames drawn, 3 not');
});

test('the window page draws the Frames: the tree card, the screen, the toolbar button, and reports them', () => {
  const page = fs.readFileSync(path.join(__dirname, '..', 'tools', 'scalpel-window', 'index.html'), 'utf8');
  for (const needle of ['function drawFrames(f)', 'function framesCard(t)', 'parts.push(framesCard(t))', "tool('f', tr('Frames'))", 'else if (v.frames) main.innerHTML = drawFrames(v.frames)', 'frames: { cards:']) assert.ok(page.includes(needle), needle);
  // (Every stage has its colour.)
  for (const st of ui.STAGES) assert.ok(new RegExp(`${st.key}: 'var\\(--g-`).test(page), st.key);
});
