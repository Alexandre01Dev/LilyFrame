'use strict';
// Two WebContentsViews, one over the other; webContents.sendInputEvent to the lower one's contents. What each page heard
// is reported on a line `VIEWINPUT <json>`.
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { app, BrowserWindow, WebContentsView } = require('electron');

const userData = fs.mkdtempSync(path.join(os.tmpdir(), 'view-input-'));
process.on('exit', () => fs.rmSync(userData, { recursive: true, force: true }));
app.setPath('userData', userData);
const later = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
app.whenReady().then(async () => {
  const win = new BrowserWindow({ width: 600, height: 400, show: false });
  await win.loadFile(path.join(__dirname, 'window.html'));
  const [under, over] = [0, 1].map(() => new WebContentsView({ webPreferences: {} }));
  for (const view of [under, over]) {
    win.contentView.addChildView(view);
    view.setBounds({ x: 100, y: 50, width: 400, height: 300 });
    await view.webContents.loadFile(path.join(__dirname, 'page.html'));
  }
  await later(500);
  const { webContents } = under;
  const press = (x, y) => {
    webContents.sendInputEvent({ type: 'mouseMove', x, y });
    webContents.sendInputEvent({ type: 'mouseDown', x, y, button: 'left', clickCount: 1 });
    webContents.sendInputEvent({ type: 'mouseUp', x, y, button: 'left', clickCount: 1 });
  };
  press(60, 50);
  await later(300);
  press(60, 100);
  await later(300);
  webContents.sendInputEvent({ type: 'keyDown', keyCode: 'a' });
  webContents.sendInputEvent({ type: 'char', keyCode: 'a' });
  webContents.sendInputEvent({ type: 'keyUp', keyCode: 'a' });
  webContents.sendInputEvent({ type: 'mouseWheel', x: 200, y: 200, deltaX: 0, deltaY: -200 });
  await later(1000);
  const heard = (view) => view.webContents.executeJavaScript('({ heard, value: field.value, scrolled: scrollY })');
  process.stdout.write(`VIEWINPUT ${JSON.stringify({ under: await heard(under), over: await heard(over) })}\n`);
  app.quit();
}).catch((e) => {
  process.stderr.write(`${e.stack}\n`);
  app.exit(1);
});
