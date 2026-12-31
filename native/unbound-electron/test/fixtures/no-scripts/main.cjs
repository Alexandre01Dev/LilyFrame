'use strict';
// What of site.cjs's pages ran, each in a hidden window: `RAN {json}`, and quits. NO_SCRIPTS_ONLY: the pages whose names have that.
const { app, BrowserWindow } = require('electron');
const { site } = require('./site.cjs');

app.whenReady().then(async () => {
  const win = new BrowserWindow({ width: 700, height: 500, show: false });
  const only = process.env.NO_SCRIPTS_ONLY;
  const found = await (await site()).run((url) => win.loadURL(url).catch(() => {}), (name) => !only || name.startsWith(only));
  process.stdout.write(`RAN ${JSON.stringify(found)}\n`, () => app.exit(0));
});
app.on('window-all-closed', () => {});
