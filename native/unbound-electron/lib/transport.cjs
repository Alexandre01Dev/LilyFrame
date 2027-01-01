'use strict';
// The main process's end of the link to its windows (the window's end: lilyframe-host's electron.rs).
//
// One server per main process: a Unix domain socket in a folder of its own (0700) on macOS and Linux, loopback TCP on
// Windows. Each FrogLight window it starts connects and says who it is first (HELLO: the one-time token given in its
// environment, its window id); a connection that does not is closed. Frames: u32 little-endian length of what follows,
// one byte of kind, the body.

const net = require('node:net');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const crypto = require('node:crypto');
const { EventEmitter } = require('node:events');

/** Frame kinds, main process to window. */
const TO_WINDOW = Object.freeze({ TO_PAGE: 1, COMMAND: 2, REPLY: 3, INIT: 4, REPLY_BYTES: 5, REPLY_START: 6, REPLY_PIECE: 7, REPLY_END: 8, FILE: 9, WRITTEN: 10, FILTERED: 11 });
/** Frame kinds, window to main process. */
const FROM_WINDOW = Object.freeze({ HELLO: 0, FROM_PAGE: 1, EVENT: 2, REQUEST: 3, FORGET: 4 });
const MAX_FRAME = 512 * 1024 * 1024;
/** The longest body an answer carries beside its text: what fitted in base64 in a string (512 MB) before. */
const MAX_BYTES = 384 * 1024 * 1024;
/** How much of a body may wait for its window to read it before the network is no longer read. */
const MOST_WAITING = 1024 * 1024;
/** What a window's socket takes at once on macOS once a body goes to it (`widen`). */
const SEND_BUFFER = 1024 * 1024;
/** How long a window has to say who it is. */
const HELLO_TIMEOUT_MS = 15000;

/** One frame's bytes. */
function frame(kind, body) {
  const bytes = Buffer.isBuffer(body) ? body : Buffer.from(body == null ? '' : String(body), 'utf8');
  const head = Buffer.allocUnsafe(5);
  head.writeUInt32LE(bytes.length + 1, 0);
  head[4] = kind;
  return Buffer.concat([head, bytes]);
}

/** Frames read from a stream's chunks. */
class FrameReader {
  constructor() {
    this.chunks = [];
    this.length = 0;
  }
  /** The chunk's complete frames, as [kind, body]; throws on a frame too long or empty. */
  push(chunk) {
    this.chunks.push(chunk);
    this.length += chunk.length;
    const out = [];
    for (;;) {
      if (this.length < 4) break;
      const head = this.peek(4);
      const len = head.readUInt32LE(0);
      if (len === 0 || len > MAX_FRAME) throw new Error(`unbound-electron: a frame of ${len} bytes`);
      if (this.length < 4 + len) break;
      const all = this.take(4 + len);
      out.push([all[4], all.subarray(5)]);
    }
    return out;
  }
  peek(n) {
    if (this.chunks[0].length >= n) return this.chunks[0];
    const joined = Buffer.concat(this.chunks);
    this.chunks = [joined];
    return joined;
  }
  take(n) {
    const joined = this.chunks.length === 1 ? this.chunks[0] : Buffer.concat(this.chunks);
    const taken = joined.subarray(0, n);
    const rest = joined.subarray(n);
    this.chunks = rest.length ? [rest] : [];
    this.length = rest.length;
    return taken;
  }
}

/** A window's connection, once it said who it is: frames in ('frame', kind, body), frames out (`send`). */
class WindowLink extends EventEmitter {
  constructor(socket, reader) {
    super();
    this.socket = socket;
    this.reader = reader;
    this.closed = false;
    /** Whether its window takes files before they are on the disk (`giveFile`): its HELLO's to say. */
    this.takesFiles = false;
    // (Each body on its way listens for its end.)
    this.setMaxListeners(0);
    socket.on('close', () => {
      this.closed = true;
      this.emit('close');
    });
    socket.on('error', () => {});
  }
  send(kind, body) {
    if (this.closed) return false;
    return this.socket.write(frame(kind, body));
  }
  sendJson(kind, value) {
    return this.send(kind, JSON.stringify(value));
  }
  /** A file the next answer names, given before it is on the disk: `number`, what WRITTEN calls it. */
  giveFile(number, file, bytes) {
    if (this.closed || !this.takesFiles || bytes.length > MAX_BYTES) return false;
    this.widen();
    const name = Buffer.from(file, 'utf8');
    const head = Buffer.allocUnsafe(13);
    head.writeUInt32LE(1 + 8 + name.length + bytes.length, 0);
    head[4] = TO_WINDOW.FILE;
    head.writeUInt32LE(number, 5);
    head.writeUInt32LE(name.length, 9);
    this.socket.cork();
    this.socket.write(head);
    this.socket.write(name);
    this.socket.write(bytes);
    this.socket.uncork();
    return true;
  }
  /** The answer to a window's request (`id` is its u64 id, as the 8 bytes it came with). */
  reply(idBytes, text) {
    return this.send(TO_WINDOW.REPLY, Buffer.concat([idBytes, Buffer.from(text, 'utf8')]));
  }
  /** The same, `bytes` beside its text and not in it (REPLY_BYTES), for a request that asked for it: nothing copied. */
  replyBytes(idBytes, text, bytes) {
    if (this.closed) return false;
    if (bytes.length > MAX_BYTES) throw new RangeError(`an answer of ${bytes.length} bytes`);
    this.widen();
    const said = Buffer.from(text, 'utf8');
    const head = Buffer.allocUnsafe(17);
    head.writeUInt32LE(1 + 8 + 4 + said.length + bytes.length, 0);
    head[4] = TO_WINDOW.REPLY_BYTES;
    idBytes.copy(head, 5, 0, 8);
    head.writeUInt32LE(said.length, 13);
    this.socket.cork();
    this.socket.write(head);
    this.socket.write(said);
    const sent = this.socket.write(bytes);
    this.socket.uncork();
    return sent;
  }
  /**
   * The same, its body as the network brings it: each piece of `stream` (a Readable, decoded) sent as it comes, so that
   * a long body crosses to its window while it downloads, held whole nowhere here (gathered first, 100 MB took both
   * times one after the other, and this process copied it whole, answering nothing else meanwhile). `expected`: its
   * length when known (0 otherwise), a hint. `piece` is told each piece. Resolves once it is all sent; rejects, the
   * window told its request failed, when the stream fails or the body is longer than an answer may have.
   */
  async replyStream(idBytes, text, stream, expected = 0, piece = null) {
    this.widen();
    const said = Buffer.from(text, 'utf8');
    const start = Buffer.allocUnsafe(8);
    start.writeUInt32LE(said.length, 0);
    start.writeUInt32LE(Math.min(expected, MAX_BYTES), 4);
    this.send(TO_WINDOW.REPLY_START, Buffer.concat([idBytes, start, said]));
    const gone = () => stream.destroy();
    this.once('close', gone);
    let length = 0;
    try {
      for await (const bytes of stream) {
        if (this.closed) return;
        length += bytes.length;
        if (length > MAX_BYTES) throw new RangeError(`an answer of more than ${MAX_BYTES} bytes`);
        if (piece) piece(bytes);
        const head = Buffer.allocUnsafe(13);
        head.writeUInt32LE(9 + bytes.length, 0);
        head[4] = TO_WINDOW.REPLY_PIECE;
        idBytes.copy(head, 5, 0, 8);
        this.socket.cork();
        this.socket.write(head);
        this.socket.write(bytes);
        this.socket.uncork();
        if (this.socket.writableLength > MOST_WAITING) await this.drained();
      }
      this.send(TO_WINDOW.REPLY_END, Buffer.concat([idBytes, Buffer.from([1])]));
    } catch (e) {
      this.send(TO_WINDOW.REPLY_END, Buffer.concat([idBytes, Buffer.from([0])]));
      throw e;
    } finally {
      this.off('close', gone);
    }
  }
  /** Once the window has read what waits for it, or is gone. */
  drained() {
    if (this.closed || !this.socket.writableNeedDrain) return Promise.resolve();
    this._drained ||= new Promise((resolve) => {
      const done = () => {
        this.socket.off('drain', done);
        this.off('close', done);
        this._drained = null;
        resolve();
      };
      this.socket.on('drain', done);
      this.on('close', done);
    });
    return this._drained;
  }
  /**
   * macOS gives a Unix domain socket 8 KB (net.local.stream.sendspace), its sender and its reader waking each other for
   * each: 1 MB took 0.7 to 0.8 ms, 0.4 to 0.5 of them this process's; with a buffer of 1 MB, 0.1. Node has no call for
   * it: the main process's own addon does it, when there is one (nothing waits for it). Its load is 16 ms the first time:
   * asked for once a page of the web is loaded, or while its first request is out (`widenSoon`), not before an answer.
   */
  widen() {
    if (this._wide || process.platform !== 'darwin') return;
    this._wide = true;
    require('./cocoa.cjs').loadSoon((native) => {
      const fd = !this.closed && this.socket._handle ? this.socket._handle.fd : -1;
      if (fd >= 0 && native.sendBuffer) native.sendBuffer(fd, SEND_BUFFER);
    });
  }
  widenSoon() {
    if (!this._wide) setImmediate(() => this.widen());
  }
  close() {
    this.socket.end();
  }
}

/**
 * The server windows connect to. `onWindow(link, hello)` is called for each window that said who it is with the token;
 * it answers with the INIT frame.
 */
class Server {
  constructor(onWindow) {
    this.onWindow = onWindow;
    this.token = crypto.randomBytes(32).toString('hex');
    this.server = null;
    this.endpoint = null;
    this.folder = null;
  }

  async listen() {
    this.server = net.createServer((socket) => this.accept(socket));
    // (The windows connect to it; it is not what keeps the main process alive: app.cjs is.)
    if (process.platform === 'win32') {
      await new Promise((resolve, reject) => {
        this.server.once('error', reject);
        this.server.listen({ host: '127.0.0.1', port: 0 }, resolve);
      });
      this.endpoint = `tcp:127.0.0.1:${this.server.address().port}`;
    } else {
      // Darwin's sun_path is 104 bytes including NUL. The same private directory holds
      // main.sock and view-<window>-<generation>.sock. Measure encoded bytes, not JS characters.
      let prefix = path.join(os.tmpdir(), 'unbound-electron-');
      if (process.platform === 'darwin' && Buffer.byteLength(prefix + 'XXXXXX/view-9007199254740991-9007199254740991.sock') >= 104) {
        prefix = '/tmp/unbound-electron-';
      }
      this.folder = fs.mkdtempSync(prefix);
      try {
        fs.chmodSync(this.folder, 0o700);
        const socket = path.join(this.folder, 'main.sock');
        await new Promise((resolve, reject) => {
          this.server.once('error', reject);
          this.server.listen(socket, resolve);
        });
        this.endpoint = `unix:${socket}`;
      } catch (error) {
        this.closeSync();
        throw error;
      }
    }
    this.server.unref();
    const cleanup = () => this.closeSync();
    process.once('exit', cleanup);
    return this;
  }

  accept(socket) {
    const reader = new FrameReader();
    let link = null;
    const timer = setTimeout(() => socket.destroy(), HELLO_TIMEOUT_MS);
    timer.unref();
    socket.on('error', () => {});
    socket.on('data', (chunk) => {
      let frames;
      try {
        frames = reader.push(chunk);
      } catch (e) {
        process.stderr.write(`${e.message}\n`);
        socket.destroy();
        return;
      }
      for (const [kind, body] of frames) {
        if (link) {
          link.emit('frame', kind, body);
          continue;
        }
        clearTimeout(timer);
        let hello = null;
        try {
          hello = kind === FROM_WINDOW.HELLO ? JSON.parse(body.toString('utf8')) : null;
        } catch {}
        if (!hello || typeof hello.token !== 'string' || !sameToken(hello.token, this.token)) {
          socket.destroy();
          return;
        }
        link = new WindowLink(socket, reader);
        link.takesFiles = hello.files === true;
        this.onWindow(link, hello);
      }
    });
  }

  closeSync() {
    try {
      this.server && this.server.close();
    } catch {}
    if (this.folder) {
      try {
        fs.rmSync(this.folder, { recursive: true, force: true });
      } catch {}
      this.folder = null;
    }
  }
}

function sameToken(a, b) {
  const x = Buffer.from(a, 'utf8');
  const y = Buffer.from(b, 'utf8');
  return x.length === y.length && crypto.timingSafeEqual(x, y);
}

module.exports = { TO_WINDOW, FROM_WINDOW, MAX_FRAME, frame, FrameReader, WindowLink, Server };
