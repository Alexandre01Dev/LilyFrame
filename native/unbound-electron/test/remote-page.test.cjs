'use strict';
// A window's page from the web (`win.loadURL('https://…')`, a WebContentsView's `webContents.loadURL`), run by
// LilyFrame's engine as Electron runs it, with the app's preload and IPC: Claude's desktop app loads https://claude.ai
// in its main view, and unbound answered ERR_UNKNOWN_URL_SCHEME (-302). The main process is the window's network
// (lib/electron/network.cjs): the page, its files and its fetches are requested through the window's session (its
// webRequest listeners, its interception of the scheme, its cookies, its user agent), redirects followed, a failure
// named by Chromium's error code; the session's cookies (lib/electron/cookies.cjs) are the server's, the page's
// document.cookie's and the app's `session.cookies`.
//
// The probes run a main process against an HTTP server of their own on 127.0.0.1. The live test (skipped when
// FrogLight, the engine or the JS bridge has not been built) runs test/fixtures/remote-page: a page served by such a
// server, behind a redirect, whose script, style sheet, image, module, fetch and cookies report what they saw.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { execFileSync } = require('node:child_process');
const { appReport, built } = require('./helpers.cjs');

const ROOT = path.join(__dirname, '..');
const REGISTER = path.join(ROOT, 'lib', 'register.cjs');
const INTERNAL = JSON.stringify(path.join(ROOT, 'lib', 'electron', 'protocol.cjs'));
const COOKIES = JSON.stringify(path.join(ROOT, 'lib', 'electron', 'cookies.cjs'));
const NETWORK = JSON.stringify(path.join(ROOT, 'lib', 'electron', 'network.cjs'));
const WINDOWS = JSON.stringify(path.join(ROOT, 'lib', 'electron', 'windows.cjs'));
const LOOPBACKS = JSON.stringify(path.join(__dirname, 'fixtures', 'loopbacks.cjs'));

/**
 * `body` run in a main process of its own (no window is loaded, so no FrogLight starts), with `serve(handler)`. Its
 * `userData` is a folder of its own, deleted after it: the default session's lasting cookies are kept there, never in
 * the user's own Application Support.
 */
function probe(body) {
  const userData = fs.mkdtempSync(path.join(os.tmpdir(), 'unbound-remote-page-'));
  const script = `require(${JSON.stringify(REGISTER)}).register({ kind: 'main' });
require('electron').app.setPath('userData', process.env.REMOTE_PAGE_USER_DATA);
process.emitWarning = () => {};
const http = require('node:http');
// An HTTP server on 127.0.0.1 for the probe: its base address.
const serve = (handler) => new Promise((resolve) => {
  const server = http.createServer(handler);
  server.listen(0, '127.0.0.1', () => { server.unref(); resolve('http://127.0.0.1:' + server.address().port); });
});
// A port nothing listens on.
const closedPort = () => new Promise((resolve) => {
  const server = http.createServer();
  server.listen(0, '127.0.0.1', () => { const port = server.address().port; server.close(() => resolve(port)); });
});
(async () => { ${body} })().then((out) => { process.stdout.write(JSON.stringify(out)); process.exit(0); }, (e) => { process.stdout.write(JSON.stringify({ error: String(e && e.stack || e) })); process.exit(0); });`;
  try {
    return JSON.parse(execFileSync(process.execPath, ['--input-type=commonjs', '-e', script], { encoding: 'utf8', timeout: 30000, env: { ...process.env, REMOTE_PAGE_USER_DATA: userData } }));
  } finally {
    fs.rmSync(userData, { recursive: true, force: true });
  }
}

test("the cookie store keeps a server's cookies by RFC 6265's rules and gives the page's document.cookie its own", () => {
  const out = probe(`
    const { CookieStore } = require(${COOKIES});
    const jar = new CookieStore(null);
    const set = (url, line, http) => jar.setFromHeader(url, line, { http: http !== false });
    const results = {
      host: set('https://a.example.com/docs/page', 'host=1'),
      domain: set('https://a.example.com/', 'wide=2; Domain=example.com; Path=/'),
      foreign: set('https://a.example.com/', 'other=3; Domain=other.com'),
      tld: set('https://a.example.com/', 'tld=4; Domain=com'),
      secureFromHttp: set('http://a.example.com/', 'sec=5; Secure'),
      secureFromHttps: set('https://a.example.com/', 'sec=6; Secure; Path=/'),
      httpOnly: set('https://a.example.com/', 'hidden=7; HttpOnly; Path=/'),
      scriptHttpOnly: set('https://a.example.com/', 'bad=8; HttpOnly', false),
      scriptPlain: set('https://a.example.com/', 'mine=9; Path=/', false),
      scriptReplacesHttpOnly: set('https://a.example.com/', 'hidden=10; Path=/', false),
    };
    return {
      results,
      docs: jar.header('https://a.example.com/docs/x'),
      root: jar.header('https://a.example.com/'),
      insecure: jar.header('http://a.example.com/'),
      sibling: jar.header('https://b.example.com/'),
      script: jar.header('https://a.example.com/', { http: false }),
      gone: (set('https://a.example.com/', 'mine=; Max-Age=0; Path=/'), jar.header('https://a.example.com/', { http: false })),
      loopbackSecure: set('http://127.0.0.1:8080/', 'local=1; Secure'),
    };`);
  assert.equal(out.error, undefined, out.error);
  assert.deepEqual(out.results, { host: true, domain: true, foreign: false, tld: false, secureFromHttp: false, secureFromHttps: true, httpOnly: true, scriptHttpOnly: false, scriptPlain: true, scriptReplacesHttpOnly: false });
  // (Longest path first; the host's own cookie only below /docs.)
  assert.equal(out.docs, 'host=1; wide=2; sec=6; hidden=7; mine=9');
  assert.equal(out.root, 'wide=2; sec=6; hidden=7; mine=9');
  assert.equal(out.insecure, 'wide=2; hidden=7; mine=9');
  assert.equal(out.sibling, 'wide=2', "a cookie set without a Domain is its host's alone");
  assert.equal(out.script, 'wide=2; sec=6; mine=9');
  assert.equal(out.gone, 'wide=2; sec=6');
  assert.equal(out.loopbackSecure, true, 'this machine is a secure address for cookies, as Chromium treats it');
});

// A Domain is checked against the public suffix list as Chromium checks it (cookie_util.cc GetCookieDomainWithString,
// the private registries included). Before, only a Domain without a dot was refused: `co.uk` or `github.io` made a
// cookie every site under that suffix was sent, and a suffix's own host naming itself set a cookie for all of them.
test("a cookie's Domain is refused when it is a public suffix, private registries included, as Chromium refuses it", () => {
  const out = probe(`
    const { CookieStore } = require(${COOKIES});
    const jar = new CookieStore(null);
    const set = (url, line) => jar.setFromHeader(url, line, { http: true });
    const results = {
      suffix: set('https://a.example.co.uk/', 'suffix=1; Domain=co.uk; Path=/'),
      registrable: set('https://a.example.co.uk/', 'registrable=2; Domain=example.co.uk; Path=/'),
      privateSuffix: set('https://x.github.io/', 'pages=3; Domain=github.io; Path=/'),
      ownSite: set('https://x.github.io/', 'own=4; Domain=x.github.io; Path=/'),
      suffixHost: set('https://co.uk/', 'itself=5; Domain=co.uk; Path=/'),
      ip: set('http://127.0.0.1/', 'ip=6; Domain=127.0.0.1; Path=/'),
    };
    let api = null;
    try { await jar.set({ url: 'https://x.github.io/', name: 'api', value: '7', domain: '.github.io' }); api = 'set'; } catch (e) { api = e.message; }
    const all = await jar.get({});
    return {
      results,
      api,
      otherUK: jar.header('https://b.example.co.uk/'),
      otherSuffixSite: jar.header('https://a.co.uk/'),
      otherPages: jar.header('https://y.github.io/'),
      pages: jar.header('https://deep.x.github.io/'),
      domains: Object.fromEntries(all.map((c) => [c.name, c.domain])),
    };`);
  assert.equal(out.error, undefined, out.error);
  assert.deepEqual(out.results, { suffix: false, registrable: true, privateSuffix: false, ownSite: true, suffixHost: true, ip: true });
  assert.equal(out.api, 'Failed to set cookie with an invalid domain attribute', 'session.cookies.set applies the same rule');
  assert.equal(out.otherUK, 'registrable=2');
  assert.equal(out.otherSuffixSite, '', "a suffix's own host keeps a cookie naming itself as its own alone");
  assert.equal(out.otherPages, '', 'another site under github.io gets nothing of x.github.io');
  assert.equal(out.pages, 'own=4');
  assert.deepEqual(out.domains, { registrable: '.example.co.uk', own: '.x.github.io', itself: 'co.uk', ip: '127.0.0.1' });
});

test("session.cookies is Electron's: get, set, remove, the changed event, and a persistent session's file", () => {
  const out = probe(`
    const fs = require('node:fs');
    const os = require('node:os');
    const path = require('node:path');
    const { CookieStore } = require(${COOKIES});
    const { session } = require('electron');
    const changes = [];
    const jar = session.defaultSession.cookies;
    jar.on('changed', (e, cookie, cause, removed) => changes.push([cookie.name, cause, removed]));
    await jar.set({ url: 'https://app.example.com/', name: 'token', value: 'abc', expirationDate: Date.now() / 1000 + 3600, httpOnly: true });
    await jar.set({ url: 'https://app.example.com/', name: 'temp', value: '1', domain: '.example.com' });
    const all = await jar.get({});
    const byName = await jar.get({ name: 'token' });
    const byUrl = await jar.get({ url: 'https://other.example.com/' });
    let invalid = null;
    await jar.set({ url: 'not a url', name: 'x', value: 'y' }).catch((e) => (invalid = e.message));
    await jar.remove('https://app.example.com/', 'temp');
    const after = (await jar.get({})).map((c) => c.name);
    await jar.flushStore();
    const defaultFile = fs.existsSync(path.join(require('electron').app.getPath('userData'), 'unbound-cookies.json'));
    // A persistent store: its lasting cookies written, read back by another store.
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'unbound-cookies-'));
    const file = path.join(dir, 'unbound-cookies.json');
    const first = new CookieStore(() => file);
    first.setFromHeader('https://s.example.com/', 'keep=1; Max-Age=3600');
    first.setFromHeader('https://s.example.com/', 'session=1');
    await first.flushStore();
    const second = new CookieStore(file);
    const kept = second.header('https://s.example.com/');
    fs.rmSync(dir, { recursive: true, force: true });
    return { all, byName: byName.map((c) => c.name), byUrl: byUrl.map((c) => c.name), invalid, after, changes, kept, defaultFile, dir };`);
  assert.equal(out.error, undefined, out.error);
  const token = out.all.find((c) => c.name === 'token');
  assert.equal(token.value, 'abc');
  assert.equal(token.domain, 'app.example.com');
  assert.equal(token.hostOnly, true);
  assert.equal(token.httpOnly, true);
  assert.equal(token.session, false);
  assert.equal(typeof token.expirationDate, 'number');
  const temp = out.all.find((c) => c.name === 'temp');
  assert.equal(temp.domain, '.example.com');
  assert.equal(temp.session, true);
  assert.deepEqual(out.byName, ['token']);
  assert.deepEqual(out.byUrl, ['temp']);
  assert.match(out.invalid, /invalid url/);
  assert.deepEqual(out.after, ['token']);
  assert.deepEqual(out.changes, [['token', 'explicit', false], ['temp', 'explicit', false], ['temp', 'explicit', true]]);
  assert.equal(out.kept, 'keep=1', 'a session cookie is not kept on disk');
  assert.equal(out.defaultFile, true, "the default session's lasting cookies are kept in its userData");
  assert.equal(fs.existsSync(out.dir), false, 'a store flushed is not written again at exit (its folder deleted since)');
});

test("a window's request of the web is the network's through its session: a browser's headers, its cookies, its listeners", () => {
  const out = probe(`
    const { session, app } = require('electron');
    const internal = require(${INTERNAL});
    const seen = [];
    const base = await serve((req, res) => {
      seen.push({ url: req.url, method: req.method, accept: req.headers.accept, ua: req.headers['user-agent'], cookie: req.headers.cookie || '', referer: req.headers.referer || '', added: req.headers['x-added'] || '', lang: req.headers['accept-language'] });
      if (req.url === '/login') { res.writeHead(200, { 'set-cookie': ['sid=s1; Path=/; HttpOnly', 'theme=dark; Path=/'], 'content-type': 'text/html' }); res.end('<p>in</p>'); return; }
      res.writeHead(200, { 'content-type': req.url.endsWith('.css') ? 'text/css' : 'text/html', 'x-server': 'yes' });
      res.end('body of ' + req.url);
    });
    const ses = session.defaultSession;
    ses.setUserAgent('UnboundTest/1.0');
    const events = [];
    ses.webRequest.onBeforeSendHeaders({ urls: ['http://127.0.0.1/*'] }, (d, cb) => { events.push('send ' + d.resourceType); cb({ requestHeaders: { ...d.requestHeaders, 'X-Added': 'by-listener' } }); });
    ses.webRequest.onHeadersReceived((d, cb) => { events.push('headers ' + d.statusCode + ' ' + (d.responseHeaders['set-cookie'] || []).length); cb({ responseHeaders: { ...d.responseHeaders, 'x-listener': ['seen'] } }); });
    ses.webRequest.onCompleted((d) => events.push('completed ' + d.url.replace(base, '')));
    const wc = { id: 7, session: ses, mainFrame: {}, getUserAgent: () => ses.getUserAgent(), _prefs: {} };
    const login = await internal.respond(base + '/login', { context: { webContents: wc, resourceType: 'mainFrame' } });
    const css = await internal.respond(base + '/a.css', { context: { webContents: wc, resourceType: 'stylesheet', initiator: base + '/login#top' } });
    const cookies = (await ses.cookies.get({ url: base + '/' })).map((c) => c.name + '=' + c.value + (c.httpOnly ? ' (httpOnly)' : ''));
    return { login: { status: login.status, text: login.bytes.toString(), listener: login.headers['x-listener'], setCookie: login.headers['set-cookie'] || null }, css: { status: css.status, text: css.bytes.toString(), server: css.headers['x-server'] }, seen, events, cookies };`);
  assert.equal(out.error, undefined, out.error);
  assert.deepEqual(out.login, { status: 200, text: '<p>in</p>', listener: 'seen', setCookie: null });
  assert.deepEqual(out.css, { status: 200, text: 'body of /a.css', server: 'yes' });
  assert.equal(out.seen[0].accept.split(',')[0], 'text/html', 'a page is asked for as HTML');
  assert.equal(out.seen[0].ua, 'UnboundTest/1.0', "the session's user agent");
  assert.equal(out.seen[0].added, 'by-listener', "onBeforeSendHeaders's headers are the ones sent");
  assert.match(out.seen[0].lang, /^[a-z]{2}/);
  assert.equal(out.seen[1].accept, 'text/css,*/*;q=0.1');
  assert.equal(out.seen[1].cookie, 'sid=s1; theme=dark', "the server's cookies go back to it, HttpOnly ones too");
  assert.equal(out.seen[1].referer, out.seen[1].referer && out.seen[1].referer.replace(/#.*/, ''), 'no fragment in a Referer');
  assert.match(out.seen[1].referer, /\/login$/);
  assert.deepEqual(out.events, ['send mainFrame', 'headers 200 2', 'completed /login', 'send stylesheet', 'headers 200 0', 'completed /a.css']);
  assert.deepEqual(out.cookies.sort(), ['sid=s1 (httpOnly)', 'theme=dark']);
});

test('redirects are followed as a browser follows them, the same request, its address the last one', () => {
  const out = probe(`
    const { session } = require('electron');
    const internal = require(${INTERNAL});
    const seen = [];
    const base = await serve((req, res) => {
      let body = '';
      req.on('data', (c) => (body += c));
      req.on('end', () => {
        seen.push(req.method + ' ' + req.url + (body ? ' ' + body : '') + (req.headers.cookie ? ' [' + req.headers.cookie + ']' : ''));
        if (req.url === '/start') { res.writeHead(302, { location: '/middle', 'set-cookie': 'hop=1; Path=/' }); res.end(); return; }
        if (req.url === '/middle') { res.writeHead(301, { location: base + '/end?x=1' }); res.end(); return; }
        if (req.url === '/post') { res.writeHead(303, { location: '/end' }); res.end(); return; }
        if (req.url === '/keep') { res.writeHead(307, { location: '/end' }); res.end(); return; }
        if (req.url === '/loop') { res.writeHead(302, { location: '/loop' }); res.end(); return; }
        res.writeHead(200, { 'content-type': 'text/plain' });
        res.end('end ' + req.method);
      });
    });
    const ses = session.defaultSession;
    const redirects = [];
    ses.webRequest.onBeforeRedirect((d) => redirects.push(d.id + ' ' + d.statusCode + ' ' + d.redirectURL.replace(base, '')));
    const ids = [];
    ses.webRequest.onBeforeRequest((d, cb) => { ids.push(d.id); cb({}); });
    const wc = { id: 3, session: ses, mainFrame: {}, getUserAgent: () => 'UA', _prefs: {} };
    const hops = [];
    const a = await internal.respond(base + '/start', { context: { webContents: wc, resourceType: 'mainFrame', onRedirect: (to, status) => { hops.push(status + ' ' + to.replace(base, '')); } } });
    const post = await internal.respond(base + '/post', { method: 'POST', body: 'data', context: { webContents: wc, resourceType: 'xhr' } });
    const keep = await internal.respond(base + '/keep', { method: 'POST', body: 'kept', context: { webContents: wc, resourceType: 'xhr' } });
    const loop = await internal.respond(base + '/loop', { context: { webContents: wc } });
    const cancelled = await internal.respond(base + '/start', { context: { webContents: wc, onRedirect: () => false } });
    return {
      a: { status: a.status, url: a.url.replace(base, ''), redirected: a.redirected, text: a.bytes.toString() },
      post: [post.status, post.bytes.toString(), post.url.replace(base, '')],
      keep: keep.bytes.toString(),
      loop: loop.failed,
      cancelled: cancelled.failed,
      hops,
      firstRedirects: redirects.slice(0, 2),
      sameId: ids[0] === ids[1] && ids[1] === ids[2],
      seen: seen.slice(0, 7),
    };`);
  assert.equal(out.error, undefined, out.error);
  assert.deepEqual(out.a, { status: 200, url: '/end?x=1', redirected: true, text: 'end GET' });
  assert.deepEqual(out.hops, ['302 /middle', '301 /end?x=1']);
  assert.match(out.firstRedirects[0], /^\d+ 302 \/middle$/);
  assert.match(out.firstRedirects[1], /^\d+ 301 \/end\?x=1$/);
  assert.equal(out.sameId, true, 'a redirect goes on as the same request (its id)');
  assert.deepEqual(out.post, [200, 'end GET', '/end']);
  assert.equal(out.keep, 'end POST', '307 keeps the method and body');
  assert.deepEqual(out.loop, { errno: -310, code: 'ERR_TOO_MANY_REDIRECTS' });
  assert.deepEqual(out.cancelled, { errno: -3, code: 'ERR_ABORTED' });
  assert.deepEqual(out.seen, ['GET /start', 'GET /middle [hop=1]', 'GET /end?x=1 [hop=1]', 'POST /post data [hop=1]', 'GET /end [hop=1]', 'POST /keep kept [hop=1]', 'POST /end kept [hop=1]']);
});

test("a network failure is Chromium's error code; a session's protocol.handle('http') answers in place of the network", () => {
  const out = probe(`
    const { session, protocol } = require('electron');
    const internal = require(${INTERNAL});
    const network = require(${NETWORK});
    const port = await closedPort();
    const errors = [];
    session.defaultSession.webRequest.onErrorOccurred((d) => errors.push(d.error));
    const refused = await internal.respond('http://127.0.0.1:' + port + '/');
    const unresolved = await internal.respond('http://unbound-test.invalid/');
    const unsafe = await internal.respond('http://127.0.0.1:1/');
    const other = session.fromPartition('persist:intercepting');
    other.protocol.handle('http', (request) => new Response('intercepted ' + new URL(request.url).pathname + ' ' + request.headers.get('accept').split(',')[0], { headers: { 'set-cookie': 'from=handler; Path=/' } }));
    const wc = { id: 9, session: other, mainFrame: {}, getUserAgent: () => 'UA', _prefs: {} };
    const intercepted = await internal.respond('http://127.0.0.1:' + port + '/x', { context: { webContents: wc, resourceType: 'mainFrame' } });
    const kept = await other.cookies.get({});
    return {
      refused: refused.failed,
      unresolved: unresolved.failed,
      unsafe: unsafe.failed,
      errors,
      intercepted: intercepted.bytes.toString(),
      kept: kept.map((c) => c.name + '=' + c.value),
      aggregate: network.netError(Object.assign(new TypeError('fetch failed'), { cause: Object.assign(new AggregateError([Object.assign(new Error('a'), { code: 'ECONNREFUSED' })]), {}) })),
      reset: network.netError(Object.assign(new TypeError('fetch failed'), { cause: { code: 'ECONNRESET' } })),
      cert: network.netError(Object.assign(new TypeError('fetch failed'), { cause: { code: 'CERT_HAS_EXPIRED' } })),
    };`);
  assert.equal(out.error, undefined, out.error);
  assert.deepEqual(out.refused, { errno: -102, code: 'ERR_CONNECTION_REFUSED' });
  assert.deepEqual(out.unresolved, { errno: -105, code: 'ERR_NAME_NOT_RESOLVED' });
  assert.deepEqual(out.unsafe, { errno: -312, code: 'ERR_UNSAFE_PORT' });
  assert.deepEqual(out.errors, ['net::ERR_CONNECTION_REFUSED', 'net::ERR_NAME_NOT_RESOLVED', 'net::ERR_UNSAFE_PORT']);
  assert.equal(out.intercepted, 'intercepted /x text/html');
  assert.deepEqual(out.kept, ['from=handler']);
  assert.deepEqual(out.aggregate, { errno: -102, code: 'ERR_CONNECTION_REFUSED' });
  assert.deepEqual(out.reset, { errno: -101, code: 'ERR_CONNECTION_RESET' });
  assert.deepEqual(out.cert, { errno: -201, code: 'ERR_CERT_DATE_INVALID' });
});

test("a page's fetch of another origin is CORS's: refused without Access-Control-Allow-Origin, preflighted, its headers filtered", () => {
  const out = probe(`
    const { session } = require('electron');
    const internal = require(${INTERNAL});
    const seen = [];
    const api = await serve((req, res) => {
      seen.push(req.method + ' ' + req.url + ' origin=' + (req.headers.origin || '') + ' cookie=' + (req.headers.cookie || '') + (req.headers['access-control-request-headers'] ? ' ask=' + req.headers['access-control-request-headers'] : ''));
      const allow = req.url.startsWith('/open') ? { 'access-control-allow-origin': req.headers.origin || '*', 'access-control-allow-credentials': 'true', 'access-control-allow-methods': 'PUT', 'access-control-allow-headers': 'x-token', 'access-control-expose-headers': 'x-exposed' } : {};
      res.writeHead(200, { 'content-type': 'application/json', 'x-exposed': '1', 'x-hidden': '1', ...allow });
      res.end('{"ok":true}');
    });
    const page = 'http://localhost:1/app';
    const ses = session.defaultSession;
    await ses.cookies.set({ url: api + '/', name: 'c', value: '1', sameSite: 'no_restriction', secure: true });
    // (One that says no SameSite is Lax: it does not go with another site's fetch, credentials or not.)
    await ses.cookies.set({ url: api + '/', name: 'lax', value: '1' });
    const wc = { id: 4, session: ses, mainFrame: {}, getUserAgent: () => 'UA', _prefs: {} };
    const ctx = { webContents: wc, resourceType: 'xhr', initiator: page, fromPage: true };
    const closed = await internal.respond(api + '/closed', { context: ctx });
    const open = await internal.respond(api + '/open', { context: ctx });
    const withCookies = await internal.respond(api + '/open/c', { context: ctx, credentials: 'include' });
    const put = await internal.respond(api + '/open/put', { method: 'PUT', headers: { 'x-token': 't', cookie: 'forged=1' }, body: '{}', context: ctx });
    const refusedPut = await internal.respond(api + '/closed/put', { method: 'PUT', body: '{}', context: ctx });
    const opaque = await internal.respond(api + '/closed', { context: ctx, mode: 'no-cors' });
    const insecure = { ...ctx, webContents: { ...wc, _prefs: { webSecurity: false } } };
    const noSecurity = await internal.respond(api + '/closed', { context: insecure });
    return {
      closed: [closed.failed, /No 'Access-Control-Allow-Origin'/.test(closed.console)],
      open: [open.status, open.headers],
      withCookies: withCookies.status,
      put: put.status,
      refusedPut: refusedPut.failed && refusedPut.failed.code,
      opaque: [opaque.status, opaque.bytes.length, opaque.opaque],
      noSecurity: noSecurity.status,
      seen,
    };`);
  assert.equal(out.error, undefined, out.error);
  assert.deepEqual(out.closed, [{ errno: -2, code: 'ERR_FAILED' }, true]);
  assert.deepEqual(out.open, [200, { 'content-type': 'application/json', 'x-exposed': '1' }]);
  assert.equal(out.withCookies, 200);
  assert.equal(out.put, 200);
  assert.equal(out.refusedPut, 'ERR_FAILED');
  assert.deepEqual(out.opaque, [0, 0, true]);
  assert.equal(out.noSecurity, 200, 'webSecurity: false lets another origin through');
  assert.deepEqual(out.seen.slice(0, 6), [
    'GET /closed origin=http://localhost:1 cookie=',
    'GET /open origin=http://localhost:1 cookie=',
    'GET /open/c origin=http://localhost:1 cookie=c=1',
    'OPTIONS /open/put origin=http://localhost:1 cookie= ask=x-token',
    'PUT /open/put origin=http://localhost:1 cookie=',
    'OPTIONS /closed/put origin=http://localhost:1 cookie=',
  ]);
});

// An img of another origin in a frame without the network's grant is asked of the main process as Blink's img asks it
// (the JS bridge's 03-html.js, otherOriginImage): its opaque answer keeps its bytes for the decoder, which a page's own
// no-cors fetch never gets; CORS's refusal is an answer that says so, for the img's error event, where a fetch's is
// none (a TypeError). Live: test/frame-images.test.cjs.
test("an img's no-cors request of another origin keeps its bytes for the decoder, a page's fetch gets none, a refused one says so", () => {
  const out = probe(`
    const { session } = require('electron');
    const internal = require(${INTERNAL});
    const { protocolFetch } = require(${WINDOWS});
    const img = await serve((req, res) => { res.writeHead(200, { 'content-type': 'image/png', ...(req.url === '/secret.png' ? { 'cache-control': 'private, no-store' } : {}) }); res.end('PNGBYTES'); });
    const wc = { id: 5, session: session.defaultSession, mainFrame: {}, getUserAgent: () => 'UA', _prefs: {} };
    const ctx = { webContents: wc, resourceType: 'xhr', initiator: 'http://localhost:1/frame', fromPage: true };
    const noStore = async (name, more) => JSON.parse(await protocolFetch({ url: img + name, mode: 'no-cors', ...more }, ctx)).noStore;
    const forImg = await internal.respond(img + '/a.png', { context: ctx, mode: 'no-cors', credentials: 'include', destination: 'image' });
    const forFetch = await internal.respond(img + '/a.png', { context: ctx, mode: 'no-cors' });
    const answer = (s) => { const j = JSON.parse(s); return j && [j.status, j.type, j.body64 === undefined ? null : Buffer.from(j.body64, 'base64').toString(), j.failed === true]; };
    return {
      forImg: [forImg.status, forImg.opaque, forImg.bytes.toString()],
      forFetch: [forFetch.status, forFetch.opaque, forFetch.bytes.length],
      imgAnswer: answer(await protocolFetch({ url: img + '/a.png', mode: 'no-cors', credentials: 'include', destination: 'image' }, ctx)),
      fetchAnswer: answer(await protocolFetch({ url: img + '/a.png', mode: 'no-cors' }, ctx)),
      noStore: [await noStore('/a.png', { destination: 'image' }), await noStore('/secret.png', { destination: 'image' }), await noStore('/secret.png')].map(String),
      refusedImg: answer(await protocolFetch({ url: img + '/a.png', mode: 'cors', credentials: 'same-origin', destination: 'image' }, ctx)),
      refusedFetch: answer(await protocolFetch({ url: img + '/a.png', mode: 'cors' }, ctx)),
    };`);
  assert.equal(out.error, undefined, out.error);
  assert.deepEqual(out.forImg, [0, true, 'PNGBYTES'], "an img's opaque answer keeps its bytes for the decoder");
  assert.deepEqual(out.forFetch, [0, true, 0], "a page's no-cors fetch reads nothing of it");
  assert.deepEqual(out.imgAnswer, [0, 'opaque', 'PNGBYTES', false]);
  assert.deepEqual(out.fetchAnswer, [0, 'opaque', '', false]);
  assert.deepEqual(out.noStore, ['undefined', 'true', 'undefined'], "an img's says no-store, its headers kept from the page; a page's fetch is told nothing");
  assert.deepEqual(out.refusedImg, [0, null, null, true], "CORS's refusal of an img: an answer that says so");
  assert.equal(out.refusedFetch, null, "CORS's refusal of a fetch: none (a TypeError)");
});

test('loadURL of an address the network cannot reach fails as Electron: did-fail-load and the promise rejected with the code', () => {
  const out = probe(`
    const { BrowserWindow } = require('electron');
    const port = await closedPort();
    const win = new BrowserWindow({ show: false });
    const events = [];
    for (const name of ['did-start-loading', 'did-start-navigation', 'did-navigate', 'did-stop-loading']) win.webContents.on(name, () => events.push(name));
    win.webContents.on('did-fail-load', (e, errno, code, url, isMainFrame) => events.push(['did-fail-load', errno, code, url.replace(String(port), 'PORT'), isMainFrame]));
    let rejected = null;
    await win.loadURL('http://127.0.0.1:' + port + '/page').catch((e) => (rejected = { message: e.message.replace(String(port), 'PORT'), code: e.code, errno: e.errno }));
    return { events, rejected, url: win.webContents.getURL() };`);
  assert.equal(out.error, undefined, out.error);
  assert.deepEqual(out.rejected, { message: "ERR_CONNECTION_REFUSED (-102) loading 'http://127.0.0.1:PORT/page'", code: 'ERR_CONNECTION_REFUSED', errno: -102 });
  assert.deepEqual(out.events, ['did-start-loading', 'did-start-navigation', ['did-fail-load', -102, 'ERR_CONNECTION_REFUSED', 'http://127.0.0.1:PORT/page', true], 'did-stop-loading']);
  assert.equal(out.url, '', 'the window keeps the page it had');
});

test("a page from the web is kept where the spool mirrors its address, at the address it was redirected to; its window answers its document.cookie", () => {
  const out = probe(`
    const fs = require('node:fs');
    const { BrowserWindow } = require('electron');
    const internal = require(${INTERNAL});
    const base = await serve((req, res) => {
      if (req.url === '/') { res.writeHead(302, { location: '/app/home' }); res.end(); return; }
      if (req.url === '/missing') { res.writeHead(404, { 'content-type': 'text/html' }); res.end('<h1>not here</h1>'); return; }
      res.writeHead(200, { 'content-type': 'text/html', 'set-cookie': ['seen=1; Path=/', 'secret=2; Path=/; HttpOnly'] });
      res.end('<p>home</p>');
    });
    const win = new BrowserWindow({ show: false });
    const wc = win.webContents;
    const redirects = [];
    wc.on('did-redirect-navigation', (e, url) => redirects.push(url.replace(base, '')));
    const loaded = await internal.loadPage(base + '/', { webContents: wc }, { onRedirect: (to) => { redirects.push('hop ' + to.replace(base, '')); } });
    const missing = await internal.loadPage(base + '/missing', { webContents: wc });
    const site = internal.spoolSite(loaded.url, loaded.folder);
    wc._url = loaded.url;
    const answers = [];
    win._request({ t: 'cookie-set', url: loaded.url, cookie: 'fromPage=3; Path=/' }, (a) => answers.push(a));
    win._request({ t: 'cookie-set', url: loaded.url, cookie: 'secret=forged; Path=/' }, (a) => answers.push(a));
    win._request({ t: 'cookie-get', url: 'http://elsewhere.example/' }, (a) => answers.push(JSON.parse(a)));
    const prevented = [];
    wc.on('will-navigate', (e, url) => { prevented.push(url.replace(base, '')); e.preventDefault(); });
    win._request({ t: 'navigate', url: 'other', replace: false }, (a) => answers.push(a));
    return {
      loaded: { url: loaded.url.replace(base, ''), status: loaded.status, text: fs.readFileSync(loaded.file, 'utf8'), inMirror: loaded.file.startsWith(site.root), base: site.base === base, port: /!\\d+$/.test(site.root) },
      missing: [missing.status, fs.readFileSync(missing.file, 'utf8')],
      redirects,
      answers,
      prevented,
    };`);
  assert.equal(out.error, undefined, out.error);
  assert.deepEqual(out.loaded, { url: '/app/home', status: 200, text: '<p>home</p>', inMirror: true, base: true, port: true });
  assert.deepEqual(out.missing, [404, '<h1>not here</h1>'], "a server's error page is the page, as Chromium shows it");
  assert.deepEqual(out.redirects, ['hop /app/home']);
  // (The page's script sets a cookie, may not replace an HttpOnly one, and reads its own origin's only.
  // Where the app prevents it from going, it is told that it stays.)
  assert.deepEqual(out.answers, ['1', '1', 'seen=1; fromPage=3', 'stays']);
  assert.deepEqual(out.prevented, ['/app/other'], "will-navigate is told the address, read against the page's");
});

test('two documents of one path, opened together, are each their own; one that is gone is kept no more', () => {
  const out = probe(`
    const fs = require('node:fs');
    const { BrowserWindow } = require('electron');
    const internal = require(${INTERNAL});
    const base = await serve((req, res) => { res.writeHead(200, { 'content-type': 'text/html' }); res.end('<p>' + req.url + '</p>'); });
    const wc = new BrowserWindow({ show: false }).webContents;
    const pages = await Promise.all(['one', 'two'].map((q) => internal.loadPage(base + '/search?q=' + q, { webContents: wc })));
    const read = () => pages.map((p) => { try { return fs.readFileSync(p.file, 'utf8'); } catch { return null; } });
    const both = read();
    // (Each at its address: where it is in its own mirror.)
    const places = pages.map((p) => p.file.slice(internal.spoolSite(p.url, p.folder).root.length).replaceAll(require('node:path').sep, '/'));
    wc._keepDocument(pages[0].folder);
    wc._keepDocument(pages[1].folder);
    await new Promise((ok) => setTimeout(ok, 200));
    const second = read();
    const other = fs.mkdtempSync(require('node:path').join(require('node:os').tmpdir(), 'unbound-not-a-document-'));
    internal.dropDocument(other);
    wc._keepDocument();
    await new Promise((ok) => setTimeout(ok, 200));
    const kept = fs.existsSync(other);
    fs.rmdirSync(other);
    return { both, places, second, none: read(), kept };`);
  assert.equal(out.error, undefined, out.error);
  assert.deepEqual(out.both, ['<p>/search?q=one</p>', '<p>/search?q=two</p>']);
  assert.deepEqual(out.places, ['/search', '/search']);
  assert.deepEqual(out.second, [null, '<p>/search?q=two</p>']);
  assert.deepEqual([out.none, out.kept], [[null, null], true], 'and no other folder is ever removed');
});

test("an iframe of a page from the web is a subframe as Electron has it: its events, mainFrame.frames, webRequest's subFrame, its own cookies", () => {
  const out = probe(`
    const fs = require('node:fs');
    const { BrowserWindow, session, webFrameMain, webContents } = require('electron');
    const page = await serve((req, res) => { res.writeHead(200, { 'content-type': 'text/html' }); res.end('<p>page</p>'); });
    // (The frame's site another host, localhost: cookies are a host's whatever its port, RFC 6265 §8.5 and Chromium's
    // cookie store, so a server on another port of 127.0.0.1 would share the page's. Another site too: only its cookies
    // that say SameSite=None are set and read in the page, as in Chromium.)
    const other = 'http://localhost:' + await require(${LOOPBACKS}).onLoopbacks((req, res) => {
      if (req.url === '/start') { res.writeHead(302, { location: '/frame' }); res.end(); return; }
      res.writeHead(200, { 'content-type': 'text/html', 'set-cookie': ['frameSide=2; SameSite=None; Secure; Path=/', 'frameLax=2; Path=/'] });
      res.end('<p>frame</p>');
    });
    const strip = (u) => String(u).split(page).join('PAGE').split(other).join('OTHER');
    const win = new BrowserWindow({ show: false });
    const wc = win.webContents;
    wc._url = page + '/index.html';
    await session.defaultSession.cookies.set({ url: page + '/', name: 'pageSide', value: '1' });
    const events = [];
    wc.on('frame-created', (e, d) => events.push(['frame-created', strip(d.frame.url), d.frame.name, d.frame.parent === wc.mainFrame]));
    wc.on('did-start-navigation', (d, url, inPlace, isMainFrame) => events.push(['did-start-navigation', strip(url), isMainFrame]));
    wc.on('did-redirect-navigation', (d, url, inPlace, isMainFrame) => events.push(['did-redirect-navigation', strip(url), isMainFrame]));
    wc.on('did-frame-navigate', (e, url, code, text, isMainFrame, pid, rid) => events.push(['did-frame-navigate', strip(url), code, text, isMainFrame, pid === wc.getProcessId(), rid === (wc.mainFrame.frames[0] || {}).routingId]));
    wc.on('did-frame-finish-load', (e, isMainFrame, pid, rid) => events.push(['did-frame-finish-load', isMainFrame, rid === (wc.mainFrame.frames[0] || {}).routingId]));
    const requests = [];
    session.defaultSession.webRequest.onBeforeRequest((d, cb) => { requests.push([strip(d.url), d.resourceType, d.frame === (wc.mainFrame.frames[0] || null)]); cb({}); });
    const ask = (msg) => new Promise((resolve) => win._request(msg, (a) => resolve(JSON.parse(a))));
    const answer = await ask({ t: 'frame-load', url: other + '/start', name: 'challenge', parent: 0 });
    const frame = wc.mainFrame.frames[0];
    win._windowEvent({ ev: 'frame-loaded', frame: answer.frame });
    const tree = {
      frames: wc.mainFrame.frames.length,
      subtree: wc.mainFrame.framesInSubtree.map((f) => strip(f.url)),
      frame: { url: strip(frame.url), origin: strip(frame.origin), name: frame.name, top: frame.top === wc.mainFrame, parent: frame.parent === wc.mainFrame },
      byId: webFrameMain.fromId(frame.processId, frame.routingId) === frame,
      byToken: webFrameMain.fromFrameToken(frame.processId, frame.frameToken) === frame,
      contents: webContents.fromFrame(frame) === wc,
    };
    const cookies = {
      frame: await ask({ t: 'cookie-get', url: answer.url, frame: answer.frame }),
      page: await ask({ t: 'cookie-get', url: wc._url }),
      // (A frame names another origin's address: its own origin's cookies all the same.)
      forged: await ask({ t: 'cookie-get', url: page + '/', frame: answer.frame }),
    };
    win._windowEvent({ ev: 'frame-gone', frame: answer.frame });
    return {
      answer: { frame: answer.frame === frame.routingId, url: strip(answer.url), status: answer.status, text: fs.readFileSync(answer.file, 'utf8'), base: strip(answer.base), inRoot: answer.file.startsWith(answer.root) },
      events, requests, tree, cookies,
      gone: { frames: wc.mainFrame.frames.length, detached: frame.detached, byId: webFrameMain.fromId(frame.processId, frame.routingId) || null },
      refused: await ask({ t: 'frame-load', url: 'file:///etc/hosts', name: '', parent: 0 }),
    };`);
  assert.equal(out.error, undefined, out.error);
  assert.deepEqual(out.answer, { frame: true, url: 'OTHER/frame', status: 200, text: '<p>frame</p>', base: 'OTHER', inRoot: true });
  assert.deepEqual(out.events, [
    ['frame-created', 'OTHER/start', 'challenge', true],
    ['did-start-navigation', 'OTHER/start', false],
    ['did-redirect-navigation', 'OTHER/frame', false],
    ['did-frame-navigate', 'OTHER/frame', 200, 'OK', false, true, true],
    ['did-frame-finish-load', false, true],
  ]);
  assert.deepEqual(out.requests, [['OTHER/start', 'subFrame', true], ['OTHER/frame', 'subFrame', true]]);
  assert.deepEqual(out.tree, {
    frames: 1,
    subtree: ['PAGE/index.html', 'OTHER/frame'],
    frame: { url: 'OTHER/frame', origin: 'OTHER', name: 'challenge', top: true, parent: true },
    byId: true,
    byToken: true,
    contents: true,
  });
  assert.deepEqual(out.cookies, { frame: 'frameSide=2', page: 'pageSide=1', forged: 'frameSide=2' });
  assert.deepEqual(out.gone, { frames: 0, detached: true, byId: null });
  assert.deepEqual(out.refused, { error: 'not an address of the web' });
});

test("a sandboxed iframe of a page from the web (an opaque origin) reads and sets no cookie and asks from the origin null", () => {
  const out = probe(`
    const { BrowserWindow, session } = require('electron');
    const page = await serve((req, res) => { res.writeHead(200, { 'content-type': 'text/html' }); res.end('<p>page</p>'); });
    // (The frame's site: its document, and /data, which says the Cookie and Origin it was asked with, allowing the
    // origin null as a server that serves sandboxed frames does.)
    const other = 'http://localhost:' + await require(${LOOPBACKS}).onLoopbacks((req, res) => {
      if (req.url === '/data') {
        res.writeHead(200, { 'content-type': 'application/json', 'access-control-allow-origin': req.headers.origin || '*' });
        res.end(JSON.stringify({ cookie: req.headers.cookie || '', origin: req.headers.origin || '' }));
        return;
      }
      res.writeHead(200, { 'content-type': 'text/html' });
      res.end('<p>frame</p>');
    });
    const win = new BrowserWindow({ show: false });
    const wc = win.webContents;
    wc._url = page + '/index.html';
    await session.defaultSession.cookies.set({ url: other + '/', name: 'session', value: 'secret', sameSite: 'no_restriction', secure: true });
    const ask = (msg) => new Promise((resolve) => win._request(msg, (a) => resolve(a)));
    const seen = async (frame) => {
      const a = JSON.parse(await ask({ t: 'protocol-fetch', frame, request: { url: other + '/data', method: 'GET', headers: {}, credentials: 'same-origin', mode: 'cors' } }));
      return JSON.parse(Buffer.from(a.body64, 'base64').toString('utf8'));
    };
    const of = async (opaque) => {
      const loaded = JSON.parse(await ask(Object.assign({ t: 'frame-load', url: other + '/frame', name: '', parent: 0 }, opaque ? { opaque: true } : {})));
      const frame = wc._subframe(loaded.frame);
      const out = {
        origin: frame.origin === other ? 'OTHER' : frame.origin,
        get: JSON.parse(await ask({ t: 'cookie-get', url: loaded.url, frame: loaded.frame })),
        set: await ask({ t: 'cookie-set', url: loaded.url, cookie: 'forged=1; SameSite=None; Secure; Path=/', frame: loaded.frame }),
        fetch: await seen(loaded.frame),
      };
      win._windowEvent({ ev: 'frame-gone', frame: loaded.frame });
      return out;
    };
    const opaque = await of(true);
    const kept = (await session.defaultSession.cookies.get({ url: other + '/' })).map((c) => c.name).sort();
    const sameOrigin = await of(false);
    return { opaque, kept, sameOrigin };`);
  assert.equal(out.error, undefined, out.error);
  // (Chromium: document.cookie a SecurityError, which the window's bridge throws first; the main process's own check
  // gives nothing and keeps nothing. A fetch from origin null: another origin's request, no same-origin cookie.)
  assert.deepEqual(out.opaque, { origin: 'null', get: '', set: '0', fetch: { cookie: '', origin: 'null' } });
  assert.deepEqual(out.kept, ['session'], 'the opaque frame set nothing');
  // The same frame without its sandbox (allow-same-origin): its origin's cookies, read, set and sent.
  assert.deepEqual(out.sameOrigin, { origin: 'OTHER', get: 'session=secret', set: '1', fetch: { cookie: 'session=secret; forged=1', origin: '' } });
});

// ---- The live test: a page from the web in a FrogLight window ----

/** The fixture app's `REMOTE` report, its page in the window or (`view`) in a WebContentsView of it. */
function remotePageReport(view) {
  return appReport('remote-page', 'REMOTE', { REMOTE_PAGE_VIEW: view ? '1' : '' });
}

/** What the fixture's page saw, as Chromium would have shown it. */
function assertRemotePage(report) {
  assert.equal(report.error, undefined, report.error);
  const seen = report.seen;
  assert.equal(seen.href, report.base + '/app/index.html?q=1', "location is the address the page ended at, after the server's redirect");
  assert.equal(seen.origin, report.base);
  assert.equal(seen.script, 'classic script ran');
  assert.equal(seen.module, 'module ran: 42');
  assert.equal(seen.style, '7px', "the style sheet's rule applies");
  assert.equal(seen.image, '3x2', 'the image is drawn at its size');
  assert.equal(seen.fetch, 'fetched {"answer":42}');
  assert.equal(seen.link, report.base + '/app/next.html');
  assert.equal(seen.cookieBefore, 'server=1', "the server's cookie is the page's (its HttpOnly one is not)");
  assert.equal(seen.preload, 'preload ran', "the app's preload runs in a page from the web");
  assert.deepEqual(report.sessionCookies, ['page=2', 'secret=hidden', 'server=1'], "the page's cookie is the session's, which has the server's");
  assert.equal(report.cookieOnFetch, 'server=1; secret=hidden; page=2', "the page's fetch carries the session's cookies");
  assert.deepEqual(report.events, ['did-start-loading', 'did-start-navigation', 'did-redirect-navigation', 'did-navigate', 'did-finish-load']);
  assert.deepEqual(report.ipc, 'pong from main');
  // The page's own navigation to the next page: the main process's to load (will-navigate), the preload in it again.
  assert.equal(report.willNavigate, report.base + '/app/next.html');
  assert.deepEqual(report.next, { next: report.base + '/app/next.html', cookie: 'server=1; page=2', preload: 'preload ran' });
}

test('a window loads a page from an HTTP server: its script, style sheet, image, module, fetch and cookies, behind a redirect', { skip: !built && 'FrogLight, the engine or the JS bridge is not built', timeout: 90000 }, async () => {
  assertRemotePage(await remotePageReport(false));
});

// (Its page host's FrogLight was refused when it connected, the host being none of the app's windows: the view's
// page never started, `ERR_FAILED (-2): the window closed before its page loaded`.)
test("a WebContentsView loads a page from an HTTP server, as Claude's desktop app loads claude.ai", { skip: !built && 'FrogLight, the engine or the JS bridge is not built', timeout: 90000 }, async () => {
  assertRemotePage(await remotePageReport(true));
});
