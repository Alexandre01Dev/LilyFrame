'use strict';
// An answer gathered whole by the main process (lib/electron/network.cjs) has a bound, compressed or not: a page that
// asks for one without end, or for one that a few hundred bytes unpack to, fails that request, and not the app.
const test = require('node:test');
const assert = require('node:assert/strict');
const http = require('node:http');
const zlib = require('node:zlib');
const { send, netError } = require('../lib/electron/network.cjs');

const MOST = 384 * 1024 * 1024;

test('an answer longer than a window may be given fails, compressed or not', async () => {
  const zeros = Buffer.alloc(1 << 20);
  // (Made a piece at a time: more zeros than the bound, compressed twice, some 800 bytes.)
  const once = await new Promise((resolve) => {
    const gzip = zlib.createGzip({ level: 9 });
    const out = [];
    gzip.on('data', (c) => out.push(c)).on('end', () => resolve(Buffer.concat(out)));
    let left = MOST / zeros.length + 1;
    const more = () => {
      while (left-- > 0) if (!gzip.write(zeros)) return void gzip.once('drain', more);
      gzip.end();
    };
    more();
  });
  const twice = zlib.gzipSync(once, { level: 9 });
  let sent = 0;
  const server = http.createServer((request, response) => {
    if (request.url === '/packed') {
      response.writeHead(200, { 'content-encoding': 'gzip, gzip' });
      return void response.end(twice);
    }
    if (request.url === '/plain') return void response.end(zlib.gzipSync('hello'));
    const more = () => {
      while (!response.destroyed) {
        sent += zeros.length;
        if (!response.write(zeros)) return void response.once('drain', more);
      }
    };
    more();
  });
  await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
  const at = (name) => `http://127.0.0.1:${server.address().port}/${name}`;
  try {
    assert.ok(twice.length < 4096, `${twice.length} bytes on the way`);
    await assert.rejects(send(at('packed'), {}), (e) => netError(e).code === 'ERR_CONTENT_DECODING_FAILED');
    await assert.rejects(send(at('endless'), {}), /more than/);
    assert.ok(sent < MOST * 1.5, `${sent} bytes sent`);
    assert.equal(zlib.gunzipSync((await send(at('plain'), {})).bytes).toString(), 'hello');
  } finally {
    server.closeAllConnections();
    server.close();
  }
});
