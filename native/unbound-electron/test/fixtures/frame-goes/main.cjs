// The site's cases gone through, each in a window of its own. GOES_CASES: only these, `|` between them.
const { app, BrowserWindow } = require('electron');
const { site } = require('./site.cjs');

if (process.env.GOES_EVENTS) require('./events.cjs');
else app.whenReady().then(async () => {
  const only = process.env.GOES_CASES ? process.env.GOES_CASES.split('|') : undefined;
  const report = await (await site(only)).run(
    (url) => {
      const win = new BrowserWindow({ width: 400, height: 300, show: false });
      win.loadURL(url).catch(() => {});
      return win;
    },
    (x, y, win) => {
      for (const type of ['mouseMove', 'mouseDown', 'mouseUp']) win.webContents.sendInputEvent({ type, x, y, button: 'left', clickCount: 1 });
    },
    Number(process.env.GOES_WAIT) || 2500,
    4,
    (win) => win.destroy(),
  );
  process.stdout.write(`GOES ${JSON.stringify(report)}\n`, () => app.exit(0));
});
app.on('window-all-closed', () => {});
