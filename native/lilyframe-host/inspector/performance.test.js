// The Performance panel (performance.js) under Node, on a made-up page: what it says of a host's figures. Run by
// inspect_panels_tests.rs (`node performance.test.js`); prints "performance.js: all passed" and exits 0 when everything
// holds.
'use strict';
const assert = require('assert');
const fs = require('fs');
const path = require('path');
const vm = require('vm');

const source = fs.readFileSync(path.join(__dirname, 'performance.js'), 'utf8');
const MB = 1048576;

function load(language) {
  const elements = new Map();
  const make = (sel) => {
    if (!elements.has(sel)) {
      const heard = {};
      elements.set(sel, {
        innerHTML: '', textContent: '', title: '', style: { setProperty() {} }, classList: { toggle() {} }, heard,
        addEventListener: (event, f) => { heard[event] = f; }, getBoundingClientRect: () => ({ width: 400, height: 120 }),
      });
    }
    return elements.get(sel);
  };
  const handlers = {};
  const asked = [];
  const reply = { now: {} };
  const I = {
    $: (sel, root) => make(root ? `chart ${sel}` : sel), $$: () => [], view: 'performance', prefs: {}, remember() {},
    esc: (s) => String(s).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/"/g, '&quot;'),
    group: (n) => String(Math.round(n)),
    rpc: async (op, args) => { asked.push([op, args]); return reply.now; },
    on: (event, f) => { (handlers[event] ||= []).push(f); },
  };
  const polls = [];
  const clock = { now: 1_000_000 };
  const context = vm.createContext({
    __inspector: I, __panelsKit: { icons: {}, clock: () => '12:00:00.000', every: (_ms, f) => polls.push(f) }, console,
    navigator: { language }, window: { addEventListener() {} }, setTimeout: () => 0, Date: { now: () => clock.now },
  });
  vm.runInContext(source, context, { filename: 'performance.js' });
  return { reply, elements, handlers, asked, clock, poll: polls[0], told: context.__performance, html: (sel) => elements.get(sel).innerHTML };
}

const frame = (more) => ({ scripts: 0, page: 0, draw: 0, show: 0, input: 0, ...more });
const stats = (performance, more) => ({
  domNodes: 120, pageNodes: 100, items: 40, layers: 2, requests: 3, frameMs: 1, fps: 60, memoryMb: 65, ...more,
  performance: { reserved: 65 * MB, peak: 91 * MB, graphics: 38 * MB, images: 12 * MB, layers: 4 * MB, script: 6 * MB, cpu: 19, frames: 60, late: 0, work: 3.1, stages: frame({ scripts: 2, page: 0.6, draw: 0.5, show: 12 }), slow: [], ...performance },
});

(async () => {
  const said = async (panel, s, times = 1) => {
    panel.reply.now = s;
    for (let k = 0; k < times; k++) { panel.clock.now += 500; await panel.poll(); }
  };
  // All is well: the four figures at the top, and nothing to look at.
  const p = load('en-GB');
  await said(p, stats());
  const cards = p.html('#perf-cards');
  for (const wanted of ['Reserved memory', '65 MB', 'at most 91 MB', 'Graphics memory', '38 MB', 'images 12 MB · layers 4.0 MB', '>60<', 'none late', '19 %']) assert.ok(cards.includes(wanted), `${wanted}: ${cards}`);
  assert.ok(p.html('#perf-notes').includes('Nothing slow, nothing that grows.'));
  assert.ok(p.html('#perf-frame').includes('3.1 ms of work'), p.html('#perf-frame'));
  // Slow frames: what took the time is named.
  await said(p, stats({ slow: [{ at: 1, ms: 312, ...frame({ scripts: 300, page: 12 }) }, { at: 2, ms: 24, ...frame({ page: 20, draw: 4 }) }] }));
  assert.ok(p.html('#perf-notes').includes('2 slow frames in the last minute, the longest 312 ms: the page’s JavaScript took 89 % of their time.'), p.html('#perf-notes'));
  assert.ok(p.html('#perf-notes').includes('at-bad'));
  assert.ok(p.html('#perf-slow').includes('Style and layout'), 'the last one first');
  // At rest, and at work all the same.
  await said(p, stats({ frames: 0, cpu: 64 }));
  assert.ok(p.html('#perf-cards').includes('At rest') && p.html('#perf-notes').includes('Nothing moves, and the page still takes 64 % of a core'), p.html('#perf-notes'));
  // Memory that goes up and stays; a peak that comes back down is nothing.
  const grows = load('en');
  for (let k = 0; k < 90; k++) await said(grows, stats({ reserved: (65 + k) * MB }));
  assert.match(grows.html('#perf-notes'), /Reserved memory went up by \d+ MB in the last minute/);
  const peak = load('en');
  for (let k = 0; k < 90; k++) await said(peak, stats({ reserved: (k > 30 && k < 60 ? 200 : 65) * MB }));
  assert.ok(peak.html('#perf-notes').includes('Nothing slow'));
  // In French; a platform that says no graphics memory; the names of pages are text, never markup.
  const fr = load('fr-FR');
  await said(fr, stats({ graphics: null }));
  assert.ok(fr.html('#perf-cards').includes('Mémoire réservée') && fr.html('#perf-cards').includes('65 Mo') && fr.html('#perf-cards').includes('<b>–</b>'), fr.html('#perf-cards'));
  for (const f of fr.handlers.view) f({ view: 'performance' });
  assert.deepStrictEqual(JSON.parse(JSON.stringify(fr.asked.at(-1))), ['program.watch', { on: true }]);
  for (const f of fr.handlers.program) f({ figures: { compiled: { from: 'cache', ms: 12 }, processes: 5, reserved: 300 * MB, graphics: 90 * MB, cpu: 30, rows: [{ title: '<img src=x>', active: true, reserved: 65 * MB, graphics: 38 * MB, cpu: 19 }, { title: 'Fenêtre', reserved: 80 * MB }] } });
  const program = fr.html('#perf-program');
  assert.ok(program.includes('5 processus') && program.includes('300 Mo') && program.includes('&lt;img') && !program.includes('<img'), program);
  assert.ok(fr.html('#perf-holds').includes('prise déjà compilée, en 12 ms'));
  assert.ok(program.indexOf('Fenêtre') < program.indexOf('&lt;img'), 'the largest first');
  for (const f of fr.handlers.view) f({ view: 'console' });
  assert.deepStrictEqual(JSON.parse(JSON.stringify(fr.asked.at(-1))), ['program.watch', { on: false }]);
  // A host that measures none of it still shows its own figures.
  const other = load('en');
  await said(other, { frameMs: 4, fps: 30, memoryMb: 50, pageNodes: 9, items: 3, layers: 0, requests: 0 });
  assert.ok(other.html('#perf-cards').includes('50 MB') && other.html('#perf-cards').includes('30'));
  console.log('performance.js: all passed');
})().catch((e) => { console.error(e); process.exit(1); });
