'use strict';
// scalpel's interface in a LilyFrame window: this main process holds the model (tools/scalpel-ui.cjs), does what it
// asks (lists the processes, samples a tree, saves a file) and sends each new view to the page, which draws it and
// sends back keys and clicks. `node tools/scalpel.cjs` opens it; so does `unbound-electron tools/scalpel-window
// [--pid <pid>] [--every 5] [--json out.json] [--theme dark] [--lang fr]`.
//
// SCALPEL_WINDOW_TEST=<json>: a test's run. The JSON is a list of steps, each inputs to send once the page has drawn
// the last view ({ "inputs": ["down", "enter"] }); the page reports what it drew after each step, the main process
// prints one `SCALPEL-WINDOW {json}` line of those reports and quits as q would (an unbound run stopped with it).
// { "wait": 4000 } reports the view as it is that long after; { "until": "running" } once an unbound run's tree has
// been sampled with its window in it, 2 processes at least (30 s at most, or once the run has ended). { "hold": true }
// stops there and keeps the window, for FrogLight's scripted keys and shots (UNBOUND_ELECTRON_FROGLIGHT_ARGS).
// { "page": "lang-menu" } does something on the page itself, before the step's inputs: opens the language's menu.
// A test's run is the first window's: the windows n opens are not reported.
//
// Each window holds a model of its own, does what it asks and draws its views: n opens a tree in a new window, which
// goes on by itself (sampled again, its own selection, its own screens). q on a window's first screen closes it; the
// app quits once the last one is closed. The theme is the app's, every window's.
const fs = require('node:fs');
const path = require('node:path');
const { app, BrowserWindow, ipcMain, dialog, nativeTheme } = require('electron');
const ui = require('../scalpel-ui.cjs');
const i18n = require('../scalpel-i18n.cjs');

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
let options;
try {
  options = ui.parseMenu(process.argv.slice(2).filter((a) => a !== '--window'));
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
function sendTheme(only) {
  for (const w of only ? [only] : windows.values()) {
    if (!w.win || w.win.isDestroyed()) continue;
    w.win.webContents.send('theme', { theme, system: systemTheme() });
    if (process.platform !== 'darwin') {
      try {
        w.win.setTitleBarOverlay({ ...barColors(), height: TITLE_BAR });
      } catch {}
    }
  }
}
nativeTheme.on('updated', () => sendTheme());
ipcMain.on('theme', (_event, name) => {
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

// (The language: --lang, else the one chosen last (L, or the page's picker: kept like the theme), else English. The
// page is sent the language's dictionary when it changes, before the view that speaks it.)
const langFile = () => path.join(app.getPath('userData'), 'lang.json');
function savedLang() {
  if (TEST) return 'en';
  try {
    return i18n.langOf(JSON.parse(fs.readFileSync(langFile(), 'utf8')).lang);
  } catch {
    return 'en';
  }
}
function sendLang(w, lang) {
  if (lang === w.sentLang) return;
  if (w.sentLang !== null && !TEST && !options.lang) {
    try {
      fs.mkdirSync(path.dirname(langFile()), { recursive: true });
      fs.writeFileSync(langFile(), `${JSON.stringify({ lang })}\n`);
    } catch {}
  }
  w.sentLang = lang;
  w.win.webContents.send('lang', { lang, langs: i18n.LANGS, names: i18n.NAMES, dict: i18n.dictionary(lang) });
}

// (An unbound run's settings, by app: the ones last started with, kept like the theme (a test's run neither reads
// nor writes them), given to each window's model and saved when a run starts after they changed.)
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

// (The windows, by their page's webContents' id: each its BrowserWindow, its model's state, the last view sent (to
// send only what changed) and the language its page was last sent. The first is the one a test's run reports.)
const windows = new Map();
let first = null;
// (Each view sent is numbered: a test's step takes the report of a view sent after it, not of one drawn before.)
let seq = 0;
let expectFrom = 0;
const fromSender = (sender) => (sender ? windows.get(sender.id) : null);

function send(w) {
  if (!w.win || w.win.isDestroyed()) return;
  const v = ui.view(w.state);
  const text = JSON.stringify(v);
  if (text === w.shown) return;
  w.shown = text;
  sendLang(w, v.lang);
  w.win.webContents.send('view', { ...v, seq: ++seq });
  trace(`view ${seq} sent to window ${w.win.id} (${v.screen})`);
}

/** A file saved where the person says (the system's dialog, the model's name proposed); a test's where it is told. */
function writerOf(w) {
  return async (file, text) => {
    if (TEST) {
      fs.writeFileSync(file, text);
      return file;
    }
    const title = i18n.within(w.state.lang, () => i18n.tr('Save the sample as JSON'));
    const r = await dialog.showSaveDialog(w.win, { title, defaultPath: file, filters: [{ name: 'JSON', extensions: ['json'] }] });
    if (r.canceled || !r.filePath) return false;
    fs.writeFileSync(r.filePath, text);
    return r.filePath;
  };
}

/**
 * An input applied to a window's model and its effects started; false once that model has quit, its window closed
 * then (and the app quit with the last one). The model's window effect, a tree in a new window, is this file's.
 */
function apply(w, input) {
  if (w.closed) return false;
  w.state = ui.update(w.state, input);
  const effects = w.state.effects;
  w.state = { ...w.state, effects: [] };
  const to = (next) => dispatch(w, next);
  for (const e of effects) {
    if (e.kind === 'window') openWindow({ slot: e.slot, from: w });
    else if (e.kind === 'run-settings') saveRunSettings(e.all);
    else ui.perform(e, to, { self: process.pid, write: w.write });
  }
  if (w.state.quit) {
    closeWindow(w);
    return false;
  }
  return true;
}

function dispatch(w, input) {
  if (apply(w, input)) send(w);
}

/** A window closed by its model (q) or by its button: its run, if it has one, stopped; the app quit after the last. */
function closeWindow(w) {
  if (w.closed) return;
  w.closed = true;
  if (!w.state.quit) {
    // (Closed by its button: what quitting stops (an unbound run) stopped all the same.)
    w.state = ui.update(w.state, 'ctrl-c');
    for (const e of w.state.effects) if (e.kind !== 'window') ui.perform(e, () => {}, { self: process.pid });
  }
  windows.delete(w.id);
  if (windows.size === 0 || TEST) app.quit();
  else if (w.win && !w.win.isDestroyed()) w.win.close();
}

ipcMain.on('input', (event, input) => {
  const w = fromSender(event.sender);
  trace(`input ${JSON.stringify(input)}${w ? ` from window ${w.win.id}` : ''}`);
  if (w) dispatch(w, input);
});
ipcMain.on('ready', (event) => {
  const w = fromSender(event.sender);
  if (!w) return;
  if (TEST && w === first) w.win.webContents.send('test');
  sendTheme(w);
  w.shown = '';
  const was = w.sentLang;
  w.sentLang = null;
  if (was) sendLang(w, was);
  send(w);
});

// (A test's steps: each step's inputs together once the page has drawn what the last one asked for, then the view
// sent again, so that each step is reported once it has settled. A step { "hold": true } leaves the window as it is,
// for FrogLight's own steps: its scripted keys, its shots.)
const reports = [];
let held = false;
ipcMain.on('report', (event, what) => {
  if (!TEST || held || !(what.seq >= expectFrom) || fromSender(event.sender) !== first) return;
  expectFrom = Infinity;
  reports.push(what);
  const step = TEST[reports.length - 1];
  if (!step) {
    process.stdout.write(`SCALPEL-WINDOW ${JSON.stringify(reports)}\n`);
    if (apply(first, 'ctrl-c')) app.quit();
    return;
  }
  if (step.page) first.win.webContents.send('test', step.page);
  if (step.hold) {
    held = true;
    return;
  }
  for (const input of step.inputs || []) if (!apply(first, input)) return;
  const again = () => {
    expectFrom = seq + 1;
    first.shown = '';
    send(first);
  };
  if (step.wait) setTimeout(again, step.wait);
  else if (step.until === 'running') {
    const since = Date.now();
    const poll = setInterval(() => {
      const state = first.state;
      if ((state.b && state.b.sample && state.b.sample.processes.length >= 2 && !state.busy) || Date.now() - since > 30000 || (state.unbound && /ended|failed/.test(state.unbound.phase))) {
        clearInterval(poll);
        again();
      }
    }, 200);
  } else again();
});

/**
 * A window and its model. The first: the trees listed, or --pid's opened. Another (n): `slot`'s tree shown at once
 * and going on by itself, the trees listed behind it (q goes back to them), a little below and right of `from`.
 */
function openWindow({ slot = null, from = null } = {}) {
  const at = from && from.win && !from.win.isDestroyed() ? from.win.getBounds() : null;
  const win = new BrowserWindow({
    width: 1180,
    height: 820,
    ...(at && (at.x || at.y) ? { x: at.x + 32, y: at.y + 32 } : {}),
    show: false,
    title: 'Scalpel',
    icon: ICON,
    titleBarStyle: 'hidden',
    titleBarOverlay: { ...barColors(), height: TITLE_BAR },
    backgroundColor: darkNow() ? '#14161b' : '#f5f6f8',
    webPreferences: { preload: path.join(__dirname, 'preload.cjs'), contextIsolation: true, sandbox: true },
  });
  const lang = from ? from.state.lang : options.lang || savedLang();
  const w = {
    id: win.webContents.id,
    win,
    state: ui.initial({ every: options.every, json: options.json, top: options.top, lang, now: Date.now(), windows: true, runSettings: runSettings || (runSettings = savedRunSettings()) }),
    shown: '',
    sentLang: null,
    closed: false,
  };
  w.write = writerOf(w);
  windows.set(w.id, w);
  if (!first) first = w;
  win.once('ready-to-show', () => win.show());
  win.on('closed', () => closeWindow(w));
  win.loadFile(path.join(__dirname, 'index.html'));
  if (slot) {
    dispatch(w, { type: 'adopt', slot });
    ui.perform({ kind: 'list' }, (input) => dispatch(w, input), { self: process.pid });
  } else {
    dispatch(w, options.pid ? { type: 'open', pid: options.pid } : 'r');
    if (options.pid) ui.perform({ kind: 'list' }, (input) => dispatch(w, input), { self: process.pid });
  }
  return w;
}

app.whenReady().then(() => {
  if (process.platform === 'darwin' && app.dock && typeof app.dock.setIcon === 'function') app.dock.setIcon(ICON);
  openWindow();
  const timer = setInterval(() => {
    const now = Date.now();
    for (const w of [...windows.values()]) dispatch(w, { type: 'tick', now });
  }, 1000);
  if (timer.unref) timer.unref();
});

app.on('window-all-closed', () => app.quit());
