// The pages of site.cjs in a hidden window: prints what the server received of them, `LAST {json}`, and quits.
const { app, BrowserWindow } = require('electron');
const { site } = require('./site.cjs');

app.whenReady().then(async () => {
  const s = await site();
  const win = new BrowserWindow({ width: 400, height: 300, show: false });
  const received = await s.run((url) => win.loadURL(url).catch(() => {}), () => win.close());
  process.stdout.write(`LAST ${JSON.stringify(received)}\n`, () => app.exit(0));
});
app.on('window-all-closed', () => {});
