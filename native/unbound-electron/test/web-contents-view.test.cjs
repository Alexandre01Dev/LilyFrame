'use strict';
// Electron's WebContentsView always has a WebContents: the one it is given, or a new one from its webPreferences.
// Claude's desktop app keys a WeakMap on `new WebContentsView({ webPreferences }).webContents` as soon as it makes
// one, and stopped there ("Invalid value used as weak map key") while unbound gave it null.
const test = require('node:test');
const assert = require('node:assert/strict');
const path = require('node:path');
const { probe } = require('./helpers.cjs');

const REGISTER = path.join(__dirname, '..', 'lib', 'register.cjs');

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

// ---- A view's page drawn in the window it is in (a FrogLight stand-in, test/fixtures/fake-froglight.cjs) ----

const fs = require('node:fs');
const os = require('node:os');
const { spawn } = require('node:child_process');

const FAKE = path.join(__dirname, 'fixtures', 'fake-froglight.cjs');
/** False where a script may be started as a program; else why not. */
const noFake = process.platform === 'win32' && 'Windows starts no script as a program, and the stand-in for FrogLight is one';

/**
 * `body` run in a main process whose windows are fake FrogLights, which write what they are told to a log: the body
 * reads it with `log()` and waits for a line with `until(pred)`. Its folders (`dir`) are a temporary one of its own,
 * the app's userData included. `views`: where a view's page runs, `inprocess` (drawn in its window's FrogLight, the
 * way off macOS) or `remote` (a page host of its own, which its window shows: macOS's); `env`, more of its environment.
 */
async function withFakeFrogLight(body, { views = 'inprocess', env: more = {} } = {}) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'unbound-views-'));
  const logFile = path.join(dir, 'froglight.log');
  const script = `require(${JSON.stringify(REGISTER)}).register({ kind: 'main' });
process.emitWarning = () => {};
const fs = require('node:fs');
const path = require('node:path');
const dir = ${JSON.stringify(dir)};
require('electron').app.setPath('userData', path.join(dir, 'user-data'));
const log = () => { try { return fs.readFileSync(${JSON.stringify(logFile)}, 'utf8').split('\\n').filter(Boolean).map((l) => JSON.parse(l)); } catch { return []; } };
const until = async (pred, what) => {
  for (let i = 0; i < 400; i++) { const hit = log().filter(pred); if (hit.length) return hit[hit.length - 1]; await new Promise((r) => setTimeout(r, 10)); }
  throw new Error('never: ' + what + '\\n' + log().map((l) => JSON.stringify(l)).join('\\n'));
};
const settle = () => new Promise((r) => setTimeout(r, 60));
(async () => { ${body} })().then((out) => { process.stdout.write(JSON.stringify(out)); process.exit(0); }, (e) => { process.stdout.write(JSON.stringify({ error: String(e && e.stack || e) })); process.exit(0); });`;
  const env = { ...process.env, UNBOUND_ELECTRON_FROGLIGHT: FAKE, FAKE_FROGLIGHT_LOG: logFile, PATH: `${path.dirname(process.execPath)}${path.delimiter}${process.env.PATH || ''}` };
  delete env.UNBOUND_ELECTRON_FROGLIGHT_ARGS;
  delete env.FAKE_FROGLIGHT_NO_REMOTE;
  if (views === 'inprocess') env.UNBOUND_ELECTRON_VIEWS = 'inprocess';
  else delete env.UNBOUND_ELECTRON_VIEWS;
  Object.assign(env, more);
  try {
    const child = spawn(process.execPath, ['--input-type=commonjs', '-e', script], { env, cwd: dir, stdio: ['ignore', 'pipe', 'pipe'] });
    let out = '';
    let err = '';
    child.stdout.on('data', (d) => (out += d));
    child.stderr.on('data', (d) => (err += d));
    const code = await new Promise((resolve) => {
      const timer = setTimeout(() => (child.kill('SIGKILL'), resolve('timeout')), 30000);
      child.on('exit', (c) => (clearTimeout(timer), resolve(c)));
    });
    assert.ok(out, `no output (exit ${code})\n${err}`);
    return JSON.parse(out);
  } finally {
    // (The fake FrogLights it started may still be writing their logs there as they end.)
    fs.rmSync(dir, { recursive: true, force: true, maxRetries: 20, retryDelay: 50 });
  }
}

/** Two pages of their own, a preload each, in the probe's folder. */
const TWO_PAGES = `
  for (const name of ['a', 'b', 'c']) {
    fs.writeFileSync(path.join(dir, name + '.html'), '<!doctype html><p>' + name + '</p>');
    fs.writeFileSync(path.join(dir, 'preload-' + name + '.js'), '// PRELOAD-MARK-' + name + '\\n');
  }
  const { app, BrowserWindow, WebContentsView, ipcMain } = require('electron');
  app._emitReady(); // (no main module here to be loaded)
  const ready = [];
  ipcMain.on('page-ready', (e, id) => ready.push({ sender: e.sender.id, id }));
  const view = (name) => new WebContentsView({ webPreferences: { preload: path.join(dir, 'preload-' + name + '.js') } });
`;

test('a view’s corners rounded (setBorderRadius): told with its place, once a change, and no more once square again', { skip: noFake }, async () => {
  const out = await withFakeFrogLight(`${TWO_PAGES}
    const win = new BrowserWindow({ width: 800, height: 600, show: false });
    const a = view('a');
    win.contentView.addChildView(a);
    a.setBounds({ x: 8, y: 8, width: 400, height: 500 });
    await a.webContents.loadFile(path.join(dir, 'a.html'));
    const layouts = () => log().filter((l) => l.kind === 'command' && l.cmd.op === 'viewLayout' && l.cmd.views.length === 1);
    await until((l) => l.kind === 'command' && l.cmd.op === 'viewLayout' && l.cmd.views.length === 1, 'laid out');
    await settle();
    const square = 'radius' in layouts().at(-1).cmd.views[0];
    a.setBorderRadius(12);
    const round = await until((l) => l.kind === 'command' && l.cmd.op === 'viewLayout' && l.cmd.views.some((v) => v.radius === 12), 'rounded');
    await settle();
    const count = layouts().length;
    a.setBorderRadius(12);
    await settle();
    const again = layouts().length - count;
    a.setBorderRadius(-3);
    await settle();
    const { x, y, width, height, radius } = round.cmd.views[0];
    return { square, round: { x, y, width, height, radius }, again, last: 'radius' in layouts().at(-1).cmd.views[0], changed: layouts().length > count };`);
  assert.equal(out.error, undefined, out.error);
  assert.deepEqual(out, { square: false, round: { x: 8, y: 8, width: 400, height: 500, radius: 12 }, again: 0, last: false, changed: true });
});

test('a view turned in depth, faded, moved in a while (setTransform, View.animate): told to its window once, flat again with null', { skip: noFake }, async () => {
  const out = await withFakeFrogLight(`${TWO_PAGES}
    const { View } = require('electron');
    const win = new BrowserWindow({ width: 800, height: 600, show: false });
    const a = view('a');
    win.contentView.addChildView(a);
    a.setBounds({ x: 0, y: 0, width: 400, height: 500 });
    await a.webContents.loadFile(path.join(dir, 'a.html'));
    const layouts = () => log().filter((l) => l.kind === 'command' && l.cmd.op === 'viewLayout' && l.cmd.views.length === 1).map((l) => l.cmd);
    await until((l) => l.kind === 'command' && l.cmd.op === 'viewLayout' && l.cmd.views.length === 1, 'laid out');
    await settle();
    const flat = layouts().at(-1);
    const turn = [0.8, 0, -0.6, 0.0015, 0, 1, 0, 0, 0.6, 0, 0.8, -0.002, 0, 0, 0, 1];
    const said = View.animate(0.3, () => (a.setTransform(turn, { opacity: 0.5 }), a.setBounds({ x: 40, y: 0, width: 400, height: 500 }), 'done'));
    await settle();
    const turned = layouts().at(-1);
    a.setTransform(null);
    await settle();
    const back = layouts().at(-1);
    let refused = '';
    try { a.setTransform([1, 2, 3]); } catch (e) { refused = e.name; }
    return {
      flat: ['transform' in flat.views[0], 'opacity' in flat.views[0], 'over' in flat], said,
      turned: [turned.views[0].transform, turned.views[0].opacity, turned.views[0].x, turned.over],
      back: ['transform' in back.views[0], 'opacity' in back.views[0], 'over' in back], refused,
    };`);
  assert.equal(out.error, undefined, out.error);
  assert.deepEqual(out, {
    flat: [false, false, false], said: 'done',
    turned: [[0.8, 0, -0.6, 0.0015, 0, 1, 0, 0, 0.6, 0, 0.8, -0.002, 0, 0, 0, 1], 0.5, 40, 0.3],
    back: [false, false, false], refused: 'TypeError',
  });
});

test('a plain View that shows what a page shows (setMirror): told with the page it is of, no more with null', { skip: noFake }, async () => {
  const out = await withFakeFrogLight(`${TWO_PAGES}
    const { View } = require('electron');
    const win = new BrowserWindow({ width: 800, height: 600, show: false });
    const a = view('a');
    const side = new View();
    win.contentView.addChildView(side);
    win.contentView.addChildView(a);
    for (const v of [a, side]) v.setBounds({ x: 0, y: 0, width: 400, height: 500 });
    await a.webContents.loadFile(path.join(dir, 'a.html'));
    const last = () => log().filter((l) => l.kind === 'command' && l.cmd.op === 'viewLayout').at(-1).cmd.views;
    await settle();
    const none = last().length;
    side.setMirror(a, { light: 0.6 });
    await settle();
    const [first, page] = last();
    side.setMirror(null);
    await settle();
    let refused = '';
    try { side.setMirror(side); } catch (e) { refused = e.name; }
    return { none, plain: first.plain, light: first.mirror.light, same: first.mirror.id === page.id, page: 'mirror' in page, after: last().length, refused };`);
  assert.equal(out.error, undefined, out.error);
  assert.deepEqual(out, { none: 1, plain: true, light: 0.6, same: true, page: false, after: 1, refused: 'TypeError' });
});

test('the things of a page, one by one (take): each has a view of its own over the page, turned as it, until given back', { skip: noFake }, async () => {
  const out = await withFakeFrogLight(`${TWO_PAGES}
    const win = new BrowserWindow({ width: 800, height: 600, show: false });
    const a = view('a');
    const over = view('b');
    win.contentView.addChildView(a);
    win.contentView.addChildView(over);
    a.setBounds({ x: 100, y: 0, width: 400, height: 500 });
    await a.webContents.loadFile(path.join(dir, 'a.html'));
    const asked = [];
    let page = [{ id: 1, kind: 'button' }, { id: 2, kind: 'text' }, { id: 3, kind: 'picture' }];
    a.webContents.executeJavaScript = async (code) => {
      const ask = JSON.parse(code.slice(code.lastIndexOf('})(') + 3, -1));
      asked.push(ask);
      return ask.do === 'list' ? page : (ask.apart || []).filter((id) => id !== 9);
    };
    const last = () => log().filter((l) => l.kind === 'command' && l.cmd.op === 'viewLayout').at(-1).cmd.views;
    const turn = [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1];
    a.setTransform(turn);
    const taken = await a.take((thing) => thing.kind === 'text' ? 'hide' : thing.kind !== 'field');
    taken[1].setBounds({ x: 0, y: -20, width: 0, height: 0 });
    await settle();
    const first = last();
    // Asked again: one gone, one new, one the page could not give.
    page = [{ id: 1, kind: 'button' }, { id: 4, kind: 'button' }, { id: 9, kind: 'button' }];
    const again = await a.take('button');
    await settle();
    const second = last();
    await a.giveBack([again[1]]);
    await a.giveBack();
    await settle();
    return {
      things: taken.map((l) => l.thing.id), order: win.contentView.children.indexOf(over), first: first.map((v) => [!!v.plain, v.mirror ? v.mirror.part : null, v.y, v.clip.width, 'transform' in v]),
      same: again[0] === taken[0], again: again.map((l) => l.thing.id), second: second.map((v) => (v.mirror ? v.mirror.part : null)), asked, after: last().length,
    };`);
  assert.equal(out.error, undefined, out.error);
  assert.deepEqual(out, {
    things: [1, 3], order: 1, first: [[false, null, 0, 400, true], [true, 1, 0, 800, true], [true, 3, -20, 800, true]],
    same: true, again: [1, 4], second: [null, 1, 4], after: 1,
    asked: [
      { do: 'list', select: '' }, { do: 'give', apart: [1, 2, 3], back: [] },
      { do: 'list', select: 'button' }, { do: 'give', apart: [1, 4, 9], back: [2, 3] },
      { do: 'give', back: [4] }, { do: 'give', back: 'all' },
    ],
  });
});

test('two WebContentsViews side by side: each page opened in the window’s FrogLight, laid out, with its own preload and IPC', { skip: noFake }, async () => {
  const out = await withFakeFrogLight(`${TWO_PAGES}
    const win = new BrowserWindow({ width: 800, height: 600, show: false });
    const a = view('a');
    const b = view('b');
    win.contentView.addChildView(a);
    win.contentView.addChildView(b);
    a.setBounds({ x: 0, y: 0, width: 400, height: 600 });
    b.setBounds({ x: 400, y: 0, width: 400, height: 600 });
    await Promise.all([a.webContents.loadFile(path.join(dir, 'a.html')), b.webContents.loadFile(path.join(dir, 'b.html'))]);
    const [ha, hb] = [a.webContents._win.id, b.webContents._win.id];
    await until((l) => l.kind === 'init' && l.page === hb, 'b’s page link');
    await settle();
    const firstLayout = await until((l) => l.kind === 'command' && l.cmd.op === 'viewLayout' && l.cmd.views.length === 2, 'both laid out');
    // One moved and resized: laid out again.
    b.setBounds({ x: 420, y: 20, width: 300, height: 200 });
    const moved = await until((l) => l.kind === 'command' && l.cmd.op === 'viewLayout' && l.cmd.views.some((v) => v.id === hb && v.x === 420), 'b moved');
    const pids = [a.webContents.getProcessId(), b.webContents.getProcessId(), win.webContents.getProcessId()];
    const focused = BrowserWindow.getFocusedWindow();
    const all = log();
    return {
      ha, hb, aId: a.webContents.id, bId: b.webContents.id, winId: win.id,
      spawns: all.filter((l) => l.kind === 'spawn').map((l) => ({ window: l.window, site: path.basename(l.site) })),
      opened: all.filter((l) => l.kind === 'command' && l.cmd.op === 'viewPage').map((l) => ({ window: l.window, id: l.cmd.id, page: path.basename(l.cmd.page), size: [l.cmd.width, l.cmd.height] })),
      inits: Object.fromEntries(all.filter((l) => l.kind === 'init').map((l) => [l.page, l.marks])),
      firstLayout: firstLayout.cmd.views.map(({ id, x, y, width, height, clip, visible }) => ({ id, x, y, width, height, clip, visible })),
      moved: moved.cmd.views.find((v) => v.id === hb),
      ready: ready.filter((r) => r.id !== win.id),
      pids, samePid: pids.every((p) => p === pids[2] && p > 0),
      focused: focused ? focused.id : null,
    };`);
  assert.equal(out.error, undefined, out.error);
  // The window's FrogLight alone, on a page of its own (the app loaded none in the window), not one per view.
  assert.deepEqual(out.spawns, [{ window: out.winId, site: 'blank' }]);
  assert.deepEqual(
    out.opened.sort((x, y) => x.id - y.id),
    [
      { window: out.winId, id: out.ha, page: 'a.html', size: [400, 600] },
      { window: out.winId, id: out.hb, page: 'b.html', size: [400, 600] },
    ],
  );
  assert.deepEqual(out.inits[out.ha], ['PRELOAD-MARK-a'], 'a’s page given its own preload');
  assert.deepEqual(out.inits[out.hb], ['PRELOAD-MARK-b']);
  assert.deepEqual(out.inits[out.winId], [], 'the window’s blank page runs none of the views’ preloads');
  assert.deepEqual(out.firstLayout, [
    { id: out.ha, x: 0, y: 0, width: 400, height: 600, clip: { x: 0, y: 0, width: 400, height: 600 }, visible: true },
    { id: out.hb, x: 400, y: 0, width: 400, height: 600, clip: { x: 400, y: 0, width: 400, height: 600 }, visible: true },
  ]);
  assert.deepEqual([out.moved.x, out.moved.y, out.moved.width, out.moved.height], [420, 20, 300, 200]);
  // Each page's IPC on its own link: the main process hears it from that view's contents.
  assert.deepEqual(
    out.ready.sort((x, y) => x.id - y.id),
    [
      { sender: out.aId, id: out.ha },
      { sender: out.bId, id: out.hb },
    ],
  );
  assert.equal(out.samePid, true, `a view's page runs in its window's process: ${out.pids}`);
  assert.equal(out.focused, out.winId, 'a view’s page focused is its webContents’ focus, not a window of its own');
});

test('views laid out as the tree paints: nested bounds, clips, hidden parents, removed views; a view loaded before it is in a window moves there', { skip: noFake }, async () => {
  const out = await withFakeFrogLight(`${TWO_PAGES}
    const { View } = require('electron');
    const win = new BrowserWindow({ width: 800, height: 600, show: false });
    const box = new View();
    box.setBounds({ x: 100, y: 50, width: 300, height: 200 });
    win.contentView.addChildView(box);
    const a = view('a');
    box.addChildView(a);
    a.setBounds({ x: 50, y: 20, width: 400, height: 100 });
    a.setBackgroundColor('#80112233');
    await a.webContents.loadFile(path.join(dir, 'a.html'));
    const ha = a.webContents._win.id;
    const nested = await until((l) => l.kind === 'command' && l.cmd.op === 'viewLayout' && l.cmd.views.length === 1, 'a laid out');
    // c loaded in no window: a hidden FrogLight of its own; put in the window, it moves there.
    const c = view('c');
    await c.webContents.loadFile(path.join(dir, 'c.html'));
    const hc = c.webContents._win.id;
    await until((l) => l.kind === 'init' && l.page === hc, 'c in its own window');
    const alonePid = c.webContents.getProcessId();
    win.contentView.addChildView(c);
    c.setBounds({ x: 0, y: 300, width: 200, height: 100 });
    await until((l) => l.kind === 'command' && l.cmd.op === 'viewPage' && l.cmd.id === hc, 'c opened in the window');
    await until((l) => l.kind === 'init' && l.page === hc && l.window !== hc, 'c’s page link from the window');
    const killed = await until((l) => l.kind === 'killed' && l.window === hc, 'c’s own FrogLight ended');
    // The box hidden: a with it. Then a taken out of the window: no longer laid out.
    box.setVisible(false);
    const hidden = await until((l) => l.kind === 'command' && l.cmd.op === 'viewLayout' && l.cmd.views.some((v) => v.id === ha && !v.visible), 'a hidden with its parent');
    box.removeChildView(a);
    const removed = await until((l) => l.kind === 'command' && l.cmd.op === 'viewLayout' && !l.cmd.views.some((v) => v.id === ha), 'a removed');
    const all = log();
    return {
      winId: win.id, ha, hc, alonePid, killedPid: killed.pid,
      cPid: c.webContents.getProcessId(), winPid: win.webContents.getProcessId(),
      nested: nested.cmd.views[0],
      hidden: hidden.cmd.views.find((v) => v.id === ha).visible,
      removed: removed.cmd.views.map((v) => v.id),
      drops: all.filter((l) => l.kind === 'command' && l.cmd.op === 'viewPageDrop').map((l) => l.cmd.id),
    };`);
  assert.equal(out.error, undefined, out.error);
  // A view's bounds are its parent's coordinates; what its parents leave of it is its clip.
  assert.deepEqual(out.nested, {
    id: out.ha,
    x: 150,
    y: 70,
    width: 400,
    height: 100,
    clip: { x: 150, y: 70, width: 250, height: 100 },
    visible: true,
    background: '#80112233',
  });
  assert.equal(out.killedPid, out.alonePid, 'the hidden FrogLight c ran in ended when c moved into the window');
  assert.equal(out.cPid, out.winPid, 'c now runs in the window’s FrogLight');
  assert.equal(out.hidden, false);
  assert.deepEqual(out.removed, [out.hc], 'a view taken out of the window is laid out no more');
  assert.deepEqual(out.drops, [], 'its page stays in the window’s FrogLight, hidden (shown again without a reload)');
});

test('a window resized lays its views out again: its root view fills it', { skip: noFake }, async () => {
  const out = await withFakeFrogLight(`${TWO_PAGES}
    const win = new BrowserWindow({ width: 800, height: 600, show: false });
    const a = view('a');
    win.contentView.addChildView(a);
    a.setBounds({ x: 600, y: 0, width: 400, height: 600 });
    await a.webContents.loadFile(path.join(dir, 'a.html'));
    const ha = a.webContents._win.id;
    const before = await until((l) => l.kind === 'command' && l.cmd.op === 'viewLayout' && l.cmd.views.length === 1, 'a laid out');
    let rootChanged = 0;
    win.contentView.on('bounds-changed', () => rootChanged++);
    win._windowEvent({ ev: 'resize', bounds: { x: 0, y: 0, width: 1000, height: 700 } });
    const after = await until((l) => l.kind === 'command' && l.cmd.op === 'viewLayout' && l.cmd.views[0].clip.width === 400, 'laid out again');
    return { before: before.cmd.views[0].clip, after: after.cmd.views[0].clip, root: win.contentView.getBounds(), rootChanged };`);
  assert.equal(out.error, undefined, out.error);
  assert.deepEqual(out.before, { x: 600, y: 0, width: 200, height: 600 }, 'the window’s edge clips the view');
  assert.deepEqual(out.after, { x: 600, y: 0, width: 400, height: 600 });
  assert.deepEqual(out.root, { x: 0, y: 0, width: 1000, height: 700 });
  assert.equal(out.rootChanged, 1);
});

test('two windows loading in the same turn both connect (the link’s server listening before either is started)', { skip: noFake }, async () => {
  const out = await withFakeFrogLight(`${TWO_PAGES}
    const one = new BrowserWindow({ width: 300, height: 200, show: false });
    const two = new BrowserWindow({ width: 300, height: 200, show: false });
    await Promise.all([one.loadFile(path.join(dir, 'a.html')), two.loadFile(path.join(dir, 'b.html'))]);
    const all = log();
    return { ids: [one.id, two.id], inits: all.filter((l) => l.kind === 'init').map((l) => l.page).sort(), errors: all.filter((l) => l.kind === 'link-error') };`);
  assert.equal(out.error, undefined, out.error);
  assert.deepEqual(out.errors, []);
  assert.deepEqual(out.inits, out.ids);
});

// A page's navigator.userAgent is its webContents' user agent in Electron (a Chromium renderer takes its frame's at
// commit): the window is told it in INIT, for its own page and for each view's page, each its own (the one set on it,
// else its session's).
test('each page is told its own webContents’ user agent: the one set on it, else its session’s', { skip: noFake }, async () => {
  const out = await withFakeFrogLight(`${TWO_PAGES}
    const { session } = require('electron');
    session.defaultSession.setUserAgent('Session/2.0 (shared)');
    const win = new BrowserWindow({ width: 600, height: 400, show: false });
    win.webContents.setUserAgent('Window/1.0 (own)');
    const a = view('a');
    win.contentView.addChildView(a);
    a.setBounds({ x: 0, y: 0, width: 300, height: 400 });
    await win.loadFile(path.join(dir, 'b.html'));
    await a.webContents.loadFile(path.join(dir, 'a.html'));
    const ha = a.webContents.id;
    await until((l) => l.kind === 'init' && l.page === ha, 'a’s page link');
    const inits = log().filter((l) => l.kind === 'init');
    return { win: inits.find((l) => l.page === win.id).userAgent, view: inits.find((l) => l.page === ha).userAgent };`);
  assert.equal(out.error, undefined, out.error);
  assert.equal(out.win, 'Window/1.0 (own)', 'the window’s page: the user agent set on its webContents');
  assert.equal(out.view, 'Session/2.0 (shared)', 'a view’s page: its session’s, none set on it');
});

// ---- A view's page in a page host of its own, for its contents' whole life, its frames shown by its view's window
// (macOS: FrogLight's view_out.rs and view_surface.rs) ----

const remoteOnly = noFake || process.platform !== 'darwin' && 'page hosts shown by their windows are macOS only';

test('a view’s page runs in a page host of its own for its contents’ whole life: put in a window, moved to another, its window navigating', { skip: remoteOnly }, async () => {
  const out = await withFakeFrogLight(`${TWO_PAGES}
    const one = new BrowserWindow({ width: 600, height: 400, show: false });
    const two = new BrowserWindow({ width: 600, height: 400, show: false });
    const a = view('a');
    // Loaded in no window: its page host started, with the socket its windows connect to.
    await a.webContents.loadFile(path.join(dir, 'a.html'));
    const ha = a.webContents._win.id;
    const host = await until((l) => l.kind === 'spawn' && l.window === ha, 'a’s page host');
    await until((l) => l.kind === 'init' && l.page === ha, 'a’s page loaded');
    const hostPid = a.webContents.getProcessId();
    // Put in a window: that window shows it (viewRemote, once both are linked), the page host goes on.
    one.contentView.addChildView(a);
    a.setBounds({ x: 10, y: 20, width: 300, height: 200 });
    await until((l) => l.kind === 'command' && l.window === one.id && l.cmd.op === 'viewRemote', 'shown in one');
    await until((l) => l.kind === 'command' && l.window === one.id && l.cmd.op === 'viewLayout' && l.cmd.views.some((v) => v.id === ha), 'laid out in one');
    const inOne = { pid: a.webContents.getProcessId(), window: BrowserWindow.fromWebContents(a.webContents) === one };
    // Moved to another window: the first lets go, the second shows it.
    two.contentView.addChildView(a);
    await until((l) => l.kind === 'command' && l.window === two.id && l.cmd.op === 'viewRemote', 'shown in two');
    await until((l) => l.kind === 'command' && l.window === one.id && l.cmd.op === 'viewPageDrop' && l.cmd.id === ha, 'let go by one');
    // The window's own page navigates (its FrogLight started again): the new one shows the view again.
    await two.loadFile(path.join(dir, 'b.html'));
    await until((l) => l.kind === 'command' && l.window === two.id && l.cmd.op === 'viewRemote' && log().filter((m) => m.kind === 'spawn' && m.window === two.id).length === 2, 'shown again after two navigated');
    await settle();
    const all = log();
    return {
      ha, oneId: one.id, twoId: two.id, hostPid, inOne,
      hostSpawns: all.filter((l) => l.kind === 'spawn' && l.window === ha).length,
      hostViewOut: host.viewOut, hostArgv: host.argv,
      windowArgv: all.find((l) => l.kind === 'spawn' && l.window === one.id).argv,
      hostKilled: all.some((l) => l.kind === 'killed' && l.window === ha),
      remotes: all.filter((l) => l.kind === 'command' && l.cmd.op === 'viewRemote').map((l) => ({ window: l.window, id: l.cmd.id, socket: l.cmd.socket })),
      viewPages: all.filter((l) => l.kind === 'command' && l.cmd.op === 'viewPage').length,
      inits: all.filter((l) => l.kind === 'init' && l.page === ha).length,
      pidNow: a.webContents.getProcessId(), twoPid: two.webContents.getProcessId(),
      windowNow: BrowserWindow.fromWebContents(a.webContents) === two,
    };`, { views: 'remote', env: { UNBOUND_ELECTRON_FROGLIGHT_ARGS: JSON.stringify(['--wait', '1']) } });
  assert.equal(out.error, undefined, out.error);
  assert.equal(out.hostSpawns, 1, 'one page host for the view’s whole life');
  assert.equal(out.hostKilled, false, 'never ended by a move or a navigation');
  assert.equal(out.inits, 1, 'its page loaded once: what it holds goes on');
  assert.match(out.hostViewOut, /view-[\d-]+\.sock$/);
  assert.ok(!out.hostArgv.includes('--wait'), `the app’s windows’ arguments (a capture’s) are not a page host’s: ${out.hostArgv}`);
  assert.ok(out.windowArgv.includes('--wait'), 'a window is given them');
  assert.deepEqual(out.remotes, [
    { window: out.oneId, id: out.ha, socket: out.hostViewOut },
    { window: out.twoId, id: out.ha, socket: out.hostViewOut },
    { window: out.twoId, id: out.ha, socket: out.hostViewOut },
  ], 'each window shows it once a link, the socket its page host listens at');
  assert.equal(out.viewPages, 0, 'never drawn by a window itself');
  assert.equal(out.inOne.window, true);
  assert.equal(out.inOne.pid, out.hostPid, 'getProcessId: the page host’s, as a renderer’s');
  assert.equal(out.pidNow, out.hostPid);
  assert.notEqual(out.pidNow, out.twoPid, 'not the window’s');
  assert.equal(out.windowNow, true);
});

test('a window is told which of its views are of one session, a private one’s a session apart', { skip: remoteOnly }, async () => {
  const out = await withFakeFrogLight(`${TWO_PAGES}
    const win = new BrowserWindow({ width: 600, height: 400, show: false });
    const ids = [];
    for (const partition of [undefined, undefined, 'private-1']) {
      const v = new WebContentsView({ webPreferences: partition ? { partition } : {} });
      win.contentView.addChildView(v);
      v.setBounds({ x: 0, y: 0, width: 300, height: 400 });
      await v.webContents.loadFile(path.join(dir, 'a.html'));
      ids.push(v.webContents._win.id);
    }
    const told = (id) => log().find((l) => l.kind === 'command' && l.cmd.op === 'viewRemote' && l.cmd.id === id);
    for (const id of ids) await until((l) => l.kind === 'command' && l.cmd.op === 'viewRemote' && l.cmd.id === id, 'view ' + id + ' shown');
    return { sessions: ids.map((id) => told(id).cmd.session) };`, { views: 'remote' });
  assert.equal(out.error, undefined, out.error);
  const [a, b, apart] = out.sessions;
  assert.ok(Number.isInteger(a) && a > 0, `a number: ${out.sessions}`);
  assert.equal(b, a, 'two tabs of one profile');
  assert.ok(Number.isInteger(apart) && apart !== a, 'a private window’s');
});

test('a window that cannot show page hosts (view-remote-failed) draws its views’ pages itself, as off macOS', { skip: remoteOnly }, async () => {
  const out = await withFakeFrogLight(`${TWO_PAGES}
    const win = new BrowserWindow({ width: 600, height: 400, show: false });
    const a = view('a');
    win.contentView.addChildView(a);
    a.setBounds({ x: 0, y: 0, width: 300, height: 400 });
    await a.webContents.loadFile(path.join(dir, 'a.html'));
    const ha = a.webContents._win.id;
    await until((l) => l.kind === 'command' && l.cmd.op === 'viewRemote' && l.cmd.id === ha, 'shown remotely first');
    await until((l) => l.kind === 'command' && l.cmd.op === 'viewPage' && l.cmd.id === ha, 'then drawn by the window');
    await until((l) => l.kind === 'killed' && l.window === ha, 'its page host ended');
    // Another view put in that window: drawn there from the start.
    const b = view('b');
    win.contentView.addChildView(b);
    b.setBounds({ x: 300, y: 0, width: 300, height: 400 });
    await b.webContents.loadFile(path.join(dir, 'b.html'));
    const hb = b.webContents._win.id;
    await until((l) => l.kind === 'command' && l.cmd.op === 'viewPage' && l.cmd.id === hb, 'b drawn by the window');
    await settle();
    const all = log();
    return {
      ha, hb, winId: win.id,
      bRemote: all.some((l) => l.kind === 'command' && l.cmd.op === 'viewRemote' && l.cmd.id === hb),
      bHost: all.some((l) => l.kind === 'spawn' && l.window === hb),
      pids: [a.webContents.getProcessId(), b.webContents.getProcessId(), win.webContents.getProcessId()],
    };`, { views: 'remote', env: { FAKE_FROGLIGHT_NO_REMOTE: '1' } });
  assert.equal(out.error, undefined, out.error);
  assert.equal(out.bRemote, false, 'the window known not to show them');
  assert.equal(out.bHost, false, 'no page host started for a view already in it');
  assert.ok(out.pids.every((p) => p === out.pids[2] && p > 0), `both pages run in the window’s FrogLight: ${out.pids}`);
});

// (Before, view-remote-failed always meant the whole window: a view whose page host alone could not be reached took the
// window's other views' page hosts down with it.)
test('a page host a window could not reach is drawn in it alone; the window’s other views keep their page hosts', { skip: remoteOnly }, async () => {
  const out = await withFakeFrogLight(`${TWO_PAGES}
    const win = new BrowserWindow({ width: 600, height: 400, show: false });
    const a = view('a');
    win.contentView.addChildView(a);
    a.setBounds({ x: 0, y: 0, width: 300, height: 400 });
    await a.webContents.loadFile(path.join(dir, 'a.html'));
    const ha = a.webContents._win.id;
    await until((l) => l.kind === 'command' && l.cmd.op === 'viewPage' && l.cmd.id === ha, 'a drawn by the window');
    const b = view('b');
    win.contentView.addChildView(b);
    b.setBounds({ x: 300, y: 0, width: 300, height: 400 });
    await b.webContents.loadFile(path.join(dir, 'b.html'));
    const hb = b.webContents._win.id;
    await until((l) => l.kind === 'command' && l.cmd.op === 'viewRemote' && l.cmd.id === hb, 'b shown from its page host');
    await settle();
    const all = log();
    return {
      ha, hb,
      aKilled: all.some((l) => l.kind === 'killed' && l.window === ha),
      bKilled: all.some((l) => l.kind === 'killed' && l.window === hb),
      bPage: all.some((l) => l.kind === 'command' && l.cmd.op === 'viewPage' && l.cmd.id === hb),
      pids: [a.webContents.getProcessId(), b.webContents.getProcessId(), win.webContents.getProcessId()],
    };`, { views: 'remote', env: { FAKE_FROGLIGHT_FIRST_REMOTE_UNREACHABLE: '1' } });
  assert.equal(out.error, undefined, out.error);
  assert.equal(out.aKilled, true, 'a’s page host ended, its page drawn by the window');
  assert.equal(out.pids[0], out.pids[2]);
  assert.equal(out.bKilled, false, 'b’s page host goes on');
  assert.equal(out.bPage, false, 'b is not drawn by the window');
  assert.notEqual(out.pids[1], out.pids[2], 'b’s page runs in its page host');
});

// (Before, a page host that could not draw for a window, no OpenGL, closed its socket and said nothing: its view stayed
// empty.)
test('a page host that cannot draw for a window (view-out-failed): its view’s page is drawn by the window, now and after', { skip: remoteOnly }, async () => {
  const out = await withFakeFrogLight(`${TWO_PAGES}
    const win = new BrowserWindow({ width: 600, height: 400, show: false });
    const a = view('a');
    win.contentView.addChildView(a);
    a.setBounds({ x: 0, y: 0, width: 300, height: 400 });
    await a.webContents.loadFile(path.join(dir, 'a.html'));
    const ha = a.webContents._win.id;
    await until((l) => l.kind === 'command' && l.cmd.op === 'viewPage' && l.cmd.id === ha, 'a drawn by the window');
    await until((l) => l.kind === 'killed' && l.window === ha, 'its page host ended');
    // One loaded in no window: its page host goes on until the view is put in one, which then draws it.
    const b = view('b');
    await b.webContents.loadFile(path.join(dir, 'b.html'));
    const hb = b.webContents._win.id;
    await until((l) => l.kind === 'init' && l.page === hb, 'b loaded in its page host');
    await settle();
    win.contentView.addChildView(b);
    b.setBounds({ x: 300, y: 0, width: 300, height: 400 });
    await until((l) => l.kind === 'command' && l.cmd.op === 'viewPage' && l.cmd.id === hb, 'b drawn by the window');
    // a navigates: drawn by the window again, no page host started for it.
    await a.webContents.loadFile(path.join(dir, 'c.html'));
    await settle();
    const all = log();
    return {
      ha, hb,
      aHosts: all.filter((l) => l.kind === 'spawn' && l.window === ha).length,
      remoteTold: all.filter((l) => l.kind === 'command' && l.cmd.op === 'viewRemote' && (l.cmd.id === ha || l.cmd.id === hb)).length,
      aPages: all.filter((l) => l.kind === 'command' && l.cmd.op === 'viewPage' && l.cmd.id === ha).map((l) => l.cmd.page),
      pids: [a.webContents.getProcessId(), b.webContents.getProcessId(), win.webContents.getProcessId()],
    };`, { views: 'remote', env: { FAKE_FROGLIGHT_VIEW_OUT_FAILS: '1' } });
  assert.equal(out.error, undefined, out.error);
  assert.equal(out.aHosts, 1, 'no page host started again for a');
  assert.deepEqual(out.aPages, ['a.html', 'c.html']);
  assert.ok(out.pids.every((p) => p === out.pids[2] && p > 0), `both pages run in the window’s FrogLight: ${out.pids}`);
});

// (Before, webContents.focus() focused the page host's own window, which is never shown: the keys stayed where they
// were.)
test('webContents.focus() of a view whose page runs in a page host: its window gives that page the keys (viewFocus)', { skip: remoteOnly }, async () => {
  const out = await withFakeFrogLight(`${TWO_PAGES}
    const win = new BrowserWindow({ width: 600, height: 400, show: false });
    const a = view('a');
    win.contentView.addChildView(a);
    a.setBounds({ x: 0, y: 0, width: 300, height: 400 });
    await a.webContents.loadFile(path.join(dir, 'a.html'));
    const ha = a.webContents._win.id;
    await until((l) => l.kind === 'command' && l.window === win.id && l.cmd.op === 'viewRemote' && l.cmd.id === ha, 'shown');
    a.webContents.focus();
    await until((l) => l.kind === 'command' && l.window === win.id && l.cmd.op === 'viewFocus', 'its window told');
    await settle();
    const all = log();
    return {
      ha,
      told: all.filter((l) => l.kind === 'command' && l.window === win.id && l.cmd.op === 'viewFocus').map((l) => l.cmd.id),
      hostFocus: all.some((l) => l.kind === 'command' && l.window === ha && l.cmd.op === 'focus'),
    };`, { views: 'remote' });
  assert.equal(out.error, undefined, out.error);
  assert.deepEqual(out.told, [out.ha]);
  assert.equal(out.hostFocus, false, 'not its page host’s own window, which is never shown');
});

test('a plain View’s background is laid out with the views’ pages, in the paint order', { skip: noFake }, async () => {
  const out = await withFakeFrogLight(`${TWO_PAGES}
    const { View } = require('electron');
    const win = new BrowserWindow({ width: 600, height: 400, show: false });
    const panel = new View();
    panel.setBackgroundColor('#1c1917');
    panel.setBounds({ x: 0, y: 0, width: 600, height: 40 });
    const clear = new View();
    clear.setBounds({ x: 0, y: 40, width: 100, height: 100 });
    const a = view('a');
    win.contentView.addChildView(a);
    win.contentView.addChildView(panel);
    win.contentView.addChildView(clear);
    a.setBounds({ x: 0, y: 20, width: 600, height: 380 });
    await a.webContents.loadFile(path.join(dir, 'a.html'));
    const ha = a.webContents._win.id;
    const laid = await until((l) => l.kind === 'command' && l.cmd.op === 'viewLayout' && l.cmd.views.length >= 2, 'laid out');
    return { ha, views: laid.cmd.views.map(({ id, plain, x, y, width, height, background }) => ({ id, plain: !!plain, x, y, width, height, background })) };`);
  assert.equal(out.error, undefined, out.error);
  assert.deepEqual(out.views, [
    { id: out.ha, plain: false, x: 0, y: 20, width: 600, height: 380, background: null },
    { id: 0, plain: true, x: 0, y: 0, width: 600, height: 40, background: '#1c1917' },
  ], 'the page, then the panel over it; a View with no colour draws nothing');
});

test('the zoom keys zooming a page zoom the session’s pages of the same origin with it, as Chromium’s per-host zoom', { skip: noFake }, async () => {
  const out = await withFakeFrogLight(`${TWO_PAGES}
    const win = new BrowserWindow({ width: 600, height: 400, show: false });
    const [a, b, c] = [view('a'), view('b'), view('c')];
    for (const v of [a, b, c]) win.contentView.addChildView(v);
    await Promise.all([a.webContents.loadFile(path.join(dir, 'a.html')), b.webContents.loadFile(path.join(dir, 'a.html')), c.webContents.loadFile(path.join(dir, 'c.html'))]);
    // (What a page's FrogLight says when its zoom keys zoomed it.)
    a.webContents._win._windowEvent({ ev: 'zoom-level', level: 2 });
    return { levels: [a, b, c].map((v) => v.webContents.getZoomLevel()) };`);
  assert.equal(out.error, undefined, out.error);
  assert.deepEqual(out.levels, [2, 2, 0], 'the page zoomed, the other of its address with it, not the third');
});

test('a pinch magnifies a page only once setVisualZoomLevelLimits allows it, as Electron (whose visual zoom is off)', { skip: noFake }, async () => {
  const out = await withFakeFrogLight(`${TWO_PAGES}
    const win = new BrowserWindow({ width: 600, height: 400, show: false });
    await win.loadFile(path.join(dir, 'a.html'));
    const first = await until((l) => l.kind === 'init', 'the window’s INIT');
    await win.webContents.setVisualZoomLevelLimits(1, 3);
    const allowed = await until((l) => l.kind === 'command' && l.cmd.op === 'setVisualZoomLevelLimits', 'the limits told');
    await win.loadFile(path.join(dir, 'b.html'));
    const inits = await (async () => { for (let i = 0; i < 400; i++) { const all = log().filter((l) => l.kind === 'init'); if (all.length >= 2) return all; await settle(); } return log().filter((l) => l.kind === 'init'); })();
    return { first: first.visualZoom, allowed: allowed.cmd, again: inits.length >= 2 ? inits[inits.length - 1].visualZoom : 'no second INIT' };`);
  assert.equal(out.error, undefined, out.error);
  assert.equal(out.first, false, 'off from the start, as Electron');
  assert.deepEqual(out.allowed, { op: 'setVisualZoomLevelLimits', min: 1, max: 3 });
  assert.equal(out.again, true, 'kept for the page it navigates to');
});
