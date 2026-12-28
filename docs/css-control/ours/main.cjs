'use strict';
// Opens CONTROL_PAGE in our engine and writes what CONTROL_READ says of it, once it says something, in CONTROL_OUT.
// Started by ours.py, which says where everything is. In the window of Unbound Browser when CONTROL_BROWSER names its
// browser.cjs, else in one of its own.
const { app, BrowserWindow } = require('electron');
const fs = require('node:fs');
const { CONTROL_PAGE: page, CONTROL_READ: read, CONTROL_OUT: out, CONTROL_LIMIT: limit, CONTROL_BROWSER: live, CONTROL_PROFILE: profile, CONTROL_PHOTOS: photos } = process.env;
const sleep = (ms) => new Promise((done) => setTimeout(done, ms));
app.setPath('userData', profile);
async function open() {
  if (live) {
    const { Browser, userAgent } = require(live);
    app.userAgentFallback = userAgent();
    const browser = new Browser({ engine: 'V8', kept: true });
    await browser.ready;
    const tab = browser.open();
    browser.go(page);
    return tab.wc;
  }
  // (Shown without taking the focus: a window out of sight is not drawn, and the drawing is measured.)
  const window = new BrowserWindow({ width: 1280, height: 860, show: false });
  window.showInactive();
  window.loadURL(page);
  return window.webContents;
}
app.whenReady().then(async () => {
  const contents = await open(), start = Date.now();
  let said = null;
  while (!said && Date.now() - start < limit * 1000) {
    await sleep(500);
    said = await Promise.race([sleep(20000).then(() => null), contents.executeJavaScript(read).catch(() => null)]);
  }
  console.log(said ? `read after ${Date.now() - start} ms` : 'nothing came');
  if (said) fs.writeFileSync(out, String(said));
  // (CONTROL_PHOTOS: how far down the page is scrolled for each photograph, photo-<that>.png beside CONTROL_OUT.)
  for (const y of said && photos ? photos.split(',') : []) {
    await contents.executeJavaScript(`scrollTo(0, ${y}); [scrollY, devicePixelRatio].join(' ')`);
    await sleep(400);
    const to = require('node:path').join(require('node:path').dirname(out), `photo-${y}.png`);
    console.log(require('node:child_process').execFileSync('powershell', ['-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', require('node:path').join(__dirname, 'photo.ps1'), '-Of', String(process.pid), '-To', to], { encoding: 'utf8' }).trim());
  }
  app.exit(said ? 0 : 1);
}).catch((error) => { console.log(error.stack); app.exit(1); });
