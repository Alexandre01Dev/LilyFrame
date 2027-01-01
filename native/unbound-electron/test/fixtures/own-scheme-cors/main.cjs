'use strict';
// What an application's own page reads of another origin: a file, a page of its scheme as registered one way or another, one of a window without
// web security; what its script was given, and what the server was told of where the request came from, on one line.
// Electron runs it too (`electron test/fixtures/own-scheme-cors`): expected.json is what 44.10.2 (Chromium 152) said. Servers of this machine alone.
const { app, BrowserWindow, protocol } = require('electron');
const fs = require('node:fs');
const http = require('node:http');
const path = require('node:path');

if (process.env.DATA) app.setPath('userData', process.env.DATA);
app.disableHardwareAcceleration();
app.dock?.hide();
app.on('window-all-closed', () => {});
const SCHEMES = {
  'app-full': { standard: true, secure: true, supportFetchAPI: true, corsEnabled: true },
  'app-standard': { standard: true },
  'app-bypass': { standard: true, secure: true, supportFetchAPI: true, bypassCSP: true },
  'app-plain': { supportFetchAPI: true },
};
protocol.registerSchemesAsPrivileged(Object.entries(SCHEMES).map(([scheme, privileges]) => ({ scheme, privileges })));

const PNG = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==', 'base64');
const PAGE = '<!doctype html><meta charset="utf-8"><title>own</title>';
const script = `async (base) => {
  const out = {};
  const ask = async (name, at, init) => { try { const r = await fetch(base + at, init); out[name] = (r.type === 'opaque' ? 'opaque ' : '') + r.status + ' ' + (await r.text()); } catch (e) { out[name] = e.name; } };
  await ask('unsaid', '/unsaid');
  await ask('any', '/any');
  await ask('this origin', '/this');
  await ask('null', '/null');
  await ask('opaque', '/unsaid', { mode: 'no-cors' });
  await ask('a header', '/any', { headers: { 'x-own': '1' } });
  await ask('a header refused', '/this', { headers: { 'x-else': '1' } });
  await ask('cookies, any', '/any', { credentials: 'include' });
  await ask('cookies, this origin', '/this', { credentials: 'include' });
  const xhr = (at) => new Promise((done) => { const x = new XMLHttpRequest(); x.open('GET', base + at); x.onload = () => done(x.status + ' ' + x.responseText); x.onerror = () => done('error'); x.send(); });
  out['xhr, unsaid'] = await xhr('/unsaid');
  out['xhr, any'] = await xhr('/any');
  const picture = (at, cors) => new Promise((done) => { const i = new Image(); if (cors) i.crossOrigin = ''; i.onload = () => done('load ' + i.naturalWidth); i.onerror = () => done('error'); i.src = base + at; });
  out['picture'] = await picture('/unsaid-picture', false);
  out['picture, cors, unsaid'] = await picture('/unsaid-picture?cors', true);
  out['picture, cors, any'] = await picture('/any-picture', true);
  return out;
}`;

app.whenReady().then(async () => {
  let seen = [];
  const server = http.createServer((q, r) => {
    const [, says, picture] = /^\/(\w+?)(-picture)?(?:\?|$)/.exec(q.url) || [];
    seen.push([q.method, q.url, q.headers.origin || '-'].join(' '));
    const allow = { any: '*', this: q.headers.origin || 'http://nobody.test', null: 'null' }[says];
    if (allow) r.setHeader('access-control-allow-origin', allow).setHeader('access-control-allow-headers', 'x-own').setHeader('access-control-allow-credentials', 'true');
    r.setHeader('content-type', picture ? 'image/png' : 'text/plain').end(q.method === 'OPTIONS' ? '' : picture ? PNG : `of ${says}`);
  });
  await new Promise((done) => server.listen(0, '127.0.0.1', done));
  const base = `http://127.0.0.1:${server.address().port}`;
  for (const scheme of Object.keys(SCHEMES)) protocol.handle(scheme, () => new Response(PAGE, { headers: { 'content-type': 'text/html' } }));
  const file = path.join(app.getPath('userData'), 'own.html');
  fs.mkdirSync(path.dirname(file), { recursive: true });
  fs.writeFileSync(file, PAGE);
  const report = {};
  const kinds = [['file', null], ...Object.keys(SCHEMES).map((s) => [s, `${s}://a/index.html`]), ['app-full, webSecurity false', 'app-full://a/index.html', { webSecurity: false }]];
  for (const [kind, url, webPreferences = {}] of kinds) {
    seen = [];
    const w = new BrowserWindow({ show: false, width: 300, height: 200, webPreferences });
    await (url ? w.loadURL(url) : w.loadFile(file));
    report[kind] = { read: await w.webContents.executeJavaScript(`(${script})(${JSON.stringify(base)})`), seen };
    w.destroy();
  }
  process.stdout.write(`OWN ${JSON.stringify(report)}\n`);
  app.exit(0);
}).catch((e) => {
  process.stdout.write(`OWN ${JSON.stringify({ error: String(e && e.stack) })}\n`);
  app.exit(1);
});
