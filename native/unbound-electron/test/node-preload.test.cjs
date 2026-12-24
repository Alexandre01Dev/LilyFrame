'use strict';
// A preload that is not sandboxed (`sandbox: false`, contextIsolation on) runs with Node in the main process
// (lib/node-preload.cjs), and what it exposes with contextBridge reaches the page through the window's link
// (lib/renderer/bridge.cjs). The app is test/fixtures/node-preload; it is skipped when FrogLight or the JS bridge has
// not been built. The bridge itself and the rule that picks such preloads are checked without a window.
const test = require('node:test');
const assert = require('node:assert/strict');
const { appReport } = require('./helpers.cjs');
const { froglightPath, enginePath, bridgePath } = require('../lib/froglight.cjs');
const { codec } = require('../lib/codec.cjs');
const { unboundBridge } = require('../lib/renderer/bridge.cjs');
const { nodePreloads } = require('../lib/node-preload.cjs');

const missing = [!froglightPath() && 'FrogLight', process.platform === 'darwin' && !enginePath() && 'the engine', !bridgePath() && 'the JS bridge'].filter(Boolean);

test('which preloads run with Node: not sandboxed, with contextIsolation', () => {
  assert.equal(nodePreloads({ sandbox: false, contextIsolation: true, nodeIntegration: false }), true);
  assert.equal(nodePreloads({ sandbox: false }), true);
  assert.equal(nodePreloads({ nodeIntegration: true }), true);
  assert.equal(nodePreloads({ nodeIntegration: true, sandbox: true }), false);
  assert.equal(nodePreloads({}), false);
  assert.equal(nodePreloads({ sandbox: true }), false);
  // (Without contextIsolation the preload shares the page's window, which only the page's own runtime has.)
  assert.equal(nodePreloads({ sandbox: false, contextIsolation: false }), false);
});

/** Two bridges linked as the main process and the page are: the page's calls synchronous, the main's messages. */
function linked() {
  const queue = [];
  let main;
  let page;
  const flush = async () => {
    while (queue.length) {
      const [to, msg] = queue.shift();
      to.handle(JSON.parse(JSON.stringify(msg)));
      await new Promise((r) => setImmediate(r));
    }
  };
  main = unboundBridge(codec, 'm', {
    post: (msg) => queue.push([page, msg]),
    call: (id, a) => (queue.push([page, { t: 'bridge-callback', id, a }]), null),
  });
  page = unboundBridge(codec, 'p', {
    post: (msg) => queue.push([main, msg]),
    call: (id, a) => JSON.parse(JSON.stringify(main.call(id, JSON.parse(JSON.stringify(a))))),
  });
  const expose = (value) => page.decode(JSON.parse(JSON.stringify(main.encode(value))));
  return { expose, flush };
}

test('the bridge: values copied, functions and promises proxied, errors thrown, callbacks called back', async () => {
  const { expose, flush } = linked();
  const self = {
    n: 3,
    $: 'a member named $',
    get computed() {
      return 'read when sent';
    },
    times(x) {
      return x * this.n;
    },
    bytes: () => new Uint8Array([1, 2]),
    nested: { fn: () => 'deep', list: [() => 'in a list'] },
    throws: () => {
      throw new RangeError('out');
    },
    later: (cb) => setImmediate(() => cb('back', { k: 1 })),
    same: (fn) => fn,
    promise: () => Promise.resolve({ ok: true }),
    rejects: () => Promise.reject(new Error('no')),
  };
  const api = expose(self);
  assert.equal(api.n, 3);
  assert.equal(api.$, 'a member named $');
  assert.equal(api.computed, 'read when sent');
  assert.equal(api.times(5), 15);
  assert.deepEqual(api.bytes(), new Uint8Array([1, 2]));
  assert.equal(api.nested.fn(), 'deep');
  assert.equal(api.nested.list[0](), 'in a list');
  assert.throws(() => api.throws(), { name: 'RangeError', message: 'out' });
  const called = new Promise((resolve) => api.later((...a) => resolve(a)));
  const p = api.promise();
  const r = api.rejects();
  r.catch(() => {});
  await new Promise((resolve) => setImmediate(resolve));
  await flush();
  assert.deepEqual(await called, ['back', { k: 1 }]);
  assert.deepEqual(await p, { ok: true });
  await assert.rejects(r, { message: 'no' });
  // (A function of the page given back to it is its own.)
  const mine = () => 1;
  assert.equal(api.same(mine), mine);
});

test('a sandbox:false preload reads with fs and exposes an API the page calls', { skip: missing.length ? `${missing.join(', ')} not built` : false, timeout: 90000 }, async () => {
  const seen = await appReport('node-preload', 'NODEPRELOAD', { UNBOUND_ELECTRON_FROGLIGHT_ARGS: '["--hidden"]' });
  assert.equal(seen.error, undefined, seen.error);
  assert.equal(seen.timedOut, undefined);
  // (As it is on this disk: git may have written it with Windows line endings.)
  const text = require('node:fs').readFileSync(require('node:path').join(__dirname, 'fixtures', 'node-preload', 'data.txt'), 'utf8');
  assert.match(text, /^read from the preload with fs\r?\n$/);
  assert.equal(seen.kind, 'object');
  assert.equal(seen.data, text);
  assert.equal(seen.readData, text);
  assert.equal(seen.readDataAsync, text);
  assert.equal(seen.sha, 'ba7816bf');
  assert.equal(seen.sum, 5);
  assert.deepEqual(seen.bytes, ['[object Uint8Array]', [1, 2, 3]]);
  assert.deepEqual(seen.info, { type: 'renderer', sandboxed: false, platform: process.platform, eol: process.platform === 'win32' ? 2 : 1, zoom: 'number' });
  assert.equal(seen.deep, 'deep');
  assert.equal(seen.inList, 'in a list');
  assert.equal(seen.throws, 'TypeError: boom');
  assert.equal(seen.rejects, 'async boom');
  assert.deepEqual(seen.later, ['called back', { n: 1 }]);
  assert.equal(seen.ping, 7);
  assert.equal(seen.echo, 'echo: hi');
  assert.deepEqual(seen.sync, { answer: 42 });
  assert.deepEqual(seen.loaded, { loadSeen: true, loadedEvent: true });
  assert.equal(seen.pageHasRequire, 'undefined');
});

test("the modules a preload requires are its own, and see its global as globalThis.window while its code runs", () => {
  const fs = require('node:fs');
  const os = require('node:os');
  const path = require('node:path');
  const { EventEmitter } = require('node:events');
  const { NodePreload } = require('../lib/node-preload.cjs');
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'unbound-node-preload-window-'));
  // (As Discord's native modules: what the preload set on its global, read through globalThis.window when they load.)
  fs.writeFileSync(path.join(dir, 'late.cjs'), 'exports.native = globalThis.window && globalThis.window.Native;\n');
  fs.writeFileSync(path.join(dir, 'early.cjs'), 'exports.hasWindow = typeof globalThis.window;\n');
  fs.writeFileSync(
    path.join(dir, 'preload.cjs'),
    "const { contextBridge } = require('electron');\n" +
      "const early = require('./early.cjs');\n" +
      "contextBridge.exposeInMainWorld('api', { early: () => early.hasWindow, late: () => require('./late.cjs').native, nested: () => require('./uses-electron.cjs').renderer, viaModule: () => { const M = require('module'); const m = new M(__filename); m.filename = __filename; m.paths = []; return m.require(require('path').join(__dirname, 'late.cjs')).native; } });\n" +
      "process.once('loaded', () => { global.Native = { ok: 1 }; });\n",
  );
  const wc = Object.assign(new EventEmitter(), { id: 1, _win: { _bounds: { width: 10, height: 10 } }, getURL: () => 'https://example.com/', getUserAgent: () => 'ua' });
  // (The main process loaded the same module first, for itself: the preload's is loaded again, as a renderer's is.)
  assert.equal(require(path.join(dir, 'late.cjs')).native, undefined);
  fs.writeFileSync(path.join(dir, 'uses-electron.cjs'), "exports.renderer = typeof require('electron').ipcRenderer;\n");
  const pre = new NodePreload(wc, [path.join(dir, 'preload.cjs')], {}, { ipcMain: null, fromId: () => null });
  assert.deepEqual(pre.run(), []);
  assert.equal(typeof globalThis.window, 'undefined', 'the main process keeps no window');
  const api = Object.fromEntries(pre.exposed()).api;
  const call = (id) => JSON.parse(pre.callFromPage({ id, a: [] })).v;
  assert.equal(call(api.early.id), 'object');
  assert.deepEqual(call(api.late.id), { ok: 1 });
  assert.equal(call(api.nested.id), 'object', "a module the preload requires gets the renderer's electron");
  // (Discord's native module loader: a Module of its own, made with require('module'), and its require.)
  assert.deepEqual(call(api.viaModule.id), { ok: 1 });
  assert.equal(typeof globalThis.window, 'undefined');
  pre.dispose();
});

test('a native addon loaded again gets a copy of its first exports, not a second load', () => {
  const path = require('node:path');
  const { loadAddonsOnce } = require('../lib/node-preload.cjs');
  let loads = 0;
  const target = {
    dlopen(module) {
      loads++;
      module.exports = { n: 1, fn() {} };
    },
  };
  loadAddonsOnce({ target });
  loadAddonsOnce({ target });
  const file = path.join(__dirname, 'no-such-addon.node');
  const main = {};
  target.dlopen(main, file);
  main.exports.n = 2; // (the main process's module wraps and changes what the addon gave it)
  delete main.exports.fn;
  const preload = {};
  target.dlopen(preload, file);
  assert.equal(loads, 1);
  assert.equal(preload.exports.n, 1);
  assert.equal(typeof preload.exports.fn, 'function');
  assert.notEqual(preload.exports, main.exports);
});
