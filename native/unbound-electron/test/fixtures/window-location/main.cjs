'use strict';
// What writing `window.location` does: the property itself (steps.cjs), then where pages go by it (site.cjs), and what of them is read once they went
// (stays.cjs).
const { app, BrowserWindow } = require('electron');
const path = require('node:path');
const steps = require('./steps.cjs');
const { site } = require('./site.cjs');
const { stays } = require('./stays.cjs');

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

app.whenReady().then(async () => {
  const win = new BrowserWindow({ width: 500, height: 500, show: false });
  const page = win.webContents;
  await win.loadFile(path.join(__dirname, 'page.html'));
  await sleep(500);
  const written = await steps({ sleep, js: (code) => page.executeJavaScript(code) });
  const go = (url) => win.loadURL(url).catch(() => {});
  const went = await (await site()).run(go, require('./chromium-site.json'));

  // Which addresses stop the reading of the page that writes them; and what its app has to say of it.
  const fails = [];
  page.on('did-fail-load', (_e, _errno, code) => fails.push(code));
  page.on('will-navigate', (e, url) => {
    const does = new URL(url).searchParams.get('app');
    if (does) e.preventDefault();
    if (does === 'loads') go(url.replace('app=loads&n=1', 'n=2'));
  });
  const empty = {};
  const read = await (await stays({ app: true })).run(go, async (name) => {
    // (A page of the web that did not answer, its place taken: where the window is, and what it shows.)
    if (!/nobody there|not found|never asked/.test(name)) return;
    for (let i = 0; i < 100 && page.getURL().includes('/page?'); i++) await sleep(50);
    empty[name] = [fails.splice(0).join(), page.getURL().replace(/:\d+/, ':port'), await page.executeJavaScript('document.body.childNodes.length')];
  });
  // An app's own page: another site and a mail are not opened without the user's gesture, nor what is no page of its site.
  const own = {};
  for (const to of ['https://unbound.test/', 'mailto:a@unbound.test', 'nobody-handles:x', '../../../nowhere.html', '#part']) {
    await win.loadFile(path.join(__dirname, 'own.html'), { search: '?' + encodeURIComponent(to) });
    await sleep(300);
    own[to] = await page.executeJavaScript('told.join(", ")');
  }
  process.stdout.write(`WHERE ${JSON.stringify({ written, went, read, empty, own })}\n`, () => app.exit(0));
});
app.on('window-all-closed', () => {});
