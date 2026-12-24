// The page of site.cjs in a hidden window of 400 by 300: prints what its iframes asked for, `BELOW {json}`, and quits.
const { app, BrowserWindow } = require('electron');
const { site } = require('./site.cjs');

app.whenReady().then(async () => {
  const s = await site();
  const win = new BrowserWindow({ width: 400, height: 300, useContentSize: true, show: false });
  const seen = await s.run((url) => win.loadURL(url).catch(() => {}));
  process.stdout.write(`BELOW ${JSON.stringify(seen)}\n`, () => app.exit(0));
});
app.on('window-all-closed', () => app.quit());
