'use strict';
// Where the page is once something took the focus (steps.cjs), by a script and by input events.
const { app, BrowserWindow } = require('electron');
const path = require('node:path');
const steps = require('./steps.cjs');

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

app.whenReady().then(async () => {
  const win = new BrowserWindow({ width: 500, height: 400, useContentSize: true, show: false });
  const page = win.webContents;
  await win.loadFile(path.join(__dirname, 'page.html'));
  await sleep(500);
  const send = async (event, after = 15) => {
    page.sendInputEvent(event);
    await sleep(after);
  };
  const mouse = (type) => (x, y, clickCount = 1, shift = false) => send({ type, x, y, button: 'left', clickCount, modifiers: shift ? ['shift'] : [] });
  const said = await steps({
    sleep,
    js: (code) => page.executeJavaScript(code),
    down: mouse('mouseDown'),
    up: mouse('mouseUp'),
    move: mouse('mouseMove'),
    key: async (keyCode, shift = false, held = []) => {
      const modifiers = shift ? ['shift', ...held] : held;
      await send({ type: 'keyDown', keyCode, modifiers }, 0);
      await send({ type: 'keyUp', keyCode, modifiers }, 30);
    },
    text: async (typed) => {
      for (const keyCode of typed) {
        await send({ type: 'keyDown', keyCode }, 0);
        await send({ type: 'char', keyCode }, 0);
        await send({ type: 'keyUp', keyCode });
      }
    },
  });
  process.stdout.write(`SCROLLED ${JSON.stringify(said)}\n`, () => app.exit(0));
});
app.on('window-all-closed', () => {});
