'use strict';
// Electron's WebContentsView always has a WebContents: the one it is given, or a new one from its webPreferences.
// Claude's desktop app keys a WeakMap on `new WebContentsView({ webPreferences }).webContents` as soon as it makes
// one, and stopped there ("Invalid value used as weak map key") while unbound gave it null.
const test = require('node:test');
const assert = require('node:assert/strict');
const path = require('node:path');
const { execFileSync } = require('node:child_process');

const REGISTER = path.join(__dirname, '..', 'lib', 'register.cjs');

/** `body` run in a main process of its own (no window is loaded, so no FrogLight starts). */
function probe(body) {
  const script = `require(${JSON.stringify(REGISTER)}).register({ kind: 'main' });
process.emitWarning = () => {};
(async () => { ${body} })().then((out) => { process.stdout.write(JSON.stringify(out)); process.exit(0); }, (e) => { process.stdout.write(JSON.stringify({ error: String(e && e.stack || e) })); process.exit(0); });`;
  return JSON.parse(execFileSync(process.execPath, ['--input-type=commonjs', '-e', script], { encoding: 'utf8', timeout: 20000 }));
}

test('a WebContentsView made from webPreferences has a WebContents of its own, as in Electron', () => {
  const out = probe(`
    const { WebContentsView, WebContents, webContents } = require('electron');
    const a = new WebContentsView({ webPreferences: { sandbox: true } });
    const b = new WebContentsView();
    const keys = new WeakMap();
    keys.set(a.webContents, 'a');
    keys.set(b.webContents, 'b');
    return {
      ids: [typeof a.webContents.id, typeof b.webContents.id],
      distinct: a.webContents !== b.webContents && a.webContents.id !== b.webContents.id,
      weakMap: [keys.get(a.webContents), keys.get(b.webContents)],
      listed: webContents.getAllWebContents().includes(a.webContents) && webContents.fromId(a.webContents.id) === a.webContents,
      api: ['loadURL', 'send', 'on', 'executeJavaScript'].every((m) => typeof a.webContents[m] === 'function'),
    };`);
  assert.equal(out.error, undefined, out.error);
  assert.deepEqual(out.ids, ['number', 'number']);
  assert.equal(out.distinct, true);
  assert.deepEqual(out.weakMap, ['a', 'b']);
  assert.equal(out.listed, true, 'webContents.getAllWebContents and fromId know the view’s contents');
  assert.equal(out.api, true);
});

test('a view’s page host is none of the app’s windows: getAllWindows, browser-window-created, window-all-closed', () => {
  const out = probe(`
    const { app, BrowserWindow, WebContentsView } = require('electron');
    const created = [];
    app.on('browser-window-created', (_e, w) => created.push(w.id));
    let allClosed = 0;
    app.on('window-all-closed', () => allClosed++);
    const win = new BrowserWindow({ show: false });
    const view = new WebContentsView({ webPreferences: {} });
    win.contentView.addChildView(view);
    await new Promise((r) => setImmediate(r));
    const before = BrowserWindow.getAllWindows().map((w) => w.id);
    win.destroy();
    await new Promise((r) => setImmediate(r));
    return { before, winId: win.id, created, allClosed, after: BrowserWindow.getAllWindows().length, viewAlive: !view.webContents.isDestroyed() };`);
  assert.equal(out.error, undefined, out.error);
  assert.deepEqual(out.before, [out.winId]);
  assert.deepEqual(out.created, [out.winId]);
  assert.equal(out.allClosed, 1, 'the last window going is the last window, a view’s page host left aside');
  assert.equal(out.after, 0);
  assert.equal(out.viewAlive, true, 'a view’s contents outlive the window, as Electron’s do until closed');
});

test('win.contentView is one WebContentsView of the window’s own contents; views move between parents', () => {
  const out = probe(`
    const { BrowserWindow, WebContentsView, View } = require('electron');
    const win = new BrowserWindow({ show: false, width: 640, height: 480 });
    const root = win.contentView;
    const view = new WebContentsView({ webPreferences: {} });
    const box = new View();
    const lost = BrowserWindow.fromWebContents(view.webContents);
    root.addChildView(box);
    box.addChildView(view);
    const found = BrowserWindow.fromWebContents(view.webContents) === win && view.webContents.getOwnerBrowserWindow() === win;
    const copy = root.children;
    copy.pop();
    root.addChildView(view, 0);
    let bounds = 0;
    view.on('bounds-changed', () => bounds++);
    view.setBounds({ x: 1.4, y: 2, width: 300.6, height: 200 });
    view.setBounds({ x: 1, y: 2, width: 301, height: 200 });
    view.setVisible(false);
    let typeError = null;
    try { root.addChildView({}); } catch (e) { typeError = e.constructor.name; }
    return {
      same: win.contentView === root && win.getContentView() === root,
      isView: root instanceof WebContentsView && root.webContents === win.webContents,
      rootSize: [root.getBounds().width, root.getBounds().height],
      ownWindow: BrowserWindow.fromWebContents(win.webContents) === win,
      lost, found,
      childrenCopy: root.children.length,
      order: root.children.map((v) => (v === view ? 'view' : v === box ? 'box' : '?')),
      boxChildren: box.children.length,
      bounds: view.getBounds(), boundsEvents: bounds,
      visible: view.getVisible(),
      typeError,
    };`);
  assert.equal(out.error, undefined, out.error);
  assert.equal(out.same, true, 'the same root view each time');
  assert.equal(out.isView, true);
  assert.deepEqual(out.rootSize, [640, 480]);
  assert.equal(out.ownWindow, true);
  assert.equal(out.lost, null, 'a view in no window has no window');
  assert.equal(out.found, true, 'a view’s contents belong to the window the view is in');
  assert.equal(out.childrenCopy, 2, 'children is a copy');
  assert.deepEqual(out.order, ['view', 'box'], 'a view added again is moved, at its index');
  assert.equal(out.boxChildren, 0);
  assert.deepEqual(out.bounds, { x: 1, y: 2, width: 301, height: 200 });
  assert.equal(out.boundsEvents, 1, 'bounds-changed when they change, once');
  assert.equal(out.visible, false);
  assert.equal(out.typeError, 'TypeError');
});
