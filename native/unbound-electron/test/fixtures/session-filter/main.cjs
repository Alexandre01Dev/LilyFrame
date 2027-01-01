'use strict';
// An application that filters what its pages ask of the network by its session's webRequest: of each road a page has to
// another origin, it cancels one address (`/no-<road>`) and adds a header to another (`/yes-<road>`). Its page is a file, a
// page of its own scheme, then one from the web, then a blank one whose session listens only once it is there. What its listener saw and what the server was asked, on one line.
// Electron runs it too (`electron test/fixtures/session-filter`): expected.json is what 44.10.2 (Chromium 152) said.
// (Servers of this machine alone.)
const { app, BrowserWindow, protocol, session } = require('electron');
const crypto = require('node:crypto');
const fs = require('node:fs');
const http = require('node:http');
const path = require('node:path');

if (process.env.DATA) app.setPath('userData', process.env.DATA);
app.disableHardwareAcceleration();
app.dock?.hide();
app.on('window-all-closed', () => {});
protocol.registerSchemesAsPrivileged([{ scheme: 'app-own', privileges: { standard: true, secure: true, supportFetchAPI: true, corsEnabled: true } }]);

const PNG = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==', 'base64');
/** What a road's file is, for it to be taken. */
const TYPES = { script: 'text/javascript', module: 'text/javascript', import: 'text/javascript', importScripts: 'text/javascript', sheet: 'text/css', sheetImport: 'text/css',
  img: 'image/png', imgCors: 'image/png', background: 'image/png', newImage: 'image/png', font: 'font/woff2', video: 'video/mp4', iframe: 'text/html', eventSource: 'text/event-stream' };

/** The roads a page's own markup takes, then those of its script, each asked at `at('<road>')`. */
const markup = (at, word) => `
  <script src="${at('script')}"></script><script type="module" src="${at('module')}"></script>
  <link rel="stylesheet" href="${at('sheet')}"><style>@import url("${at('sheetImport')}");</style>
  <style>@font-face { font-family: far-${word}; src: url("${at('font')}") format("woff2"); } #a-${word} { font-family: far-${word}; } #b-${word} { width: 9px; height: 9px; background: url("${at('background')}"); }</style>
  <p id="a-${word}">far</p><div id="b-${word}"></div><img src="${at('img')}"><img crossorigin src="${at('imgCors')}">
  <video src="${at('video')}" preload="auto" muted></video><iframe src="${at('iframe')}"></iframe>`;
const script = `async (base) => {
  const both = (road, ask) => Promise.all(['no', 'yes'].map((word) => { try { return Promise.resolve(ask(base + '/' + word + '-' + road)).catch(() => {}); } catch { return null; } }));
  const worker = (road, text) => both(road, (url) => new Promise((done) => { const w = new Worker(URL.createObjectURL(new Blob([text(url)], { type: 'text/javascript' }))); w.onmessage = w.onerror = done; setTimeout(done, 2000); }));
  await both('fetch', (url) => fetch(url));
  await both('fetchCookies', (url) => fetch(url, { credentials: 'include' }));
  await both('fetchOpaque', (url) => fetch(url, { mode: 'no-cors' }));
  await both('fetchHeader', (url) => fetch(url, { headers: { 'x-own': '1' } }));
  await both('fetchPost', (url) => fetch(url, { method: 'POST', body: 'a body' }));
  await both('keepalive', (url) => fetch(url, { keepalive: true }));
  await both('xhr', (url) => new Promise((done) => { const x = new XMLHttpRequest(); x.open('GET', url); x.onloadend = done; x.send(); }));
  await both('beacon', (url) => navigator.sendBeacon(url, 'x'));
  await both('newImage', (url) => new Promise((done) => { const i = new Image(); i.onload = i.onerror = done; i.src = url; }));
  await both('import', (url) => import(url));
  await both('socket', (url) => new Promise((done) => { const w = new WebSocket(url.replace('http', 'ws')); w.onopen = () => { w.close(); done(); }; w.onerror = done; }));
  await both('eventSource', (url) => new Promise((done) => { const e = new EventSource(url); e.onopen = e.onerror = () => { e.close(); done(); }; }));
  await worker('workerFetch', (url) => 'fetch("' + url + '").then(() => postMessage(1), () => postMessage(0))');
  await worker('importScripts', (url) => 'try { importScripts("' + url + '"); } catch {} postMessage(1)');
  // Sent on: to the address cancelled, then to the other.
  await both('hop', (url) => fetch(url.replace('/no-', '/go-no-').replace('/yes-', '/go-yes-')));
  await new Promise((done) => setTimeout(done, 1500));
}`;

app.whenReady().then(async () => {
  let served = new Map();
  const note = (q) => served.set(new URL(q.url, 'http://x/').pathname.slice(1), q.headers['x-app'] ? 'with the header' : 'as it was');
  const server = http.createServer((q, r) => {
    note(q);
    const road = q.url.slice(1).replace(/^(go-)?(no|yes)-/, '');
    if (q.headers.origin) r.setHeader('access-control-allow-origin', q.headers.origin).setHeader('access-control-allow-credentials', 'true').setHeader('access-control-allow-headers', 'x-own, x-app, content-type');
    if (q.url.startsWith('/go-')) return void r.writeHead(302, { location: '/' + q.url.slice(4) }).end();
    r.setHeader('content-type', TYPES[road] || 'text/plain').end(TYPES[road] === 'image/png' ? PNG : TYPES[road] === 'text/plain' ? 'far' : '');
  });
  server.on('upgrade', (q, s) => {
    note(q);
    const key = crypto.createHash('sha1').update(q.headers['sec-websocket-key'] + '258EAFA5-E914-47DA-95CA-C5AB0DC85B11').digest('base64');
    s.on('error', () => {}).write(`HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: ${key}\r\n\r\n`);
  });
  await new Promise((done) => server.listen(0, '127.0.0.1', done));
  const base = `http://127.0.0.1:${server.address().port}`;
  const html = `<!doctype html><meta charset="utf-8"><title>filtered</title>${['no', 'yes'].map((word) => markup((road) => `${base}/${word}-${road}`, word)).join('')}`;
  const web = http.createServer((q, r) => r.setHeader('content-type', 'text/html').end(q.url === '/blank' ? '<!doctype html><title>blank</title>' : html));
  await new Promise((done) => web.listen(0, '127.0.0.1', done));
  protocol.handle('app-own', () => new Response(html, { headers: { 'content-type': 'text/html' } }));
  const file = path.join(app.getPath('userData'), 'filtered.html');
  fs.mkdirSync(path.dirname(file), { recursive: true });
  fs.writeFileSync(file, html);

  let seen = new Map();
  const listen = ({ webRequest }) => {
    const ours = (d) => d.url.replace(/^ws/, 'http').startsWith(base);
    webRequest.onBeforeRequest((d, go) => {
      if (ours(d)) seen.set(new URL(d.url).pathname.slice(1), d.resourceType);
      go({ cancel: ours(d) && new URL(d.url).pathname.startsWith('/no-') });
    });
    webRequest.onBeforeSendHeaders((d, go) => go({ requestHeaders: ours(d) ? { ...d.requestHeaders, 'x-app': '1' } : d.requestHeaders }));
  };
  const late = session.fromPartition('late');
  listen(session.defaultSession);
  const report = {};
  for (const [kind, url] of [['file', null], ['own scheme', 'app-own://a/'], ['web', `http://127.0.0.1:${web.address().port}/`], ['late', `http://127.0.0.1:${web.address().port}/blank`]]) {
    [seen, served] = [new Map(), new Map()];
    const w = new BrowserWindow({ show: false, width: 300, height: 200, webPreferences: kind === 'late' ? { session: late } : {} });
    await (url ? w.loadURL(url) : w.loadFile(file));
    if (kind === 'late') listen(late);
    await w.webContents.executeJavaScript(`(${script})(${JSON.stringify(base)})`);
    const roads = [...new Set([...seen.keys(), ...served.keys()].map((name) => name.replace(/^(go-)?(no|yes)-/, '')))].sort();
    report[kind] = Object.fromEntries(roads.map((road) => [road, { as: seen.get(`no-${road}`) ?? null, cancelled: !served.has(`no-${road}`), other: served.get(`yes-${road}`) ?? null }]));
    w.destroy();
  }
  process.stdout.write(`FILTERED ${JSON.stringify(report)}\n`);
  app.exit(0);
}).catch((e) => {
  process.stdout.write(`FILTERED ${JSON.stringify({ error: String(e && e.stack) })}\n`);
  app.exit(1);
});
