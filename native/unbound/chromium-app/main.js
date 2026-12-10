// unbound-chromium's window: the page Chrome was asked to open (`--app=<url>` or a URL), in one window with no browser
// around it, as Chrome's app mode shows one. bin/unbound-chromium.js reads Chrome's command line and gives this app
// what it understood in UNBOUND_CHROMIUM (JSON): { url, width, height, x, y, headless, fullscreen, maximized }.
//
// UNBOUND_CHROMIUM_TIMING=1: the time from the launcher's start to the page's load is printed
// (`UNBOUND_CHROMIUM_LOADED <ms>`), and UNBOUND_CHROMIUM_EXIT_AFTER_LOAD=1 quits then (tools/measure-chromium.cjs).
'use strict';
const { app, BrowserWindow, Menu } = require('electron');

const opts = JSON.parse(process.env.UNBOUND_CHROMIUM || '{}');
const started = Number(process.env.UNBOUND_CHROMIUM_STARTED) || Date.now();

Menu.setApplicationMenu(null);
app.whenReady().then(() => {
  const win = new BrowserWindow({
    width: opts.width || 1024,
    height: opts.height || 768,
    ...(Number.isFinite(opts.x) && Number.isFinite(opts.y) ? { x: opts.x, y: opts.y } : {}),
    show: !opts.headless,
    fullscreen: !!opts.fullscreen,
    autoHideMenuBar: true,
    webPreferences: { contextIsolation: true, sandbox: true },
  });
  if (opts.maximized) win.maximize();
  win.webContents.on('page-title-updated', (_e, title) => win.setTitle(title));
  win.webContents.on('did-finish-load', () => {
    if (process.env.UNBOUND_CHROMIUM_TIMING === '1') process.stdout.write(`UNBOUND_CHROMIUM_LOADED ${Date.now() - started}\n`);
    if (process.env.UNBOUND_CHROMIUM_EXIT_AFTER_LOAD === '1') app.quit();
  });
  win.loadURL(opts.url || 'about:blank').catch((e) => {
    process.stderr.write(`unbound-chromium: ${opts.url}: ${e.message}\n`);
  });
});
app.on('window-all-closed', () => app.quit());
