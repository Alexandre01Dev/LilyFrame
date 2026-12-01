'use strict';
// Chromium's network for the main process (lib/electron/cronet.cjs, docs/cronet.md): how the process chooses it, the
// app's lilyframe_cronet package and its path checks, the service's protocol, and requests through it. No Chromium
// here: a protocol stand-in (fixtures/fake-cronet-service.cjs, Node's http) plays the service, and, when it was built
// (`cargo build --example stand-in-service` in native/lilyframe-cronet), the real service's protocol code over the
// crate's own stand-in of Chromium's library. With LILYFRAME_CRONET naming Chromium's real library (lfnet, built as
// native/lilyframe-cronet/lfnet/README.md says), the last test runs the crate's service over it.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const http = require('node:http');
const { spawn, execFile } = require('node:child_process');
const cronet = require('../lib/electron/cronet.cjs');
const network = require('../lib/electron/network.cjs');

const FAKE = path.join(__dirname, 'fixtures', 'fake-cronet-service.cjs');
const STAND_IN = path.join(__dirname, '..', '..', 'lilyframe-cronet', 'target', 'debug', 'examples', `stand-in-service${process.platform === 'win32' ? '.exe' : ''}`);
const NETWORK = path.join(__dirname, '..', 'lib', 'electron', 'network.cjs');
/** Chromium's real library, when the environment names one, and the crate's service (`cargo build` in native/lilyframe-cronet). */
const REAL_LIBRARY = process.env.LILYFRAME_CRONET || '';
const SERVICE = path.join(__dirname, '..', '..', 'lilyframe-cronet', 'target', 'debug', `lilyframe-cronet-service${process.platform === 'win32' ? '.exe' : ''}`);
/** A library path nothing loads: the stand-ins never open it. */
const LIBRARY = path.join(os.tmpdir(), 'no-such-libcronet.dylib');

/** Starts the protocol stand-in as Service.start starts a service, with `mode` (FAKE_CRONET_MODE) and a request log. */
function viaNode(mode = '', extra = {}) {
  return (file, args, options) => spawn(process.execPath, [FAKE, ...args], { ...options, env: { ...process.env, LILYFRAME_CRONET: '', FAKE_CRONET_MODE: mode, ...extra } });
}

/** A local server: /text, /echo, /redirect, /big, /slow; what it was sent is in `seen`. */
async function server() {
  const seen = [];
  const s = http.createServer((req, res) => {
    const chunks = [];
    req.on('data', (c) => chunks.push(c));
    req.on('end', () => {
      const body = Buffer.concat(chunks).toString('utf8');
      seen.push({ method: req.method, url: req.url, headers: req.headers, body });
      if (req.url === '/text') {
        res.setHeader('Set-Cookie', ['a=1', 'b=2']);
        res.setHeader('X-Multi', ['a', 'b']);
        res.setHeader('Content-Type', 'text/plain');
        res.end('hello');
      } else if (req.url === '/echo') {
        res.setHeader('Content-Type', 'application/json');
        res.end(JSON.stringify({ method: req.method, headers: req.headers, body }));
      } else if (req.url === '/redirect') {
        res.writeHead(302, { Location: '/text' });
        res.end();
      } else if (req.url === '/big') {
        const big = Buffer.alloc(300000);
        for (let i = 0; i < big.length; i++) big[i] = (i * 7) % 251;
        res.end(big);
      } else if (req.url === '/slow') {
        // Never answers.
      } else {
        res.writeHead(404, 'Nope');
        res.end('missing');
      }
    });
  });
  await new Promise((resolve) => s.listen(0, '127.0.0.1', resolve));
  return { url: `http://127.0.0.1:${s.address().port}`, seen, close: () => new Promise((resolve) => s.close(resolve)) };
}

/** A port nothing listens on. */
async function closedPort() {
  const s = http.createServer();
  await new Promise((resolve) => s.listen(0, '127.0.0.1', resolve));
  const { port } = s.address();
  await new Promise((resolve) => s.close(resolve));
  return port;
}

function tempDir() {
  return fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), 'unbound-cronet-')));
}

/** An app folder whose froglet.fletproj lists lilyframe_cronet; `manifest` is the package's, or null (not installed). */
function app(manifest, files = []) {
  const dir = tempDir();
  fs.writeFileSync(path.join(dir, 'froglet.fletproj'), 'name some_app\r\ndependency\tlilyframe_cronet ^0.159.0;\r\n');
  if (manifest != null) {
    const root = path.join(dir, '.frog', 'packages', 'lilyframe_cronet');
    fs.mkdirSync(root, { recursive: true });
    fs.writeFileSync(path.join(root, 'froglet.fletproj'), manifest);
    for (const f of files) {
      fs.mkdirSync(path.dirname(path.join(root, f)), { recursive: true });
      fs.writeFileSync(path.join(root, f), '');
    }
  }
  return dir;
}

function collect() {
  const lines = [];
  return { warn: (m) => lines.push(m), lines };
}

test('platform names as Frog packages do', () => {
  assert.equal(cronet.platform('darwin', 'arm64'), 'osx-arm64');
  assert.equal(cronet.platform('darwin', 'x64'), 'osx-x64');
  assert.equal(cronet.platform('win32', 'ia32'), 'win-x86');
  assert.equal(cronet.platform('linux', 'x64'), 'linux-x64');
});

test('a manifest’s directives: comments, a trailing semicolon and CRLF go', () => {
  assert.deepEqual(cronet.directives('name x # the name\r\n\r\n  native cronet osx-arm64 a b.dylib ;\n# only a comment\n'), [
    ['name', 'x'],
    ['native', 'cronet', 'osx-arm64', 'a', 'b.dylib'],
  ]);
});

test('the choice from the environment alone', () => {
  const none = () => null;
  const service = () => '/the/service';
  let c = collect();
  assert.deepEqual(cronet.wanted({ env: {}, service, warn: c.warn }), { kind: 'system' }, 'nothing asked: the built-in network');
  assert.deepEqual(c.lines, []);
  assert.deepEqual(cronet.wanted({ env: { LILYFRAME_NETWORK: 'system', LILYFRAME_CRONET: LIBRARY }, service }), { kind: 'system' }, 'system wins over a library');
  assert.deepEqual(cronet.wanted({ env: { LILYFRAME_NETWORK: 'chrome' }, service }), { kind: 'error', why: "LILYFRAME_NETWORK must be 'system' or 'cronet', not 'chrome'" });
  assert.deepEqual(cronet.wanted({ env: { LILYFRAME_NETWORK: 'cronet' }, service }), {
    kind: 'error',
    why: 'LILYFRAME_NETWORK=cronet, but no Chromium library: install the lilyframe_cronet package or set LILYFRAME_CRONET',
  });
  assert.deepEqual(cronet.wanted({ env: { LILYFRAME_CRONET: LIBRARY }, service }), { kind: 'cronet', library: LIBRARY, service: '/the/service' });
  assert.deepEqual(cronet.wanted({ env: { LILYFRAME_NETWORK: ' cronet ', LILYFRAME_CRONET: LIBRARY, UNBOUND_ELECTRON_CRONET: '/mine' }, service }), {
    kind: 'cronet',
    library: LIBRARY,
    service: '/mine',
  });
  // A library named without a service to run it: an error, with or without LILYFRAME_NETWORK=cronet, never Node's.
  const noService = { kind: 'error', why: `no lilyframe-cronet-service for Chromium's library ${LIBRARY}: set UNBOUND_ELECTRON_CRONET, or build native/lilyframe-cronet` };
  for (const env of [{ LILYFRAME_CRONET: LIBRARY }, { LILYFRAME_NETWORK: 'cronet', LILYFRAME_CRONET: LIBRARY }]) {
    c = collect();
    assert.deepEqual(cronet.wanted({ env, service: none, warn: c.warn }), noService, JSON.stringify(env));
    assert.deepEqual(c.lines, [], 'choose() says it, once');
  }
});

test('the app’s package: listed, installed, its files for this platform', () => {
  const service = () => '/checkout/service';
  let c = collect();
  const missing = app(null);
  assert.deepEqual(cronet.wanted({ env: {}, appPath: missing, rid: 'osx-arm64', service, warn: c.warn }), { kind: 'system' });
  assert.deepEqual(c.lines, ["the app lists lilyframe_cronet, which is not installed (frog install): Node's network serves instead"]);
  assert.equal(cronet.wanted({ env: { LILYFRAME_NETWORK: 'cronet' }, appPath: missing, rid: 'osx-arm64', service }).kind, 'error');

  const manifest = [
    'name lilyframe_cronet',
    'version 0.159.8154.34',
    '# one line per platform',
    'native cronet osx-arm64 native/osx-arm64/liblfnet.dylib;',
    'native lilyframe_cronet_service osx-arm64 native/osx-arm64/lilyframe-cronet-service',
    'native cronet win-x64 native/win-x64/lfnet.dll',
    '',
  ].join('\n');
  const dir = app(manifest, ['native/osx-arm64/liblfnet.dylib', 'native/osx-arm64/lilyframe-cronet-service', 'native/win-x64/lfnet.dll']);
  const root = path.join(dir, '.frog', 'packages', 'lilyframe_cronet');
  assert.deepEqual(cronet.wanted({ env: {}, appPath: dir, rid: 'osx-arm64', service }), {
    kind: 'cronet',
    library: path.join(root, 'native', 'osx-arm64', 'liblfnet.dylib'),
    service: path.join(root, 'native', 'osx-arm64', 'lilyframe-cronet-service'),
  });
  assert.deepEqual(cronet.wanted({ env: { LILYFRAME_CRONET: LIBRARY }, appPath: dir, rid: 'osx-arm64', service }), {
    kind: 'cronet',
    library: LIBRARY,
    service: path.join(root, 'native', 'osx-arm64', 'lilyframe-cronet-service'),
  }, 'LILYFRAME_CRONET replaces the package’s library');
  assert.deepEqual(cronet.wanted({ env: { LILYFRAME_NETWORK: 'system' }, appPath: dir, rid: 'osx-arm64', service }), { kind: 'system' });

  c = collect();
  assert.deepEqual(cronet.wanted({ env: {}, appPath: dir, rid: 'win-x64', service, warn: c.warn }), { kind: 'system' }, 'a package without a library and service for this platform names none');
  assert.deepEqual(c.lines, ["the lilyframe_cronet package has no library and service for win-x64: Node's network serves instead"]);
  assert.equal(cronet.wanted({ env: {}, appPath: dir, rid: 'linux-x64', service, warn: () => {} }).kind, 'system');
  assert.equal(cronet.wanted({ env: { LILYFRAME_NETWORK: 'cronet' }, appPath: dir, rid: 'linux-x64', service }).kind, 'error');

  const unlisted = tempDir();
  fs.writeFileSync(path.join(unlisted, 'froglet.fletproj'), 'name other\ndependency unbound_electron ^1.0.0\n');
  assert.equal(cronet.projectPackage(unlisted, 'osx-arm64'), null, 'an app that does not list it');
  assert.equal(cronet.projectPackage(tempDir(), 'osx-arm64'), null, 'an app without a froglet.fletproj');
  assert.equal(cronet.projectPackage(null, 'osx-arm64'), null);
});

test('a package never names a file outside itself', () => {
  const dir = app('name lilyframe_cronet\n');
  const root = path.join(dir, '.frog', 'packages', 'lilyframe_cronet');
  fs.writeFileSync(path.join(dir, 'outside.dylib'), '');
  fs.mkdirSync(path.join(root, 'native'), { recursive: true });
  fs.writeFileSync(path.join(root, 'native', 'inside.dylib'), '');
  const named = (p) => {
    fs.writeFileSync(path.join(root, 'froglet.fletproj'), `name lilyframe_cronet\nnative cronet osx-arm64 ${p}\n`);
    return cronet.packageNative(root, 'cronet', 'osx-arm64');
  };
  assert.equal(named('native/inside.dylib'), path.join(root, 'native', 'inside.dylib'));
  assert.equal(named('../../../outside.dylib'), null, '..');
  assert.equal(named('native/../../../../outside.dylib'), null, '.. after a folder');
  assert.equal(named(path.join(dir, 'outside.dylib')), null, 'absolute');
  assert.equal(named('C:/outside.dylib'), null, 'a drive');
  assert.equal(named('\\\\server\\share\\outside.dylib'), null, 'a share');
  assert.equal(named('native/absent.dylib'), null, 'a file that is not there');
  if (process.platform !== 'win32') {
    fs.symlinkSync(path.join(dir, 'outside.dylib'), path.join(root, 'native', 'link.dylib'));
    assert.equal(named('native/link.dylib'), null, 'a link out of the package');
  }
});

test('the service’s framing, read a byte at a time', () => {
  const got = [];
  const read = cronet.messageReader((m, payload) => got.push([m.op, payload.toString('utf8')]));
  const bytes = Buffer.from('{"op":"ready","version":"1","n":0}\n{"id":1,"op":"data","n":5}\nhe\nlo{"id":1,"op":"end","n":0}\n');
  for (const b of bytes) read(Buffer.from([b]));
  assert.deepEqual(got, [['ready', ''], ['data', 'he\nlo'], ['end', '']]);
  assert.throws(() => cronet.messageReader(() => {})(Buffer.from('hello\n')), /the network service wrote what is not a message: "hello"/);
  assert.throws(() => cronet.messageReader(() => {})(Buffer.from('{"op":"ready"}\n')), /the network service wrote a message without a length/);
  assert.throws(() => cronet.messageReader(() => {})(Buffer.from('{"op":"data","n":-1}\n')), /without a length/);
});

test('requests through the service: GET, POST, one hop, a large body, at once, HEAD', async () => {
  const s = await server();
  const log = path.join(tempDir(), 'requests.jsonl');
  const service = await cronet.Service.start(FAKE, LIBRARY, { spawnService: viaNode('', { FAKE_CRONET_LOG: log }) });
  try {
    assert.equal(service.version, '0.0.0.0-unbound-electron-test');

    const r = await cronet.send(service, `${s.url}/text`, { headers: { Accept: '*/*', 'X-List': ['1', '2'] } });
    assert.equal(r.status, 200);
    assert.equal(r.headers['x-multi'], 'a, b', 'a header sent twice, joined');
    assert.equal(r.headers['content-type'], 'text/plain');
    assert.equal(r.headers['content-length'], undefined, 'the body is decoded: its length goes');
    assert.equal(r.headers['set-cookie'], undefined);
    assert.deepEqual(r.setCookies, ['a=1', 'b=2'], 'Set-Cookie’s lines apart, for the session’s jar');
    assert.equal(r.bytes.toString('utf8'), 'hello');
    const sent = s.seen.at(-1);
    assert.equal(sent.headers['user-agent'], undefined, 'no user agent the caller did not give');
    assert.equal(sent.headers['x-list'], '1, 2');

    const post = await cronet.send(service, `${s.url}/echo`, { method: 'post', headers: { 'Content-Type': 'text/plain' }, body: 'héllo' });
    assert.deepEqual(JSON.parse(post.bytes.toString('utf8')).body, 'héllo');
    assert.equal(JSON.parse(post.bytes.toString('utf8')).method, 'POST');
    const typed = await cronet.send(service, `${s.url}/echo`, { method: 'PUT', body: new Uint8Array([104, 105]) });
    assert.equal(JSON.parse(typed.bytes.toString('utf8')).body, 'hi');
    const get = await cronet.send(service, `${s.url}/echo`, { body: 'dropped' });
    assert.equal(JSON.parse(get.bytes.toString('utf8')).body, '', 'a GET carries no body');
    await assert.rejects(cronet.send(service, `${s.url}/echo`, { method: 'POST', body: { an: 'object' } }), /cannot go to Chromium's network/);

    const hop = await cronet.send(service, `${s.url}/redirect`);
    assert.equal(hop.status, 302, 'one hop: the redirect is the caller’s to follow');
    assert.equal(hop.headers.location, '/text');

    const big = await cronet.send(service, `${s.url}/big`);
    assert.equal(big.bytes.length, 300000);
    for (let i = 0; i < big.bytes.length; i += 997) assert.equal(big.bytes[i], (i * 7) % 251);

    const many = await Promise.all(Array.from({ length: 12 }, () => cronet.send(service, `${s.url}/text`)));
    assert.ok(many.every((m) => m.status === 200 && m.bytes.toString() === 'hello'));

    const missing = await cronet.send(service, `${s.url}/none`);
    assert.equal(missing.status, 404);
    assert.equal(missing.statusText, 'Nope');

    const head = await cronet.send(service, `${s.url}/text`, { method: 'HEAD' });
    assert.equal(head.status, 200);
    assert.equal(head.bytes.length, 0);

    const logged = fs.readFileSync(log, 'utf8').trim().split('\n').map((l) => JSON.parse(l));
    assert.equal(logged[0].url, `${s.url}/text`);
    assert.equal(logged[0].method, 'GET');
    assert.equal(service.requests.size, 0);
  } finally {
    service.close();
    await s.close();
  }
});

test('failures carry Chromium’s error, and a timeout cancels', async () => {
  const port = await closedPort();
  const service = await cronet.Service.start(FAKE, LIBRARY, { spawnService: viaNode() });
  try {
    const e = await cronet.send(service, `http://127.0.0.1:${port}/`).then(() => null, (x) => x);
    assert.ok(e, 'a refused connection fails');
    assert.equal(e.message, 'net::ERR_CONNECTION_REFUSED');
    assert.deepEqual(network.netError(e), { errno: -102, code: 'ERR_CONNECTION_REFUSED' }, 'as Chromium named it, not mapped again');
  } finally {
    service.close();
  }

  const hanging = await cronet.Service.start(FAKE, LIBRARY, { spawnService: viaNode('hang') });
  try {
    const e = await hanging.request('http://127.0.0.1:1/slow', { timeoutMs: 200 }).then(() => null, (x) => x);
    assert.equal(e.code, 'ETIMEDOUT');
    assert.deepEqual(network.netError(e), network.failure('CONNECTION_TIMED_OUT'));
    assert.equal(hanging.requests.size, 0, 'settled, and what the service says of it later is dropped');

    // An AbortSignal (round 8's network.send passes the caller's) cancels the request in the service.
    const controller = new AbortController();
    setTimeout(() => controller.abort(), 100);
    const aborted = await cronet.send(hanging, 'http://127.0.0.1:1/slow', { timeoutMs: 5000, signal: controller.signal }).then(() => null, (x) => x);
    assert.equal(aborted.name, 'AbortError');
    assert.deepEqual(network.netError(aborted), network.failure('ABORTED'));
    assert.equal(hanging.requests.size, 0, 'settled, its listener gone');
    const sent = hanging.lastId;
    await assert.rejects(hanging.request('http://127.0.0.1:1/', { signal: AbortSignal.abort() }), { name: 'AbortError' });
    assert.equal(hanging.lastId, sent, 'an aborted signal sends nothing');
  } finally {
    hanging.close();
  }
  await assert.rejects(hanging.request('http://127.0.0.1:1/'), (e) => e.message === 'the network service was closed' && e.netError.code === 'ERR_FAILED');
});

test('a service that cannot start, or dies, says why', async () => {
  await assert.rejects(cronet.Service.start(FAKE, '', { spawnService: viaNode() }), { message: 'no Chromium library: give its path as the argument, or in LILYFRAME_CRONET' });
  await assert.rejects(cronet.Service.start(FAKE, LIBRARY, { spawnService: viaNode('exit-at-start') }), { message: 'the network service exited (code 3)' });
  await assert.rejects(cronet.Service.start(path.join(tempDir(), 'no-such-service'), LIBRARY), /no-such-service/);

  const dying = await cronet.Service.start(FAKE, LIBRARY, { spawnService: viaNode('exit-on-request') });
  const e = await dying.request('http://127.0.0.1:1/').then(() => null, (x) => x);
  assert.equal(e.message, 'the network service exited (code 4)');
  assert.deepEqual(e.netError, { errno: -2, code: 'ERR_FAILED' });
  await assert.rejects(dying.request('http://127.0.0.1:1/'), { message: 'the network service exited (code 4)' }, 'and every request after: no other stack');
});

test('choose: the service, or why not', async () => {
  const fake = { version: '1.2.3.4' };
  let c = collect();
  assert.deepEqual(await cronet.choose({ kind: 'system' }, { warn: c.warn, trace: false }), { kind: 'system' });
  assert.deepEqual(await cronet.choose({ kind: 'error', why: 'bad' }, { warn: c.warn, trace: false }), { kind: 'unavailable', why: 'bad' });
  assert.deepEqual(c.lines, ['bad']);
  const started = [];
  const ok = await cronet.choose({ kind: 'cronet', library: 'L', service: 'S' }, { start: async (s, l) => (started.push([s, l]), fake), trace: false });
  assert.deepEqual(ok, { kind: 'cronet', service: fake });
  assert.deepEqual(started, [['S', 'L']]);
  const boom = async () => {
    throw new Error('boom');
  };
  c = collect();
  assert.deepEqual(await cronet.choose({ kind: 'cronet', library: 'L', service: 'S' }, { start: boom, warn: c.warn, trace: false }), { kind: 'unavailable', why: 'boom' }, 'never Node’s instead');
  assert.deepEqual(c.lines, ["Chromium's network is required and cannot be used: boom"]);

  const traced = [];
  const write = process.stderr.write;
  process.stderr.write = (chunk) => (traced.push(String(chunk)), true);
  try {
    await cronet.choose({ kind: 'cronet', library: 'L', service: 'S' }, { start: async () => fake, trace: true });
    await cronet.choose({ kind: 'system' }, { trace: true });
    await cronet.choose({ kind: 'error', why: 'bad' }, { warn: () => {}, trace: true });
  } finally {
    process.stderr.write = write;
  }
  assert.deepEqual(traced, ['net: cronet 1.2.3.4 (L)\n', 'net: system\n', 'net: unavailable: bad\n']);
});

/**
 * network.cjs's send() in a process of its own (the choice is once per process), with `env` and send's `init` (JSON):
 * { result, stderr }. A streamed answer's body is read whole; `streamed` says it came as a stream.
 */
function sendInAProcess(url, env, init = { headers: { accept: '*/*' } }) {
  const script = `
    const n = require(${JSON.stringify(NETWORK)});
    n.send(${JSON.stringify(url)}, ${JSON.stringify(init)}).then(async (r) => {
      let body = r.bytes;
      if (r.stream !== undefined) {
        const chunks = [];
        if (r.stream) for await (const c of r.stream) chunks.push(c);
        body = Buffer.concat(chunks);
      }
      const out = { status: r.status, body: body.toString('utf8') };
      if (r.stream !== undefined) out.streamed = r.stream === null ? 'none' : 'yes';
      process.stdout.write(JSON.stringify(out));
    }, (e) => process.stdout.write(JSON.stringify({ error: e.message, net: n.netError(e) })));`;
  const clean = { ...process.env };
  for (const k of ['LILYFRAME_NETWORK', 'LILYFRAME_CRONET', 'UNBOUND_ELECTRON_CRONET', 'LILYFRAME_TRACE_NET']) delete clean[k];
  return new Promise((resolve, reject) => {
    execFile(process.execPath, ['-e', script], { cwd: tempDir(), env: { ...clean, LILYFRAME_TRACE_NET: '1', ...env }, timeout: 20000 }, (error, stdout, stderr) => {
      if (error) reject(new Error(`${error.message}\n${stderr}`));
      else resolve({ result: JSON.parse(stdout), stderr });
    });
  });
}

test('network.send: Chromium’s when chosen, Node’s otherwise, never Node’s when Chromium’s cannot be used', { skip: process.platform === 'win32' && 'the service stand-in is a shell script' }, async () => {
  const s = await server();
  const dir = tempDir();
  const wrapper = path.join(dir, 'service');
  fs.writeFileSync(wrapper, `#!/bin/sh\nexec ${JSON.stringify(process.execPath)} ${JSON.stringify(FAKE)} "$@"\n`, { mode: 0o755 });
  const log = path.join(dir, 'requests.jsonl');
  try {
    const through = await sendInAProcess(`${s.url}/text`, { LILYFRAME_CRONET: LIBRARY, UNBOUND_ELECTRON_CRONET: wrapper, FAKE_CRONET_LOG: log });
    assert.deepEqual(through.result, { status: 200, body: 'hello' });
    assert.match(through.stderr, /^net: cronet 0\.0\.0\.0-unbound-electron-test \(/m);
    assert.equal(JSON.parse(fs.readFileSync(log, 'utf8').trim()).url, `${s.url}/text`, 'it went through the service');

    fs.rmSync(log, { force: true });
    const system = await sendInAProcess(`${s.url}/text`, { LILYFRAME_NETWORK: 'system', LILYFRAME_CRONET: LIBRARY, UNBOUND_ELECTRON_CRONET: wrapper, FAKE_CRONET_LOG: log });
    assert.deepEqual(system.result, { status: 200, body: 'hello' });
    assert.match(system.stderr, /^net: system$/m);
    assert.equal(fs.existsSync(log), false, 'the service was not started');

    const required = await sendInAProcess(`${s.url}/text`, { LILYFRAME_NETWORK: 'cronet' });
    assert.equal(required.result.error, "Chromium's network is required and cannot be used (LILYFRAME_NETWORK=cronet, but no Chromium library: install the lilyframe_cronet package or set LILYFRAME_CRONET)");
    assert.deepEqual(required.result.net, { errno: -2, code: 'ERR_FAILED' });

    // A library named whose service cannot start: an error, with or without LILYFRAME_NETWORK=cronet.
    const seenBefore = s.seen.length;
    for (const network of [{}, { LILYFRAME_NETWORK: 'cronet' }]) {
      const refused = await sendInAProcess(`${s.url}/text`, { ...network, LILYFRAME_CRONET: LIBRARY, UNBOUND_ELECTRON_CRONET: path.join(dir, 'no-such-service') });
      assert.match(refused.result.error, /^Chromium's network is required and cannot be used \(.*no-such-service/, JSON.stringify(network));
      assert.deepEqual(refused.result.net, { errno: -2, code: 'ERR_FAILED' });
      assert.match(refused.stderr, /unbound-electron: Chromium's network is required and cannot be used: .*no-such-service/);
    }
    assert.equal(s.seen.length, seenBefore, 'nothing went out through Node');
  } finally {
    await s.close();
  }
});

test('network.send through Chromium’s: a reload’s headers, a streamed answer, round 8’s options', { skip: process.platform === 'win32' && 'the service stand-in is a shell script' }, async () => {
  const s = await server();
  const dir = tempDir();
  const wrapper = path.join(dir, 'service');
  fs.writeFileSync(wrapper, `#!/bin/sh\nexec ${JSON.stringify(process.execPath)} ${JSON.stringify(FAKE)} "$@"\n`, { mode: 0o755 });
  const log = path.join(dir, 'requests.jsonl');
  const env = { LILYFRAME_CRONET: LIBRARY, UNBOUND_ELECTRON_CRONET: wrapper, FAKE_CRONET_LOG: log };
  const sentHeaders = () => {
    const lines = fs.readFileSync(log, 'utf8').trim().split('\n');
    fs.rmSync(log, { force: true });
    return JSON.parse(lines[lines.length - 1]).headers;
  };
  try {
    // `cache` becomes the headers Chromium's HTTP cache reads (http_cache_transaction.cc), before the request's own.
    const validate = await sendInAProcess(`${s.url}/text`, env, { headers: { Accept: '*/*' }, cache: 'validate' });
    assert.deepEqual(validate.result, { status: 200, body: 'hello' });
    assert.deepEqual(sentHeaders(), [['Cache-Control', 'max-age=0'], ['Accept', '*/*']]);
    await sendInAProcess(`${s.url}/text`, env, { headers: { Accept: '*/*' }, cache: 'bypass' });
    assert.deepEqual(sentHeaders(), [['Pragma', 'no-cache'], ['Cache-Control', 'no-cache'], ['Accept', '*/*']]);
    await sendInAProcess(`${s.url}/text`, env, { headers: { 'cache-control': 'max-age=5', Gone: null }, cache: 'bypass' });
    assert.deepEqual(sentHeaders(), [['Pragma', 'no-cache'], ['cache-control', 'max-age=5']], 'the request’s own wins; a null header goes');
    await sendInAProcess(`${s.url}/text`, env, { headers: { Accept: '*/*' } });
    assert.deepEqual(sentHeaders(), [['Accept', '*/*']], 'no reload, no header');

    // `stream`: the main process's own requests read the body as a stream.
    const streamed = await sendInAProcess(`${s.url}/text`, env, { stream: true });
    assert.deepEqual(streamed.result, { status: 200, body: 'hello', streamed: 'yes' });
    const head = await sendInAProcess(`${s.url}/text`, env, { method: 'HEAD', stream: true });
    assert.deepEqual(head.result, { status: 200, body: '', streamed: 'none' });
    fs.rmSync(log, { force: true });
  } finally {
    await s.close();
  }
});

test('the real service’s protocol, over the crate’s stand-in of Chromium', { skip: !fs.existsSync(STAND_IN) && `${STAND_IN} is not built` }, async () => {
  const s = await server();
  const service = await cronet.Service.start(STAND_IN, LIBRARY);
  try {
    assert.equal(service.version, '0.0.0.0-lilyframe-testing');
    const r = await cronet.send(service, `${s.url}/text`, { headers: { Accept: '*/*' } });
    assert.equal(r.status, 200);
    assert.equal(r.bytes.toString('utf8'), 'hello');
    assert.deepEqual(r.setCookies, ['a=1', 'b=2']);
    assert.equal(s.seen.at(-1).headers['user-agent'], undefined);
    const post = await cronet.send(service, `${s.url}/echo`, { method: 'POST', body: 'body' });
    assert.equal(JSON.parse(post.bytes.toString('utf8')).body, 'body');
    const hop = await cronet.send(service, `${s.url}/redirect`);
    assert.equal(hop.status, 302);
    const big = await cronet.send(service, `${s.url}/big`);
    assert.equal(big.bytes.length, 300000);
    const port = await closedPort();
    const e = await cronet.send(service, `http://127.0.0.1:${port}/`).then(() => null, (x) => x);
    assert.equal(e.netError.code, 'ERR_CONNECTION_REFUSED');
    assert.equal(e.netError.errno, -102);
  } finally {
    service.close();
    await s.close();
  }
});

test('Chromium’s real network: the service over the library, and network.send through it', {
  skip: (!REAL_LIBRARY && 'LILYFRAME_CRONET names no Chromium library') || (!fs.existsSync(SERVICE) && `${SERVICE} is not built`),
}, async () => {
  const s = await server();
  try {
    const service = await cronet.Service.start(SERVICE, REAL_LIBRARY);
    try {
      assert.match(service.version, /^\d+\.\d+\.\d+\.\d+$/, 'Chromium’s version');
      const r = await cronet.send(service, `${s.url}/text`, { headers: { Accept: '*/*' } });
      assert.equal(r.status, 200);
      assert.equal(r.bytes.toString('utf8'), 'hello');
      assert.deepEqual(r.setCookies, ['a=1', 'b=2']);
      const sent = s.seen.at(-1).headers;
      assert.equal(sent['user-agent'], undefined, 'no user agent');
      assert.match(sent['accept-encoding'], /gzip/, 'Chromium writes its own Accept-Encoding');
      const post = await cronet.send(service, `${s.url}/echo`, { method: 'POST', body: 'body' });
      assert.equal(JSON.parse(post.bytes.toString('utf8')).body, 'body');
      const hop = await cronet.send(service, `${s.url}/redirect`);
      assert.equal(hop.status, 302, 'one hop: the caller follows');
      const big = await cronet.send(service, `${s.url}/big`);
      assert.equal(big.bytes.length, 300000);
      assert.equal(big.bytes[299999], (299999 * 7) % 251);
      const port = await closedPort();
      const e = await cronet.send(service, `http://127.0.0.1:${port}/`).then(() => null, (x) => x);
      assert.equal(e.netError.code, 'ERR_CONNECTION_REFUSED');
      assert.equal(e.netError.errno, -102);
    } finally {
      service.close();
    }

    // network.send in a process of its own, which chooses from its environment as an app's main process does.
    const env = { LILYFRAME_NETWORK: 'cronet', LILYFRAME_CRONET: REAL_LIBRARY, UNBOUND_ELECTRON_CRONET: SERVICE };
    const through = await sendInAProcess(`${s.url}/text`, env, { headers: { Accept: '*/*' }, cache: 'validate' });
    assert.deepEqual(through.result, { status: 200, body: 'hello' });
    assert.match(through.stderr, /^net: cronet \d+\.\d+\.\d+\.\d+ \(/m);
    assert.equal(s.seen.at(-1).headers['cache-control'], 'max-age=0', 'a revalidation, as Chromium’s HTTP cache reads it');
    const streamed = await sendInAProcess(`${s.url}/text`, env, { stream: true });
    assert.deepEqual(streamed.result, { status: 200, body: 'hello', streamed: 'yes' });
  } finally {
    await s.close();
  }
});
