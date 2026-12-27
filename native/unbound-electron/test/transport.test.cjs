'use strict';
const test = require('node:test');
const assert = require('node:assert/strict');
const net = require('node:net');
const { frame, FrameReader, WindowLink, Server, TO_WINDOW, FROM_WINDOW, MAX_FRAME } = require('../lib/transport.cjs');

test('frames: length, kind, body', () => {
  const f = frame(2, '{"op":"show"}');
  assert.equal(f.readUInt32LE(0), 1 + 13);
  assert.equal(f[4], 2);
  assert.equal(f.subarray(5).toString(), '{"op":"show"}');
  assert.equal(frame(1, Buffer.from([1, 2])).length, 7);
  assert.equal(frame(4, null).readUInt32LE(0), 1);
});

test('a reader takes frames however the stream cuts them', () => {
  const all = Buffer.concat([frame(1, 'first'), frame(2, ''), frame(3, Buffer.alloc(70000, 7))]);
  for (const size of [1, 3, 5, 64, 1000, all.length]) {
    const reader = new FrameReader();
    const got = [];
    for (let i = 0; i < all.length; i += size) got.push(...reader.push(all.subarray(i, i + size)));
    assert.equal(got.length, 3, `chunks of ${size}`);
    assert.deepEqual([got[0][0], got[0][1].toString()], [1, 'first']);
    assert.deepEqual([got[1][0], got[1][1].length], [2, 0]);
    assert.equal(got[2][1].length, 70000);
    assert.equal(reader.length, 0);
  }
});

test('a frame with no kind or longer than allowed is refused', () => {
  const empty = Buffer.alloc(4);
  assert.throws(() => new FrameReader().push(empty), /a frame of 0 bytes/);
  const huge = Buffer.alloc(4);
  huge.writeUInt32LE(MAX_FRAME + 1, 0);
  assert.throws(() => new FrameReader().push(huge), /bytes/);
});

function connect(endpoint) {
  const options = endpoint.startsWith('unix:') ? { path: endpoint.slice(5) } : { host: '127.0.0.1', port: Number(endpoint.split(':')[2]) };
  return net.connect(options);
}

test('an answer with its bytes beside its text', () => {
  const wrote = [];
  const socket = { on() {}, cork() {}, uncork() {}, write: (b) => (wrote.push(b), true) };
  const link = new WindowLink(socket, new FrameReader());
  const id = Buffer.from([1, 2, 3, 4, 5, 6, 7, 8]);
  const bytes = Buffer.from(Array.from({ length: 256 }, (_, i) => i));
  assert.equal(link.replyBytes(id, '{"a":"é"}', bytes), true);
  assert.equal(link.replyBytes(id, '{}', Buffer.alloc(0)), true);
  assert.equal(wrote[2], bytes, 'the bytes themselves, not a copy');
  const [[kind, body], [, none]] = new FrameReader().push(Buffer.concat(wrote));
  assert.equal(kind, TO_WINDOW.REPLY_BYTES);
  assert.deepEqual(body.subarray(0, 8), id);
  const end = 12 + body.readUInt32LE(8);
  assert.equal(body.subarray(12, end).toString(), '{"a":"é"}');
  assert.deepEqual(body.subarray(end), bytes);
  assert.equal(none.length, 8 + 4 + 2);
  link.closed = true;
  assert.equal(link.replyBytes(id, '{}', bytes), false);
});

test('an answer whose body is sent as it comes: its pieces in order, no more read than the window takes', async () => {
  const { EventEmitter } = require('node:events');
  const { Readable } = require('node:stream');
  const wrote = [];
  let waiting = 0;
  const socket = Object.assign(new EventEmitter(), { cork() {}, uncork() {}, write: (b) => (wrote.push(b), (waiting += b.length), true) });
  Object.defineProperties(socket, { writableLength: { get: () => waiting }, writableNeedDrain: { get: () => waiting > 0 } });
  const link = new WindowLink(socket, new FrameReader());
  const id = Buffer.from([8, 7, 6, 5, 4, 3, 2, 1]);
  const all = Buffer.from(Uint8Array.from({ length: 5 * 1024 * 1024 }, (_, i) => i * 7));
  let read = 0;
  const body = () =>
    Readable.from((function* () {
      for (let i = 0; i < all.length; i += 300000) yield ((read = i), all.subarray(i, i + 300000));
    })(), { objectMode: true, highWaterMark: 1 });
  const seen = [];
  const sent = link.replyStream(id, '{"a":"é"}', body(), all.length, (b) => seen.push(b));
  await new Promise((r) => setTimeout(r, 50));
  assert.ok(read > 1000000 && read < 2500000, `${read} bytes read while the window takes none`);
  const drain = setInterval(() => ((waiting = 0), socket.emit('drain')), 1);
  await sent;
  const frames = new FrameReader().push(Buffer.concat(wrote));
  assert.deepEqual([frames[0][0], frames.at(-1)[0]], [TO_WINDOW.REPLY_START, TO_WINDOW.REPLY_END]);
  assert.ok(frames.every(([, f]) => f.subarray(0, 8).equals(id)));
  assert.deepEqual([frames[0][1].readUInt32LE(8), frames[0][1].readUInt32LE(12), frames[0][1].subarray(16).toString()], [10, all.length, '{"a":"é"}']);
  assert.ok(Buffer.concat(frames.slice(1, -1).map(([, f]) => f.subarray(8))).equals(all));
  assert.ok(Buffer.concat(seen).equals(all));
  assert.equal(frames.at(-1)[1][8], 1);
  // (One that fails midway says so to the window, and to its caller.)
  wrote.length = 0;
  const cut = Readable.from((async function* () {
    yield Buffer.from('half');
    throw new Error('cut');
  })());
  await assert.rejects(link.replyStream(id, '{}', cut), /cut/);
  assert.deepEqual(new FrameReader().push(Buffer.concat(wrote)).map(([kind, f]) => [kind, f.length, f.at(-1)]).at(-1), [TO_WINDOW.REPLY_END, 9, 0]);
  // (Its window gone, the rest is not read.)
  const long = body();
  const over = link.replyStream(id, '{}', long).catch(() => 'over');
  socket.emit('close');
  await over;
  clearInterval(drain);
  assert.ok(long.destroyed && link.listenerCount('close') === 0);
});

test('a window that says who it is with the token is given to the main process', async () => {
  let resolveWindow;
  const got = new Promise((r) => (resolveWindow = r));
  const server = await new Server((link, hello) => {
    link.sendJson(TO_WINDOW.INIT, { preload: 'x' });
    link.on('frame', (kind, body) => resolveWindow({ hello, kind, body: body.toString() }));
  }).listen();
  try {
    const socket = connect(server.endpoint);
    const reader = new FrameReader();
    const init = new Promise((resolve) => socket.on('data', (c) => reader.push(c).forEach(resolve)));
    socket.write(frame(FROM_WINDOW.HELLO, JSON.stringify({ token: server.token, window: 3, pid: 1 })));
    const [kind, body] = await init;
    assert.equal(kind, TO_WINDOW.INIT);
    assert.deepEqual(JSON.parse(body), { preload: 'x' });
    socket.write(frame(FROM_WINDOW.EVENT, '{"ev":"close"}'));
    const w = await got;
    assert.equal(w.hello.window, 3);
    assert.equal(w.kind, FROM_WINDOW.EVENT);
    assert.equal(w.body, '{"ev":"close"}');
    socket.destroy();
  } finally {
    server.closeSync();
  }
});

test('a connection with another token, or that says something else first, is closed', async () => {
  let windows = 0;
  const server = await new Server(() => windows++).listen();
  try {
    for (const first of [
      frame(FROM_WINDOW.HELLO, JSON.stringify({ token: 'not-the-token', window: 1 })),
      frame(FROM_WINDOW.EVENT, JSON.stringify({ token: server.token, window: 1 })),
      frame(FROM_WINDOW.HELLO, 'not json'),
    ]) {
      const socket = connect(server.endpoint);
      socket.on('error', () => {});
      const closed = new Promise((r) => socket.on('close', r));
      socket.write(first);
      await closed;
    }
    assert.equal(windows, 0);
  } finally {
    server.closeSync();
  }
});

test('the socket is in a folder only this user can open', { skip: process.platform === 'win32' }, async () => {
  const fs = require('node:fs');
  const path = require('node:path');
  const server = await new Server(() => {}).listen();
  try {
    const folder = path.dirname(server.endpoint.slice(5));
    assert.equal(fs.statSync(folder).mode & 0o777, 0o700);
  } finally {
    server.closeSync();
  }
  assert.equal(fs.existsSync(path.dirname(server.endpoint.slice(5))), false);
});

test('long macOS temp paths still permit both window sockets in one private folder', { skip: process.platform !== 'darwin' }, async (t) => {
  const fs = require('node:fs');
  const path = require('node:path');
  t.mock.method(require('node:os'), 'tmpdir', () => '/tmp/' + 'é'.repeat(48));
  const server = await new Server(() => {}).listen();
  const dir = server.folder;
  try {
    assert.equal(fs.statSync(dir).mode & 0o777, 0o700);
    assert.ok(Buffer.byteLength(server.endpoint.slice(5)) < 104);
    assert.ok(Buffer.byteLength(path.join(dir, 'view-9007199254740991-9007199254740991.sock')) < 104);
    const socket = connect(server.endpoint);
    await new Promise((resolve, reject) => socket.once('connect', resolve).once('error', reject));
    socket.destroy();
  } finally {
    server.closeSync();
  }
  assert.equal(fs.existsSync(dir), false);
});
