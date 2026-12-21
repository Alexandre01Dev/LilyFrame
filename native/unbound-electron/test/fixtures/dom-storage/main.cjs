// An Electron app (test/dom-storage.test.cjs) whose pages keep things in localStorage and sessionStorage, served by an
// HTTP server of its own on 127.0.0.1: the first page writes and goes to the second by itself, a second window reads
// and is told of the first's changes. Each page posts what it saw to the server; the main process prints one
// `STORAGE {json}` line and quits. Its user data is the folder the test gives (`DOM_STORAGE_USER_DATA`); a second run
// (`DOM_STORAGE_AGAIN`) only reads.
const fs = require('node:fs');
const http = require('node:http');
const path = require('node:path');
const { app, BrowserWindow, session } = require('electron');

app.setPath('userData', process.env.DOM_STORAGE_USER_DATA);
const report = "const report = (o) => fetch('/report', { method: 'POST', body: JSON.stringify(o) });";
const pages = {
  '/write': `localStorage.setItem('kept', 'é1'); localStorage.gone = 'x'; delete localStorage.gone; sessionStorage.mine = '2'; location.href = '/read';`,
  '/read': `report({ read: [localStorage.getItem('kept'), localStorage.gone, sessionStorage.getItem('mine'), localStorage.length] });`,
  '/other': `addEventListener('storage', (e) => report({ event: [e.key, e.oldValue, e.newValue, new URL(e.url).pathname, e.storageArea === localStorage, localStorage.kept] }));
    report({ other: [localStorage.getItem('kept'), sessionStorage.getItem('mine')] });`,
};
const seen = {};
let waiting = [];
const heard = (name) => new Promise((resolve) => { waiting.push([name, resolve]); told(); });
const told = () => { waiting = waiting.filter(([name, resolve]) => !(name in seen && (resolve(), true))); };
const server = http.createServer((req, res) => {
  if (req.url === '/report') {
    let body = '';
    req.on('data', (d) => (body += d));
    req.on('end', () => { Object.assign(seen, JSON.parse(body)); res.end(); told(); });
    return;
  }
  res.writeHead(200, { 'content-type': 'text/html; charset=utf-8' });
  res.end(`<!doctype html><title>storage</title><p>page</p><script>${report}${pages[req.url] || ''}</script>`);
});
const done = () => { process.stdout.write(`STORAGE ${JSON.stringify(seen)}\n`); app.exit(0); };
setTimeout(() => { seen.error = 'timeout'; done(); }, 60000);
app.on('window-all-closed', () => {});
app.whenReady().then(async () => {
  // (One port for both runs: the port is part of the origin.)
  const port = Number(process.env.DOM_STORAGE_PORT);
  await new Promise((resolve, reject) => server.once('error', reject).listen(port, '127.0.0.1', resolve));
  const base = `http://127.0.0.1:${port}`;
  const win = new BrowserWindow({ width: 300, height: 200, show: false });
  win.loadURL(base + (process.env.DOM_STORAGE_AGAIN ? '/read' : '/write')).catch(() => {});
  await heard('read');
  if (process.env.DOM_STORAGE_AGAIN) return done();
  const other = new BrowserWindow({ width: 300, height: 200, show: false });
  other.loadURL(`${base}/other`).catch(() => {});
  await heard('other');
  await win.webContents.executeJavaScript("localStorage.setItem('kept', 'changed'); 0");
  await heard('event');
  session.defaultSession.flushStorageData();
  const folder = path.join(process.env.DOM_STORAGE_USER_DATA, 'unbound-local-storage');
  seen.files = fs.readdirSync(folder).map((f) => (fs.statSync(path.join(folder, f)).mode & 0o777).toString(8));
  done();
}).catch((e) => { seen.error = String(e && e.stack || e); done(); });
