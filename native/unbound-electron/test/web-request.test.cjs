'use strict';
// session.webRequest applied to the requests of an app's own scheme, as Chromium applies it to every request: its
// listeners see them (filtered by Chromium's match patterns), may cancel or redirect them, change the headers sent to
// the handler and those it answers with. Fluxer's desktop app adds the secret its `fluxer-app://` handler requires in an
// onBeforeSendHeaders listener, once it has checked the request's frame is its window's main frame (webFrameMain.fromId,
// webContents.fromFrame): unbound ran no listener, the handler answered "Not found", and the window opened on nothing.
const test = require('node:test');
const assert = require('node:assert/strict');
const path = require('node:path');
const { probe } = require('./helpers.cjs');

const ROOT = path.join(__dirname, '..');
const PROTOCOL = JSON.stringify(path.join(ROOT, 'lib', 'electron', 'protocol.cjs'));
const WINDOWS = JSON.stringify(path.join(ROOT, 'lib', 'electron', 'windows.cjs'));

test("Chromium's match patterns: a scheme's, `*` for the web's schemes, a host's subdomains, a path's glob", () => {
  const { matchesPattern } = require(path.join(ROOT, 'lib', 'electron', 'protocol.cjs'));
  const cases = [
    ['fluxer-app://*/*', 'fluxer-app://app/channels/@me', true],
    ['fluxer-app://*/*', 'fluxer-app://app/', true],
    ['fluxer-app://*/*', 'other-app://app/', false],
    ['*://*/*', 'https://example.com/a', true],
    ['*://*/*', 'wss://example.com/socket', true],
    ['*://*/*', 'fluxer-app://app/', false],
    ['https://www.youtube.com/embed/*', 'https://www.youtube.com/embed/xyz?autoplay=1', true],
    ['https://www.youtube.com/embed/*', 'https://www.youtube.com/watch?v=xyz', false],
    ['*://*.example.com/*', 'https://example.com/', true],
    ['*://*.example.com/*', 'https://a.b.example.com/x', true],
    ['*://*.example.com/*', 'https://notexample.com/', false],
    ['http://localhost:8080/*', 'http://localhost:8080/x', true],
    ['http://localhost:8080/*', 'http://localhost:9090/x', false],
    ['<all_urls>', 'app-z://site/x', true],
  ];
  for (const [pattern, url, expected] of cases) assert.equal(matchesPattern(url, pattern), expected, `${pattern} ~ ${url}`);
});

test("a scheme's request goes through the session's webRequest: headers added, filtered, cancelled, redirected, answered", () => {
  const out = probe(`
    const { protocol, session } = require('electron');
    const internal = require(${PROTOCOL});
    const seen = [];
    protocol.handle('app-w', (request) => {
      const url = new URL(request.url);
      seen.push(url.pathname + ' secret=' + request.headers.get('x-secret'));
      return new Response('body of ' + url.pathname, { headers: { 'content-type': 'text/plain', 'x-drop': '1' } });
    });
    const web = session.defaultSession.webRequest;
    const events = [];
    web.onBeforeRequest({ urls: ['app-w://*/*'] }, (details, callback) => {
      events.push('before ' + new URL(details.url).pathname + ' ' + details.method + ' ' + details.resourceType);
      if (details.url.endsWith('/blocked')) return callback({ cancel: true });
      if (details.url.endsWith('/old')) return callback({ redirectURL: 'app-w://site/new' });
      callback({});
    });
    web.onBeforeSendHeaders({ urls: ['app-w://*/private/*'] }, (details, callback) => {
      callback({ requestHeaders: { ...details.requestHeaders, 'X-Secret': 'open sesame' } });
    });
    web.onHeadersReceived((details, callback) => {
      const responseHeaders = { ...details.responseHeaders };
      delete responseHeaders['x-drop'];
      responseHeaders['x-added'] = ['yes'];
      callback({ responseHeaders, statusLine: details.statusLine });
    });
    web.onCompleted((details) => events.push('completed ' + new URL(details.url).pathname + ' ' + details.statusCode));
    web.onErrorOccurred((details) => events.push('error ' + new URL(details.url).pathname + ' ' + details.error));
    const priv = await internal.respond('app-w://site/private/a');
    const pub = await internal.respond('app-w://site/public');
    const blocked = await internal.respond('app-w://site/blocked');
    const moved = await internal.respond('app-w://site/old');
    return { seen, events, priv: [priv.bytes.toString(), priv.headers], pub: pub.bytes.toString(), blocked, moved: moved.bytes.toString() };`);
  assert.equal(out.error, undefined, out.error);
  assert.deepEqual(out.seen, ['/private/a secret=open sesame', '/public secret=null', '/new secret=null'], 'a header the listener adds reaches the handler, for its URLs only');
  assert.deepEqual(out.priv, ['body of /private/a', { 'content-type': 'text/plain', 'x-added': 'yes' }], 'the headers the handler answers with, as onHeadersReceived leaves them');
  assert.equal(out.pub, 'body of /public');
  assert.deepEqual(out.blocked, { blocked: true });
  assert.equal(out.moved, 'body of /new');
  assert.deepEqual(out.events, [
    'before /private/a GET other', 'completed /private/a 200',
    'before /public GET other', 'completed /public 200',
    'before /blocked GET other', 'error /blocked net::ERR_BLOCKED_BY_CLIENT',
    'before /old GET other', 'before /new GET other', 'completed /new 200',
  ]);
});

test("a window's request names its frame as Electron's does: the main frame, found again by its ids and its contents", () => {
  const out = probe(`
    const { protocol, session, BrowserWindow, webContents, webFrameMain } = require('electron');
    const windows = require(${WINDOWS});
    const win = new BrowserWindow({ show: false });
    const wc = win.webContents;
    let checked = null;
    // (Fluxer's check, as its main process makes it before it adds its secret.)
    session.defaultSession.webRequest.onBeforeSendHeaders({ urls: ['app-f://*/*'] }, (details, callback) => {
      const frame = details.frame;
      checked = {
        resourceType: details.resourceType,
        webContentsId: details.webContentsId === wc.id,
        fromId: webFrameMain.fromId(frame.processId, frame.routingId) === frame,
        fromFrame: webContents.fromFrame(frame) === wc,
        main: wc.mainFrame === frame && frame.parent == null && frame.top === frame,
        token: typeof frame.frameToken === 'string' && frame.frameToken.length > 0 && webFrameMain.fromFrameToken(frame.processId, frame.frameToken) === frame,
      };
      callback({ requestHeaders: { ...details.requestHeaders, 'X-Auth': 'ok' } });
    });
    protocol.handle('app-f', (request) => request.headers.get('x-auth') === 'ok' ? new Response('<p>page</p>', { headers: { 'content-type': 'text/html' } }) : new Response('Not found', { status: 404 }));
    const page = await windows.resolvePage('app-f://app/', { webContents: wc, resourceType: 'mainFrame' });
    win.destroy();
    return { checked, served: !!(page && page.file) };`);
  assert.equal(out.error, undefined, out.error);
  assert.deepEqual(out.checked, { resourceType: 'mainFrame', webContentsId: true, fromId: true, fromFrame: true, main: true, token: true });
  assert.equal(out.served, true, 'the page the handler serves once the listener authorized it');
});

test('a listener is told what a file is for by what asks for it, never by how its address ends', () => {
  const { typeAsked } = require('../lib/electron/windows.cjs');
  const url = 'https://site.example/a.png';
  const types = ['style', 'script', 'worker', 'font', 'video', 'audio', undefined, 'constructor'].map((what) => typeAsked({ url, for: what }));
  assert.deepEqual(types, ['stylesheet', 'script', 'script', 'font', 'media', 'media', 'other', 'other']);
  assert.deepEqual([{ module: 'include' }, { image: 'no-cors' }, { document: true }].map((more) => typeAsked({ url: 'https://site.example/a.css', ...more })), ['script', 'image', 'subFrame']);
});

test("a page's headers are asked about as they come: let through, its head is read before its end; refused, its body is not waited for", () => {
  const out = probe(`
    const { session } = require('electron');
    const { loadPage } = require(${PROTOCOL});
    const { Early } = require(${JSON.stringify(path.join(ROOT, 'lib', 'electron', 'early.cjs'))});
    const http = require('node:http');
    const events = [];
    let cut = 0;
    const server = http.createServer((q, s) => {
      s.writeHead(q.url === '/gone' ? 404 : 200, { 'content-type': 'text/html', 'x-page': q.url, 'set-cookie': 'a=1' });
      s.write('<head><link rel=stylesheet href=a.css>');
      s.on('close', () => s.writableFinished || cut++);
      if (q.url === '/download') return;
      setTimeout(() => (events.push('end ' + q.url), s.end('</head>')), 300);
    });
    await new Promise((r) => server.listen(0, '127.0.0.1', r));
    const at = 'http://127.0.0.1:' + server.address().port;
    const load = async (page) => {
      const early = new Early((address) => (events.push('asked ' + address.slice(at.length)), Promise.resolve(address)));
      const r = await loadPage(at + page, {}, { heard: early });
      return r.failed ? r.failed.code : [r.status, r.headers['x-page'], r.headers['x-added'] || ''];
    };
    const web = session.defaultSession.webRequest;
    const alone = await load('/alone');
    web.onHeadersReceived((details, callback) => {
      const page = details.url.slice(at.length);
      events.push('headers ' + page + ' ' + details.statusLine + ' ' + details.responseHeaders['x-page'] + ' ' + details.responseHeaders['set-cookie']);
      if (page === '/download') return callback({ cancel: true });
      if (page === '/changed') return callback({ responseHeaders: { ...details.responseHeaders, 'x-added': ['yes'] } });
      setTimeout(callback, 50, {});
    });
    const passed = await load('/passed');
    const gone = await load('/gone');
    const changed = await load('/changed');
    const refused = await load('/download');
    await new Promise((r) => setTimeout(r, 50));
    return { alone, passed, gone, changed, refused, cut, events };`);
  assert.equal(out.error, undefined, out.error);
  assert.deepEqual([out.alone, out.passed, out.gone, out.changed, out.refused], [[200, '/alone', ''], [200, '/passed', ''], [404, '/gone', ''], [200, '/changed', 'yes'], 'ERR_BLOCKED_BY_CLIENT']);
  assert.equal(out.cut, 1, 'the refused body is cut');
  assert.deepEqual(out.events, [
    'asked /a.css', 'end /alone',
    'headers /passed HTTP/1.1 200 OK /passed a=1', 'asked /a.css', 'end /passed',
    'headers /gone HTTP/1.1 404 Not Found /gone a=1', 'asked /a.css', 'end /gone',
    // (Its headers changed, a policy of its own perhaps: nothing is asked ahead of it.)
    'headers /changed HTTP/1.1 200 OK /changed a=1', 'end /changed',
    'headers /download HTTP/1.1 200 OK /download a=1',
  ]);
});
