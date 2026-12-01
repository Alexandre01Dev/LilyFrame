'use strict';
// A WebContents' navigationHistory is Electron's whole API (lib/browser/api/web-contents.ts), over the one entry
// unbound-electron keeps; and a navigation's events are emitted as Electron's native code emits them
// (shell/common/gin_helper/event_emitter_caller.cc): a listener that throws is an uncaught exception, and the page loads
// all the same.
//
// Claude's desktop app, signed out: its claude.ai view is redirected to /login, and its did-navigate listener calls
// navigationHistory.getEntryAtIndex(0) on the first page that loads. That method was missing, the listener threw, the
// throw ended the navigation before its page host started, and the view stayed blank.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { spawn, execFileSync } = require('node:child_process');
const { froglightPath, enginePath, bridgePath } = require('../lib/froglight.cjs');

const ROOT = path.join(__dirname, '..');
const REGISTER = path.join(ROOT, 'lib', 'register.cjs');

/** `body` run in a main process of its own, no page loaded (so no FrogLight starts), its userData a folder of its own. */
function probe(body) {
  const userData = fs.mkdtempSync(path.join(os.tmpdir(), 'unbound-navigation-history-'));
  const script = `require(${JSON.stringify(REGISTER)}).register({ kind: 'main' });
require('electron').app.setPath('userData', process.env.NAVIGATION_HISTORY_USER_DATA);
process.emitWarning = () => {};
(async () => { ${body} })().then((out) => { process.stdout.write(JSON.stringify(out)); process.exit(0); }, (e) => { process.stdout.write(JSON.stringify({ error: String(e && e.stack || e) })); process.exit(0); });`;
  try {
    return JSON.parse(execFileSync(process.execPath, ['--input-type=commonjs', '-e', script], { encoding: 'utf8', timeout: 30000, env: { ...process.env, NAVIGATION_HISTORY_USER_DATA: userData } }));
  } finally {
    fs.rmSync(userData, { recursive: true, force: true });
  }
}

test("navigationHistory has Electron's methods, answering about a history of one entry as Chromium's controller does", () => {
  const out = probe(`
    const { BrowserWindow, WebContentsView } = require('electron');
    const win = new BrowserWindow({ show: false });
    const view = new WebContentsView();
    const report = (wc) => {
      const h = wc.navigationHistory;
      let restoreEmpty = null;
      try { h.restore({ entries: [] }); } catch (e) { restoreEmpty = e.message; }
      let restoreOut = null;
      try { h.restore({ index: 2, entries: [{ url: 'https://a.test/', title: 'a' }] }); } catch (e) { restoreOut = e.message; }
      return {
        methods: ['canGoBack', 'canGoForward', 'canGoToOffset', 'clear', 'goBack', 'goForward', 'goToIndex', 'goToOffset', 'getActiveIndex', 'length', 'getEntryAtIndex', 'removeEntryAtIndex', 'getAllEntries', 'restore'].filter((m) => typeof h[m] !== 'function'),
        same: wc.navigationHistory === h,
        length: h.length(),
        active: h.getActiveIndex(),
        entry0: h.getEntryAtIndex(0),
        outOfRange: [h.getEntryAtIndex(1), h.getEntryAtIndex(-1)],
        all: h.getAllEntries(),
        removed: h.removeEntryAtIndex(0),
        offsets: [h.canGoToOffset(0), h.canGoToOffset(1), h.canGoToOffset(-1)],
        back: [h.canGoBack(), h.canGoForward()],
        restoreEmpty,
        restoreOut,
      };
    };
    return { window: report(win.webContents), view: report(view.webContents) };
  `);
  assert.equal(out.error, undefined, out.error);
  const invalid = 'Invalid index. Index must be a positive integer and within the bounds of the entries length.';
  // (Before any page: Chromium's initial entry, its address empty, which getAllEntries leaves out (GetHistory).)
  const expected = {
    methods: [],
    same: true,
    length: 1,
    active: 0,
    entry0: { url: '', title: '' },
    outOfRange: [null, null],
    all: [],
    removed: false,
    offsets: [true, false, false],
    back: [false, false],
    restoreEmpty: invalid,
    restoreOut: invalid,
  };
  assert.deepEqual(out.window, expected);
  assert.deepEqual(out.view, expected);
});

const built = (() => {
  try {
    return !!(froglightPath() && enginePath() && bridgePath());
  } catch {
    return false;
  }
})();

test("a view redirected on its first navigation loads its page though did-navigate reads navigationHistory and listeners throw, as Claude's signed-out view", { skip: !built && 'FrogLight, the engine or the JS bridge is not built', timeout: 90000 }, async () => {
  const child = spawn(process.execPath, [path.join(ROOT, 'bin', 'unbound-electron.js'), path.join(__dirname, 'fixtures', 'navigation-history')], {
    env: { ...process.env, UNBOUND_ELECTRON_QUIET: '1', UNBOUND_ELECTRON_FROGLIGHT_ARGS: '["--hidden"]' },
    stdio: ['ignore', 'pipe', 'pipe'],
  });
  let stdout = '';
  let stderr = '';
  child.stdout.on('data', (d) => (stdout += d));
  child.stderr.on('data', (d) => (stderr += d));
  const code = await new Promise((resolve) => {
    const timer = setTimeout(() => {
      child.kill('SIGKILL');
      resolve('timeout');
    }, 80000);
    child.on('exit', (c) => {
      clearTimeout(timer);
      resolve(c);
    });
  });
  const line = stdout.split('\n').find((l) => l.startsWith('HISTORY '));
  assert.ok(line, `no report (exit ${code})\n${stdout}\n${stderr.slice(-4000)}`);
  const out = JSON.parse(line.slice('HISTORY '.length));
  assert.equal(out.timedOut, undefined, `the page never loaded: ${JSON.stringify(out)}\n${stderr.slice(-4000)}`);
  const login = out.base + '/login';
  assert.equal(out.loadURL, 'resolved');
  assert.equal(out.page.href, login, "the view's page ran, at the address it was redirected to");
  assert.deepEqual(out.events, ['did-start-navigation', 'did-redirect-navigation', 'did-navigate', 'dom-ready', 'did-finish-load']);
  // (At did-navigate the entry is the page committed: Chromium's initial entry is replaced by the first navigation.)
  assert.equal(out.first.url, login);
  assert.equal(typeof out.first.title, 'string');
  assert.equal(out.removed, false, 'the active entry is never removed');
  assert.deepEqual(out.after, { length: 1, active: 0, all: [login], outOfRange: [null, null], same: true });
  assert.deepEqual(out.uncaught.sort(), ['a listener of did-navigate threw', 'a listener of dom-ready threw']);
});
