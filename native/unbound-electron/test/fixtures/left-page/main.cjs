// A minimal Electron app (test/left-page.test.cjs): a window goes from page to page while what it asked the page before,
// and what that page asked, is still out. The main process prints one `LEFT {json}` line and quits.
const path = require('node:path');
const { app, BrowserWindow, ipcMain } = require('electron');
const { onLoopbacks } = require('../loopbacks.cjs');

const later = (ms, value) => new Promise((done) => setTimeout(done, ms, value));

app.whenReady().then(async () => {
  const port = await onLoopbacks((req, res) => res.writeHead(200, { 'content-type': 'text/html' }).end(`<!doctype html><body>${req.url}`));
  const own = `http://127.0.0.1:${port}`;
  const other = `http://localhost:${port}`;
  const win = new BrowserWindow({ width: 300, height: 200, show: false, webPreferences: { preload: path.join(__dirname, 'preload.cjs'), sandbox: true, contextIsolation: true } });
  const wc = win.webContents;
  const click = (to) => `{ const a = document.createElement('a'); a.href = ${JSON.stringify(to)}; document.body.append(a); a.click(); 'clicked'; }`;
  const settled = (asked) => Promise.race([asked.then((v) => ['answered', v], (e) => ['refused', e.message]), later(4000, ['nothing'])]);
  const loaded = () => new Promise((done) => wc.once('did-finish-load', done));

  // Several questions open as a script clicks a link to another site.
  await win.loadURL(`${own}/a`);
  const never = [wc.executeJavaScript('new Promise(() => {})'), wc.executeJavaScript('new Promise(() => {})')];
  const next = loaded();
  const asked = [...never, wc.executeJavaScript(click(`${other}/b`))].map(settled);
  await next;
  const questions = await Promise.all(asked);
  const after = await settled(wc.executeJavaScript('location.pathname'));

  // A page asks the main process (`invoke`) and goes before the answer; the next one asks something else.
  ipcMain.handle('slow', () => later(700, 'for the page before'));
  ipcMain.handle('slower', () => later(1500, 'for this page'));
  await win.loadURL(`${own}/c`);
  const there = loaded();
  wc.executeJavaScript(`ask('slow'); ${click(`${other}/d`)}`).catch(() => {});
  await there;
  const invoked = await settled(wc.executeJavaScript(`ask('slower')`));

  process.stdout.write(`LEFT ${JSON.stringify({ questions, after, invoked })}\n`, () => app.exit(0));
});
app.on('window-all-closed', () => app.quit());
