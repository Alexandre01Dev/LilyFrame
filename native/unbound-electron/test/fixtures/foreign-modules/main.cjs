// The page of site.cjs in a hidden window: prints what each of its ways to a module read and what its requests said,
// `MODULES {json}`, and quits.
const { app, BrowserWindow } = require('electron');
const { site } = require('./site.cjs');

app.whenReady().then(async () => {
  const s = await site();
  const win = new BrowserWindow({ width: 500, height: 400, show: false });
  const seen = await s.run((url) => win.loadURL(url).catch(() => {}));
  process.stdout.write(`MODULES ${JSON.stringify(seen)}\n`, () => app.exit(0));
});
app.on('window-all-closed', () => app.quit());
