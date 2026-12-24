// The pages of site.cjs in a hidden window: prints which of the documents in their iframes were shown, `FRAMING {json}`,
// and quits.
const { app, BrowserWindow } = require('electron');
const { site } = require('./site.cjs');

app.whenReady().then(async () => {
  const s = await site();
  const win = new BrowserWindow({ width: 600, height: 400, show: false });
  const seen = await s.run((url) => win.loadURL(url).catch(() => {}));
  process.stdout.write(`FRAMING ${JSON.stringify(seen)}\n`, () => app.exit(0));
});
app.on('window-all-closed', () => app.quit());
