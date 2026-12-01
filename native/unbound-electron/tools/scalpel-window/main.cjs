'use strict';
// scalpel's interface in a LilyFrame window: this main process holds the model (tools/scalpel-ui.cjs), does what it
// asks (lists the processes, samples a tree, saves a file) and sends each new view to the page, which draws it and
// sends back keys and clicks. `node tools/scalpel.cjs` opens it; so does `unbound-electron tools/scalpel-window
// [--pid <pid>] [--every 5] [--json out.json] [--theme dark] [--lang fr]`.
//
// SCALPEL_WINDOW_TEST=<json>: a test's run. The JSON is a list of steps, each inputs to send once the page has drawn
// the last view ({ "inputs": ["down", "enter"] }), to the pane that has the keys, or to the window's tiling for
// { "type": "tiles", ... } (see tilesInput); the page reports what the first pane drew after each step, with every
// pane's place, and the main process prints one `SCALPEL-WINDOW {json}` line of those reports and quits as q would
// (an unbound run stopped with it).
// { "wait": 4000 } reports the view as it is that long after; { "until": "running" } once an unbound run's tree has
// been sampled with its window in it, 2 processes at least (30 s at most, or once the run has ended). { "hold": true }
// stops there and keeps the window, for FrogLight's scripted keys and shots (UNBOUND_ELECTRON_FROGLIGHT_ARGS).
// { "page": "lang-menu" } does something on the page itself, before the step's inputs: opens the language's menu.
//
// One window, shared between panes as a tiling window manager shares a screen (tools/scalpel-tiles.cjs): each pane
// holds a model of its own, does what it asks and draws its views. n splits the pane that has the keys, the new pane
// showing its tree (or the list), going on by itself (sampled again, its own selection, its own screens), and given
// the keys. q on a pane's first screen closes it, what was beside it taking its place; the app quits with the last
// one. The theme and the language are the window's, every pane's.
const fs = require('node:fs');
const path = require('node:path');
const { app, BrowserWindow, ipcMain, dialog, nativeTheme, clipboard } = require('electron');
const ui = require('../scalpel-ui.cjs');
const tiles = require('../scalpel-tiles.cjs');
const i18n = require('../scalpel-i18n.cjs');
const shape = require('../scalpel-shape.cjs');

// (The app's name is package.json's productName, Scalpel: the menu bar's on macOS. Its icon, drawn by make-icon.cjs:
// the window's and the Dock's in Electron. The window's title follows the page's, Scalpel and the screen shown.)
const ICON = path.join(__dirname, 'icons', 'scalpel-512.png');

const TEST = process.env.SCALPEL_WINDOW_TEST ? JSON.parse(process.env.SCALPEL_WINDOW_TEST) : null;
// (A test's windows take no start-up snapshot: FrogLight would show the screen a test ended on, hidden, at the next
// start of this window for real. They get this process's environment when they open.)
if (TEST) process.env.FROGLIGHT_STARTUP_SNAPSHOT = '0';
// (SCALPEL_TRACE=1: each input the page sends and each view sent back, with the time since the epoch, on stderr: how
// soon the window hears of a key, and answers.)
const trace = process.env.SCALPEL_TRACE ? (what) => process.stderr.write(`scalpel: ${(Date.now() / 1000).toFixed(3)} ${what}\n`) : () => {};
// (scalpel v2: the page in Froglet, v2.html and logic.flet, sent its views shaped (scalpel-shape.cjs) as texts; v1's
// index.html, sent the views as objects, stays as it was. The model and what it does are the same for both.)
// (scalpel v3: v3/scalpel.html, a plain page, its logic a Froglet script beside it (v3/scalpel.flet) that finds and
// fills its elements, sent its views, the tiling, the theme and the words as JSON (the objects v1 is sent, as text);
// it sends its inputs and reports as JSON too. It takes the place of v2 when both are asked for.)
const V3 = process.argv.includes('--v3') || process.env.SCALPEL_WINDOW_V3 === '1';
const V2 = !V3 && (process.argv.includes('--v2') || process.env.SCALPEL_WINDOW_V2 === '1');
let options;
try {
  options = ui.parseMenu(process.argv.slice(2).filter((a) => a !== '--window' && a !== '--v2' && a !== '--v3'));
} catch (error) {
  process.stderr.write(`scalpel: ${error.message}\n`);
  process.exit(2);
}

// (The theme: --theme, else the one chosen last (kept in the app's data folder; a test's run neither reads nor
// writes it), else auto, the system's.)
const THEMES = ['auto', 'light', 'dark'];
const themeFile = () => path.join(app.getPath('userData'), 'theme.json');
function savedTheme() {
  if (TEST) return 'auto';
  try {
    const { theme } = JSON.parse(fs.readFileSync(themeFile(), 'utf8'));
    return THEMES.includes(theme) ? theme : 'auto';
  } catch {
    return 'auto';
  }
}
let theme = options.theme || savedTheme();
const systemTheme = () => (nativeTheme.shouldUseDarkColors ? 'dark' : 'light');
const darkNow = () => (theme === 'auto' ? systemTheme() : theme) === 'dark';
// (The window has no system title bar: the page's header is the bar, the window's buttons over it — macOS's own in
// its top left; Windows's and Linux's drawn by the host in its top right, in the bar's colours, changed with the
// theme. TITLE_BAR is the header's first row, the buttons centred in it.)
const TITLE_BAR = 48;
const barColors = () => (darkNow() ? { color: '#1c1f26', symbolColor: '#e6e9ef' } : { color: '#ffffff', symbolColor: '#1b2130' });
function sendTheme() {
  if (!win || win.isDestroyed()) return;
  if (V3) win.webContents.send('theme', JSON.stringify({ theme, system: systemTheme() }));
  else win.webContents.send('theme', V2 ? `${theme}\t${systemTheme()}` : { theme, system: systemTheme() });
  if (process.platform !== 'darwin') {
    try {
      win.setTitleBarOverlay({ ...barColors(), height: TITLE_BAR });
    } catch {}
  }
}
nativeTheme.on('updated', () => sendTheme());
ipcMain.on('theme', (_event, given) => {
  let name = given;
  if (V3) {
    try {
      name = JSON.parse(String(given));
    } catch {
      return;
    }
  }
  if (!THEMES.includes(name)) return;
  theme = name;
  if (!TEST && !options.theme) {
    try {
      fs.mkdirSync(path.dirname(themeFile()), { recursive: true });
      fs.writeFileSync(themeFile(), `${JSON.stringify({ theme })}\n`);
    } catch {}
  }
  sendTheme();
});

// (The language: --lang, else the one chosen last (L, or the page's picker: kept like the theme), else English; the
// window's, every pane's: one changing it changes it for all. The page is sent the language's dictionary when it
// changes, before the view that speaks it.)
const langFile = () => path.join(app.getPath('userData'), 'lang.json');
function savedLang() {
  if (TEST) return 'en';
  try {
    return i18n.langOf(JSON.parse(fs.readFileSync(langFile(), 'utf8')).lang);
  } catch {
    return 'en';
  }
}
let sentLang = null;
function sendLang(lang) {
  if (lang === sentLang || !win || win.isDestroyed()) return;
  if (sentLang !== null && !TEST && !options.lang) {
    try {
      fs.mkdirSync(path.dirname(langFile()), { recursive: true });
      fs.writeFileSync(langFile(), `${JSON.stringify({ lang })}\n`);
    } catch {}
  }
  sentLang = lang;
  const words = { lang, langs: i18n.LANGS, names: i18n.NAMES, dict: i18n.dictionary(lang) };
  win.webContents.send('lang', V3 ? JSON.stringify(words) : V2 ? shape.langText(lang) : words);
}

// (An unbound run's settings, by app: the ones last started with, kept like the theme (a test's run neither reads
// nor writes them), given to each pane's model and saved when a run starts after they changed.)
const runSettingsFile = () => path.join(app.getPath('userData'), 'run-settings.json');
function savedRunSettings() {
  if (TEST) return {};
  try {
    const all = JSON.parse(fs.readFileSync(runSettingsFile(), 'utf8'));
    return all && typeof all === 'object' && !Array.isArray(all) ? all : {};
  } catch {
    return {};
  }
}
let runSettings = null;
function saveRunSettings(all) {
  runSettings = all;
  if (TEST) return;
  try {
    fs.mkdirSync(path.dirname(runSettingsFile()), { recursive: true });
    fs.writeFileSync(runSettingsFile(), `${JSON.stringify(all, null, 2)}\n`);
  } catch {}
}

// (The window, and its panes by id: each its model's state, the last view sent (to send only what changed). The
// panes share the window as `layout` has it (tools/scalpel-tiles.cjs); `focused` has the keys. The first is the one a
// test's run reports.)
let win = null;
const panes = new Map();
let nextPane = 1;
let layout = null;
let focused = null;
let first = null;
let quitting = false;
// (Each view sent is numbered: a test's step takes the report of a view sent after it, not of one drawn before.)
let seq = 0;
let expectFrom = 0;

function send(p) {
  if (!win || win.isDestroyed() || p.closed) return;
  const v = ui.view(p.state);
  const text = V2 ? shape.shape(p.id, v, { single: panes.size <= 1, focused: p.id === focused }) : JSON.stringify(v);
  if (text === p.shown) return;
  p.shown = text;
  sendLang(v.lang);
  ++seq;
  // (v2: the shaped text, its first record numbered: `view pane seq screen`.)
  if (V2) win.webContents.send('view', text.replace(`view\t${p.id}\t0\t`, `view\t${p.id}\t${seq}\t`));
  // (v3: the view as JSON, its pane and number beside it.)
  else if (V3) win.webContents.send('view', `{"pane":${p.id},"seq":${seq},"view":${text}}`);
  else win.webContents.send('view', { pane: p.id, view: { ...v, seq } });
  trace(`view ${seq} sent to pane ${p.id} (${v.screen})`);
}

/**
 * The tree each drop of a pane onto another would make, by "pane target side": the page lays it out at once while a
 * pane is carried there, and lays out the tree it will get back when it is let go (`tilesInput`'s place).
 */
const SIDES = ['center', 'left', 'right', 'top', 'bottom'];
function placesOf(tree) {
  const list = tiles.ids(tree);
  const out = {};
  if (list.length < 2 || list.length > 12) return out;
  for (const id of list) for (const target of list) if (id !== target) for (const side of SIDES) out[`${id} ${target} ${side}`] = tiles.move(tree, id, target, side);
  return out;
}

/** The panes' tree sent to the page: it lays them out, and gives the keys to the focused one. */
function sendTiles() {
  if (!win || win.isDestroyed() || !layout) return;
  if (V2) win.webContents.send('tiles', shape.tilesText({ tree: layout, focused, panes: tiles.ids(layout) }, windowSize[0], windowSize[1]));
  // (v3: v1's object as JSON, with each drop's tree, which the page lays out while a pane is carried.)
  else if (V3) win.webContents.send('tiles', JSON.stringify({ tree: layout, shape: tiles.shape(layout), focused, panes: tiles.ids(layout), places: placesOf(layout) }));
  else win.webContents.send('tiles', { tree: layout, shape: tiles.shape(layout), focused, panes: tiles.ids(layout), places: placesOf(layout) });
  trace(`tiles ${tiles.shape(layout)}, pane ${focused} focused`);
}

/** A file saved where the person says (the system's dialog, the model's name proposed); a test's where it is told. */
function writerOf(p) {
  return async (file, text) => {
    if (TEST) {
      fs.writeFileSync(file, text);
      return file;
    }
    const title = i18n.within(p.state.lang, () => i18n.tr('Save the sample as JSON'));
    const r = await dialog.showSaveDialog(win, { title, defaultPath: file, filters: [{ name: 'JSON', extensions: ['json'] }] });
    if (r.canceled || !r.filePath) return false;
    fs.writeFileSync(r.filePath, text);
    return r.filePath;
  };
}

/**
 * An input applied to a pane's model and its effects started; false once that model has quit, its pane closed then
 * (and the app quit with the last one). The model's pane effect, a tree in a new pane, is this file's; so is the
 * language, the window's: a pane changing it changes it for the others.
 */
function apply(p, input) {
  if (p.closed) return false;
  const lang = p.state.lang;
  p.state = ui.update(p.state, input);
  const effects = p.state.effects;
  p.state = { ...p.state, effects: [] };
  const to = (next) => dispatch(p, next);
  for (const e of effects) {
    if (e.kind === 'pane') openPane({ slot: e.slot, from: p });
    else if (e.kind === 'run-settings') saveRunSettings(e.all);
    else if (e.kind === 'copy') copy(e.text, to);
    else ui.perform(e, to, { self: process.pid, write: p.write });
  }
  if (p.state.lang !== lang) {
    for (const other of panes.values()) {
      if (other === p || other.closed || other.state.lang === p.state.lang) continue;
      other.state = ui.update(other.state, { type: 'lang', lang: p.state.lang });
      send(other);
    }
  }
  if (p.state.quit) {
    closePane(p);
    return false;
  }
  return true;
}

/**
 * The run log's lines copied, on Electron's clipboard (unbound-electron's when the window runs on it); a test's run
 * writes them out instead, a line `SCALPEL-WINDOW-COPY "<text>"`, the clipboard of whoever runs it left as it was.
 */
function copy(text, to) {
  try {
    if (TEST) process.stdout.write(`SCALPEL-WINDOW-COPY ${JSON.stringify(String(text))}\n`);
    else clipboard.writeText(String(text));
  } catch (error) {
    to({ type: 'error', effect: 'copy', message: `copy: ${error && error.message ? error.message : error}` });
  }
}

function dispatch(p, input) {
  if (apply(p, input)) send(p);
}

/** What quitting stops (an unbound run) stopped for a pane whose model has not quit itself. */
function stopRuns(p) {
  if (p.state.quit) return;
  p.state = ui.update(p.state, 'ctrl-c');
  for (const e of p.state.effects) if (e.kind !== 'pane' && e.kind !== 'run-settings') ui.perform(e, () => {}, { self: process.pid });
}

/** Every pane's runs stopped, then the app quit: the window's button, the last pane closed, a test's end. */
function quitApp() {
  if (quitting) return;
  quitting = true;
  for (const p of panes.values()) {
    p.closed = true;
    stopRuns(p);
  }
  panes.clear();
  app.quit();
}

/**
 * A pane closed, by its model (q on its first screen) or by its button: its run stopped, what was beside it taking its
 * place and the keys (as i3 gives them). The last one closed quits the app; in a test's run, so does the first.
 */
function closePane(p) {
  if (p.closed) return;
  stopRuns(p);
  p.closed = true;
  panes.delete(p.id);
  if (!panes.size || (TEST && p === first)) {
    quitApp();
    return;
  }
  if (focused === p.id) {
    const path = tiles.pathOf(layout, p.id);
    const parent = path ? tiles.at(layout, path.slice(0, -1)) : null;
    const beside = parent ? (path.endsWith('a') ? parent.b : parent.a) : null;
    focused = beside ? tiles.ids(beside)[0] : null;
  }
  layout = tiles.remove(layout, p.id);
  if (!panes.has(focused)) focused = tiles.ids(layout)[0];
  sendTiles();
}

/** A pane's size in pixels, from its place in the tree and the window's: how n splits it. */
function sizeOf(id) {
  const r = tiles.rects(layout).get(id);
  const box = win && !win.isDestroyed() ? win.getContentBounds() : { width: 1180, height: 820 };
  return r ? { w: r.w * box.width, h: r.h * (box.height - TITLE_BAR) } : { w: box.width, h: box.height };
}

/**
 * A pane and its model. The first: the trees listed, or --pid's opened. Another: `from` split in two along `dir`
 * (the way it is best split when not given), the new pane after it, given the keys; `slot`'s tree shown at once and
 * going on by itself, the trees listed behind it (q goes back to them), or the list when there is no slot.
 */
function openPane({ slot = null, from = null, dir = null } = {}) {
  const id = nextPane++;
  const lang = from ? from.state.lang : options.lang || savedLang();
  const p = {
    id,
    state: ui.initial({ every: options.every, json: options.json, top: options.top, lang, userAgent: options.userAgent, now: Date.now(), panes: true, runSettings: runSettings || (runSettings = savedRunSettings()) }),
    shown: '',
    closed: false,
  };
  p.write = writerOf(p);
  panes.set(id, p);
  if (!first) first = p;
  if (from && layout) {
    const size = sizeOf(from.id);
    layout = tiles.split(layout, from.id, id, dir || tiles.splitFor(size.w, size.h));
  } else layout = tiles.leaf(id);
  focused = id;
  sendTiles();
  if (slot) {
    dispatch(p, { type: 'adopt', slot });
    ui.perform({ kind: 'list' }, (input) => dispatch(p, input), { self: process.pid });
  } else if (from) {
    dispatch(p, 'r');
  } else {
    dispatch(p, options.pid ? { type: 'open', pid: options.pid } : 'r');
    if (options.pid) ui.perform({ kind: 'list' }, (input) => dispatch(p, input), { self: process.pid });
  }
  return p;
}

// (The bar's split buttons: a new pane on the running trees, along the way chosen, as a tree's n opens one; the pane
// split keeps its tree. The list's n is what opens a tree in a new pane.)
function splitPane(p, dir) {
  if (!p.closed) openPane({ from: p, dir: dir === 'column' || dir === 'row' ? dir : null });
}

/**
 * The window's tiling, from the page (or a test's step): { op: 'focus', pane } gives a pane the keys (a click in it);
 * 'move' with a direction gives them to the pane beside (⌥ and an arrow); 'nudge' moves the divider beside the focused
 * pane (⌥⇧ and an arrow); 'resize' sets the split at `path` to `ratio` (a divider dragged, 0.5 when double-clicked);
 * 'split' splits the focused pane along `dir`, or as it is best split; 'close' closes `pane`; 'place' puts `pane` on
 * `side` of `target` (left, right, top, bottom: a pane dragged onto another's edge) or swaps the two ('center'), the
 * keys going with it.
 */
function tilesInput(input) {
  const p = panes.get(input.pane) || panes.get(focused);
  switch (input.op) {
    case 'focus':
      if (panes.has(input.pane) && input.pane !== focused) {
        focused = input.pane;
        sendTiles();
      }
      return;
    case 'move': {
      const next = tiles.neighbor(layout, focused, input.direction);
      if (next !== null && panes.has(next)) {
        focused = next;
        sendTiles();
      }
      return;
    }
    case 'nudge':
      layout = tiles.nudge(layout, focused, input.direction);
      sendTiles();
      return;
    case 'resize':
      if (typeof input.path === 'string' && /^[ab]*$/.test(input.path) && tiles.at(layout, input.path)) {
        layout = tiles.resize(layout, input.path, Number(input.ratio));
        sendTiles();
      }
      return;
    case 'split':
      if (p) splitPane(p, input.dir);
      return;
    case 'close':
      if (p) closePane(p);
      return;
    case 'place': {
      if (!panes.has(input.pane) || !panes.has(input.target)) return;
      const next = tiles.move(layout, input.pane, input.target, input.side);
      if (next === layout) return;
      layout = next;
      focused = input.pane;
      sendTiles();
      return;
    }
    default:
  }
}

// (v2's page: its window's size (for the panes' size classes), the tiling's inputs as words, an input as
// "<pane>\t<action>", which scalpel-shape.cjs's inputOf reads: the contract's request half, the same over a socket.)
let windowSize = [1180, 820];
ipcMain.on('size', (_event, text) => {
  const [w, h] = String(text).split('\t').map(Number);
  if (!(w > 0 && h > 0) || (w === windowSize[0] && h === windowSize[1])) return;
  windowSize = [w, h];
  sendTiles();
});
ipcMain.on('tiles', (_event, text) => {
  const [op, arg] = String(text).split(' ');
  if (op === 'split') tilesInput({ op, dir: arg === 'column' ? 'column' : 'row' });
  else if (op === 'close' || op === 'focus') tilesInput({ op, pane: Number(arg) });
  else if (op === 'move' || op === 'nudge') tilesInput({ op, direction: arg });
});
ipcMain.on('input', (_event, msg) => {
  if (V2) {
    const text = String(msg);
    const tab = text.indexOf('\t');
    const pane = Number(text.slice(0, tab));
    const input = shape.inputOf(text.slice(tab + 1));
    trace(`input ${JSON.stringify(input)} from pane ${pane}`);
    const p = panes.get(pane);
    if (!p || input === null) return;
    if (pane !== focused && panes.size > 1) tilesInput({ op: 'focus', pane });
    dispatch(p, input);
    return;
  }
  // (v3: v1's message, as JSON.)
  if (V3) {
    try {
      msg = JSON.parse(String(msg));
    } catch {
      return;
    }
  }
  const input = msg && msg.input;
  trace(`input ${JSON.stringify(input)} from pane ${msg && msg.pane}`);
  if (input && input.type === 'tiles') return tilesInput({ ...input, pane: input.pane ?? msg.pane });
  const p = panes.get(msg && msg.pane);
  if (p) dispatch(p, input);
});
ipcMain.on('ready', () => {
  trace('ready');
  // (What the page cannot know by itself: the platform it runs on, for its data-platform and data-form-factor. The
  // tokens are the web build's (froglet-page.js sets `web desktop` or `web mobile`, LilyFrame's host `native
  // desktop`), so one style sheet follows both with [data-platform~=…].)
  if (V2) win.webContents.send('platform', 'native desktop\tdesktop');
  if (TEST && V2) win.webContents.send('test', '1');
  else if (TEST && V3) win.webContents.send('test', '"start"');
  else if (TEST) win.webContents.send('test');
  sendTheme();
  const was = sentLang;
  sentLang = null;
  if (was) sendLang(was);
  sendTiles();
  for (const p of panes.values()) {
    p.shown = '';
    send(p);
  }
});

// (A test's steps: each step's inputs together once the page has drawn what the last one asked for, then the first
// pane's view sent again, so that each step is reported once it has settled. A step { "hold": true } leaves the window
// as it is, for FrogLight's own steps: its scripted keys, its shots; { "size": [w, h] } resizes the window.)
const reports = [];
let held = false;
function testInput(input) {
  if (input && input.type === 'tiles') tilesInput(input);
  else if (panes.has(focused)) apply(panes.get(focused), input);
  return !first.closed;
}
ipcMain.on('report', (_event, given) => {
  // (v2's report: "<pane>\t<seq>", the view it drew.)
  let what = V2 ? (([pane, n]) => ({ pane: Number(pane), seq: Number(n) }))(String(given).split('\t')) : given;
  if (V3) {
    try {
      what = JSON.parse(String(given));
    } catch {
      return;
    }
  }
  if (!TEST || held || !(what.seq >= expectFrom) || what.pane !== first.id || first.closed) return;
  expectFrom = Infinity;
  reports.push(what);
  trace(`report ${reports.length} (view ${what.seq}, ${what.tiling ? what.tiling.shape : what.screen})`);
  const step = TEST[reports.length - 1];
  if (!step) {
    process.stdout.write(`SCALPEL-WINDOW ${JSON.stringify(reports)}\n`);
    quitApp();
    return;
  }
  if (step.page) win.webContents.send('test', V3 ? JSON.stringify(step.page) : step.page);
  if (Array.isArray(step.size) && win && !win.isDestroyed()) win.setSize(step.size[0], step.size[1]);
  if (step.hold) {
    held = true;
    return;
  }
  for (const input of step.inputs || []) if (!testInput(input)) return;
  for (const p of panes.values()) if (p !== first) send(p);
  const again = () => {
    if (first.closed) return;
    expectFrom = seq + 1;
    first.shown = '';
    send(first);
  };
  if (step.wait) setTimeout(again, step.wait);
  else if (step.until === 'running') {
    const since = Date.now();
    const poll = setInterval(() => {
      const state = (panes.get(focused) || first).state;
      if ((state.b && state.b.sample && state.b.sample.processes.length >= 2 && !state.busy) || Date.now() - since > 30000 || (state.unbound && /ended|failed/.test(state.unbound.phase))) {
        clearInterval(poll);
        again();
      }
    }, 200);
  } else again();
});

app.whenReady().then(() => {
  if (process.platform === 'darwin' && app.dock && typeof app.dock.setIcon === 'function') app.dock.setIcon(ICON);
  win = new BrowserWindow({
    width: 1180,
    height: 820,
    show: false,
    title: 'Scalpel',
    icon: ICON,
    titleBarStyle: 'hidden',
    titleBarOverlay: { ...barColors(), height: TITLE_BAR },
    backgroundColor: darkNow() ? '#14161b' : '#f5f6f8',
    webPreferences: { preload: path.join(__dirname, 'preload.cjs'), contextIsolation: true, sandbox: true },
  });
  win.once('ready-to-show', () => win.show());
  win.on('closed', quitApp);
  openPane();
  win.loadFile(path.join(__dirname, V3 ? 'v3/scalpel.html' : V2 ? 'v2.html' : 'index.html'));
  const timer = setInterval(() => {
    const now = Date.now();
    for (const p of [...panes.values()]) dispatch(p, { type: 'tick', now });
  }, 1000);
  if (timer.unref) timer.unref();
});

app.on('window-all-closed', () => app.quit());
