'use strict';
// Each case of site.cjs in a window of its own, four at a time; its line, as chromium.txt has it, in the report `REQUESTS`.
const { app, BrowserWindow } = require('electron');
const { CASES, serve } = require('./site.cjs');

app.whenReady().then(async () => {
  const names = process.env.IMAGE_REQUESTS_CASES ? process.env.IMAGE_REQUESTS_CASES.split('|') : Object.keys(CASES);
  const rows = {};
  const next = async () => {
    for (let name; (name = names.shift()) !== undefined; ) {
      const { url, row } = await serve(name);
      const window = new BrowserWindow({ width: 400, height: 300, show: false });
      window.loadURL(url).catch(() => {});
      rows[name] = await row();
      window.destroy();
    }
  };
  // (The windows destroyed between two cases are not the app's end.)
  app.on('window-all-closed', () => {});
  await Promise.all([next(), next(), next(), next()]);
  process.stdout.write(`REQUESTS ${JSON.stringify(rows)}\n`);
  app.quit();
});
