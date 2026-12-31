'use strict';
// Which texts of site.cjs's pages ran under the policy of their answer's header: `TEXTS {json}`, and quits.
const { app, BrowserWindow } = require('electron');
const { site, PRESS } = require('./site.cjs');

app.whenReady().then(async () => {
  const win = new BrowserWindow({ width: 500, height: 400, show: false });
  const { cases } = await site();
  const found = {};
  for (const { name, url } of cases.filter((c) => c.name.endsWith('(header)'))) {
    await win.loadURL(url).catch(() => {});
    // (The app's own script, which no policy of the page's holds.)
    await win.webContents.executeJavaScript(PRESS);
    await new Promise((ok) => setTimeout(ok, 250));
    found[name] = JSON.parse(await win.webContents.executeJavaScript('JSON.stringify(self.ran || [])'));
  }
  process.stdout.write(`TEXTS ${JSON.stringify(found)}\n`, () => app.exit(0));
});
app.on('window-all-closed', () => {});
