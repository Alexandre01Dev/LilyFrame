// The steps of site.cjs (two sites of one server) gone through by a hidden window: prints the cookies each request came
// with, `SAMESITE {json}`, and quits.
const { app, BrowserWindow } = require('electron');
const { site } = require('./site.cjs');

app.whenReady().then(async () => {
  const s = await site();
  // (Tall: an iframe below the window's edge waits to be scrolled to.)
  const win = new BrowserWindow({ width: 400, height: 900, show: false });
  // (A window posts no form yet: those steps are the probe's.)
  const seen = await s.run((url) => win.loadURL(url).catch(() => {}), false);
  process.stdout.write(`SAMESITE ${JSON.stringify(seen)}\n`, () => app.exit(0));
});
app.on('window-all-closed', () => app.quit());
