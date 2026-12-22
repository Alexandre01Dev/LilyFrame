'use strict';
// A window whose page keeps its thread for good soon after it loads; its process number printed before that.
const { app, BrowserWindow } = require('electron');
app.whenReady().then(async () => {
  const win = new BrowserWindow({ show: false, width: 320, height: 200 });
  await win.loadFile('page.html');
  process.stdout.write(`page ${win.webContents.getOSProcessId()}\n`);
});
