'use strict';
// Pages of a server of its own on 127.0.0.1 at addresses whose names a file system may refuse, each with a style sheet, a
// script and an iframe at such addresses too. What each page says is on a line `ADDRESSNAMES <json>`, by its path.
const fs = require('node:fs');
const http = require('node:http');
const os = require('node:os');
const path = require('node:path');
const { app, BrowserWindow } = require('electron');

const PATHS = JSON.parse(process.env.ADDRESS_NAMES);
const userData = fs.mkdtempSync(path.join(os.tmpdir(), 'address-names-'));
process.on('exit', () => fs.rmSync(userData, { recursive: true, force: true }));
app.setPath('userData', userData);
app.on('window-all-closed', () => {});

const server = http.createServer((req, res) => {
  const send = (type, body) => {
    res.writeHead(200, { 'content-type': type });
    res.end(body);
  };
  if (req.url === '/s/a:b.css') send('text/css', 'h1 { color: rgb(1, 2, 3) }');
  else if (req.url === '/s/c:d%7Ce.js') send('text/javascript', 'window.ran = true;');
  else if (req.url === '/s/f:g') send('text/html', '<!doctype html><p>held</p>');
  else send('text/html; charset=utf-8', `<!doctype html><title>${encodeURI(req.url)}</title><link rel="stylesheet" href="/s/a:b.css"><h1>a page</h1><script src="/s/c:d%7Ce.js"></script><iframe src="/s/f:g"></iframe>`);
});
const late = (ms, what) => new Promise((_resolve, reject) => setTimeout(() => reject(new Error(`${what}: nothing in ${ms} ms`)), ms).unref());

app.whenReady().then(async () => {
  await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
  const said = {};
  for (const at of PATHS) {
    const win = new BrowserWindow({ width: 300, height: 200, show: false });
    try {
      await Promise.race([win.loadURL(`http://127.0.0.1:${server.address().port}${at}`), late(8000, 'the page')]);
      await new Promise((resolve) => setTimeout(resolve, 400));
      const js = `({ title: document.title, path: location.pathname, colour: getComputedStyle(document.querySelector('h1')).color, ran: window.ran === true,
        held: document.querySelector('iframe').contentDocument?.body?.textContent })`;
      said[at] = await Promise.race([win.webContents.executeJavaScript(js), late(5000, 'its script')]);
    } catch (e) {
      said[at] = String(e.message);
    }
    if (!win.isDestroyed()) win.destroy();
  }
  process.stdout.write(`ADDRESSNAMES ${JSON.stringify(said)}\n`, () => app.exit(0));
});
