'use strict';
// session.setHttpCache (lib/electron/http-cache.cjs): what is kept of a server's answers, for how long, for whom, and
// what the server is asked.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { HttpCache, PreflightCache, lifetime } = require('../lib/electron/http-cache.cjs');
const { probe } = require('./helpers.cjs');

const SITE = 'https://example.com';
const NOW = Date.UTC(2026, 11, 22, 12);
const date = (ms) => new Date(ms).toUTCString();
const DAY = 24 * 3600 * 1000;

/** `body(cache, server)` with a cache in a folder of its own; `server(url, answer)` says what is answered, and
 *  `server.asked` is what came to it. */
async function withCache(body, options = {}) {
  const folder = fs.mkdtempSync(path.join(os.tmpdir(), 'unbound-http-cache-'));
  const answers = new Map();
  const server = (url, status, headers, text = '') => answers.set(url, { status, statusText: 'S', headers, setCookies: [], bytes: Buffer.from(text) });
  server.asked = [];
  server.send = async (url, init) => {
    server.asked.push({ url, ...init });
    const a = answers.get(url.replace(/#.*/, ''));
    return { ...a, headers: { ...a.headers }, bytes: Buffer.from(a.bytes) };
  };
  const cache = new HttpCache(() => folder);
  cache.set(options);
  const get = async (url, init = {}, site = SITE) => {
    const r = await cache.send(site, url, { method: 'GET', headers: {}, ...init }, server.send);
    await cache.settled();
    return r;
  };
  try {
    await body({ cache, server, get, folder: path.join(folder, 'answers') });
  } finally {
    await cache.settled();
    fs.rmSync(folder, { recursive: true, force: true });
  }
}

test('how long an answer is good for: RFC 9111 and Chromium', () => {
  const of = (headers, status = 200, asked = NOW, came = NOW) => lifetime(status, { Date: date(NOW), ...headers }, asked, came);
  assert.deepEqual(of({ 'Cache-Control': 'public, max-age=60' }), { fresh: 60000, stale: 0, age: 0 });
  assert.deepEqual(of({ 'cache-control': 'max-age="60", stale-while-revalidate=30', age: '20' }), { fresh: 60000, stale: 30000, age: 20000 });
  assert.equal(of({ 'cache-control': 'max-age=60, no-store' }), null);
  assert.equal(of({ 'cache-control': 'max-age=60', vary: 'Accept, *' }), null);
  assert.equal(of({ 'cache-control': 'max-age=60', 'content-range': 'bytes 0-1/2' }), null);
  assert.equal(of({ 'cache-control': 'max-age=60' }, 404), null);
  assert.equal(of({ 'cache-control': 'no-cache' }), null, 'nothing to ask with');
  assert.deepEqual(of({ 'cache-control': 'no-cache, max-age=60', etag: '"a"' }), { fresh: 0, stale: 0, age: 0 });
  assert.equal(of({ 'cache-control': 'max-age=60, s-maxage=1' }).fresh, 60000, 'a private cache');
  assert.equal(of({ expires: date(NOW + 5000) }).fresh, 5000);
  assert.equal(of({ expires: '0', etag: '"a"' }).fresh, 0);
  assert.equal(of({ 'last-modified': date(NOW - 10 * DAY) }).fresh, DAY, 'a tenth of its age');
  assert.equal(of({ 'last-modified': date(NOW - 10 * DAY), 'cache-control': 'must-revalidate' }).fresh, 0);
  assert.equal(of({}, 301).fresh, 365 * DAY);
  assert.equal(of({}, 302), null);
  assert.equal(of({ 'cache-control': 'max-age=60' }, 200, NOW, NOW + 3000).age, 3000, 'the time it took to come');
});

test('a fresh answer is used without the server, and says so', () =>
  withCache(async ({ get, server, folder }) => {
    server(`${SITE}/a.js`, 200, { 'Cache-Control': 'max-age=60', 'Content-Type': 'text/javascript' }, 'let a;');
    const first = await get(`${SITE}/a.js#x`);
    assert.equal(first.fromCache, undefined);
    const again = await get(`${SITE}/a.js#y`);
    assert.equal(server.asked.length, 1);
    assert.deepEqual([again.fromCache, again.status, again.headers['Content-Type'], again.bytes.toString()], [true, 200, 'text/javascript', 'let a;']);
    const [name] = fs.readdirSync(folder);
    if (process.platform !== 'win32') {
      assert.equal(fs.statSync(path.join(folder, name)).mode & 0o777, 0o600);
      assert.equal(fs.statSync(folder).mode & 0o777, 0o700);
    }
  }));

test('it is kept from one session to the next, and not for another site', () =>
  withCache(async ({ get, server, folder }) => {
    server('https://cdn.test/f.woff2', 200, { 'Cache-Control': 'max-age=60' }, 'font');
    await get('https://cdn.test/f.woff2');
    const next = new HttpCache(() => null);
    next._default = () => path.dirname(folder);
    next.set({});
    assert.equal((await next.send(SITE, 'https://cdn.test/f.woff2', { method: 'GET', headers: {} }, server.send)).fromCache, true);
    await get('https://cdn.test/f.woff2', {}, 'https://other.test');
    assert.equal(server.asked.length, 2, 'the other site asks for its own');
  }));

test('one that is no longer fresh is asked of the server, whose 304 keeps it', () =>
  withCache(async ({ get, server, cache }) => {
    const url = `${SITE}/page`;
    server(url, 200, { ETag: '"1"', 'Last-Modified': date(NOW), 'Cache-Control': 'no-cache', 'X-Was': 'first' }, 'page');
    await get(url);
    server(url, 304, { ETag: '"1"', 'Cache-Control': 'max-age=60', 'X-Was': 'again', 'Content-Length': '0' });
    const kept = await get(url);
    assert.deepEqual([server.asked[1].headers['If-None-Match'], server.asked[1].headers['If-Modified-Since']], ['"1"', date(NOW)]);
    assert.deepEqual([kept.status, kept.bytes.toString(), kept.headers['X-Was'], kept.headers['Content-Length'], kept.fromCache], [200, 'page', 'again', undefined, true]);
    await get(url);
    assert.equal(server.asked.length, 2, 'the 304 made it fresh');
    server(url, 200, { 'Cache-Control': 'max-age=60' }, 'new page');
    assert.equal((await get(url, { cache: 'validate' })).bytes.toString(), 'new page', 'a reload asks');
    assert.equal(server.asked[2].cache, 'validate');
    assert.equal((await get(url)).bytes.toString(), 'new page');
    assert.equal(server.asked.length, 3);
    assert.equal(await cache.size(), (await fs.promises.stat(path.join(cache._folder, fs.readdirSync(cache._folder)[0]))).size);
  }));

test('stale-while-revalidate: used at once, asked meanwhile', () =>
  withCache(async ({ get, server, cache }) => {
    const url = `${SITE}/s.css`;
    server(url, 200, { 'Cache-Control': 'max-age=0, stale-while-revalidate=60' }, 'old');
    await get(url);
    server(url, 200, { 'Cache-Control': 'max-age=60' }, 'new');
    assert.equal((await get(url)).bytes.toString(), 'old');
    while (cache._asking.size) await new Promise((r) => setTimeout(r, 1));
    await cache.settled();
    assert.equal((await get(url)).bytes.toString(), 'new');
    assert.equal(server.asked.length, 2);
  }));

test('what a request depends on: Vary, its origin, a header of its own', () =>
  withCache(async ({ get, server, folder }) => {
    const url = `${SITE}/v`;
    server(url, 200, { 'Cache-Control': 'max-age=60', Vary: 'Accept-Language, Cookie' }, 'v');
    const asks = { headers: { 'Accept-Language': 'fr', Cookie: 'id=secret' } };
    await get(url, asks);
    assert.equal((await get(url, asks)).fromCache, true);
    assert.equal(fs.readFileSync(path.join(folder, fs.readdirSync(folder)[0])).includes('secret'), false, 'the cookie is not written');
    assert.equal((await get(url, { headers: { 'Accept-Language': 'fr', Cookie: 'id=other' } })).fromCache, undefined);
    server(`${SITE}/font`, 200, { 'Cache-Control': 'max-age=60' }, 'f');
    await get(`${SITE}/font`);
    assert.equal((await get(`${SITE}/font`, { headers: { Origin: SITE } })).fromCache, undefined, 'kept without who may read it');
    for (const headers of [{ Range: 'bytes=0-1' }, { Authorization: 'x' }, { 'If-None-Match': '"a"' }, { 'Cache-Control': 'no-store' }, { 'cache-control': 'no-cache' }, { Pragma: 'no-cache' }]) {
      const n = server.asked.length;
      await get(url, { headers: { ...asks.headers, ...headers } });
      assert.equal(server.asked.length, n + 1, JSON.stringify(headers));
    }
  }));

test("a fetch's own cache modes, a reload without the cache", () =>
  withCache(async ({ get, server }) => {
    const url = `${SITE}/m`;
    server(url, 200, { 'Cache-Control': 'max-age=0', ETag: '"1"' }, 'm');
    await assert.rejects(get(url, { cache: 'only-if-cached' }));
    await get(url, { cache: 'no-store' });
    assert.equal(server.asked.at(-1).cache, 'bypass');
    await assert.rejects(get(url, { cache: 'only-if-cached' }), 'no-store keeps nothing');
    await get(url, { cache: 'reload' });
    assert.equal((await get(url, { cache: 'only-if-cached' })).fromCache, true);
    assert.equal((await get(url, { cache: 'force-cache' })).fromCache, true);
    const n = server.asked.length;
    await get(url, { cache: 'no-cache' });
    assert.deepEqual([server.asked.length, server.asked.at(-1).cache, server.asked.at(-1).headers['If-None-Match']], [n + 1, 'validate', '"1"']);
    await get(url, { cache: 'bypass' });
    assert.deepEqual([server.asked.at(-1).cache, server.asked.at(-1).headers['If-None-Match']], ['bypass', undefined]);
  }));

test('a post makes what was kept of its address unknown; a streamed request is not kept', () =>
  withCache(async ({ get, server }) => {
    const url = `${SITE}/p`;
    server(url, 200, { 'Cache-Control': 'max-age=60' }, 'p');
    await get(url);
    await get(url, { method: 'POST', body: 'x' });
    await get(url);
    assert.equal(server.asked.length, 3);
    await get(url, { stream: true });
    assert.equal(server.asked.length, 4);
  }));

test('the least recently used go first; a file cut short is no answer', () =>
  withCache(
    async ({ get, server, folder, cache }) => {
      const big = 'x'.repeat(2000);
      for (const n of [1, 2, 3, 4, 5, 6]) {
        server(`${SITE}/${n}`, 200, { 'Cache-Control': 'max-age=60' }, big);
        await get(`${SITE}/${n}`);
        if (n > 1) assert.equal((await get(`${SITE}/1`)).fromCache, true, 'used at each turn');
      }
      assert.ok((await cache.size()) <= 17000 && fs.readdirSync(folder).length < 7);
      server(`${SITE}/huge`, 200, { 'Cache-Control': 'max-age=60' }, 'x'.repeat(4000));
      await get(`${SITE}/huge`);
      assert.equal((await get(`${SITE}/huge`)).fromCache, undefined, 'more than an eighth of it all');
      const file = path.join(folder, cache._name(SITE, `${SITE}/1`));
      fs.truncateSync(file, 1500);
      assert.equal((await get(`${SITE}/1`)).fromCache, undefined);
      const whole = fs.readFileSync(file);
      whole[whole.length - 1] ^= 1;
      fs.writeFileSync(file, whole);
      const again = await get(`${SITE}/1`);
      assert.deepEqual([again.fromCache, again.bytes.toString()], [undefined, big]);
      fs.writeFileSync(path.join(folder, 'other.txt'), 'x');
      await cache.clear();
      assert.deepEqual([fs.readdirSync(folder), await cache.size()], [['other.txt'], 0]);
    },
    { maxBytes: 17000 },
  ));

test('nothing is kept until it is set, once it is off, nor in a folder others may write', { skip: process.platform === 'win32' && 'POSIX modes' }, () =>
  withCache(async ({ get, server, folder, cache }) => {
    server(`${SITE}/n`, 200, { 'Cache-Control': 'max-age=60' }, 'n');
    fs.mkdirSync(folder);
    fs.chmodSync(folder, 0o777);
    await get(`${SITE}/n`);
    await get(`${SITE}/n`);
    assert.deepEqual([server.asked.length, fs.readdirSync(folder)], [2, []]);
    cache.set(null);
    await get(`${SITE}/n`);
    assert.equal(server.asked.length, 3);
    const memory = new HttpCache(() => null);
    memory.set({ folder: path.dirname(folder) });
    assert.equal(memory._on, null);
    assert.throws(() => cache.set({ folder: 'here' }), TypeError);
    assert.throws(() => cache.set({ maxBytes: -1 }), TypeError);
  }));

test("a preflight's answer is used again for as long as it says", () => {
  const kept = new PreflightCache();
  kept.set('a', 204, { 'Access-Control-Max-Age': '600' });
  kept.set('b', 204, { 'access-control-max-age': '0' });
  kept.set('c', 204, {});
  assert.equal(kept.get('a').status, 204);
  assert.ok(kept.get('a').until - Date.now() > 590000);
  assert.equal(kept.get('b'), null);
  assert.ok(kept.get('c').until - Date.now() <= 5000);
});

test('through a session: a sheet kept, its listeners told, one preflight for two requests', () => {
  const report = probe(`
    const http = require('node:http'), fs = require('node:fs'), os = require('node:os'), path = require('node:path');
    const { session } = require('electron');
    const internal = require(${JSON.stringify(path.join(__dirname, '..', 'lib', 'electron', 'protocol.cjs'))});
    const asked = [];
    const server = http.createServer((req, res) => {
      asked.push(req.method + ' ' + req.url);
      const cors = { 'access-control-allow-origin': 'https://page.test', 'access-control-allow-headers': 'x-a', 'access-control-max-age': '60' };
      res.writeHead(200, { 'cache-control': req.url === '/a.css' ? 'max-age=60' : 'no-store', 'set-cookie': 'n=' + asked.length, ...cors });
      res.end(req.method === 'OPTIONS' ? '' : 'body');
    });
    await new Promise((r) => server.listen(0, '127.0.0.1', r));
    const base = 'http://127.0.0.1:' + server.address().port;
    const folder = fs.mkdtempSync(path.join(os.tmpdir(), 'unbound-http-session-'));
    const ses = session.fromPartition('path:' + folder);
    ses.setHttpCache({});
    const seen = [];
    ses.webRequest.onCompleted((d) => seen.push(d.fromCache));
    const context = { session: ses, resourceType: 'stylesheet', initiator: 'https://page.test/' };
    await internal.respond(base + '/a.css', { context });
    await ses._http.settled();
    const again = await internal.respond(base + '/a.css', { context });
    const fetches = { ...context, resourceType: 'xhr', fromPage: true };
    for (const n of [1, 2]) await internal.respond(base + '/api', { headers: { 'X-A': String(n) }, context: fetches });
    const size = await ses.getCacheSize();
    await ses.clearCache();
    const out = { asked, seen, body: again.bytes.toString(), size, after: await ses.getCacheSize() };
    server.close();
    fs.rmSync(folder, { recursive: true, force: true });
    return out;
  `);
  assert.equal(report.error, undefined, report.error);
  assert.deepEqual(report.asked, ['GET /a.css', 'OPTIONS /api', 'GET /api', 'GET /api']);
  assert.deepEqual(report.seen, [false, true, false, false]);
  assert.equal(report.body, 'body');
  assert.ok(report.size > 0 && report.after === 0);
});

test('through a session: an iframe shares what is kept with a page of its site, not with one of another', () => {
  const report = probe(`
    const http = require('node:http'), fs = require('node:fs'), os = require('node:os'), path = require('node:path');
    const { session } = require('electron');
    const internal = require(${JSON.stringify(path.join(__dirname, '..', 'lib', 'electron', 'protocol.cjs'))});
    let asked = 0;
    const server = http.createServer((req, res) => {
      asked++;
      res.writeHead(200, { 'cache-control': 'max-age=60', 'content-type': 'text/html' });
      res.end('body');
    });
    await new Promise((r) => server.listen(0, '127.0.0.1', r));
    const base = 'http://127.0.0.1:' + server.address().port;
    const folder = fs.mkdtempSync(path.join(os.tmpdir(), 'unbound-http-frames-'));
    const ses = session.fromPartition('path:' + folder);
    ses.setHttpCache({});
    const times = async (of, name = '/a.png') => {
      const before = asked;
      await internal.respond(base + name, { context: { session: ses, resourceType: 'image', ...of } });
      await ses._http.settled();
      return asked - before;
    };
    const page = (address) => ({ coming: address, initiator: address });
    const frame = (top, own) => ({ coming: top, initiator: own, frame: {} });
    const document = { coming: 'https://a.test/', initiator: 'https://a.test/', frame: {}, resourceType: 'subFrame' };
    const out = [
      await times(page('https://a.test/')), await times(page('https://a.test/other')), await times(frame('https://a.test/', 'https://www.a.test/in')),
      await times(frame('https://a.test/', 'https://b.test/')), await times(frame('https://a.test/', 'https://b.test/again')), await times(page('https://a.test/')),
      await times(page('https://b.test/')), await times(frame('https://b.test/', 'https://a.test/')),
      await times(document, '/frame'), await times(document, '/frame'), await times({ ...document, resourceType: 'image' }, '/frame'),
    ];
    server.close();
    fs.rmSync(folder, { recursive: true, force: true });
    return out;
  `);
  assert.equal(report.error, undefined, report.error);
  // The page and its own site's iframe: once. The other site's iframe: its own, once; that site as a page, and the first
  // one in it: their own too. An iframe's document: kept for the iframe, not for the page around it.
  assert.deepEqual(report, [1, 0, 0, 1, 0, 0, 1, 1, 1, 0, 1]);
});

test('what a request may have changed is forgotten, even while it is being kept', () =>
  withCache(async ({ cache, server }) => {
    const ask = (method) => cache.send(SITE, `${SITE}/a`, { method, headers: {} }, server.send);
    server(`${SITE}/a`, 200, { 'cache-control': 'max-age=600' }, 'before');
    for (let i = 0; i < 20; i++) {
      server.asked.length = 0;
      await ask('GET');
      await ask(['PUT', 'POST', 'DELETE', 'PATCH'][i % 4]);
      await ask('GET');
      assert.equal(server.asked.filter((a) => a.method === 'GET').length, 2, `time ${i}`);
      await ask('PUT');
    }
  }));
