'use strict';
// What a window's requests of the web carry, as Chromium's network stack sends them (lib/electron/network.cjs,
// lib/electron/protocol.cjs). Claude desktop's view of claude.ai was answered 403 on the reload after its challenge:
// every request had gone out through Node's fetch (undici), which overwrites Sec-Fetch-Mode with `cors` or `no-cors`
// (the page's navigation too: `new Request` refuses the mode `navigate`), sends no Sec-Fetch-Site, -Dest, nor a
// reload's Cache-Control, offers br and zstd only over https (not to this machine), and opens one HTTP/2 connection
// per request in flight rather than one per origin. These probes check each against what Chromium sends:
// - Fetch Metadata (services/network/sec_header_helpers.cc): a navigation `navigate`/`document` (`iframe`),
//   Sec-Fetch-Site `none` for the app's own loadURL and from its initiator otherwise, the furthest of a redirect chain;
//   a script, a style sheet and an image `no-cors`, a font `cors` (css_font_face_src_value.cc), a page's fetch `cors`
//   and `empty`; none for a file whose type says nothing, nor for an address that is not potentially trustworthy;
// - Accept-Encoding (net/http/http_request_headers.cc): br and zstd over https or to this machine, `identity` for a
//   Range; each decoded;
// - a reload's Cache-Control (net/http/http_network_transaction.cc): `max-age=0`, or `no-cache` with Pragma;
// - HTTP/2 when the server picks it by ALPN, offered as `h2,http/1.1`, one connection per origin; HTTP/1.1 kept alive.
// Each probe runs a main process of its own against servers of its own on this machine.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { execFileSync } = require('node:child_process');

const ROOT = path.join(__dirname, '..');
const REGISTER = JSON.stringify(path.join(ROOT, 'lib', 'register.cjs'));
const PROTOCOL = JSON.stringify(path.join(ROOT, 'lib', 'electron', 'protocol.cjs'));
const NETWORK = JSON.stringify(path.join(ROOT, 'lib', 'electron', 'network.cjs'));
const WINDOWS = JSON.stringify(path.join(ROOT, 'lib', 'electron', 'windows.cjs'));
const LOOPBACKS = JSON.stringify(path.join(__dirname, 'fixtures', 'loopbacks.cjs'));

/**
 * `body` run in a main process of its own, with `serve(handler)` (an HTTP server on this machine, IPv4 and IPv6: its
 * port) and `header(raw, name)` (the values of a header in a request's rawHeaders). Its userData is a folder of its
 * own, deleted after it. `env`: more of the process's environment.
 */
function probe(body, env = {}) {
  const userData = fs.mkdtempSync(path.join(os.tmpdir(), 'unbound-request-headers-'));
  const script = `require(${REGISTER}).register({ kind: 'main' });
require('electron').app.setPath('userData', process.env.REQUEST_HEADERS_USER_DATA);
process.emitWarning = () => {};
const http = require('node:http');
const serve = require(${LOOPBACKS}).onLoopbacks;
const header = (raw, name) => { const out = []; for (let i = 0; i + 1 < raw.length; i += 2) if (raw[i].toLowerCase() === name) out.push(raw[i + 1]); return out; };
(async () => { ${body} })().then((out) => { process.stdout.write(JSON.stringify(out)); process.exit(0); }, (e) => { process.stdout.write(JSON.stringify({ error: String(e && e.stack || e) })); process.exit(0); });`;
  try {
    return JSON.parse(execFileSync(process.execPath, ['--input-type=commonjs', '-e', script], { encoding: 'utf8', timeout: 60000, env: { ...process.env, ...env, REQUEST_HEADERS_USER_DATA: userData } }));
  } finally {
    fs.rmSync(userData, { recursive: true, force: true });
  }
}

test("Fetch Metadata, Accept-Encoding and a reload's Cache-Control are Chromium's, for each kind of request", () => {
  const out = probe(`
    const { session } = require('electron');
    const internal = require(${PROTOCOL});
    const seen = {};
    const port = await serve((req, res) => {
      const name = req.url.split('?')[0];
      seen[name] = req.rawHeaders;
      if (name === '/hop') { res.writeHead(302, { location: 'http://localhost:' + port + '/back' }); res.end(); return; }
      if (name === '/back') { res.writeHead(302, { location: 'http://127.0.0.1:' + port + '/end' }); res.end(); return; }
      if (name === '/font-open') { res.writeHead(200, { 'access-control-allow-origin': '*' }); res.end('font'); return; }
      res.writeHead(200, { 'content-type': 'text/plain', 'set-cookie': 'sid=1; Path=/' });
      res.end('ok ' + name);
    });
    const base = 'http://127.0.0.1:' + port;
    const other = 'http://localhost:' + port;
    const ses = session.defaultSession;
    const wc = { id: 9, session: ses, mainFrame: {}, getUserAgent: () => 'UA', _prefs: {} };
    const ask = (url, context, init = {}) => internal.respond(url, { ...init, context: { webContents: wc, ...context } });
    // The app's own loadURL; the page's reload; reloadIgnoringCache; the page's iframe of another site.
    await internal.loadPage(base + '/page', { webContents: wc }, {});
    await internal.loadPage(base + '/reload', { webContents: wc, initiator: base + '/page' }, { cache: 'validate', referrer: base + '/page' });
    await internal.loadPage(base + '/hard', { webContents: wc }, { cache: 'bypass' });
    await internal.loadPage(other + '/frame', { webContents: wc, initiator: base + '/page' }, { resourceType: 'subFrame' });
    // What the page names: a script, a style sheet, an image, a font of another origin (open, then closed to it).
    await ask(base + '/app.js', { resourceType: 'script', initiator: base + '/page' });
    await ask(base + '/app.css', { resourceType: 'stylesheet', initiator: base + '/page' });
    await ask(base + '/logo.png', { resourceType: 'image', initiator: base + '/page' });
    const font = await ask(other + '/font-open', { resourceType: 'font', initiator: base + '/page' });
    const closedFont = await ask(other + '/font-closed', { resourceType: 'font', initiator: base + '/page' });
    // A file whose type says nothing, the page's fetch, a fetch with a Range, a redirect chain through another site.
    await ask(base + '/data', { resourceType: 'other', initiator: base + '/page' });
    await ask(base + '/api', { resourceType: 'xhr', initiator: base + '/page', fromPage: true }, { mode: 'cors' });
    await ask(base + '/media', { resourceType: 'xhr', initiator: base + '/page', fromPage: true }, { headers: { Range: 'bytes=0-' } });
    await ask(base + '/hop', { resourceType: 'xhr', initiator: base + '/page', fromPage: true }, { mode: 'no-cors' });
    const pick = (name) => {
      const raw = seen[name] || [];
      const one = (h) => header(raw, h).join(' | ');
      return { site: one('sec-fetch-site'), mode: one('sec-fetch-mode'), dest: one('sec-fetch-dest'), user: one('sec-fetch-user'), enc: one('accept-encoding'), cache: one('cache-control'), pragma: one('pragma'), uir: one('upgrade-insecure-requests'), origin: one('origin'), cookie: one('cookie'), referer: one('referer').replace(base, '') };
    };
    const names = ['/page', '/reload', '/hard', '/frame', '/app.js', '/app.css', '/logo.png', '/font-open', '/font-closed', '/data', '/api', '/media', '/hop', '/back', '/end'];
    return { base, got: Object.fromEntries(names.map((n) => [n, pick(n)])), font: [font.status, font.bytes && font.bytes.toString()], closedFont: closedFont.failed || null };`);
  assert.equal(out.error, undefined, out.error);
  const g = out.got;
  const ALL = 'gzip, deflate, br, zstd';
  // The app's own navigation: no initiator, so `none`; no user gesture, so no Sec-Fetch-User; nothing of a reload.
  assert.deepEqual(g['/page'], { site: 'none', mode: 'navigate', dest: 'document', user: '', enc: ALL, cache: '', pragma: '', uir: '', origin: '', cookie: '', referer: '' });
  // The page's location.reload(): its own address the initiator and the referrer, the cache validated.
  assert.deepEqual([g['/reload'].site, g['/reload'].mode, g['/reload'].dest, g['/reload'].cache, g['/reload'].referer], ['same-origin', 'navigate', 'document', 'max-age=0', '/page']);
  assert.equal(g['/reload'].cookie, 'sid=1', "the session's cookies go with a navigation");
  // reloadIgnoringCache: LOAD_BYPASS_CACHE's two headers.
  assert.deepEqual([g['/hard'].cache, g['/hard'].pragma], ['no-cache', 'no-cache']);
  // An iframe of another site: navigate, iframe, cross-site.
  assert.deepEqual([g['/frame'].site, g['/frame'].mode, g['/frame'].dest], ['cross-site', 'navigate', 'iframe']);
  // A script, a style sheet, an image: no-cors, by their destination, with the cookies (credentials include).
  assert.deepEqual([g['/app.js'].site, g['/app.js'].mode, g['/app.js'].dest, g['/app.js'].cookie], ['same-origin', 'no-cors', 'script', 'sid=1']);
  assert.deepEqual([g['/app.css'].mode, g['/app.css'].dest], ['no-cors', 'style']);
  assert.deepEqual([g['/logo.png'].mode, g['/logo.png'].dest], ['no-cors', 'image']);
  // A font of another origin: cors, its Origin sent, no cookies (credentials same-origin); refused without CORS.
  assert.deepEqual([g['/font-open'].site, g['/font-open'].mode, g['/font-open'].dest, g['/font-open'].origin, g['/font-open'].cookie], ['cross-site', 'cors', 'font', out.base, '']);
  assert.deepEqual(out.font, [200, 'font']);
  assert.deepEqual(out.closedFont, { errno: -2, code: 'ERR_FAILED' });
  // A file whose type does not say what it is for: no Fetch Metadata rather than a wrong one; Accept-Encoding still.
  assert.deepEqual([g['/data'].site, g['/data'].mode, g['/data'].dest, g['/data'].enc], ['', '', '', ALL]);
  // The page's fetch: cors, empty, one Sec-Fetch-Mode only (Node's fetch added a second).
  assert.deepEqual([g['/api'].site, g['/api'].mode, g['/api'].dest], ['same-origin', 'cors', 'empty']);
  assert.equal(g['/media'].enc, 'identity', 'a Range request asks for the bytes as they are');
  // A redirect chain: Sec-Fetch-Site is the furthest of its addresses from the initiator, back home included.
  assert.deepEqual([g['/hop'].site, g['/back'].site, g['/end'].site], ['same-origin', 'cross-site', 'cross-site']);
  assert.deepEqual([g['/end'].mode, g['/end'].dest], ['no-cors', 'empty']);
});

test("the relations, the trustworthy addresses and the encodings offered are Chromium's", () => {
  const out = probe(`
    const network = require(${NETWORK});
    return {
      relations: [
        network.originRelation('https://a.example.com/x', 'https://a.example.com/y'),
        network.originRelation('https://a.example.com/', 'https://b.example.com/'),
        network.originRelation('https://example.com:8443/', 'https://example.com/'),
        network.originRelation('http://example.com/', 'https://example.com/'),
        network.originRelation('https://example.com/', 'https://example.org/'),
        network.originRelation('https://example.com/', 'data:text/html,x'),
      ],
      trustworthy: ['https://a.test/', 'http://localhost:1/', 'http://a.localhost/', 'http://127.0.0.9/', 'http://[::1]:2/', 'http://example.test/', 'ftp://x/'].map(network.potentiallyTrustworthy),
      none: network.fetchMetadata('http://example.test/', { mode: 'navigate', destination: 'document' }),
      browser: network.fetchMetadata('https://example.test/', { mode: 'navigate', destination: 'document' }),
      gesture: network.fetchMetadata('https://example.test/', { initiator: 'https://example.test/', mode: 'navigate', destination: 'document', userActivation: true }),
      encodings: [network.acceptEncoding('https://a.test/', {}), network.acceptEncoding('http://example.test/', {}), network.acceptEncoding('http://localhost/', {}), network.acceptEncoding('https://a.test/', { range: 'bytes=0-' }), network.acceptEncoding('https://a.test/', { 'Accept-Encoding': 'gzip' })],
    };`);
  assert.equal(out.error, undefined, out.error);
  assert.deepEqual(out.relations, ['same-origin', 'same-site', 'same-site', 'cross-site', 'cross-site', 'cross-site']);
  assert.deepEqual(out.trustworthy, [true, true, true, true, true, false, false]);
  assert.equal(out.none, null, 'no Fetch Metadata to an address that is not potentially trustworthy');
  assert.deepEqual(out.browser, { 'Sec-Fetch-Site': 'none', 'Sec-Fetch-Mode': 'navigate', 'Sec-Fetch-Dest': 'document' });
  assert.deepEqual(out.gesture, { 'Sec-Fetch-Site': 'same-origin', 'Sec-Fetch-Mode': 'navigate', 'Sec-Fetch-User': '?1', 'Sec-Fetch-Dest': 'document' });
  assert.deepEqual(out.encodings, ['gzip, deflate, br, zstd', 'gzip, deflate', 'gzip, deflate, br, zstd', 'identity', null]);
});

// Sec-Fetch-Site's site (sec_header_helpers.cc): the same scheme and SameDomainOrHost with INCLUDE_PRIVATE_REGISTRIES,
// the public suffix list read as Chromium reads it (registry_controlled_domain.cc), private section included. Before,
// a name's last two labels stood for its site: `x.github.io` and `y.github.io`, `a.co.uk` and `b.co.uk`, two sites
// under one wildcard rule, and a suffix and a name under it were each taken for one site.
test("Sec-Fetch-Site's sites are the public suffix list's, private registries included, as Chromium's", () => {
  const out = probe(`
    const network = require(${NETWORK});
    const pairs = [
      // Subdomains of one registrable domain: same-site.
      ['https://a.example.com/', 'https://b.example.com/'],
      ['https://example.com/', 'https://deep.a.example.com/'],
      ['https://a.example.co.uk/', 'https://b.example.co.uk/'],
      ['https://a.city.kawasaki.jp/', 'https://b.city.kawasaki.jp/'],
      // A suffix's two names: cross-site, a private registry's too.
      ['https://x.github.io/', 'https://y.github.io/'],
      ['https://a.co.uk/', 'https://b.co.uk/'],
      ['https://a.x.kawasaki.jp/', 'https://b.x.kawasaki.jp/'],
      ['https://github.io/', 'https://x.github.io/'],
      // IP addresses and localhost: by their host alone.
      ['http://127.0.0.1:1/', 'http://127.0.0.1:2/'],
      ['http://127.0.0.1/', 'http://127.0.0.2/'],
      ['http://[::1]:1/', 'http://[::1]:2/'],
      ['http://localhost:1/', 'http://localhost:2/'],
      ['http://a.localhost/', 'http://b.localhost/'],
      ['http://localhost/', 'http://127.0.0.1/'],
    ];
    return pairs.map(([t, i]) => network.originRelation(t, i));`);
  assert.equal(out.error, undefined, out.error);
  assert.deepEqual(out, [
    'same-site', 'same-site', 'same-site', 'same-site',
    'cross-site', 'cross-site', 'cross-site', 'cross-site',
    'same-site', 'cross-site', 'same-site', 'same-site', 'cross-site', 'cross-site',
  ]);
});

test("location.reload() and webContents.reload() are the navigation again, its cache validated, as Chromium's", () => {
  const out = probe(`
    const { BrowserWindow, WebContents } = require(${WINDOWS});
    const calls = [];
    const _navigate = (url, reload, options, how) => { calls.push({ url, reload, options, how }); return Promise.resolve(); };
    // (Which of the window's pages asks: the window's own, for a message that names no iframe.)
    const asks = { _askedBy: WebContents.prototype._askedBy };
    // The page's location.reload(): its address the initiator and the referrer.
    BrowserWindow.prototype._pageNavigation.call({ id: 1, webContents: { ...asks, _url: 'https://a.test/x' }, _navigate }, { url: 'https://a.test/x', reload: true });
    // The page going elsewhere: its address the initiator.
    BrowserWindow.prototype._pageNavigation.call({ id: 1, webContents: { ...asks, _url: 'https://a.test/x', mainFrame: {}, emit: () => {} }, _navigate }, { url: 'https://a.test/y' });
    // The app's reload of a page it loaded itself, and reloadIgnoringCache: the navigation's own initiator (none).
    const wc = { _url: 'https://a.test/x', _entry: { initiator: undefined, referrer: '' }, _win: { _navigate }, _reload: WebContents.prototype._reload };
    WebContents.prototype.reload.call(wc);
    WebContents.prototype.reloadIgnoringCache.call(wc);
    return calls.map((c) => ({ url: c.url, reload: c.reload, options: c.options, initiator: c.how.initiator || null, cache: c.how.cache || null }));`);
  assert.equal(out.error, undefined, out.error);
  assert.deepEqual(out, [
    { url: 'https://a.test/x', reload: true, options: { httpReferrer: 'https://a.test/x' }, initiator: 'https://a.test/x', cache: 'validate' },
    { url: 'https://a.test/y', reload: false, options: { httpReferrer: 'https://a.test/x' }, initiator: 'https://a.test/x', cache: null },
    { url: 'https://a.test/x', reload: true, options: {}, initiator: null, cache: 'validate' },
    { url: 'https://a.test/x', reload: true, options: {}, initiator: null, cache: 'bypass' },
  ]);
});

test('send() speaks HTTP/2 when the server picks it by ALPN, HTTP/1.1 kept alive otherwise, adds no header of its own, and decodes gzip, deflate, br and zstd, whole or streamed', () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'unbound-request-tls-'));
  try {
    const key = path.join(dir, 'key.pem');
    const cert = path.join(dir, 'cert.pem');
    execFileSync('openssl', ['req', '-x509', '-newkey', 'ec', '-pkeyopt', 'ec_paramgen_curve:prime256v1', '-nodes', '-keyout', key, '-out', cert, '-days', '2', '-subj', '/CN=127.0.0.1', '-addext', 'subjectAltName=IP:127.0.0.1'], { stdio: 'ignore' });
    const out = probe(
      `
      const network = require(${NETWORK});
      const fs = require('node:fs');
      const tls = require('node:tls');
      const http2 = require('node:http2');
      const zlib = require('node:zlib');
      const key = fs.readFileSync(process.env.TLS_KEY);
      const cert = fs.readFileSync(process.env.TLS_CERT);
      const ENCODE = {
        gzip: ['gzip', (b) => zlib.gzipSync(b)],
        deflate: ['deflate', (b) => zlib.deflateSync(b)],
        raw: ['deflate', (b) => zlib.deflateRawSync(b)],
        br: ['br', (b) => zlib.brotliCompressSync(b)],
        zstd: ['zstd', (b) => zlib.zstdCompressSync(b)],
        both: ['gzip, br', (b) => zlib.brotliCompressSync(zlib.gzipSync(b))],
        unknown: ['compress', (b) => b],
        broken: ['gzip', () => Buffer.from('not gzip at all')],
      };
      const seen = [];
      const handler = (req, res) => {
        seen.push({ version: req.httpVersion, raw: req.rawHeaders });
        const enc = new URL(req.url, 'https://x').searchParams.get('enc');
        const body = Buffer.from('hello ' + (enc || 'plain'));
        if (enc) { res.writeHead(200, { 'content-encoding': ENCODE[enc][0] }); res.end(ENCODE[enc][1](body)); return; }
        res.writeHead(200, { 'content-type': 'text/plain' });
        res.end(body);
      };
      const listen = (server) => new Promise((resolve) => server.listen(0, '127.0.0.1', () => { server.unref(); resolve(server.address().port); }));
      // A server that speaks both, picking h2; one that speaks only HTTP/1.1 (and says what the client offered).
      const both = http2.createSecureServer({ key, cert, allowHTTP1: true }, handler);
      let bothConnections = 0;
      both.on('secureConnection', () => bothConnections++);
      let session = null;
      both.on('session', (s) => (session = s));
      const h2Port = await listen(both);
      const offered = [];
      const plain = http.createServer(handler);
      const h1 = tls.createServer({ key, cert, ALPNCallback: ({ protocols }) => { offered.push(protocols.join(',')); return 'http/1.1'; } }, (s) => plain.emit('connection', s));
      let h1Connections = 0;
      h1.on('secureConnection', () => h1Connections++);
      const h1Port = await listen(h1);
      const h2Base = 'https://127.0.0.1:' + h2Port;
      const h1Base = 'https://127.0.0.1:' + h1Port;
      // Three at once to the h2 server, then two more: one connection.
      const burst = await Promise.all([1, 2, 3].map((i) => network.send(h2Base + '/b' + i, { headers: { 'X-One': '1' } })));
      const later = [await network.send(h2Base + '/l1'), await network.send(h2Base + '/l2', { cache: 'validate' })];
      // What the server may send before it is read, and each request's place among the others.
      const room = [session.remoteSettings.initialWindowSize, session.state.remoteWindowSize > 14 * 1024 * 1024];
      const from = seen.length;
      for (const dest of ['document', 'style', 'font', 'script', 'image', 'report']) await network.send(h2Base + '/p', { headers: { 'Sec-Fetch-Dest': dest } });
      await network.send(h2Base + '/p', { headers: { 'Sec-Fetch-Dest': 'image', Priority: 'u=5' } });
      const priorities = seen.splice(from).map((s) => header(s.raw, 'priority').join());
      const decoded = {};
      for (const enc of Object.keys(ENCODE).filter((e) => e !== 'broken')) {
        const a = await network.send(h2Base + '/e?enc=' + enc);
        decoded[enc] = [a.bytes.toString(), a.headers['content-encoding'] || ''];
      }
      let broken = null;
      try { await network.send(h2Base + '/e?enc=broken'); } catch (e) { broken = network.netError(e); }
      const h1a = await network.send(h1Base + '/one', { headers: { 'X-One': '1' } });
      const h1b = await network.send(h1Base + '/two', { method: 'POST', body: 'abc' });
      const h1Gzip = await network.send(h1Base + '/e?enc=zstd');
      // Another name than the certificate's: the certificate's error, named as Chromium names it.
      let wrongName = null;
      try { await network.send('https://localhost:' + h2Port + '/x'); } catch (e) { wrongName = network.netError(e); }
      // Streamed (the main process's own requests): the same decodings as the body comes, over h2 and HTTP/1.1.
      const readAll = async (a) => { const parts = []; for await (const c of a.stream) parts.push(c); return Buffer.concat(parts).toString(); };
      const streamed = {};
      for (const enc of ['gzip', 'raw', 'deflate', 'br', 'zstd', 'both']) streamed[enc] = await readAll(await network.send(h2Base + '/e?enc=' + enc, { stream: true }));
      streamed.h1 = await readAll(await network.send(h1Base + '/e?enc=raw', { stream: true }));
      let brokenStream = null;
      try { await readAll(await network.send(h2Base + '/e?enc=broken', { stream: true })); } catch (e) { brokenStream = network.netError(e); }
      const names = (raw) => raw.filter((_, i) => i % 2 === 0).map((n) => n.toLowerCase());
      return {
        streamed,
        brokenStream,
        burst: burst.map((a) => [a.status, a.bytes.toString()]),
        later: later.map((a) => a.status),
        versions: seen.filter((s) => s.version === '2.0').length,
        bothConnections,
        h2Names: names(seen[0].raw).sort(),
        h2Cache: header(seen[4].raw, 'cache-control'),
        room,
        priorities,
        decoded,
        broken,
        h1: [h1a.status, h1a.bytes.toString(), h1a.statusText, h1b.bytes.toString(), h1Gzip.bytes.toString()],
        h1Raw: seen.find((s) => s.version === '1.1' && header(s.raw, 'x-one').length).raw.map((v, i) => (i % 2 === 0 ? v : /^127/.test(v) ? 'HOST' : v)),
        h1Post: header(seen.find((s) => s.version === '1.1' && !header(s.raw, 'x-one').length).raw, 'content-length'),
        offered,
        h1Connections,
        wrongName,
      };`,
      { NODE_EXTRA_CA_CERTS: cert, TLS_KEY: key, TLS_CERT: cert },
    );
    assert.equal(out.error, undefined, out.error);
    assert.deepEqual(out.burst, [[200, 'hello plain'], [200, 'hello plain'], [200, 'hello plain']]);
    assert.deepEqual(out.later, [200, 200]);
    assert.ok(out.versions >= 5, `the server picked h2, and the requests went over it (${out.versions})`);
    assert.equal(out.bothConnections, 1, 'one HTTP/2 connection for the origin, its requests multiplexed on it');
    assert.deepEqual(out.h2Names, [':authority', ':method', ':path', ':scheme', 'x-one'], 'nothing added to what the request was given');
    assert.deepEqual(out.h2Cache, ['max-age=0']);
    assert.deepEqual(out.room, [6 * 1024 * 1024, true], 'a stream’s window and the connection’s, as Chromium opens them');
    assert.deepEqual(out.priorities, ['u=0, i', 'u=0', 'u=0', 'u=1', 'i', '', 'u=5']);
    assert.deepEqual(out.decoded, {
      gzip: ['hello gzip', ''],
      deflate: ['hello deflate', ''],
      raw: ['hello raw', ''],
      br: ['hello br', ''],
      zstd: ['hello zstd', ''],
      both: ['hello both', ''],
      unknown: ['hello unknown', 'compress'],
    });
    assert.deepEqual(out.broken, { errno: -330, code: 'ERR_CONTENT_DECODING_FAILED' });
    assert.deepEqual(out.streamed, { gzip: 'hello gzip', raw: 'hello raw', deflate: 'hello deflate', br: 'hello br', zstd: 'hello zstd', both: 'hello both', h1: 'hello raw' });
    assert.deepEqual(out.brokenStream, { errno: -330, code: 'ERR_CONTENT_DECODING_FAILED' });
    assert.deepEqual(out.h1, [200, 'hello plain', 'OK', 'hello plain', 'hello zstd']);
    assert.deepEqual(out.h1Raw, ['Host', 'HOST', 'Connection', 'keep-alive', 'X-One', '1'], 'HTTP/1.1: Host and Connection first, then the request’s own, nothing else');
    assert.deepEqual(out.h1Post, ['3']);
    assert.ok(out.offered.length >= 1 && out.offered.every((o) => o === 'h2,http/1.1'), `ALPN offers h2 then http/1.1 (${out.offered})`);
    assert.equal(out.h1Connections, 1, 'an HTTP/1.1 connection kept alive for the next request');
    assert.deepEqual(out.wrongName, { errno: -200, code: 'ERR_CERT_COMMON_NAME_INVALID' });
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});
