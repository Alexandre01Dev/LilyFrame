'use strict';
// What `:active` finds for a page's scripts while something is pressed (steps.cjs), by input events.
const { app, BrowserWindow } = require('electron');
const path = require('node:path');
const steps = require('./steps.cjs');

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

app.whenReady().then(async () => {
  const win = new BrowserWindow({ width: 500, height: 500, show: false });
  const page = win.webContents;
  await win.loadFile(path.join(__dirname, 'page.html'));
  await sleep(500);
  const send = async (event, after = 15) => {
    page.sendInputEvent(event);
    await sleep(after);
  };
  const mouse = (type) => (x, y) => send({ type, x, y, button: 'left', clickCount: 1 });
  const said = await steps({
    sleep,
    js: (code) => page.executeJavaScript(code),
    down: mouse('mouseDown'),
    up: mouse('mouseUp'),
    move: mouse('mouseMove'),
  });
  process.stdout.write(`PRESSED ${JSON.stringify(said)}\n`, () => app.exit(0));
});
app.on('window-all-closed', () => {});
