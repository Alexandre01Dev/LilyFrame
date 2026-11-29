// A minimal Electron app (test/page-fetch.test.cjs): a window's page fetches from an HTTP server its main process
// started on this machine, with a header of its own, as VS Code's workbench fetches its
// extension gallery from its renderer. An Electron renderer reaches any origin, localhost included. The main process
// prints one `FETCHED {json}` line: what the page got (or the error it saw) and what the server was asked.
const http = require('node:http');
const path = require('node:path');
const { app, BrowserWindow, ipcMain } = require('electron');

const asked = [];
let reported = false;
function report(seen) {
  if (reported) return;
  reported = true;
  process.stdout.write(`FETCHED ${JSON.stringify({ ...seen, asked })}\n`);
  app.quit();
}

ipcMain.on('report', (_event, seen) => report(seen));

const server = http.createServer((req, res) => {
  asked.push(`${req.method} ${req.url} ${req.headers['x-gallery'] || '-'}`);
  res.setHeader('Access-Control-Allow-Origin', '*');
  res.setHeader('Access-Control-Allow-Headers', 'X-Gallery');
  if (req.method === 'OPTIONS') return res.end();
  res.setHeader('Content-Type', 'application/json');
  res.end(JSON.stringify({ hello: 'from main' }));
});

app.whenReady().then(() => {
  server.listen(0, '127.0.0.1', () => {
    const win = new BrowserWindow({
      width: 320,
      height: 200,
      webPreferences: { preload: path.join(__dirname, 'preload.cjs'), contextIsolation: true, sandbox: true },
    });
    win.webContents.on('did-finish-load', () => win.webContents.send('port', server.address().port));
    win.loadFile('index.html');
  });
  setTimeout(() => report({ timedOut: true }), Number(process.env.PAGE_FETCH_TIMEOUT_MS || 20000)).unref();
});

app.on('window-all-closed', () => app.quit());
app.on('quit', () => server.close());
