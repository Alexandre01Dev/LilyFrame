// The pages of site.cjs in a hidden window: prints what the server was told of them, `LAST {json}`, and quits. (Each
// iframe runs in a world of its own here: the order of what they say is the one its session sees them ask in.)
const { app, BrowserWindow } = require('electron');
const { site } = require('./site.cjs');

app.whenReady().then(async () => {
  const s = await site();
  const win = new BrowserWindow({ width: 400, height: 300, show: false });
  const asked = [];
  win.webContents.session.webRequest.onBeforeRequest((details, go) => {
    asked.push(new URL(details.url).search);
    go({});
  });
  const report = await s.run((url) => win.loadURL(url).catch(() => {}), asked);
  process.stdout.write(`LAST ${JSON.stringify(report)}\n`, () => app.exit(0));
});
app.on('window-all-closed', () => {});
