'use strict';
// The main process's own requests of the web go through a session, as Electron's do (lib/browser/api/net-fetch.ts,
// lib/common/api/net-client-request.ts, shell/common/api/electron_api_url_loader.cc). They were Node's fetch: no
// session's cookies sent or kept, no webRequest listener, no protocol.handle('https'). Claude's main process asks
// claude.ai for its features and its bootstrap with net.fetch, and was answered 403 without the cookies its page had.
// - net.fetch is the default session's fetch, session.fetch its own session's;
// - a fetch Request's credentials ('same-origin' by default) become 'include' without an Origin header: the session's
//   cookies are sent and what the server sets is kept; 'omit' does neither (net-fetch.ts);
// - net.request keeps the session's cookies out unless `credentials` or `useSessionCookies` says otherwise
//   (kURLLoadOptionBlockAllCookies), and `credentials: 'same-origin'` needs `origin`;
// - the request has the session's user agent and webRequest listeners, Fetch Metadata with no initiator (Sec-Fetch-Site
//   `none`, the mode `no-cors` unless an Origin is given, the destination `empty`), and no Accept of the browser's;
// - the session's protocol.handle('http') answers it, unless `bypassCustomProtocolHandlers` (a handler that hands the
//   request on to the network);
// - `redirect: 'error'` and `'manual'` reject as Electron's; its signal aborts it; a failure rejects with
//   `net::ERR_…`; the cache modes 'no-cache' and 'reload' are LOAD_VALIDATE_CACHE and LOAD_BYPASS_CACHE.
// Each probe runs a main process of its own against a server of its own on this machine.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { execFileSync } = require('node:child_process');

const ROOT = path.join(__dirname, '..');
const REGISTER = JSON.stringify(path.join(ROOT, 'lib', 'register.cjs'));

/**
 * `body` run in a main process of its own, with `base` (an HTTP server on 127.0.0.1 answering /echo with the request's
 * method, cookie and chosen headers as JSON, /set?c=name=value with that cookie set, /hop with a redirect to /echo,
 * /slow after 3 s) and `seen` (what reached it). Its userData is a folder of its own, deleted after it.
 */
function probe(body) {
  const userData = fs.mkdtempSync(path.join(os.tmpdir(), 'unbound-net-fetch-'));
  const script = `require(${REGISTER}).register({ kind: 'main' });
const electron = require('electron');
electron.app.setPath('userData', process.env.NET_FETCH_USER_DATA);
process.emitWarning = () => {};
const http = require('node:http');
const seen = [];
const server = http.createServer((req, res) => {
  const u = new URL(req.url, 'http://x');
  const pick = (n) => req.headers[n] === undefined ? null : req.headers[n];
  const got = { path: u.pathname, method: req.method, cookie: pick('cookie'), ua: pick('user-agent'), accept: pick('accept'), lang: pick('accept-language'), enc: pick('accept-encoding'), site: pick('sec-fetch-site'), mode: pick('sec-fetch-mode'), dest: pick('sec-fetch-dest'), user: pick('sec-fetch-user'), cache: pick('cache-control'), pragma: pick('pragma'), extra: pick('x-extra') };
  seen.push(got);
  if (u.pathname === '/set') { res.writeHead(200, { 'set-cookie': u.searchParams.get('c') + '; Path=/; Max-Age=3600' }); res.end('set'); return; }
  if (u.pathname === '/hop') { res.writeHead(302, { location: '/echo' }); res.end(); return; }
  if (u.pathname === '/drip') {
    // (gzip, its first part flushed at once, the rest 400 ms later.)
    const gz = require('node:zlib').createGzip();
    res.writeHead(200, { 'content-encoding': 'gzip' });
    gz.pipe(res);
    gz.write('first ');
    gz.flush(() => { got.firstAt = Date.now(); setTimeout(() => { got.restAt = Date.now(); gz.end('second'); }, 400); });
    return;
  }
  if (u.pathname === '/slow') { const t = setTimeout(() => res.end('late'), 3000); req.on('close', () => { got.closed = true; clearTimeout(t); }); return; }
  res.writeHead(200, { 'content-type': 'application/json' });
  res.end(JSON.stringify(got));
});
(async () => {
  await new Promise((r) => server.listen(0, '127.0.0.1', r));
  server.unref();
  const base = 'http://127.0.0.1:' + server.address().port;
  const { net, session, protocol } = electron;
  const json = async (r) => JSON.parse(await r.text());
  ${body}
})().then((out) => { process.stdout.write(JSON.stringify(out)); process.exit(0); }, (e) => { process.stdout.write(JSON.stringify({ error: String(e && e.stack || e) })); process.exit(0); });`;
  try {
    return JSON.parse(execFileSync(process.execPath, ['--input-type=commonjs', '-e', script], { encoding: 'utf8', timeout: 60000, env: { ...process.env, NET_FETCH_USER_DATA: userData } }));
  } finally {
    fs.rmSync(userData, { recursive: true, force: true });
  }
}

test("net.fetch sends the default session's cookies and keeps what the server sets; credentials 'omit' does neither", () => {
  const out = probe(`
    const ses = session.defaultSession;
    await ses.cookies.set({ url: base, name: 'pre', value: '0' });
    const set = await net.fetch(base + '/set?c=a=1');
    const echo = await json(await net.fetch(base + '/echo'));
    const omitted = await json(await net.fetch(base + '/echo', { credentials: 'omit' }));
    await net.fetch(base + '/set?c=b=2', { credentials: 'omit' });
    const sameOrigin = await json(await net.fetch(base + '/echo', { headers: { Origin: base }, credentials: 'same-origin' }));
    const kept = (await ses.cookies.get({})).map((c) => c.name + '=' + c.value).sort();
    const hop = await net.fetch(base + '/hop');
    const hopped = await json(hop);
    return { setCookie: set.headers.get('set-cookie'), echo, omitted, sameOrigin, kept, hop: [hop.status, hop.url.replace(base, ''), hop.redirected, hopped.cookie], ua: ses.getUserAgent() };`);
  assert.equal(out.error, undefined, out.error);
  assert.equal(out.setCookie, 'a=1; Path=/; Max-Age=3600', "the response's Set-Cookie is the main process's to read");
  assert.equal(out.echo.cookie, 'pre=0; a=1');
  assert.equal(out.omitted.cookie, null);
  assert.equal(out.sameOrigin.cookie, 'pre=0; a=1', "same-origin with an Origin of the same origin sends them");
  assert.deepEqual(out.kept, ['a=1', 'pre=0'], "a response to credentials 'omit' sets nothing");
  assert.deepEqual(out.hop, [200, '/echo', true, 'pre=0; a=1']);
  // What the request carries: the session's user agent, the network's headers, Fetch Metadata with no initiator.
  assert.equal(out.echo.ua, out.ua);
  assert.equal(out.echo.accept, null, "no Accept of the browser's (a fetch Request has none)");
  assert.ok(out.echo.lang, 'Accept-Language, the profile’s');
  assert.equal(out.echo.enc, 'gzip, deflate, br, zstd');
  assert.deepEqual([out.echo.site, out.echo.mode, out.echo.dest, out.echo.user], ['none', 'no-cors', 'empty', null]);
  assert.deepEqual([out.sameOrigin.site, out.sameOrigin.mode], ['same-origin', 'cors'], 'an Origin makes it the initiator, and the mode cors is sent');
});

test("session.fetch is its own session's: its cookies, its webRequest listeners, its protocol.handle('http') unless bypassed", () => {
  const out = probe(`
    const other = session.fromPartition('persist:other');
    await session.defaultSession.cookies.set({ url: base, name: 'main', value: '1' });
    await other.cookies.set({ url: base, name: 'other', value: '2' });
    other.webRequest.onBeforeSendHeaders((details, callback) => callback({ requestHeaders: { ...details.requestHeaders, 'X-Extra': 'from-listener ' + (details.webContentsId === undefined ? 'no-wc' : 'wc') } }));
    const fromOther = await json(await other.fetch(base + '/echo'));
    const fromMain = await json(await net.fetch(base + '/echo'));
    // A handler that hands the request on to the network, and one that answers it.
    let handed = 0;
    other.protocol.handle('http', (request) => { handed++; return net.fetch(request, { bypassCustomProtocolHandlers: true }); });
    const through = await json(await other.fetch(base + '/echo'));
    protocol.handle('http', (request) => new Response('handler ' + new URL(request.url).pathname));
    const answered = await (await net.fetch(base + '/echo')).text();
    return { fromOther, fromMain, handed, through, answered };`);
  assert.equal(out.error, undefined, out.error);
  assert.deepEqual([out.fromOther.cookie, out.fromOther.extra], ['other=2', 'from-listener no-wc']);
  assert.deepEqual([out.fromMain.cookie, out.fromMain.extra], ['main=1', null]);
  assert.equal(out.handed, 1, 'the handler is asked once, and its own net.fetch goes to the network');
  assert.equal(out.through.cookie, 'main=1', "the handler's net.fetch is the default session's");
  assert.equal(out.answered, 'handler /echo');
});

test("net.request keeps the session's cookies out unless credentials or useSessionCookies asks for them", () => {
  const out = probe(`
    await session.defaultSession.cookies.set({ url: base, name: 'pre', value: '0' });
    const ask = (options) => new Promise((resolve, reject) => {
      const r = net.request(options);
      r.on('response', (res) => { let text = ''; res.setEncoding('utf8'); res.on('data', (c) => (text += c)); res.on('end', () => resolve({ status: res.statusCode, text, setCookie: res.headers['set-cookie'] || null })); });
      r.on('error', reject);
      r.end();
    });
    const plain = JSON.parse((await ask(base + '/echo')).text);
    const plainSet = await ask(base + '/set?c=x=1');
    const withCookies = JSON.parse((await ask({ url: base + '/echo', useSessionCookies: true })).text);
    await ask({ url: base + '/set?c=y=2', useSessionCookies: true });
    const included = JSON.parse((await ask({ url: base + '/echo', credentials: 'include' })).text);
    let sameOrigin = null;
    try { net.request({ url: base + '/echo', credentials: 'same-origin' }); } catch (e) { sameOrigin = e.message; }
    const manual = await ask({ url: base + '/hop', redirect: 'manual' });
    const kept = (await session.defaultSession.cookies.get({})).map((c) => c.name).sort();
    return { plain: plain.cookie, plainSet: plainSet.setCookie, withCookies: withCookies.cookie, included: included.cookie, sameOrigin, manual: manual.status, kept, meta: [plain.site, plain.mode, plain.dest] };`);
  assert.equal(out.error, undefined, out.error);
  assert.equal(out.plain, null);
  assert.deepEqual(out.plainSet, ['x=1; Path=/; Max-Age=3600'], 'the Set-Cookie is still read');
  assert.equal(out.withCookies, 'pre=0');
  assert.equal(out.included, 'pre=0; y=2');
  assert.equal(out.sameOrigin, 'credentials: same-origin requires origin to be set');
  assert.equal(out.manual, 302, "redirect 'manual' answers the redirect itself, as before");
  assert.deepEqual(out.kept, ['pre', 'y'], 'only a request with the cookies keeps what is set');
  assert.deepEqual(out.meta, ['none', 'no-cors', 'empty']);
});

test("redirect 'error' and 'manual' reject as Electron's; a signal aborts; a failure is net::ERR_…; cache modes are load flags", () => {
  const out = probe(`
    const reason = async (p) => { try { await p; return 'resolved'; } catch (e) { return e.name + ': ' + e.message; } };
    const redirectError = await reason(net.fetch(base + '/hop', { redirect: 'error' }));
    const manual = await reason(net.fetch(base + '/hop', { redirect: 'manual' }));
    const controller = new AbortController();
    const slow = net.fetch(base + '/slow', { signal: controller.signal });
    setTimeout(() => controller.abort(), 200);
    const t0 = Date.now();
    const aborted = await reason(slow);
    const abortedIn = Date.now() - t0;
    await new Promise((r) => setTimeout(r, 200));
    const refused = await reason(net.fetch('http://127.0.0.1:9/x'));
    await net.fetch(base + '/echo', { cache: 'no-cache' });
    await net.fetch(base + '/echo', { cache: 'reload' });
    await net.fetch(base + '/echo', { cache: 'no-store' });
    const caches = seen.filter((s) => s.path === '/echo').map((s) => [s.cache, s.pragma]);
    return { redirectError, manual, aborted, abortedIn, closed: !!seen.find((s) => s.path === '/slow').closed, refused, caches };`);
  assert.equal(out.error, undefined, out.error);
  assert.equal(out.redirectError, "Error: Attempted to redirect, but redirect policy was 'error'");
  assert.equal(out.manual, 'Error: Redirect was cancelled');
  assert.equal(out.aborted, 'AbortError: This operation was aborted');
  assert.ok(out.abortedIn < 2000, `rejected when aborted (${out.abortedIn} ms)`);
  assert.equal(out.closed, true, "the server saw the aborted request's connection go");
  assert.equal(out.refused, 'Error: net::ERR_UNSAFE_PORT');
  assert.deepEqual(out.caches, [['max-age=0', null], ['no-cache', 'no-cache'], [null, null]]);
});

test("net.request with credentials 'omit' sends the Cookie header it is given, none of the session's, as Claude's signed-in event logging asks", () => {
  // (Claude's main process posts its events with net.request({ credentials: 'omit', redirect: 'error' }) and a Cookie
  // header of its own when signed in. Chromium's URLRequestHttpJob adds the store's cookies only to a request allowed
  // credentials; the header a browser-side request is given stays.)
  const out = probe(`
    await session.defaultSession.cookies.set({ url: base, name: 'jar', value: '1' });
    const got = await new Promise((resolve, reject) => {
      const r = net.request({ method: 'POST', url: base + '/echo', credentials: 'omit', redirect: 'error' });
      r.setHeader('Cookie', 'given=2');
      r.on('response', (res) => { let text = ''; res.setEncoding('utf8'); res.on('data', (c) => (text += c)); res.on('end', () => resolve(JSON.parse(text))); });
      r.on('error', reject);
      r.end('{}');
    });
    return { cookie: got.cookie, method: got.method };`);
  assert.equal(out.error, undefined, out.error);
  assert.deepEqual(out, { cookie: 'given=2', method: 'POST' });
});

test('the scheme trace says a streamed answer is streamed, not 0 bytes', () => {
  const out = probe(`
    process.env.UNBOUND_ELECTRON_TRACE_SCHEMES = '1';
    const lines = [];
    const write = process.stderr.write;
    process.stderr.write = (chunk) => (lines.push(String(chunk)), true);
    try {
      await (await net.fetch(base + '/echo')).text();
    } finally {
      process.stderr.write = write;
    }
    return { trace: lines.filter((l) => l.includes('/echo')).map((l) => l.trim().replace(base, 'BASE')) };`);
  assert.equal(out.error, undefined, out.error);
  assert.equal(out.trace.length, 1);
  assert.match(out.trace[0], /^unbound-electron: GET BASE\/echo \(other\) → 200 streamed in \d+ ms, clock \d+$/);
});

test('a response comes as its body comes: net.fetch and net.request stream it, decoded', () => {
  const out = probe(`
    const r = await net.fetch(base + '/drip');
    const reader = r.body.getReader();
    const first = await reader.read();
    const firstAt = Date.now();
    let rest = '';
    for (;;) { const { done, value } = await reader.read(); if (done) break; rest += Buffer.from(value).toString(); }
    const drip = seen.find((s) => s.path === '/drip');
    const viaRequest = await new Promise((resolve, reject) => {
      const q = net.request(base + '/drip');
      q.on('response', (res) => { const parts = []; res.on('data', (c) => parts.push([String(c), Date.now()])); res.on('end', () => resolve(parts)); });
      q.on('error', reject);
      q.end();
    });
    const drip2 = seen.filter((s) => s.path === '/drip')[1];
    return { encoding: r.headers.get('content-encoding'), first: Buffer.from(first.value).toString(), early: firstAt < drip.restAt, rest, request: viaRequest.map((p) => p[0]).join(''), requestEarly: viaRequest[0][1] < drip2.restAt };`);
  assert.equal(out.error, undefined, out.error);
  assert.equal(out.encoding, null, 'decoded, its Content-Encoding gone');
  assert.equal(out.first, 'first ');
  assert.equal(out.early, true, 'the first part was read before the server sent the rest');
  assert.equal(out.rest, 'second');
  assert.equal(out.request, 'first second');
  assert.equal(out.requestEarly, true);
});
