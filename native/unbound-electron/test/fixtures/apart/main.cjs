// The documents of site.cjs, each in the page of a hidden window that holds it: prints what each read and what its
// requests said, `APART {json}`, and quits. APART_ONLY: some of them, by name, a `|` between two.
const { app, BrowserWindow } = require('electron');
const { site } = require('./site.cjs');

app.whenReady().then(async () => {
  const s = await site();
  // (Tall: an iframe below the window's edge waits to be scrolled to.)
  const win = new BrowserWindow({ width: 500, height: 600, show: false });
  const only = process.env.APART_ONLY ? process.env.APART_ONLY.split('|') : undefined;
  const seen = await s.run((url) => win.loadURL(url).catch(() => {}), only);
  process.stdout.write(`APART ${JSON.stringify(seen)}\n`, () => app.exit(0));
});
app.on('window-all-closed', () => app.quit());
