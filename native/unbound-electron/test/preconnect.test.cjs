'use strict';
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const https = require('node:https');
const http2 = require('node:http2');
const { execFileSync } = require('node:child_process');
const os = require('node:os');

process.env.NODE_TLS_REJECT_UNAUTHORIZED = '0';
const network = require('../lib/electron/network.cjs');

const folder = fs.mkdtempSync(path.join(os.tmpdir(), 'unbound-preconnect-'));
test.after(() => fs.rmSync(folder, { recursive: true, force: true }));
execFileSync('openssl', ['req', '-x509', '-newkey', 'rsa:2048', '-nodes', '-days', '2', '-subj', '/CN=localhost', '-keyout', path.join(folder, 'k.pem'), '-out', path.join(folder, 'c.pem')], { stdio: 'ignore' });
const pair = { key: fs.readFileSync(path.join(folder, 'k.pem')), cert: fs.readFileSync(path.join(folder, 'c.pem')) };

const settled = () => new Promise((r) => setTimeout(r, 150));

for (const [name, make] of [
  ['HTTP/1.1', (answer) => https.createServer(pair, answer)],
  ['HTTP/2', (answer) => http2.createSecureServer({ ...pair, allowHTTP1: true }, answer)],
]) {
  test(`${name}: the first request goes on the connection opened ahead`, async () => {
    let connections = 0;
    let requests = 0;
    const server = make((_req, res) => (requests++, res.end('hello')));
    server.on('secureConnection', () => connections++);
    await new Promise((r) => server.listen(0, '127.0.0.1', r));
    const url = `https://127.0.0.1:${server.address().port}/`;
    network.preconnect(url);
    network.preconnect(url);
    await settled();
    assert.equal(connections, 1);
    assert.equal(requests, 0);
    network.preconnect(url);
    const answer = await network.send(url, {});
    assert.equal(answer.bytes.toString(), 'hello');
    assert.equal(connections, 1);
    // One asked while the connection is being opened waits for it.
    server.closeAllConnections?.();
    server.close();
  });
}

test('a request made while the connection is being opened shares it', async () => {
  let connections = 0;
  const server = http2.createSecureServer(pair, (_req, res) => res.end('hello'));
  server.on('secureConnection', () => connections++);
  await new Promise((r) => server.listen(0, '127.0.0.1', r));
  const url = `https://127.0.0.1:${server.address().port}/`;
  network.preconnect(url);
  assert.equal((await network.send(url, {})).status, 200);
  assert.equal(connections, 1);
  server.close();
});

test('an address that cannot be reached, or is no https address, is nobody’s error', async () => {
  for (const url of ['https://127.0.0.1:9/', 'http://127.0.0.1/', 'file:///x', 'nonsense', 'https://127.0.0.1:22/']) network.preconnect(url);
  await settled();
  await assert.rejects(network.send('https://127.0.0.1:59999/', {}));
});
