'use strict';
// When a request over HTTP/2 that ended before its answer is sent again (lib/electron/network.cjs, lostRequest). A server
// closes the connections it keeps whenever it likes: a module asked for on one that was going away was lost, and its
// page's whole script with it. `asked` is how many times Chromium 152 (chrome-headless-shell) asked for the same address
// of the same server, cut in the same way: a stream refused, three times in all; a connection that went away, twice when
// its server had been heard on it before, else once; a stream reset for another reason, once.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const http2 = require('node:http2');
const { execFileSync } = require('node:child_process');

process.env.UNBOUND_ELECTRON_CRONET = '0'; // (Node's own HTTP/2 is what is tested.)
const network = require('../lib/electron/network.cjs');
const C = http2.constants;

const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'unbound-http2-again-'));
test.after(() => fs.rmSync(dir, { recursive: true, force: true }));
const [key, cert] = ['key.pem', 'cert.pem'].map((f) => path.join(dir, f));
execFileSync('openssl', ['req', '-x509', '-newkey', 'ec', '-pkeyopt', 'ec_paramgen_curve:prime256v1', '-nodes', '-keyout', key, '-out', cert, '-days', '2', '-subj', '/CN=127.0.0.1', '-addext', 'subjectAltName=IP:127.0.0.1'], { stdio: 'ignore' });
process.env.NODE_TLS_REJECT_UNAUTHORIZED = '0'; // (This process alone, whose only server is its own.)
process.emitWarning = () => {};

const WAYS = {
  refused: (s) => s.close(C.NGHTTP2_REFUSED_STREAM),
  cancelled: (s) => s.close(C.NGHTTP2_CANCEL),
  'internal error': (s) => s.close(C.NGHTTP2_INTERNAL_ERROR),
  'going away': (s) => {
    const { session } = s;
    session.goaway(C.NGHTTP2_NO_ERROR, Math.max(0, s.id - 2));
    setTimeout(() => session.destroy(), 20);
  },
  dropped: (s) => s.session.destroy(),
  closed: (s, raws) => raws.get(s.session.socket.remotePort).destroy(),
  reset: (s, raws) => raws.get(s.session.socket.remotePort).resetAndDestroy(),
};

/** A server that cuts the first `times` requests of `cut` in the way named; `asked`: how many times each address was. */
async function serve(t, way, times, cut) {
  const asked = {};
  const raws = new Map();
  const server = http2.createSecureServer({ key: fs.readFileSync(key), cert: fs.readFileSync(cert) });
  server.on('connection', (raw) => raws.set(raw.remotePort, raw.on('error', () => {})));
  server.on('session', (s) => s.on('error', () => {}));
  server.on('sessionError', () => {});
  server.on('stream', (s, headers) => {
    s.on('error', () => {});
    const at = headers[':path'];
    asked[at] = (asked[at] || 0) + 1;
    if (at === cut && asked[at] <= times) return WAYS[way](s, raws);
    if (at.startsWith('/slow') && asked[at] === 1) return; // (In flight when the connection goes: answered the second time.)
    s.respond({ ':status': 200, 'content-type': 'text/plain' });
    s.end(`${headers[':method']} ${at}`);
  });
  await new Promise((ok) => server.listen(0, '127.0.0.1', ok));
  server.unref();
  t.after(() => {
    server.close();
    for (const raw of raws.values()) raw.destroy();
  });
  return { base: `https://127.0.0.1:${server.address().port}`, asked };
}

const got = (p) => p.then((a) => String(a.bytes), () => 'failed');

for (const [way, times, later, first] of [
  // way, how many times it is cut, then [answered, asked] of a later request of a connection, and of its first one
  ['refused', 1, [true, 2], [true, 2]],
  ['refused', 2, [true, 3], [true, 3]],
  ['refused', 9, [false, 3], [false, 3]],
  ['going away', 1, [true, 2], [false, 1]],
  ['going away', 9, [false, 2], [false, 1]],
  ['dropped', 1, [true, 2], [false, 1]],
  ['dropped', 9, [false, 2], [false, 1]],
  ['reset', 1, [true, 2], [false, 1]],
  ['reset', 9, [false, 2], [false, 1]],
  ['cancelled', 1, [false, 1], [false, 1]],
  ['internal error', 1, [false, 1], [false, 1]],
]) {
  test(`${way}, ${times} time(s): asked again as Chromium does`, async (t) => {
    for (const [kind, expected] of [['later', later], ['first', first]]) {
      const s = await serve(t, way, times, '/cut');
      if (kind === 'later') assert.equal(await got(network.send(s.base + '/before')), 'GET /before');
      const answer = await got(network.send(s.base + '/cut'));
      assert.deepEqual([answer === 'GET /cut', s.asked['/cut']], expected, `${kind}: ${answer}`);
    }
  });
}

test('every request in flight on a connection that goes away is answered, a post too, and the next ones share a new connection', async (t) => {
  const s = await serve(t, 'closed', 1, '/cut');
  await network.send(s.base + '/before');
  const slow = ['/slow1', '/slow2', '/slow3'].map((at) => got(network.send(s.base + at)));
  const post = got(network.send(s.base + '/slow4', { method: 'POST', body: Buffer.from('x') }));
  while (Object.keys(s.asked).filter((at) => at.startsWith('/slow')).length < 4) await new Promise((ok) => setTimeout(ok, 5));
  const cut = got(network.send(s.base + '/cut'));
  assert.deepEqual(await Promise.all([...slow, post, cut]), ['GET /slow1', 'GET /slow2', 'GET /slow3', 'POST /slow4', 'GET /cut']);
  assert.deepEqual(s.asked, { '/before': 1, '/slow1': 2, '/slow2': 2, '/slow3': 2, '/slow4': 2, '/cut': 2 });
});
