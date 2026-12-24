'use strict';
// Opaque Response Blocking: another origin's HTML, JSON and XML, named by a page as a script, a picture or a film, do not
// reach its process (lib/electron/orb.cjs). What is refused is what Chromium 152 refuses (fixtures/orb-cases.cjs, each
// answer served to it on this machine); a file asked with CORS is given only when its answer allows the page.
const test = require('node:test');
const assert = require('node:assert/strict');
const { Readable } = require('node:stream');
const { probe } = require('./helpers.cjs');
const orb = require('../lib/electron/orb.cjs');
const CASES = require('./fixtures/orb-cases.cjs');

const named = (headers, type) => (name) => ({ ...headers, 'content-type': type ?? '' })[name] || '';

test('another origin\'s answers are kept from a page when Chromium 152 keeps them', () => {
  for (const [what, status, type, headers, body, kept] of CASES) assert.equal(orb.refused(status, named(headers, type), Buffer.from(body)), kept, what);
  // (A film's player is given a file's middle, which has no beginning to look at.)
  assert.equal(orb.refused(206, named({ 'content-range': 'bytes 5-20/900' }, 'application/octet-stream'), Buffer.from('{"a":1}'), true), false);
});

test('an answer that comes as it is read is looked at and given whole', async () => {
  const kept = async (pieces, type) => {
    const stream = Readable.from(pieces.map((p) => Buffer.from(p)), { objectMode: false });
    const refused = await orb.keepsFrom({ status: 200, stream }, named({}, type));
    let whole = '';
    for await (const b of stream) whole += b;
    return [refused, whole];
  };
  assert.deepEqual(await kept(['{"a"', ':1}'], 'text/css'), [false, '{"a":1}']);
  assert.deepEqual(await kept(['var a', ' = 1;'], 'text/javascript'), [false, 'var a = 1;']);
  assert.deepEqual(await kept(['{"a":1', '}'], 'text/javascript'), [true, '{"a":1}']);
  assert.deepEqual(await kept([], 'text/javascript'), [false, '']);
  const large = 'x'.repeat(300000);
  assert.deepEqual(await kept([large, large], 'image/png'), [false, large + large]);
});

test('a page\'s files of another origin: private ones refused, those asked with CORS only when it allows them', () => {
  const out = probe(`
    const fs = require('node:fs'), http = require('node:http');
    const { BrowserWindow, session } = require('electron');
    const { protocol, ...lib } = require(${JSON.stringify(require.resolve('../lib/electron/protocol.cjs'))});
    const asked = [];
    const server = http.createServer((req, res) => {
      asked.push([req.url, req.headers['sec-fetch-mode'], req.headers['sec-fetch-dest'], req.headers.origin ? 'origin' : '', req.headers.cookie ? 'cookie' : ''].join(' '));
      const page = req.headers.origin || '';
      const [type, body] = req.url.startsWith('/mail') ? ['application/json', '{"mail":"hers"}'] : ['text/javascript', 'var asked = ' + JSON.stringify(req.headers['sec-fetch-mode'])];
      const cors = req.url.endsWith('any') ? { 'access-control-allow-origin': '*' } : req.url.endsWith('page') ? { 'access-control-allow-origin': page, 'access-control-allow-credentials': 'true' } : {};
      if (req.url === '/moved') return void res.writeHead(302, { location: b + '/mail' }).end();
      res.writeHead(200, { 'content-type': type, ...cors }).end(body);
    });
    await new Promise((ok) => server.listen(0, '127.0.0.1', ok));
    server.unref();
    const a = 'http://127.0.0.1:' + server.address().port, b = 'http://localhost:' + server.address().port;
    session.defaultSession.cookies.setFromHeader(b + '/', 'who=her; SameSite=None; Secure; Path=/');
    const wc = new BrowserWindow({ show: false }).webContents;
    wc._url = a + '/';
    const get = async (url, resourceType, cors) => {
      const file = await lib.resolveToFile(url, { webContents: wc, resourceType, initiator: a + '/', ...(cors ? { module: cors } : {}) });
      return file && fs.readFileSync(file, 'utf8');
    };
    const page = async (url, destination) => { const r = await lib.respond(url, { mode: 'no-cors', destination, credentials: 'include', context: { webContents: wc, resourceType: destination, initiator: a + '/', fromPage: true } }); return r.failed ? r.failed.code : r.status; };
    const out = { script: await get(b + '/mail', 'script'), image: await get(b + '/mail', 'image'), sheet: await get(b + '/mail', 'stylesheet'), named: await get(b + '/mail.html', 'subFrame'), moved: await get(a + '/moved', 'script'), own: await get(a + '/mail', 'script'),
      js: await get(b + '/a.js', 'script'), pageImage: await page(b + '/mail', 'image'), pageFilm: await page(b + '/mail', 'video'), pageFetch: await page(b + '/mail', 'empty') };
    asked.length = 0;
    out.module = await get(b + '/a.js', 'script', 'same-origin');
    out.any = await get(b + '/a.js?any', 'script', 'same-origin');
    out.anyWithCookies = await get(b + '/a.js?any', 'script', 'include');
    out.withCookies = await get(b + '/a.js?page', 'script', 'include');
    // (Asked without CORS after, the same address is another file: neither is written over the other's.)
    const file = await lib.resolveToFile(b + '/a.js?any', { webContents: wc, resourceType: 'script', initiator: a + '/', module: 'same-origin' });
    out.apart = [await get(b + '/a.js?any', 'script'), fs.readFileSync(file, 'utf8')];
    out.asked = asked;
    return out;`);
  assert.equal(out.error, undefined, out.error);
  assert.deepEqual(out, {
    script: null, image: null, sheet: null, named: null, moved: null, own: '{"mail":"hers"}', js: 'var asked = "no-cors"',
    pageImage: 'ERR_BLOCKED_BY_ORB', pageFilm: 'ERR_BLOCKED_BY_ORB', pageFetch: 0,
    module: null, any: 'var asked = "cors"', anyWithCookies: null, withCookies: 'var asked = "cors"',
    apart: ['var asked = "no-cors"', 'var asked = "cors"'],
    asked: ['/a.js cors script origin ', '/a.js?any cors script origin ', '/a.js?any cors script origin cookie', '/a.js?page cors script origin cookie', '/a.js?any cors script origin ', '/a.js?any no-cors script  cookie'],
  });
});
