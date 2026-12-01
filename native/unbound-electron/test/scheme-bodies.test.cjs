'use strict';
// An app's own scheme answered with bytes rather than files, as Electron answers it: `protocol.handle` returning a
// Response (a string, a stream), the buffer, string and stream protocols, a request's method and body reaching the
// handler. Fluxer's desktop app serves its whole page so (its index.html built per request, its assets streamed), and
// unbound asked a scheme's handler for files only: Fluxer's window opened on nothing.
//
// What a window loads as a file (its page, scripts, styles, images) is written to the scheme's spool, a folder that
// mirrors the scheme's addresses; a page's fetch() of the scheme is the handler's answer itself. The live test (skipped
// when FrogLight, the engine or the JS bridge has not been built) runs test/fixtures/scheme-bodies: a page of `app-z://`
// whose script, a stream, POSTs to the handler and reports what it saw.
const test = require('node:test');
const assert = require('node:assert/strict');
const path = require('node:path');
const { spawn, execFileSync } = require('node:child_process');
const { froglightPath, enginePath, bridgePath } = require('../lib/froglight.cjs');

const ROOT = path.join(__dirname, '..');
const REGISTER = path.join(ROOT, 'lib', 'register.cjs');

/** `body` run in a main process of its own (no window is loaded, so no FrogLight starts). */
function probe(body) {
  const script = `require(${JSON.stringify(REGISTER)}).register({ kind: 'main' });
process.emitWarning = () => {};
(async () => { ${body} })().then((out) => { process.stdout.write(JSON.stringify(out)); process.exit(0); }, (e) => { process.stdout.write(JSON.stringify({ error: String(e && e.stack || e) })); process.exit(0); });`;
  return JSON.parse(execFileSync(process.execPath, ['--input-type=commonjs', '-e', script], { encoding: 'utf8', timeout: 20000 }));
}

test("protocol.handle's Response: its status, headers and bytes, a stream's too, a request's method and body", () => {
  const out = probe(`
    const { protocol } = require('electron');
    const internal = require(${JSON.stringify(path.join(ROOT, 'lib', 'electron', 'protocol.cjs'))});
    const seen = [];
    protocol.handle('app-h', async (request) => {
      const url = new URL(request.url);
      seen.push(request.method + ' ' + url.pathname + url.search + ' ' + (request.method === 'POST' ? await request.text() : ''));
      if (url.pathname === '/page') return new Response('<p>hi</p>', { status: 200, headers: { 'content-type': 'text/html', 'content-security-policy': "script-src 'nonce-x'" } });
      if (url.pathname === '/stream') {
        const bytes = new TextEncoder().encode('one two');
        return new Response(new ReadableStream({ start(c) { c.enqueue(bytes.slice(0, 3)); c.enqueue(bytes.slice(3)); c.close(); } }));
      }
      if (url.pathname === '/api') return Response.json({ got: true }, { status: 201, statusText: 'Created' });
      return new Response('missing', { status: 404 });
    });
    const page = await internal.respond('app-h://host/page?x=1');
    const stream = await internal.respond('app-h://host/stream');
    const api = await internal.respond('app-h://host/api', { method: 'POST', headers: { 'content-type': 'text/plain' }, body: 'ping' });
    const missing = await internal.respond('app-h://host/nope');
    const none = await internal.respond('app-unknown://host/');
    return {
      page: { status: page.status, headers: page.headers, text: page.bytes.toString() },
      stream: stream.bytes.toString(),
      api: { status: api.status, statusText: api.statusText, text: api.bytes.toString() },
      missing: missing.status,
      none,
      seen,
    };`);
  assert.equal(out.error, undefined, out.error);
  assert.deepEqual(out.page, { status: 200, headers: { 'content-type': 'text/html', 'content-security-policy': "script-src 'nonce-x'" }, text: '<p>hi</p>' });
  assert.equal(out.stream, 'one two');
  assert.deepEqual(out.api, { status: 201, statusText: 'Created', text: '{"got":true}' });
  assert.equal(out.missing, 404);
  assert.equal(out.none, null);
  assert.deepEqual(out.seen, ['GET /page?x=1 ', 'GET /stream ', 'POST /api ping', 'GET /nope ']);
});

test('the buffer, string and stream protocols answer as Electron calls them; an error is a 404', () => {
  const out = probe(`
    const { protocol } = require('electron');
    const { Readable } = require('node:stream');
    const internal = require(${JSON.stringify(path.join(ROOT, 'lib', 'electron', 'protocol.cjs'))});
    protocol.registerBufferProtocol('app-b', (request, callback) => callback({ mimeType: 'text/css', data: Buffer.from('a{}') }));
    protocol.registerStringProtocol('app-s', (request, callback) => callback(request.method + ' ' + Buffer.concat(request.uploadData.map((d) => d.bytes)).toString()));
    protocol.registerStreamProtocol('app-r', (request, callback) => callback({ statusCode: 202, headers: { 'X-One': ['a', 'b'] }, data: Readable.from([Buffer.from('st'), Buffer.from('ream')]) }));
    protocol.registerBufferProtocol('app-e', (request, callback) => callback({ error: -6 }));
    const b = await internal.respond('app-b://h/a.css');
    const s = await internal.respond('app-s://h/', { method: 'PUT', body: 'payload' });
    const r = await internal.respond('app-r://h/');
    const e = await internal.respond('app-e://h/');
    return { b: [b.status, b.headers['content-type'], b.bytes.toString()], s: s.bytes.toString(), r: [r.status, r.headers['x-one'], r.bytes.toString()], e: e.status };`);
  assert.equal(out.error, undefined, out.error);
  assert.deepEqual(out.b, [200, 'text/css', 'a{}']);
  assert.equal(out.s, 'PUT payload');
  assert.deepEqual(out.r, [202, 'a, b', 'stream']);
  assert.equal(out.e, 404);
});

test("a window's page answered with bytes: spooled where its scheme is mirrored, served from there, and fetched whole", () => {
  const out = probe(`
    const fs = require('node:fs');
    const path = require('node:path');
    const { protocol } = require('electron');
    const internal = require(${JSON.stringify(path.join(ROOT, 'lib', 'electron', 'protocol.cjs'))});
    const windows = require(${JSON.stringify(path.join(ROOT, 'lib', 'electron', 'windows.cjs'))});
    const file = path.join(require('node:os').tmpdir(), 'unbound-scheme-file-' + process.pid + '.html');
    fs.writeFileSync(file, '<p>file</p>');
    protocol.handle('app-z', async (request) => {
      const url = new URL(request.url);
      if (url.pathname === '/') return new Response('<p>page</p>', { headers: { 'content-type': 'text/html' } });
      if (url.pathname === '/assets/a%20b.js') return new Response('x = 1');
      if (url.pathname === '/file.html') return { unboundFilePath: file, status: 200, headers: new Headers(), body: null };
      if (url.pathname === '/api') return Response.json({ method: request.method, body: await request.text() });
      return new Response('missing', { status: 404 });
    });
    const page = await windows.resolvePage('app-z://site/?v=2#top');
    const asset = await internal.resolveToFile('app-z://site/assets/a%20b.js');
    const missing = await internal.resolveToFile('app-z://site/nope.js');
    const fromFile = await windows.resolvePage('app-z://site/file.html');
    const fetched = JSON.parse(await windows.protocolFetch({ url: 'app-z://site/api', method: 'POST', headers: {}, body: 'ping' }));
    const fetchedFile = JSON.parse(await windows.protocolFetch({ url: 'app-z://site/file.html', method: 'GET', headers: {} }));
    const notFound = JSON.parse(await windows.protocolFetch({ url: 'app-other://x/', method: 'GET', headers: {} }));
    fs.rmSync(file, { force: true });
    return {
      page: { site: page.site, page: page.page, schemeSite: page.schemeSite, text: fs.readFileSync(page.file, 'utf8') },
      asset: [path.relative(page.site, asset), fs.readFileSync(asset, 'utf8')],
      missing,
      fromFile: { file: fromFile.file === file, schemeSite: fromFile.schemeSite || null },
      fetched: { status: fetched.status, body: Buffer.from(fetched.body64, 'base64').toString() },
      fetchedFile: { status: fetchedFile.status, type: fetchedFile.headers['content-type'], body: Buffer.from(fetchedFile.body64, 'base64').toString() },
      notFound: notFound.status,
    };`);
  assert.equal(out.error, undefined, out.error);
  assert.match(out.page.site, /unbound-electron-schemes-[^/]+\/app-z\/site$/);
  assert.equal(out.page.page, 'index.html?v=2#top');
  assert.deepEqual(out.page.schemeSite, { root: out.page.site, base: 'app-z://site' });
  assert.equal(out.page.text, '<p>page</p>');
  assert.deepEqual(out.asset, [path.join('assets', 'a b.js'), 'x = 1']);
  assert.equal(out.missing, null, 'a handler’s 404 is no file');
  assert.deepEqual(out.fromFile, { file: true, schemeSite: null }, 'a file answer is served as the file it is');
  assert.deepEqual(out.fetched, { status: 200, body: '{"method":"POST","body":"ping"}' });
  assert.deepEqual(out.fetchedFile, { status: 200, type: 'text/html', body: '<p>file</p>' });
  assert.equal(out.notFound, 404);
});

test("a page's subresources whose addresses differ by their query alone are files of their own; its documents keep their path's place", () => {
  // (Before, the spool named a file by the address's path alone: `/image?id=1` and `/image?id=2` were one file, the one
  // written last, and the host drew the second picture for both, as a challenge's tiles or a font service's sheets.)
  const out = probe(`
    const fs = require('node:fs');
    const path = require('node:path');
    const { protocol } = require('electron');
    const internal = require(${JSON.stringify(path.join(ROOT, 'lib', 'electron', 'protocol.cjs'))});
    const windows = require(${JSON.stringify(path.join(ROOT, 'lib', 'electron', 'windows.cjs'))});
    protocol.handle('app-q', async (request) => {
      const url = new URL(request.url);
      return new Response(url.pathname + url.search, { headers: { 'content-type': 'text/plain' } });
    });
    const one = await internal.resolveToFile('app-q://site/image?id=1', { resourceType: 'other' });
    const two = await internal.resolveToFile('app-q://site/image?id=2', { resourceType: 'other' });
    const plain = await internal.resolveToFile('app-q://site/image', { resourceType: 'other' });
    const sheet = await internal.resolveToFile('app-q://site/css/a.css?family=B', { resourceType: 'stylesheet' });
    const page = await windows.resolvePage('app-q://site/?v=2', { resourceType: 'mainFrame' });
    const frame = await internal.resolveToFile('app-q://site/frame.html?x=1', { resourceType: 'subFrame' });
    const site = page.site;
    const at = (f) => [path.relative(site, f).split(path.sep).join('/'), fs.readFileSync(f, 'utf8')];
    return { one: at(one), two: at(two), plain: at(plain), sheet: at(sheet), page: [page.page, fs.readFileSync(page.file, 'utf8')], frame: at(frame) };`);
  assert.equal(out.error, undefined, out.error);
  assert.equal(out.one[1], '/image?id=1', 'the first picture keeps its bytes');
  assert.equal(out.two[1], '/image?id=2');
  assert.notEqual(out.one[0], out.two[0], 'two queries, two files');
  assert.match(out.one[0], /^image~[0-9a-f]{16}$/);
  assert.deepEqual(out.plain, ['image', '/image'], 'an address without a query at its path');
  assert.match(out.sheet[0], /^css\/a~[0-9a-f]{16}\.css$/, 'beside the path, its extension kept');
  assert.equal(out.sheet[1], '/css/a.css?family=B');
  assert.deepEqual(out.page, ['index.html?v=2', '/?v=2'], "a window's page at its path's place, its query apart");
  assert.deepEqual(out.frame, ['frame.html', '/frame.html?x=1'], "an iframe's document too");
});

const missing = [!froglightPath() && 'FrogLight', process.platform === 'darwin' && !enginePath() && 'the engine', !bridgePath() && 'the JS bridge'].filter(Boolean);
const skip = missing.length ? `${missing.join(', ')} not built` : false;

test("a page of the app's scheme answered with bytes: its scripts streamed or added, its modules, its location the scheme's, its POST the handler's, its origin", { skip, timeout: 90000 }, async () => {
  const child = spawn(process.execPath, [path.join(ROOT, 'bin', 'unbound-electron.js'), path.join(ROOT, 'test', 'fixtures', 'scheme-bodies')], {
    env: { ...process.env, UNBOUND_ELECTRON_QUIET: '1', UNBOUND_ELECTRON_FROGLIGHT_ARGS: JSON.stringify(['--hidden']) },
    stdio: ['ignore', 'pipe', 'pipe'],
  });
  let stdout = '';
  let stderr = '';
  child.stdout.on('data', (c) => (stdout += c));
  child.stderr.on('data', (c) => (stderr += c));
  const code = await new Promise((resolve) => child.on('exit', resolve));
  const line = stdout.split('\n').find((l) => l.startsWith('SCHEME '));
  assert.ok(line, `no report; stdout:\n${stdout}\nstderr:\n${stderr}`);
  const seen = JSON.parse(line.slice('SCHEME '.length));
  assert.equal(seen.timedOut, undefined, stderr);
  assert.equal(seen.error, undefined, stderr);
  assert.equal(seen.href, 'app-z://site/?v=2');
  assert.equal(seen.text, 'scheme page');
  assert.deepEqual(seen.echo, { status: 201, body: { method: 'POST', body: 'ping' } });
  assert.equal(seen.late, true, "a script a script adds is the handler's");
  assert.deepEqual(seen.sheets, ['load', 'error'], "a style sheet it adds loads when the handler has it, fails when not");
  assert.equal(seen.module, 42, "a module the page imports is the handler's");
  assert.equal(seen.origin, 'app-z://site', 'a standard scheme has an origin of its own');
  assert.deepEqual(seen.secure, [true, 'object'], "a secure scheme's page is a secure context");
  assert.equal(seen.moved, 'app-z://site/moved?x=1', "its path changes through the history API, as Fluxer's router changes it");
  assert.equal(seen.elsewhere, 'SecurityError', 'another host is another origin');
  assert.deepEqual(seen.asked, ['GET /?v=2', 'GET /js/main%20file.js', 'POST /api/echo', 'GET /js/late.js', 'GET /css/late.css', 'GET /css/missing.css', 'GET /js/mod.js']);
  assert.equal(code, 0, stderr);
});
