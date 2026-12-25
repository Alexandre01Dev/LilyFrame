'use strict';
// Each case of site.cjs in a window of its own, four at a time; its lines, as chromium.txt has them, in the report `KINDS`.
const { app, BrowserWindow } = require('electron');
const { CASES, serve } = require('./site.cjs');

app.whenReady().then(async () => {
  const only = process.env.REQUEST_KINDS_CASES;
  const names = only ? only.split('|') : Object.keys(CASES);
  const lines = [];
  const next = async () => {
    for (let name; (name = names.shift()) !== undefined; ) {
      const { rows } = await serve(name);
      const window = new BrowserWindow({ width: 400, height: 300, show: false });
      lines.push(...(await rows(async (url) => void window.loadURL(url).catch(() => {}))));
      window.destroy();
    }
  };
  // (The windows destroyed between two cases are not the app's end.)
  app.on('window-all-closed', () => {});
  await Promise.all([next(), next(), next(), next()]);
  process.stdout.write(`KINDS ${JSON.stringify(lines)}\n`);
  app.quit();
});
