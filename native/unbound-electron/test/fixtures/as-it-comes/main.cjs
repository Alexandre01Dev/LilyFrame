'use strict';
// A page reads what its server writes as it is written: three words a third of a second apart, plain or compressed, by fetch and by
// XMLHttpRequest, with its cookies or without; and a page that reads no more of it ends the request. The page is from the web, then of the
// application's own scheme, its session listening to its requests. When each word was read after the request, on one line. Servers of this machine alone.
const { app, BrowserWindow, protocol, session } = require('electron');
const http = require('node:http');
const zlib = require('node:zlib');

if (process.env.DATA) app.setPath('userData', process.env.DATA);
app.disableHardwareAcceleration();
app.dock?.hide();
app.on('window-all-closed', () => {});
protocol.registerSchemesAsPrivileged([{ scheme: 'app-own', privileges: { standard: true, secure: true, supportFetchAPI: true, corsEnabled: true } }]);

const EVERY = 330;
const script = `async (base) => {
  const words = async (at, init) => {
    const began = performance.now(), reader = (await fetch(base + at, init)).body.getReader(), text = new TextDecoder(), out = [];
    for (;;) { const { done, value } = await reader.read(); if (done) return out; out.push([text.decode(value, { stream: true }), Math.round(performance.now() - began)]); }
  };
  const out = { plain: await words('/words'), cookies: await words('/words', { credentials: 'include' }), zipped: await words('/words?zip', { credentials: 'include' }) };
  out.xhr = await new Promise((done) => {
    const began = performance.now(), x = new XMLHttpRequest(), seen = [];
    x.withCredentials = true;
    x.open('GET', base + '/words');
    x.onprogress = () => { if (!seen.length || seen.at(-1)[0] !== x.responseText) seen.push([x.responseText, Math.round(performance.now() - began)]); };
    x.onload = () => done(seen);
    x.onerror = () => done('error');
    x.send();
  });
  // (What fails midway: the words that came are read, then it fails.)
  const reader = (await fetch(base + '/cut', { credentials: 'include' })).body.getReader();
  out.cut = [new TextDecoder().decode((await reader.read()).value), await reader.read().then(() => 'read', (e) => e.name)];
  const left = (await fetch(base + '/endless', { credentials: 'include' })).body.getReader();
  await left.read();
  await left.cancel();
  out.whole = await (await fetch(base + '/words', { credentials: 'include' })).text();
  await new Promise((done) => setTimeout(done, 500));
  return out;
}`;

app.whenReady().then(async () => {
  let left = false;
  const server = http.createServer(async (q, r) => {
    r.setHeader('access-control-allow-origin', q.headers.origin || '*').setHeader('access-control-allow-credentials', 'true').setHeader('content-type', 'text/event-stream').setHeader('cache-control', 'no-store');
    if (q.url === '/page') return void r.setHeader('content-type', 'text/html').end('<!doctype html><title>web</title>');
    if (q.url === '/endless') {
      const timer = setInterval(() => r.write('again '), 50);
      return void r.on('close', () => { clearInterval(timer); left = true; });
    }
    if (q.url === '/cut') {
      r.write('half ');
      return void setTimeout(() => r.destroy(), EVERY);
    }
    const zip = q.url.endsWith('zip') && zlib.createGzip();
    if (zip) r.setHeader('content-encoding', 'gzip'), zip.pipe(r);
    for (const word of ['one ', 'two ', 'three']) {
      if (word !== 'one ') await new Promise((done) => setTimeout(done, EVERY));
      (zip || r).write(word);
      if (zip) zip.flush(zlib.constants.Z_SYNC_FLUSH);
    }
    (zip || r).end();
  });
  await new Promise((done) => server.listen(0, '127.0.0.1', done));
  const base = `http://127.0.0.1:${server.address().port}`;
  protocol.handle('app-own', () => new Response('<!doctype html><title>own</title>', { headers: { 'content-type': 'text/html' } }));
  const report = {};
  for (const [kind, url] of [['web', `${base}/page`], ['own scheme, filtered', 'app-own://a/']]) {
    if (kind.includes('filtered')) session.defaultSession.webRequest.onBeforeRequest((d, go) => go({}));
    left = false;
    const w = new BrowserWindow({ show: false, width: 300, height: 200 });
    await w.loadURL(url);
    report[kind] = { ...(await w.webContents.executeJavaScript(`(${script})(${JSON.stringify(base)})`)), left };
    w.destroy();
  }
  process.stdout.write(`COMES ${JSON.stringify(report)}\n`);
  app.exit(0);
}).catch((e) => {
  process.stdout.write(`COMES ${JSON.stringify({ error: String(e && e.stack) })}\n`);
  app.exit(1);
});
