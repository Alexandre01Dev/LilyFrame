// A minimal Electron app (test/node-preload.test.cjs) whose window's preload is not sandboxed (`sandbox: false`, with
// contextIsolation), as Discord's main window's: the preload reads a file with `fs` and exposes an API through
// contextBridge; the page calls it (values, promises, callbacks, errors) and reports through it. The main process prints
// one `NODEPRELOAD {json}` line and quits.
const path = require('node:path');
const { app, BrowserWindow, ipcMain } = require('electron');

let reported = false;
function report(seen) {
  if (reported) return;
  reported = true;
  process.stdout.write(`NODEPRELOAD ${JSON.stringify(seen)}\n`);
  app.quit();
}

ipcMain.on('report', (_event, seen) => report(seen));
ipcMain.handle('echo', (_event, value) => `echo: ${value}`);
ipcMain.on('sync-question', (event, value) => {
  event.returnValue = { answer: value * 2 };
});

app.whenReady().then(() => {
  const win = new BrowserWindow({
    width: 320,
    height: 200,
    show: true,
    webPreferences: { preload: path.join(__dirname, 'preload.cjs'), nodeIntegration: false, contextIsolation: true, sandbox: false },
  });
  win.webContents.on('did-finish-load', () => {
    setTimeout(() => win.webContents.send('ping', 7), 200);
  });
  win.loadFile('index.html');
  setTimeout(() => report({ timedOut: true }), Number(process.env.NODEPRELOAD_TIMEOUT_MS || 30000)).unref();
});

app.on('window-all-closed', () => app.quit());
