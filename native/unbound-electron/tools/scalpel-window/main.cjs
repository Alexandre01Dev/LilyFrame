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
const fs = require('node:fs');
const path = require('node:path');
const { app, BrowserWindow, ipcMain, dialog, nativeTheme } = require('electron');
const ui = require('../scalpel-ui.cjs');
const i18n = require('../scalpel-i18n.cjs');

// (The app's name is package.json's productName, Scalpel: the menu bar's on macOS. Its icon, drawn by make-icon.cjs:
// the window's and the Dock's in Electron. The window's title follows the page's, Scalpel and the screen shown.)
const ICON = path.join(__dirname, 'icons', 'scalpel-512.png');

const TEST = process.env.SCALPEL_WINDOW_TEST ? JSON.parse(process.env.SCALPEL_WINDOW_TEST) : null;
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
function sendTheme() {
  if (!win || win.isDestroyed()) return;
  win.webContents.send('theme', { theme, system: systemTheme() });
  if (process.platform !== 'darwin') {
    try {
      win.setTitleBarOverlay({ ...barColors(), height: TITLE_BAR });
    } catch {}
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
let sentLang = null;
function sendLang(lang) {
  if (lang === sentLang) return;
  if (sentLang !== null && !TEST && !options.lang) {
    try {
      fs.mkdirSync(path.dirname(langFile()), { recursive: true });
      fs.writeFileSync(langFile(), `${JSON.stringify({ lang })}\n`);
    } catch {}
  }
  sentLang = lang;
  win.webContents.send('lang', { lang, langs: i18n.LANGS, names: i18n.NAMES, dict: i18n.dictionary(lang) });
}

let state = ui.initial({ every: options.every, json: options.json, top: options.top, lang: options.lang || savedLang(), now: Date.now() });
let win = null;
let shown = '';
// (Each view sent is numbered: a test's step takes the report of a view sent after it, not of one drawn before.)
let seq = 0;
let expectFrom = 0;

function send() {
  if (!win || win.isDestroyed()) return;
  const v = ui.view(state);
  const text = JSON.stringify(v);
  if (text === shown) return;
  shown = text;
  sendLang(v.lang);
  win.webContents.send('view', { ...v, seq: ++seq });
  trace(`view ${seq} sent (${v.screen})`);
}

/** A file saved where the person says (the system's dialog, the model's name proposed); a test's where it is told. */
async function write(file, text) {
  if (TEST) {
    fs.writeFileSync(file, text);
    return file;
  }
  const title = i18n.within(state.lang, () => i18n.tr('Save the sample as JSON'));
  const r = await dialog.showSaveDialog(win, { title, defaultPath: file, filters: [{ name: 'JSON', extensions: ['json'] }] });
  if (r.canceled || !r.filePath) return false;
  fs.writeFileSync(r.filePath, text);
  return r.filePath;
}

/** An input applied to the model and its effects started; false once the model has quit. */
function apply(input) {
  state = ui.update(state, input);
  const effects = state.effects;
  state = { ...state, effects: [] };
  for (const e of effects) ui.perform(e, dispatch, { self: process.pid, write });
  if (state.quit) app.quit();
  return !state.quit;
}

function dispatch(input) {
  if (apply(input)) send();
}

ipcMain.on('input', (_event, input) => {
  trace(`input ${JSON.stringify(input)}`);
  dispatch(input);
});
ipcMain.on('ready', () => {
  if (TEST && win) win.webContents.send('test');
  sendTheme();
  shown = '';
  const was = sentLang;
  sentLang = null;
  if (was) sendLang(was);
  send();
});

// (A test's steps: each step's inputs together once the page has drawn what the last one asked for, then the view
// sent again, so that each step is reported once it has settled. A step { "hold": true } leaves the window as it is,
// for FrogLight's own steps: its scripted keys, its shots.)
const reports = [];
let held = false;
ipcMain.on('report', (_event, what) => {
  if (!TEST || held || !(what.seq >= expectFrom)) return;
  expectFrom = Infinity;
  reports.push(what);
  const step = TEST[reports.length - 1];
  if (!step) {
    process.stdout.write(`SCALPEL-WINDOW ${JSON.stringify(reports)}\n`);
    if (apply('ctrl-c')) app.quit();
    return;
  }
  if (step.page && win) win.webContents.send('test', step.page);
  if (step.hold) {
    held = true;
    return;
  }
  for (const input of step.inputs || []) if (!apply(input)) return;
  const again = () => {
    expectFrom = seq + 1;
    shown = '';
    send();
  };
  if (step.wait) setTimeout(again, step.wait);
  else if (step.until === 'running') {
    const since = Date.now();
    const poll = setInterval(() => {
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
  win.loadFile(path.join(__dirname, 'index.html'));
  const timer = setInterval(() => dispatch({ type: 'tick', now: Date.now() }), 1000);
  if (timer.unref) timer.unref();
  dispatch(options.pid ? { type: 'open', pid: options.pid } : 'r');
  if (options.pid) ui.perform({ kind: 'list' }, dispatch, { self: process.pid });
});

app.on('window-all-closed', () => app.quit());
