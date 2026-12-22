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
const TO_WINDOW = Object.freeze({ TO_PAGE: 1, COMMAND: 2, REPLY: 3, INIT: 4, REPLY_BYTES: 5 });
/** Frame kinds, window to main process. */
const FROM_WINDOW = Object.freeze({ HELLO: 0, FROM_PAGE: 1, EVENT: 2, REQUEST: 3 });
const MAX_FRAME = 512 * 1024 * 1024;
/** The longest body an answer carries beside its text: what fitted in base64 in a string (512 MB) before. */
const MAX_BYTES = 384 * 1024 * 1024;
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
  /** The answer to a window's request (`id` is its u64 id, as the 8 bytes it came with). */
  reply(idBytes, text) {
    return this.send(TO_WINDOW.REPLY, Buffer.concat([idBytes, Buffer.from(text, 'utf8')]));
  }
  /** The same, `bytes` beside its text and not in it (REPLY_BYTES), for a request that asked for it: nothing copied. */
  replyBytes(idBytes, text, bytes) {
    if (this.closed) return false;
    if (bytes.length > MAX_BYTES) throw new RangeError(`an answer of ${bytes.length} bytes`);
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
      this.folder = fs.mkdtempSync(path.join(os.tmpdir(), 'unbound-electron-'));
      fs.chmodSync(this.folder, 0o700);
      const socket = path.join(this.folder, 'main.sock');
      await new Promise((resolve, reject) => {
        this.server.once('error', reject);
        this.server.listen(socket, resolve);
      });
      this.endpoint = `unix:${socket}`;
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
