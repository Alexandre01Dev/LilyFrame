'use strict';
// What `autofocus` gives the focus, page by page (pages.cjs), then where a letter typed in the last goes.
const { app, BrowserWindow } = require('electron');
const { answers } = require('./pages.cjs');

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

app.whenReady().then(async () => {
  const win = new BrowserWindow({ width: 400, height: 300, show: false });
  const said = await answers((url) => win.loadURL(url));
  for (const type of ['keyDown', 'char', 'keyUp']) win.webContents.sendInputEvent({ type, keyCode: 'x' });
  await sleep(100);
  said.typed = await win.webContents.executeJavaScript('b.value');
  process.stdout.write(`AUTOFOCUS ${JSON.stringify(said)}\n`, () => app.exit(0));
});
app.on('window-all-closed', () => {});
