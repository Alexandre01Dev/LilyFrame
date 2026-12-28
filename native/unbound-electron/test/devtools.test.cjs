'use strict';
// lib/electron/devtools.cjs: a window's inspector as Electron's DevTools, and the pages of its WebContentsViews listed
// in it. The windows' FrogLights are links that only record what they are told.
const test = require('node:test');
const assert = require('node:assert/strict');
const { BrowserWindow } = require('../lib/electron/windows.cjs');
const { WebContentsView } = require('../lib/electron/system.cjs');
const { Menu, dispatchClick } = require('../lib/electron/menu.cjs');
const { access } = require('../lib/electron/devtools.cjs');

// (The last window closed ends the application, and with it this process.)
new BrowserWindow({ show: false });

const turn = () => new Promise((resolve) => setImmediate(() => setImmediate(resolve)));
const linked = (win) => {
  const sent = [];
  win._link = { sendJson: (_kind, value) => sent.push(value) };
  return { sent, take: (op) => sent.splice(0).filter((c) => c.op === op) };
};
/** A view whose page runs in a FrogLight of its own, shown in `win`. */
function page(win, title, url) {
  const view = new WebContentsView();
  const host = view.webContents._win;
  Object.assign(host, { _remote: true, _hostWindow: win });
  win._hosted.add(host);
  view.webContents.getTitle = () => title;
  view.webContents.getURL = () => url;
  return { view, host, wc: view.webContents, id: host.id, link: linked(host) };
}
const end = (win, ...pages) => {
  for (const { host } of pages) Object.assign(host, { _link: null, _remote: false, _hostWindow: null });
  win._hosted.clear();
  win._link = null;
  win.destroy();
};

test('what opens a window’s inspector is what it asked for', () => {
  const said = (devTools) => {
    const win = new BrowserWindow({ show: false, webPreferences: devTools === undefined ? {} : { devTools } });
    const is = access(win);
    win.destroy();
    return is;
  };
  assert.equal(said(undefined), 'program', 'F12 is the page’s, as in Electron: the app’s menu or its code opens it');
  assert.equal(said(true), 'keys');
  assert.equal(said(false), 'off');
});

test('openDevTools, its events, its menu; none with devTools: false', async () => {
  const win = new BrowserWindow({ show: false });
  const { sent, take } = linked(win);
  const events = [];
  for (const e of ['devtools-opened', 'devtools-closed']) win.webContents.on(e, () => events.push(e));
  win.webContents.openDevTools({ mode: 'bottom' });
  assert.deepEqual(sent.splice(0), [{ op: 'openDevTools', side: 'bottom' }], 'one page: no list');
  assert.equal(win.webContents.isDevToolsOpened(), false, 'not until its window says so');
  win.inspector._event({ ev: 'inspector', open: true, side: 'bottom', size: 320, page: 0 });
  assert.equal(win.webContents.isDevToolsOpened(), true);
  win.webContents.toggleDevTools();
  assert.equal(take('closeDevTools').length, 1);
  win.inspector._event({ ev: 'inspector', open: false, side: 'bottom', size: 0, page: 0 });
  assert.deepEqual(events, ['devtools-opened', 'devtools-closed']);
  // The menu's role.
  Menu.setApplicationMenu(Menu.buildFromTemplate([{ label: 'View', submenu: [{ role: 'toggleDevTools' }] }]));
  try {
    const item = Menu.getApplicationMenu()._template()[0].submenu[0];
    assert.notEqual(item.enabled, false);
    assert.match(item.accelerator, /\+I$/);
    sent.splice(0);
    dispatchClick(item.id, win);
    assert.equal(take('openDevTools').length, 1);
  } finally {
    Menu.setApplicationMenu(null);
  }
  end(win);

  const none = new BrowserWindow({ show: false, webPreferences: { devTools: false } });
  const link = linked(none);
  none.webContents.openDevTools();
  await turn();
  assert.deepEqual(link.sent, []);
  end(none);
});

test('the views’ pages are listed, the one shown served to its window’s panel alone, again after a navigation', async () => {
  const win = new BrowserWindow({ show: false, webPreferences: { devTools: true } });
  win._viewsOnly = true;
  const { sent, take } = linked(win);
  const a = page(win, 'A', 'http://a/');
  const b = page(win, 'B', 'http://b/');
  win.inspector.refresh();
  win.inspector.refresh();
  await turn();
  const lists = take('inspectorPages');
  assert.equal(lists.length, 1, 'said once');
  assert.deepEqual(lists[0].pages, [{ id: a.id, title: 'A', url: 'http://a/' }, { id: b.id, title: 'B', url: 'http://b/' }]);
  assert.equal(a.link.sent.length + b.link.sent.length, 0, 'closed: no page opens anything');
  // An endpoint nobody asked for goes nowhere.
  const { event, attached } = require('../lib/electron/devtools.cjs');
  event(a.host, { ev: 'inspector-endpoint', url: 'ws://127.0.0.1:1/x?token=t' });
  assert.deepEqual(sent, []);

  event(win, { ev: 'inspector', open: true, side: 'right', size: 460, page: a.id });
  assert.deepEqual(a.link.sent.splice(0), [{ op: 'inspectorServe' }]);
  assert.deepEqual(b.link.sent, []);
  assert.equal(a.wc.isDevToolsOpened(), true);
  assert.equal(b.wc.isDevToolsOpened(), false);
  event(b.host, { ev: 'inspector-endpoint', url: 'ws://127.0.0.1:2/x' });
  assert.deepEqual(take('inspectorConnect'), [], 'not the page shown');
  event(a.host, { ev: 'inspector-endpoint', url: 'ws://127.0.0.1:1/x' });
  assert.deepEqual(take('inspectorConnect'), [{ op: 'inspectorConnect', id: a.id, url: 'ws://127.0.0.1:1/x' }]);

  // It navigates: another FrogLight, asked in its turn; an answer of the one before is no longer heard.
  const again = linked(a.host);
  attached(a.host);
  assert.deepEqual(again.sent, [{ op: 'inspectorServe' }]);

  // A page with nothing in it yet (a blank tab), and back: the first one's panel was gone, it is asked again.
  const blank = b.host._link;
  b.host._link = null;
  event(win, { ev: 'inspector-select', id: b.id });
  await turn();
  event(win, { ev: 'inspector-select', id: a.id });
  await turn();
  assert.deepEqual(again.sent.splice(0), [{ op: 'inspectorServe' }, { op: 'inspectorServe' }]);
  b.host._link = blank;
  take('inspectorPages');

  // Another page chosen in the list; then its view closed.
  event(win, { ev: 'inspector-select', id: b.id });
  await turn();
  assert.equal(take('inspectorPages')[0].current, b.id);
  assert.deepEqual(b.link.sent, [{ op: 'inspectorServe' }]);
  assert.equal(b.wc.isDevToolsOpened(), true);
  win._hosted.delete(b.host);
  win.inspector.refresh();
  await turn();
  const left = take('inspectorPages')[0];
  assert.deepEqual([left.pages.length, left.current], [1, a.id]);
  end(win, a, b);
});

test('a program gives its own list, its current page and the place it keeps around its pages', async () => {
  const win = new BrowserWindow({ show: false, webPreferences: { devTools: true } });
  const { take } = linked(win);
  const [a, b] = [page(win, 'A', 'http://a/'), page(win, 'B', 'http://b/')];
  const heard = [];
  let current = b.wc;
  win.inspector.provide({
    pages: () => [{ webContents: b.wc, title: 'Second' }, { webContents: a.wc }],
    current: () => current,
    select: (wc) => (current = wc),
    insets: () => ({ top: 84, right: 0 }),
    changed: (how) => heard.push(how),
  });
  await turn();
  const [said] = take('inspectorPages');
  assert.deepEqual([said.pages.map((p) => p.title), said.current, said.insets], [['Second', 'A'], b.id, { top: 84, right: 0 }]);
  win.inspector._event({ ev: 'inspector', open: true, side: 'right', size: 460, page: b.id });
  assert.deepEqual(heard, [{ open: true, side: 'right', size: 460 }]);
  win.inspector._event({ ev: 'inspector-select', id: a.id });
  await turn();
  assert.equal(take('inspectorPages')[0].current, a.id);
  win.inspector._event({ ev: 'inspector-select', id: 999 });
  assert.equal(current, a.wc, 'a page it does not have is not chosen');
  end(win, a, b);
});

test('a program opens it on a panel, and gives its figures while they are shown', () => {
  const win = new BrowserWindow({ show: false, webPreferences: { devTools: true } });
  const { sent, take } = linked(win);
  const watched = [];
  win.inspector.provide({ watch: (on) => watched.push(on) });
  const figures = { reserved: 1, rows: [] };
  win.inspector.figures(figures);
  win.inspector.toggle({ view: 'performance' });
  assert.deepEqual(sent.splice(0), [{ op: 'openDevTools', view: 'performance' }], 'and no figures: nobody looks');
  win.inspector._event({ ev: 'inspector-watch', on: true });
  assert.deepEqual(watched, [], 'not before it is open');
  win.inspector._event({ ev: 'inspector', open: true, side: 'right', size: 460, page: 0 });
  // Open on another panel, it goes to this one; there already, it closes.
  win.inspector.toggle({ view: 'performance' });
  assert.equal(take('openDevTools').length, 1);
  win.inspector._event({ ev: 'inspector-watch', on: true });
  win.inspector.figures(figures);
  assert.deepEqual(sent.splice(0), [{ op: 'inspectorFigures', figures }]);
  win.inspector.toggle({ view: 'performance' });
  assert.equal(take('closeDevTools').length, 1);
  win.inspector._event({ ev: 'inspector', open: false, side: 'right', size: 0, page: 0 });
  win.inspector.figures(figures);
  assert.deepEqual([watched, sent], [[true, false], []]);
  end(win);
});

test('Windows’ processes: the helper’s answers read, given up on when it ends', async () => {
  const { Processes, table, graphics } = require('../lib/electron/processes.cjs');
  const line = (pid, parent, reserved, name) => [pid, parent, 133, 25_000_000, 5000, reserved, 4000, 12, name, 'C:\\x\\' + name, 'a "b"'].join('\t');
  assert.deepEqual(table(`${line(4, 0, 7, 'System')}\r\n\r\nodd\n`), [{ pid: 4, parent: 0, time: 2500, resident: 5000, reserved: 7, name: 'System' }]);
  assert.deepEqual([...graphics('12 100 5\r\n12 1 1\nadapter 7 7\n13 0 9\n')], [[12, 107], [13, 9]]);
  const { EventEmitter } = require('node:events');
  const child = Object.assign(new EventEmitter(), { stdout: Object.assign(new EventEmitter(), { setEncoding() {} }), stdin: Object.assign(new EventEmitter(), { asked: [], write: (t) => child.stdin.asked.push(t), end: () => child.emit('exit') }) });
  const started = [];
  const processes = new Processes(() => 'froglight', (program, args) => (started.push([program, ...args]), child));
  const look = processes.look();
  assert.deepEqual([started, child.stdin.asked], [[['froglight', '--scalpel-proc']], ['1 processes\n', '2 gpu\n']]);
  // (In pieces, and the second before the first.)
  child.stdout.emit('data', '12 100 5\n<<en');
  child.stdout.emit('data', `d 2>>\n${line(12, 4, 900, 'froglight.exe')}\n<<end 1>>\n`);
  assert.deepEqual((await look).map((p) => [p.pid, p.reserved, p.graphics]), [[12, 900, 105]]);
  const late = processes.look();
  processes.close();
  assert.deepEqual(await late, []);
});
