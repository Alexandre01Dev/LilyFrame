// The page of site.cjs in a hidden window: prints what was asked for and read, `ONCE {json}`, and quits.
const { app, BrowserWindow } = require('electron');
const { site } = require('./site.cjs');

app.whenReady().then(async () => {
  const s = await site();
  const win = new BrowserWindow({ width: 900, height: 900, useContentSize: true, show: false });
  const seen = await s.run((url) => win.loadURL(url).catch(() => {}));
  process.stdout.write(`ONCE ${JSON.stringify(seen)}\n`, () => app.exit(0));
});
app.on('window-all-closed', () => app.quit());
