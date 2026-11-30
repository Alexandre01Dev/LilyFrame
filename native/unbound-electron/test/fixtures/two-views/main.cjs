'use strict';
// Two WebContentsViews side by side in one window (test/two-views.test.cjs), each with its own preload and IPC, the
// window's own page a header above them. Once both pages have loaded, the right view is moved and made smaller. Each
// press a page hears comes back to this process over that page's IPC (who sent it, where in the page), and is answered.
// Printed: `TWOVIEWS <json>` once both pages were pressed (or TWO_VIEWS_TIMEOUT_MS passed); the app quits
// TWO_VIEWS_QUIT_MS after it started (the window's picture is taken before that). userData in a temporary folder: the
// test's (TWO_VIEWS_USER_DATA), or one made here and removed when the app ends.
const { app, BrowserWindow, WebContentsView, ipcMain } = require('electron');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');

const userData = process.env.TWO_VIEWS_USER_DATA || fs.mkdtempSync(path.join(os.tmpdir(), 'two-views-'));
if (!process.env.TWO_VIEWS_USER_DATA) process.on('exit', () => fs.rmSync(userData, { recursive: true, force: true }));
app.setPath('userData', userData);

const report = { ready: {}, clicks: [], moved: null };
let printed = false;
function print(extra) {
  if (printed) return;
  printed = true;
  process.stdout.write(`TWOVIEWS ${JSON.stringify({ ...report, ...extra })}\n`);
}

app.whenReady().then(() => {
  const win = new BrowserWindow({ width: 820, height: 540, title: 'Two views', backgroundColor: '#e7e5e4' });
  win.loadFile(path.join(__dirname, 'window.html'));
  const make = (name) => {
    const view = new WebContentsView({ webPreferences: { preload: path.join(__dirname, `preload-${name}.cjs`) } });
    win.contentView.addChildView(view);
    return view;
  };
  const left = make('left');
  const right = make('right');
  left.setBounds({ x: 12, y: 56, width: 392, height: 472 });
  right.setBounds({ x: 416, y: 56, width: 392, height: 472 });
  const names = new Map([
    [left.webContents.id, 'left'],
    [right.webContents.id, 'right'],
  ]);
  ipcMain.on('ready', (e, info) => {
    report.ready[info.name] = { ...info, sender: names.get(e.sender.id) || `contents ${e.sender.id}` };
    if (report.ready.left && report.ready.right && !report.moved) {
      // Both loaded: the right view moved and made smaller.
      setTimeout(() => {
        right.setBounds({ x: 430, y: 80, width: 370, height: 300 });
        report.moved = right.getBounds();
      }, 800);
    }
  });
  ipcMain.on('pressed', (e, press) => {
    report.clicks.push({ ...press, sender: names.get(e.sender.id) || `contents ${e.sender.id}` });
    e.sender.send('ack', press.count);
    if (report.clicks.some((c) => c.name === 'left') && report.clicks.some((c) => c.name === 'right')) print();
  });
  left.webContents.loadFile(path.join(__dirname, 'page.html'), { query: { side: 'left' } });
  right.webContents.loadFile(path.join(__dirname, 'page.html'), { query: { side: 'right' } });
  setTimeout(() => print({ timedOut: true }), Number(process.env.TWO_VIEWS_TIMEOUT_MS || 20000)).unref();
  setTimeout(() => app.quit(), Number(process.env.TWO_VIEWS_QUIT_MS || 25000));
});

app.on('window-all-closed', () => app.quit());
// (What came, if not all, said before it goes.)
app.on('will-quit', () => print({ timedOut: true }));
