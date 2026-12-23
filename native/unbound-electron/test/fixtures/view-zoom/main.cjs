'use strict';
// A WebContentsView's page zoomed by its contents: what it is told, where it hears a press, another page in the view, and
// a view opened at a zoom. Reported on a line `VIEWZOOM <json>`.
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { app, BaseWindow, WebContentsView } = require('electron');

const userData = fs.mkdtempSync(path.join(os.tmpdir(), 'view-zoom-'));
process.on('exit', () => fs.rmSync(userData, { recursive: true, force: true }));
app.setPath('userData', userData);
const later = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
const page = path.join(__dirname, 'page.html');
const READ = `(() => { const c = getComputedStyle(m); return { ratio: devicePixelRatio, size: [innerWidth, innerHeight], color: c.color, weight: c.fontWeight,
  border: getComputedStyle(press).borderTopWidth, left: press.getBoundingClientRect().left, heard } })()`;
app.whenReady().then(async () => {
  const win = new BaseWindow({ width: 700, height: 500, show: false });
  const open = async (webPreferences) => {
    const view = new WebContentsView({ webPreferences });
    win.contentView.addChildView(view);
    view.setBounds({ x: 50, y: 30, width: 420, height: 300 });
    await view.webContents.loadFile(page);
    await later(400);
    return view.webContents;
  };
  const contents = await open({});
  const read = async () => ({ ...(await contents.executeJavaScript(READ)), factor: contents.getZoomFactor() });
  const report = { before: await read() };
  contents.setZoomFactor(1.5);
  await later(500);
  // (In the view's points: the middle of the button, 80 by 80 of the page's, a half further.)
  for (const type of ['mouseMove', 'mouseDown', 'mouseUp']) contents.sendInputEvent({ type, x: 120, y: 120, button: 'left', clickCount: 1 });
  await later(400);
  report.zoomed = await read();
  await contents.loadFile(page);
  await later(500);
  report.again = await read();
  contents.setZoomFactor(1);
  await later(500);
  report.back = await read();
  report.opened = await (await open({ zoomFactor: 2 })).executeJavaScript(READ);
  process.stdout.write(`VIEWZOOM ${JSON.stringify(report)}\n`);
  app.quit();
}).catch((e) => {
  process.stderr.write(`${e.stack}\n`);
  app.exit(1);
});
