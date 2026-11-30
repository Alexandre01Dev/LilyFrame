'use strict';
// Electron's net.request: its response is an IncomingMessage, a Readable stream. electron-updater (Bitwarden's update
// check) calls response.setEncoding, and threw "response.setEncoding is not a function" while unbound's response was a
// bare EventEmitter.
const test = require('node:test');
const assert = require('node:assert/strict');
const http = require('node:http');
const { Readable, Writable } = require('node:stream');
const { pipeline } = require('node:stream/promises');
const { net } = require('../lib/electron/system.cjs');

/** A local server for `handler`, and its address. */
async function serve(handler) {
  const server = http.createServer(handler);
  await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
  return { server, url: `http://127.0.0.1:${server.address().port}` };
}

function response(request) {
  return new Promise((resolve, reject) => {
    request.on('response', resolve);
    request.on('error', reject);
    request.end();
  });
}

test('the response is a Readable: setEncoding, its status, Electron’s headers, its body read when it is read', async () => {
  const { server, url } = await serve((req, res) => {
    res.setHeader('Set-Cookie', ['a=1', 'b=2']);
    res.setHeader('X-Thing', 'yes');
    res.writeHead(201, 'Made');
    res.write('héllo ');
    setTimeout(() => res.end('wörld'), 20);
  });
  try {
    const request = net.request(`${url}/x`);
    const events = [];
    request.on('close', () => events.push('close'));
    const r = await response(request);
    assert.ok(r instanceof Readable);
    assert.equal(r.statusCode, 201);
    assert.equal(r.statusMessage, 'Made');
    assert.equal(r.headers['x-thing'], 'yes');
    assert.deepEqual(r.headers['set-cookie'], ['a=1', 'b=2'], 'set-cookie is always an array');
    assert.ok(r.rawHeaders.includes('x-thing') && r.rawHeaders.filter((h) => h === 'set-cookie').length === 2);
    r.setEncoding('utf8');
    // (Read late: nothing is lost before a listener comes.)
    await new Promise((resolve) => setTimeout(resolve, 50));
    let text = '';
    r.on('data', (chunk) => {
      assert.equal(typeof chunk, 'string');
      text += chunk;
    });
    await new Promise((resolve) => r.on('end', resolve));
    assert.equal(text, 'héllo wörld');
    await new Promise((resolve) => setImmediate(resolve));
    assert.deepEqual(events, ['close']);
    request.abort();
    assert.deepEqual(events, ['close'], 'a request closed already is not aborted');
  } finally {
    server.close();
  }
});

test('the response pipes, iterates, and a POST sends its body; an abort cuts a response under way', async () => {
  let held = null;
  const { server, url } = await serve((req, res) => {
    if (req.url === '/slow') {
      res.write('part');
      held = res;
      return;
    }
    const chunks = [];
    req.on('data', (c) => chunks.push(c));
    req.on('end', () => res.end(`${req.method} ${Buffer.concat(chunks)}`));
  });
  try {
    const post = net.request({ url: `${url}/echo`, method: 'POST' });
    post.write('one ');
    const r = await new Promise((resolve, reject) => {
      post.on('response', resolve);
      post.on('error', reject);
      post.end('two');
    });
    const parts = [];
    await pipeline(r, new Writable({ write(chunk, _e, cb) { parts.push(chunk); cb(); } }));
    assert.equal(Buffer.concat(parts).toString(), 'POST one two');
    let iterated = '';
    for await (const chunk of await response(net.request(`${url}/echo`))) iterated += chunk;
    assert.equal(iterated, 'GET ');
    const slow = net.request(`${url}/slow`);
    const events = [];
    for (const e of ['abort', 'close']) slow.on(e, () => events.push(e));
    const sr = await response(slow);
    sr.on('aborted', () => events.push('aborted'));
    sr.once('data', () => slow.abort());
    await new Promise((resolve) => sr.on('close', resolve));
    assert.deepEqual(events, ['aborted', 'abort', 'close']);
  } finally {
    if (held) held.destroy();
    server.close();
  }
});
