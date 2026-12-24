'use strict';
// What the user is in the middle of, over the page's changes that have it compiled again whole (steps.cjs), by input events.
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
    wheel: (x, y, down) => send({ type: 'mouseWheel', x, y, deltaX: 0, deltaY: -down }),
    key: async (keyCode) => {
      await send({ type: 'keyDown', keyCode }, 0);
      await send({ type: 'keyUp', keyCode }, 30);
    },
    text: async (typed) => {
      for (const keyCode of typed) {
        await send({ type: 'keyDown', keyCode }, 0);
        await send({ type: 'char', keyCode }, 0);
        await send({ type: 'keyUp', keyCode });
      }
    },
  });
  process.stdout.write(`AGAIN ${JSON.stringify(said)}\n`, () => app.exit(0));
});
app.on('window-all-closed', () => {});
