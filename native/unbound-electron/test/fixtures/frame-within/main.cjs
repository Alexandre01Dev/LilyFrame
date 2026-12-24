// The site's pages gone through by a window.
const { app, BrowserWindow } = require('electron');
const { site } = require('./site.cjs');

app.whenReady().then(async () => {
  const win = new BrowserWindow({ width: 800, height: 600, show: false });
  const report = await (await site()).run((url) => win.loadURL(url).catch(() => {}));
  process.stdout.write(`WITHIN ${JSON.stringify(report)}\n`, () => app.exit(0));
});
app.on('window-all-closed', () => {});
