// The site's pages gone through by a window, and when the main process hears that each has loaded.
const { app, BrowserWindow } = require('electron');
const { site } = require('./site.cjs');

app.whenReady().then(async () => {
  const win = new BrowserWindow({ width: 400, height: 300, show: false });
  const loaded = {};
  const report = await (await site()).run((url) => {
    const asked = Date.now();
    win.loadURL(url).then(() => (loaded[new URL(url).pathname.slice(1)] = Date.now() - asked), () => {});
  });
  process.stdout.write(`LOADED ${JSON.stringify({ report, loaded })}\n`, () => app.exit(0));
});
app.on('window-all-closed', () => {});
