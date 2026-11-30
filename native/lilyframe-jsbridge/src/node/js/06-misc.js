
  // ---- The smaller modules: stream, events, buffer, crypto, readline, timers, async_hooks, worker_threads, vm, v8... ----
  // Some are only their shape (zlib, inspector, dgram): importing them works, and what they cannot do fails when
  // it is called, with ERR_LILYFRAME_UNSUPPORTED.

  const unsupportedFn = (what) => () => { throw notSupported(what); };

  // stream: readable-stream 3.6 (vendored), with what Node added since: the legacy Stream as the classes' base, the
  // state getters, Readable.from, the promises.
  defineBuiltin('stream', () => {
    const rs = vendorModule('readable-stream');
    const { Readable, Writable, Duplex, Transform, PassThrough } = rs;
    function Stream(opts) { EventEmitter.call(this, opts); }
    Object.setPrototypeOf(Stream.prototype, EventEmitter.prototype);
    Object.setPrototypeOf(Stream, EventEmitter);
    // The legacy pipe, for the streams that are only EventEmitters.
    Stream.prototype.pipe = function (dest, o) {
      const source = this;
      const ondata = (chunk) => { if (dest.writable && dest.write(chunk) === false && source.pause) source.pause(); };
      const ondrain = () => { if (source.readable && source.resume) source.resume(); };
      source.on('data', ondata);
      dest.on('drain', ondrain);
      if (!o || o.end !== false) source.once('end', () => dest.end());
      dest.emit('pipe', source);
      return dest;
    };
    for (const C of [Readable, Writable]) {
      if (Object.getPrototypeOf(C.prototype) === EventEmitter.prototype) Object.setPrototypeOf(C.prototype, Stream.prototype);
    }
    const getters = (proto, map) => {
      for (const [k, get] of Object.entries(map)) if (!(k in proto)) Object.defineProperty(proto, k, { get, configurable: true });
    };
    const writableGetters = {
      writableEnded() { return !!(this._writableState && this._writableState.ending); },
      writableFinished() { return !!(this._writableState && this._writableState.finished); },
      writableNeedDrain() { return !!(this._writableState && this._writableState.needDrain); },
      writableCorked() { return this._writableState ? this._writableState.corked : 0; },
      writableObjectMode() { return !!(this._writableState && this._writableState.objectMode); },
      writableAborted() { return !!(this._writableState && this._writableState.destroyed && !this._writableState.finished); },
    };
    const readableGetters = {
      readableEnded() { return !!(this._readableState && this._readableState.endEmitted); },
      readableAborted() { return !!(this._readableState && this._readableState.destroyed && !this._readableState.endEmitted); },
      readableDidRead() { return !!(this._readableState && (this._readableState.dataEmitted || this._readableState.endEmitted)); },
      readableObjectMode() { return !!(this._readableState && this._readableState.objectMode); },
      readableEncoding() { return this._readableState && this._readableState.decoder ? this._readableState.decoder.encoding : null; },
    };
    const common = {
      closed() { return !!this._lfClosed; },
      errored() { return this._lfErrored || null; },
    };
    getters(Writable.prototype, { ...writableGetters, ...common });
    getters(Readable.prototype, { ...readableGetters, ...common });
    getters(Duplex.prototype, { ...writableGetters, ...readableGetters, ...common });
    const destroy = Readable.prototype.destroy;
    const markDestroy = (original) => function (err, cb) {
      if (err && !this._lfErrored) this._lfErrored = err;
      this.once('close', () => { this._lfClosed = true; });
      return original.call(this, err, cb);
    };
    Readable.prototype.destroy = markDestroy(destroy);
    Writable.prototype.destroy = markDestroy(Writable.prototype.destroy);
    Duplex.prototype.destroy = Readable.prototype.destroy;

    Readable.from = function from(iterable, o) {
      if (typeof iterable === 'string' || iterable instanceof Uint8Array) {
        return new Readable({ objectMode: true, ...o, read() { this.push(iterable); this.push(null); } });
      }
      const it = iterable[Symbol.asyncIterator] ? iterable[Symbol.asyncIterator]() : iterable[Symbol.iterator]();
      let reading = false;
      return new Readable({
        objectMode: true,
        ...o,
        read() {
          if (reading) return;
          reading = true;
          const next = async () => {
            try {
              for (;;) {
                const { value, done } = await it.next();
                if (done) { this.push(null); return; }
                if (!this.push(await value)) return;
              }
            } catch (e) { this.destroy(e); } finally { reading = false; }
          };
          next();
        },
        destroy(err, cb) {
          Promise.resolve(typeof it.return === 'function' ? it.return() : undefined).then(() => cb(err), cb);
        },
      });
    };
    Readable.fromWeb = unsupportedFn('Readable.fromWeb');
    Readable.toWeb = unsupportedFn('Readable.toWeb');
    Readable.isDisturbed = (s) => !!(s._readableState && (s._readableState.dataEmitted || s._readableState.endEmitted || s._readableState.destroyed));
    Duplex.from = unsupportedFn('Duplex.from');
    Writable.fromWeb = unsupportedFn('Writable.fromWeb');
    Writable.toWeb = unsupportedFn('Writable.toWeb');
    const finished = rs.finished;
    const pipeline = rs.pipeline;
    const finishedP = (stream, o) => new Promise((resolve, reject) => finished(stream, o || {}, (e) => (e ? reject(e) : resolve())));
    const pipelineP = (...streams) => {
      let o;
      if (streams.length && typeof streams[streams.length - 1] === 'object' && !(streams[streams.length - 1] instanceof EventEmitter) && !streams[streams.length - 1][Symbol.asyncIterator]) o = streams.pop();
      return new Promise((resolve, reject) => {
        const p = pipeline(...streams, (e, v) => (e ? reject(e) : resolve(v)));
        if (o && o.signal) o.signal.addEventListener('abort', () => p.destroy(new DOMException('The operation was aborted', 'AbortError')), { once: true });
      });
    };
    finished[promisifyCustom] = finishedP;
    pipeline[promisifyCustom] = pipelineP;
    const promises = { finished: finishedP, pipeline: pipelineP };
    let highWaterMark = 16 * 1024;
    Object.assign(Stream, {
      Stream, Readable, Writable, Duplex, Transform, PassThrough, finished, pipeline, promises,
      addAbortSignal(signal, stream) {
        const onAbort = () => stream.destroy(new DOMException('The operation was aborted', 'AbortError'));
        if (signal.aborted) onAbort(); else signal.addEventListener('abort', onAbort, { once: true });
        return stream;
      },
      compose: unsupportedFn('stream.compose'),
      isReadable: (s) => !!(s && s.readable && !s.destroyed),
      isWritable: (s) => !!(s && s.writable && !s.destroyed),
      isErrored: (s) => !!(s && s.errored),
      isDisturbed: Readable.isDisturbed,
      getDefaultHighWaterMark: (objectMode) => (objectMode ? 16 : highWaterMark),
      setDefaultHighWaterMark: (objectMode, v) => { if (!objectMode) highWaterMark = v; },
      _isUint8Array: (v) => v instanceof Uint8Array,
      _uint8ArrayToBuffer: (v) => toBuffer(v),
    });
    return Stream;
  });
  defineBuiltin('stream/promises', () => builtin('stream').promises);
  defineBuiltin('stream/consumers', () => {
    const collect = async (stream) => {
      const chunks = [];
      for await (const c of stream) chunks.push(typeof c === 'string' ? Buffer.from(c) : c);
      return Buffer.concat(chunks);
    };
    return {
      buffer: collect,
      arrayBuffer: async (s) => { const b = await collect(s); return b.buffer.slice(b.byteOffset, b.byteOffset + b.length); },
      bytes: async (s) => new Uint8Array(await collect(s)),
      text: async (s) => (await collect(s)).toString('utf8'),
      json: async (s) => JSON.parse((await collect(s)).toString('utf8')),
      blob: async (s) => new Blob([await collect(s)]),
    };
  });
  // The WHATWG streams: the DOM's own (075-streams.js, in the runtime before 02-util.js), as Node's stream/web has them.
  const webStreams = {
    ReadableStream, ReadableStreamDefaultReader, ReadableStreamBYOBReader, ReadableStreamDefaultController, ReadableByteStreamController,
    ReadableStreamBYOBRequest, WritableStream, WritableStreamDefaultWriter, WritableStreamDefaultController, TransformStream,
    TransformStreamDefaultController, CountQueuingStrategy, ByteLengthQueuingStrategy, TextEncoderStream, TextDecoderStream,
  };
  defineBuiltin('stream/web', () => webStreams);
  defineBuiltin('events', () => EventEmitter);
  defineBuiltin('buffer', () => bufferModule);
  defineBuiltin('string_decoder', () => vendorModule('string_decoder'));
  defineBuiltin('process', () => process);
  defineBuiltin('sys', () => builtin('util'));

  // Blob, as Node's: bytes kept, read back as a promise.
  class Blob {
    constructor(parts = [], o = {}) {
      const bufs = [];
      for (const p of parts) {
        if (p instanceof Blob) bufs.push(p._bytes);
        else if (typeof p === 'string') bufs.push(Buffer.from(p));
        else if (p instanceof ArrayBuffer) bufs.push(Buffer.from(p));
        else if (ArrayBuffer.isView(p)) bufs.push(Buffer.from(p.buffer, p.byteOffset, p.byteLength));
        else bufs.push(Buffer.from(String(p)));
      }
      this._bytes = Buffer.concat(bufs);
      this._type = o.type ? String(o.type).toLowerCase() : '';
    }
    get size() { return this._bytes.length; }
    get type() { return this._type; }
    async arrayBuffer() { const b = this._bytes; return b.buffer.slice(b.byteOffset, b.byteOffset + b.length); }
    async bytes() { return new Uint8Array(this._bytes); }
    async text() { return this._bytes.toString('utf8'); }
    slice(start = 0, end = this.size, type = '') { return new Blob([this._bytes.subarray(start, end)], { type }); }
    stream() {
      const bytes = new Uint8Array(this._bytes);
      return new ReadableStream({ type: 'bytes', start(c) { if (bytes.length) c.enqueue(bytes); c.close(); } });
    }
    get [Symbol.toStringTag]() { return 'Blob'; }
  }
  class File extends Blob {
    constructor(parts, name, o = {}) { super(parts, o); this.name = String(name); this.lastModified = o.lastModified ?? Date.now(); }
    get [Symbol.toStringTag]() { return 'File'; }
  }
  bufferModule.Blob = Blob;
  bufferModule.File = File;
  bufferModule.resolveObjectURL = () => undefined;

  // crypto: hashes and HMACs by the host (CommonCrypto), random bytes; no ciphers, no keys.
  defineBuiltin('crypto', () => {
    const toBytes = (data, enc) => (typeof data === 'string' ? Buffer.from(data, enc || 'utf8') : ArrayBuffer.isView(data) ? data : Buffer.from(data));
    const ALGORITHMS = { md5: 'md5', sha1: 'sha1', 'sha-1': 'sha1', sha256: 'sha256', 'sha-256': 'sha256', sha384: 'sha384', 'sha-384': 'sha384', sha512: 'sha512', 'sha-512': 'sha512', rsasha1: 'sha1', 'rsa-sha256': 'sha256' };
    const algorithm = (name) => {
      const a = ALGORITHMS[String(name).toLowerCase()];
      if (a === undefined) throw nodeError(Error, 'ERR_OSSL_EVP_UNSUPPORTED', `Digest method not supported: ${name}`);
      return a;
    };
    const encoded = (bytes, enc) => { const b = toBuffer(bytes); return enc && enc !== 'buffer' ? b.toString(enc) : b; };
    class Hash {
      constructor(alg, key) { this._alg = algorithm(alg); this._key = key; this._chunks = []; this._done = false; }
      update(data, enc) {
        if (this._done) throw nodeError(Error, 'ERR_CRYPTO_HASH_FINALIZED', 'Digest already called');
        this._chunks.push(Buffer.from(toBytes(data, enc)));
        return this;
      }
      digest(enc) {
        if (this._done) throw nodeError(Error, 'ERR_CRYPTO_HASH_FINALIZED', 'Digest already called');
        this._done = true;
        const data = this._chunks.length === 1 ? this._chunks[0] : Buffer.concat(this._chunks);
        return encoded(lf.digest(this._alg, data, this._key === undefined ? null : this._key), enc);
      }
      copy() { const h = new Hash(this._alg, this._key); h._chunks = this._chunks.slice(); return h; }
    }
    class Hmac extends Hash {}
    const randomBytes = (size, cb) => {
      const b = Buffer.allocUnsafe(size);
      lf.randomFill(b);
      if (typeof cb === 'function') { process.nextTick(cb, null, b); return undefined; }
      return b;
    };
    const randomFillSync = (buf, offset = 0, size) => {
      const view = new Uint8Array(buf.buffer || buf, (buf.byteOffset || 0) + offset, size === undefined ? (buf.byteLength - offset) : size);
      lf.randomFill(view);
      return buf;
    };
    const randomInt = (min, max, cb) => {
      if (max === undefined || typeof max === 'function') { cb = max; max = min; min = 0; }
      const range = max - min;
      const b = new Uint32Array(2);
      lf.randomFill(new Uint8Array(b.buffer));
      const n = min + Math.floor(((b[0] * 2 ** 21 + (b[1] >>> 11)) / 2 ** 53) * range);
      if (typeof cb === 'function') { process.nextTick(cb, null, n); return undefined; }
      return n;
    };
    const getRandomValues = (a) => { lf.randomFill(new Uint8Array(a.buffer, a.byteOffset, a.byteLength)); return a; };
    const subtle = {
      async digest(alg, data) {
        const name = typeof alg === 'string' ? alg : alg.name;
        const b = lf.digest(algorithm(name), toBytes(data), null);
        return b.buffer.slice(b.byteOffset, b.byteOffset + b.byteLength);
      },
    };
    for (const m of ['encrypt', 'decrypt', 'sign', 'verify', 'generateKey', 'deriveKey', 'deriveBits', 'importKey', 'exportKey', 'wrapKey', 'unwrapKey']) {
      subtle[m] = () => Promise.reject(notSupported(`crypto.subtle.${m}`));
    }
    const webcrypto = { getRandomValues, randomUUID: systemUUID, subtle, CryptoKey: class CryptoKey {} };
    const unsupported = (n) => unsupportedFn(`crypto.${n}`);
    const crypto = {
      createHash: (alg) => new Hash(alg),
      createHmac: (alg, key) => new Hmac(alg, Buffer.from(toBytes(key))),
      hash: (alg, data, enc = 'hex') => encoded(lf.digest(algorithm(alg), toBytes(data), null), enc),
      getHashes: () => ['md5', 'sha1', 'sha256', 'sha384', 'sha512'],
      getCiphers: () => [],
      getCurves: () => [],
      randomBytes, pseudoRandomBytes: randomBytes,
      randomFillSync,
      randomFill: (buf, offset, size, cb) => {
        cb = [offset, size, cb].find((f) => typeof f === 'function');
        randomFillSync(buf, typeof offset === 'number' ? offset : 0, typeof size === 'number' ? size : undefined);
        process.nextTick(cb, null, buf);
      },
      randomInt,
      randomUUID: systemUUID,
      getRandomValues,
      timingSafeEqual: (a, b) => {
        if (a.byteLength !== b.byteLength) throw nodeError(RangeError, 'ERR_CRYPTO_TIMING_SAFE_EQUAL_LENGTH', 'Input buffers must have the same byte length');
        const x = new Uint8Array(a.buffer, a.byteOffset, a.byteLength), y = new Uint8Array(b.buffer, b.byteOffset, b.byteLength);
        let d = 0;
        for (let i = 0; i < x.length; i++) d |= x[i] ^ y[i];
        return d === 0;
      },
      webcrypto, subtle,
      Hash, Hmac,
      constants: {},
      KeyObject: class KeyObject {},
      X509Certificate: class X509Certificate { constructor() { throw notSupported('crypto.X509Certificate'); } },
    };
    for (const n of ['createCipheriv', 'createDecipheriv', 'createSign', 'createVerify', 'createPublicKey', 'createPrivateKey', 'createSecretKey',
      'generateKeyPair', 'generateKeyPairSync', 'generateKey', 'generateKeySync', 'pbkdf2', 'pbkdf2Sync', 'scrypt', 'scryptSync', 'hkdf', 'hkdfSync',
      'publicEncrypt', 'privateDecrypt', 'privateEncrypt', 'publicDecrypt', 'sign', 'verify', 'createDiffieHellman', 'createECDH', 'diffieHellman', 'getDiffieHellman']) {
      crypto[n] = unsupported(n);
    }
    return crypto;
  });

  // zlib: its shape (the exthost imports it); compressing is not here.
  defineBuiltin('zlib', () => {
    const z = { constants: { Z_NO_FLUSH: 0, Z_PARTIAL_FLUSH: 1, Z_SYNC_FLUSH: 2, Z_FULL_FLUSH: 3, Z_FINISH: 4, Z_OK: 0, Z_STREAM_END: 1, Z_DEFAULT_COMPRESSION: -1, BROTLI_OPERATION_PROCESS: 0, BROTLI_OPERATION_FLUSH: 1, BROTLI_OPERATION_FINISH: 2, BROTLI_PARAM_QUALITY: 1 } };
    Object.assign(z, z.constants);
    for (const k of ['Deflate', 'Inflate', 'Gzip', 'Gunzip', 'DeflateRaw', 'InflateRaw', 'Unzip', 'BrotliCompress', 'BrotliDecompress']) {
      z[k] = class { constructor() { throw notSupported(`zlib.${k}`); } };
      z[`create${k}`] = unsupportedFn(`zlib.create${k}`);
      const fn = k[0].toLowerCase() + k.slice(1);
      z[fn] = (buf, o, cb) => { cb = typeof o === 'function' ? o : cb; process.nextTick(cb, notSupported(`zlib.${fn}`)); };
      z[`${fn}Sync`] = unsupportedFn(`zlib.${fn}Sync`);
    }
    z.crc32 = (data, value = 0) => {
      const b = typeof data === 'string' ? Buffer.from(data) : data;
      let c = ~value >>> 0;
      for (let i = 0; i < b.length; i++) { c ^= b[i]; for (let k = 0; k < 8; k++) c = (c >>> 1) ^ (0xedb88320 & -(c & 1)); }
      return ~c >>> 0;
    };
    return z;
  });

  // readline: lines read from a stream; no terminal.
  defineBuiltin('readline', () => {
    class Interface extends EventEmitter {
      constructor(input, output, completer, terminal) {
        super();
        const o = input && input.input !== undefined ? input : { input, output, completer, terminal };
        this.input = o.input;
        this.output = o.output;
        this.terminal = false;
        this.line = '';
        this.closed = false;
        this._prompt = o.prompt === undefined ? '> ' : String(o.prompt);
        this._buffer = '';
        this._questions = [];
        this._paused = false;
        this._decoder = new (vendorModule('string_decoder').StringDecoder)('utf8');
        this._crlfDelay = o.crlfDelay === undefined ? 100 : o.crlfDelay;
        this._onData = (chunk) => this._write(typeof chunk === 'string' ? chunk : this._decoder.write(chunk));
        this._onEnd = () => {
          const rest = this._buffer + this._decoder.end();
          this._buffer = '';
          if (rest.length) this._line(rest);
          this.close();
        };
        if (this.input) {
          this.input.on('data', this._onData);
          this.input.on('end', this._onEnd);
          if (typeof this.input.resume === 'function') this.input.resume();
        }
        if (o.signal) o.signal.addEventListener('abort', () => this.close(), { once: true });
      }
      _write(s) {
        this._buffer += s;
        let i;
        while ((i = this._buffer.search(/\r\n|\n|\r/)) !== -1) {
          const line = this._buffer.slice(0, i);
          const len = this._buffer[i] === '\r' && this._buffer[i + 1] === '\n' ? 2 : 1;
          if (this._buffer[i] === '\r' && i + 1 === this._buffer.length) break;
          this._buffer = this._buffer.slice(i + len);
          this._line(line);
        }
      }
      _line(line) {
        const q = this._questions.shift();
        if (q) q(line);
        else this.emit('line', line);
      }
      setPrompt(p) { this._prompt = String(p); }
      getPrompt() { return this._prompt; }
      prompt() { if (this.output) this.output.write(this._prompt); }
      question(query, o, cb) {
        cb = typeof o === 'function' ? o : cb;
        if (this.output) this.output.write(query);
        this._questions.push(cb);
      }
      write(d) { if (this.input && typeof this.input.write === 'function') this.input.write(d); }
      pause() { if (!this._paused) { this._paused = true; if (this.input && this.input.pause) this.input.pause(); this.emit('pause'); } return this; }
      resume() { if (this._paused) { this._paused = false; if (this.input && this.input.resume) this.input.resume(); this.emit('resume'); } return this; }
      close() {
        if (this.closed) return;
        this.closed = true;
        if (this.input) { this.input.removeListener('data', this._onData); this.input.removeListener('end', this._onEnd); }
        this.emit('close');
      }
      getCursorPos() { return { rows: 0, cols: 0 }; }
      [Symbol.asyncIterator]() {
        const lines = [], waiting = [];
        let done = false;
        this.on('line', (l) => (waiting.length ? waiting.shift()({ value: l, done: false }) : lines.push(l)));
        this.once('close', () => { done = true; for (const w of waiting.splice(0)) w({ value: undefined, done: true }); });
        return {
          next: () => (lines.length ? Promise.resolve({ value: lines.shift(), done: false }) : done ? Promise.resolve({ value: undefined, done: true }) : new Promise((r) => waiting.push(r))),
          return: () => { this.close(); return Promise.resolve({ value: undefined, done: true }); },
          [Symbol.asyncIterator]() { return this; },
        };
      }
    }
    const rl = {
      Interface,
      createInterface: (input, output, completer, terminal) => new Interface(input, output, completer, terminal),
      clearLine: (s, dir, cb) => { if (cb) process.nextTick(cb); return true; },
      clearScreenDown: (s, cb) => { if (cb) process.nextTick(cb); return true; },
      cursorTo: (s, x, y, cb) => { cb = [y, cb].find((f) => typeof f === 'function'); if (cb) process.nextTick(cb); return true; },
      moveCursor: (s, dx, dy, cb) => { if (cb) process.nextTick(cb); return true; },
      emitKeypressEvents: () => {},
    };
    rl.promises = {
      Interface,
      createInterface: (...a) => {
        const i = new Interface(...a);
        const q = i.question.bind(i);
        i.question = (query) => new Promise((resolve) => q(query, resolve));
        return i;
      },
    };
    return rl;
  });
  defineBuiltin('readline/promises', () => builtin('readline').promises);
  defineBuiltin('tty', () => {
    const { Socket } = builtin('net');
    return {
      isatty: () => false,
      ReadStream: class ReadStream extends Socket { constructor() { super(); this.isTTY = true; this.isRaw = false; } setRawMode() { return this; } },
      WriteStream: class WriteStream extends Socket { constructor() { super(); this.isTTY = true; this.columns = 80; this.rows = 24; } getColorDepth() { return 1; } hasColors() { return false; } getWindowSize() { return [80, 24]; } },
    };
  });

  // timers and timers/promises.
  defineBuiltin('timers', () => ({ setTimeout, setInterval, setImmediate, clearTimeout, clearInterval: clearTimeout, clearImmediate, promises: builtin('timers/promises') }));
  defineBuiltin('timers/promises', () => {
    const aborted = (signal) => signal.reason !== undefined ? signal.reason : new DOMException('The operation was aborted', 'AbortError');
    const later = (schedule, cancel) => (delay, value, o = {}) => new Promise((resolve, reject) => {
      if (o.signal && o.signal.aborted) return reject(aborted(o.signal));
      const t = schedule(() => { if (o.signal) o.signal.removeEventListener('abort', onAbort); resolve(value); }, delay);
      const onAbort = () => { cancel(t); reject(aborted(o.signal)); };
      if (o.ref === false && t.unref) t.unref();
      if (o.signal) o.signal.addEventListener('abort', onAbort, { once: true });
    });
    const st = later(setTimeout, clearTimeout);
    const si = (value, o) => later((f) => setImmediate(f), clearImmediate)(0, value, o);
    async function* interval(delay, value, o = {}) {
      let pending = 0, wake = null;
      const t = setInterval(() => { pending++; if (wake) { wake(); wake = null; } }, delay);
      if (o.ref === false) t.unref();
      try {
        for (;;) {
          if (o.signal && o.signal.aborted) throw aborted(o.signal);
          if (pending === 0) await new Promise((r) => { wake = r; if (o.signal) o.signal.addEventListener('abort', r, { once: true }); });
          if (o.signal && o.signal.aborted) throw aborted(o.signal);
          for (; pending > 0; pending--) yield value;
        }
      } finally { clearTimeout(t); }
    }
    return { setTimeout: st, setImmediate: si, setInterval: interval, scheduler: { wait: (d, o) => st(d, undefined, o), yield: () => si() } };
  });

  // async_hooks: AsyncLocalStorage carries its store through the calls made inside run(), not across what they schedule.
  defineBuiltin('async_hooks', () => {
    class AsyncLocalStorage {
      constructor() { this._store = undefined; this._enabled = true; }
      static bind(fn) { return fn; }
      static snapshot() { return (fn, ...args) => fn(...args); }
      getStore() { return this._enabled ? this._store : undefined; }
      run(store, fn, ...args) {
        const prev = this._store;
        this._store = store;
        this._enabled = true;
        try { return fn(...args); } finally { this._store = prev; }
      }
      exit(fn, ...args) {
        const prev = this._store;
        this._store = undefined;
        try { return fn(...args); } finally { this._store = prev; }
      }
      enterWith(store) { this._store = store; this._enabled = true; }
      disable() { this._enabled = false; this._store = undefined; }
    }
    class AsyncResource {
      constructor(type) { this.type = type; }
      static bind(fn, type, thisArg) { return fn.bind(thisArg); }
      bind(fn, thisArg) { return fn.bind(thisArg === undefined ? this : thisArg); }
      runInAsyncScope(fn, thisArg, ...args) { return fn.apply(thisArg, args); }
      emitDestroy() { return this; }
      asyncId() { return 1; }
      triggerAsyncId() { return 0; }
    }
    return {
      AsyncLocalStorage, AsyncResource,
      createHook: () => ({ enable() { return this; }, disable() { return this; } }),
      executionAsyncId: () => 1, triggerAsyncId: () => 0, executionAsyncResource: () => ({}),
      asyncWrapProviders: {},
    };
  });

  // diagnostics_channel: channels with their subscribers (undici and others publish to them).
  defineBuiltin('diagnostics_channel', () => {
    const channels = new Map();
    class Channel {
      constructor(name) { this.name = name; this._subscribers = []; this._stores = new Map(); }
      get hasSubscribers() { return this._subscribers.length > 0 || this._stores.size > 0; }
      subscribe(f) { this._subscribers.push(f); }
      unsubscribe(f) { const i = this._subscribers.indexOf(f); if (i === -1) return false; this._subscribers.splice(i, 1); return true; }
      publish(message) { for (const f of this._subscribers.slice()) { try { f(message, this.name); } catch (e) { process.nextTick(() => { throw e; }); } } }
      bindStore(store, transform) { this._stores.set(store, transform); }
      unbindStore(store) { return this._stores.delete(store); }
      runStores(data, fn, thisArg, ...args) {
        let run = () => { this.publish(data); return fn.apply(thisArg, args); };
        for (const [store, transform] of this._stores) {
          const inner = run;
          run = () => store.run(transform ? transform(data) : data, inner);
        }
        return run();
      }
    }
    const channel = (name) => { let c = channels.get(name); if (!c) { c = new Channel(name); channels.set(name, c); } return c; };
    const tracingChannel = (nameOrChannels) => {
      const ch = typeof nameOrChannels === 'string'
        ? Object.fromEntries(['start', 'end', 'asyncStart', 'asyncEnd', 'error'].map((k) => [k, channel(`tracing:${nameOrChannels}:${k}`)]))
        : nameOrChannels;
      return {
        ...ch,
        get hasSubscribers() { return Object.values(ch).some((c) => c.hasSubscribers); },
        subscribe(h) { for (const [k, f] of Object.entries(h)) if (ch[k]) ch[k].subscribe(f); },
        unsubscribe(h) { let ok = true; for (const [k, f] of Object.entries(h)) if (ch[k]) ok = ch[k].unsubscribe(f) && ok; return ok; },
        traceSync(fn, ctx = {}, thisArg, ...args) {
          ch.start.publish(ctx);
          try { const r = fn.apply(thisArg, args); ctx.result = r; return r; } catch (e) { ctx.error = e; ch.error.publish(ctx); throw e; } finally { ch.end.publish(ctx); }
        },
        tracePromise(fn, ctx = {}, thisArg, ...args) {
          ch.start.publish(ctx);
          try {
            return Promise.resolve(fn.apply(thisArg, args)).then(
              (r) => { ctx.result = r; ch.asyncStart.publish(ctx); ch.asyncEnd.publish(ctx); return r; },
              (e) => { ctx.error = e; ch.error.publish(ctx); ch.asyncStart.publish(ctx); ch.asyncEnd.publish(ctx); throw e; });
          } finally { ch.end.publish(ctx); }
        },
        traceCallback(fn, position = -1, ctx = {}, thisArg, ...args) {
          const i = position < 0 ? args.length + position : position;
          const cb = args[i];
          args[i] = function (err, res) {
            if (err) { ctx.error = err; ch.error.publish(ctx); } else ctx.result = res;
            ch.asyncStart.publish(ctx);
            try { return cb.apply(this, arguments); } finally { ch.asyncEnd.publish(ctx); }
          };
          return this.traceSync(fn, ctx, thisArg, ...args);
        },
      };
    };
    return {
      channel, tracingChannel, Channel,
      hasSubscribers: (name) => channels.has(name) && channels.get(name).hasSubscribers,
      subscribe: (name, f) => channel(name).subscribe(f),
      unsubscribe: (name, f) => channel(name).unsubscribe(f),
    };
  });

  // worker_threads: this isolate is the main thread; no Worker. MessageChannel works within the isolate.
  class MessagePort extends EventEmitter {
    constructor() {
      super();
      this._other = null;
      this._queue = [];
      this._started = false;
      this._closed = false;
      this._refed = false;
      this._onmessage = null;
      this.on('newListener', (name) => { if (name === 'message') this.start(); });
    }
    get onmessage() { return this._onmessage; }
    set onmessage(f) { if (this._onmessage) this.removeListener('message', this._onmessage); this._onmessage = f; if (f) this.on('message', f); }
    postMessage(data) {
      const to = this._other;
      if (!to || to._closed || this._closed) return;
      to._queue.push(structuredClone(data));
      if (to._started) to._schedule();
    }
    _schedule() {
      setImmediate(() => {
        while (this._queue.length && !this._closed) {
          const data = this._queue.shift();
          const event = new Event('message');
          event.data = data;
          event.ports = [];
          this.emit('message', this._lfEventTarget ? event : data);
        }
      });
    }
    start() { if (!this._started) { this._started = true; if (this._queue.length) this._schedule(); } }
    close() {
      if (this._closed) return;
      this._closed = true;
      const other = this._other;
      process.nextTick(() => this.emit('close'));
      if (other && !other._closed) other.close();
    }
    ref() { return this; }
    unref() { return this; }
    hasRef() { return false; }
    addEventListener(type, listener) { this._lfEventTarget = true; this.on(type, (e) => (typeof listener === 'function' ? listener(e) : listener.handleEvent(e))); }
    removeEventListener() {}
  }
  class MessageChannel {
    constructor() {
      this.port1 = new MessagePort();
      this.port2 = new MessagePort();
      this.port1._other = this.port2;
      this.port2._other = this.port1;
    }
  }
  class BroadcastChannel extends EventEmitter {
    constructor(name) { super(); this.name = String(name); }
    postMessage() {}
    close() {}
    ref() { return this; }
    unref() { return this; }
  }
  defineBuiltin('worker_threads', () => ({
    isMainThread: true, isInternalThread: false, parentPort: null, workerData: null, threadId: 0, resourceLimits: {},
    SHARE_ENV: Symbol('nodejs.worker_threads.SHARE_ENV'),
    Worker: class Worker extends EventEmitter { constructor() { super(); throw notSupported('worker_threads.Worker'); } },
    MessageChannel, MessagePort, BroadcastChannel,
    markAsUntransferable() {}, isMarkedAsUntransferable: () => false, markAsUncloneable() {},
    moveMessagePortToContext: (p) => p, receiveMessageOnPort: (p) => (p._queue.length ? { message: p._queue.shift() } : undefined),
    getEnvironmentData: () => undefined, setEnvironmentData() {},
    postMessageToThread: () => Promise.reject(notSupported('worker_threads.postMessageToThread')),
  }));
  defineBuiltin('cluster', () => Object.assign(new EventEmitter(), {
    isPrimary: true, isMaster: true, isWorker: false, workers: {}, settings: {}, SCHED_NONE: 1, SCHED_RR: 2, schedulingPolicy: 2,
    fork: unsupportedFn('cluster.fork'), setupPrimary() {}, setupMaster() {}, disconnect(cb) { if (cb) process.nextTick(cb); },
  }));

  // perf_hooks: performance (01), and observers that see nothing.
  defineBuiltin('perf_hooks', () => {
    class PerformanceObserver {
      constructor(cb) { this._cb = cb; }
      observe() {}
      disconnect() {}
      takeRecords() { return []; }
      static get supportedEntryTypes() { return ['mark', 'measure']; }
    }
    const histogram = () => ({
      min: 0, max: 0, mean: 0, stddev: 0, count: 0, exceeds: 0, percentiles: new Map(),
      enable() { return true; }, disable() { return true; }, reset() {}, percentile() { return 0; }, record() {}, recordDelta() {},
    });
    return {
      performance, PerformanceObserver, PerformanceEntry, PerformanceMark, PerformanceMeasure,
      PerformanceObserverEntryList: class PerformanceObserverEntryList { getEntries() { return []; } getEntriesByName() { return []; } getEntriesByType() { return []; } },
      PerformanceResourceTiming: class PerformanceResourceTiming extends PerformanceEntry {},
      monitorEventLoopDelay: histogram, createHistogram: histogram,
      constants: { NODE_PERFORMANCE_GC_MAJOR: 4, NODE_PERFORMANCE_GC_MINOR: 1, NODE_PERFORMANCE_GC_INCREMENTAL: 8, NODE_PERFORMANCE_GC_WEAKCB: 16 },
    };
  });

  // vm: scripts and functions compiled in this isolate's one context; a new context is not here.
  defineBuiltin('vm', () => {
    class Script {
      constructor(code, o = {}) {
        if (typeof o === 'string') o = { filename: o };
        this._code = String(code);
        this._filename = o.filename || 'evalmachine.<anonymous>';
        this.cachedDataRejected = false;
        this.sourceMapURL = undefined;
      }
      runInThisContext() { return lf.runScript(this._code, this._filename); }
      runInContext(context) { return runInContext(this._code, context, this._filename); }
      runInNewContext(sandbox) { return runInContext(this._code, sandbox || {}, this._filename); }
      createCachedData() { return Buffer.alloc(0); }
    }
    // A "context" is its object's properties seen as the code's variables, through `with`; what it declares stays in it.
    function runInContext(code, context, o) {
      const filename = typeof o === 'string' ? o : (o && o.filename) || 'evalmachine.<anonymous>';
      const f = lf.compileFunction('with (__lfContext) { return eval(__lfCode); }', filename, ['__lfContext', '__lfCode']);
      return f.call(context, context, String(code));
    }
    return {
      Script,
      runInThisContext: (code, o) => lf.runScript(String(code), typeof o === 'string' ? o : (o && o.filename) || 'evalmachine.<anonymous>'),
      runInContext,
      runInNewContext: (code, sandbox, o) => runInContext(code, sandbox || {}, o),
      createContext: (o = {}) => o,
      isContext: () => false,
      compileFunction: (code, params = [], o = {}) => lf.compileFunction(String(code), o.filename || '', params),
      measureMemory: () => Promise.reject(notSupported('vm.measureMemory')),
      constants: { USE_MAIN_CONTEXT_DEFAULT_LOADER: Symbol('vm_dynamic_import_main_context_default'), DONT_CONTEXTIFY: Symbol('vm_context_no_contextify') },
      SourceTextModule: undefined, SyntheticModule: undefined,
    };
  });

  // v8: the heap's numbers, and serialize as structured-clone-compatible JSON (not V8's wire format).
  defineBuiltin('v8', () => {
    const heap = () => {
      const h = lf.heapStatistics();
      return {
        total_heap_size: h[0], total_heap_size_executable: h[1], total_physical_size: h[2], total_available_size: h[3], used_heap_size: h[4],
        heap_size_limit: h[5], malloced_memory: h[6], peak_malloced_memory: h[6], does_zap_garbage: 0, number_of_native_contexts: 1,
        number_of_detached_contexts: 0, total_global_handles_size: 0, used_global_handles_size: 0, external_memory: h[7],
      };
    };
    return {
      getHeapStatistics: heap,
      getHeapSpaceStatistics: () => [],
      getHeapCodeStatistics: () => ({ code_and_metadata_size: 0, bytecode_and_metadata_size: 0, external_script_source_size: 0, cpu_profiler_metadata_size: 0 }),
      cachedDataVersionTag: () => 0,
      setFlagsFromString() {},
      setHeapSnapshotNearHeapLimit() {},
      serialize: (v) => Buffer.from(JSON.stringify(v)),
      deserialize: (b) => JSON.parse(toBuffer(b).toString()),
      getHeapSnapshot: unsupportedFn('v8.getHeapSnapshot'),
      writeHeapSnapshot: unsupportedFn('v8.writeHeapSnapshot'),
      isStringOneByteRepresentation: (s) => !/[^\x00-\xff]/.test(s),
      startupSnapshot: { isBuildingSnapshot: () => false, addSerializeCallback() {}, addDeserializeCallback() {}, setDeserializeMainFunction() {} },
    };
  });

  defineBuiltin('constants', () => {
    const os = builtin('os');
    return { ...os.constants.errno, ...os.constants.signals, ...os.constants.priority, ...fsConstants };
  });
  defineBuiltin('punycode', () => {
    // RFC 3492, as Node's deprecated module has it.
    const base = 36, tMin = 1, tMax = 26, skew = 38, damp = 700, initialBias = 72, initialN = 128;
    const adapt = (delta, num, first) => {
      let k = 0;
      delta = first ? Math.floor(delta / damp) : delta >> 1;
      delta += Math.floor(delta / num);
      for (; delta > ((base - tMin) * tMax) >> 1; k += base) delta = Math.floor(delta / (base - tMin));
      return Math.floor(k + ((base - tMin + 1) * delta) / (delta + skew));
    };
    const digit = (d) => d + 22 + 75 * (d < 26);
    const ucs2decode = (s) => Array.from(s, (c) => c.codePointAt(0));
    const ucs2encode = (a) => String.fromCodePoint(...a);
    function encode(input) {
      const cps = ucs2decode(input);
      let n = initialN, delta = 0, bias = initialBias;
      let out = cps.filter((c) => c < 0x80).map((c) => String.fromCharCode(c)).join('');
      const basic = out.length;
      let h = basic;
      if (basic) out += '-';
      while (h < cps.length) {
        const m = Math.min(...cps.filter((c) => c >= n));
        delta += (m - n) * (h + 1);
        n = m;
        for (const c of cps) {
          if (c < n) delta++;
          if (c === n) {
            let q = delta;
            for (let k = base; ; k += base) {
              const t = k <= bias ? tMin : k >= bias + tMax ? tMax : k - bias;
              if (q < t) break;
              out += String.fromCharCode(digit(t + ((q - t) % (base - t))));
              q = Math.floor((q - t) / (base - t));
            }
            out += String.fromCharCode(digit(q));
            bias = adapt(delta, h + 1, h === basic);
            delta = 0;
            h++;
          }
        }
        delta++;
        n++;
      }
      return out;
    }
    function decode(input) {
      const out = [];
      let n = initialN, i = 0, bias = initialBias;
      let b = input.lastIndexOf('-');
      if (b < 0) b = 0;
      for (let j = 0; j < b; j++) out.push(input.charCodeAt(j));
      for (let idx = b > 0 ? b + 1 : 0; idx < input.length;) {
        const old = i;
        for (let w = 1, k = base; ; k += base) {
          const c = input.charCodeAt(idx++);
          const d = c - 48 < 10 ? c - 22 : c - 65 < 26 ? c - 65 : c - 97 < 26 ? c - 97 : base;
          i += d * w;
          const t = k <= bias ? tMin : k >= bias + tMax ? tMax : k - bias;
          if (d < t) break;
          w *= base - t;
        }
        bias = adapt(i - old, out.length + 1, old === 0);
        n += Math.floor(i / (out.length + 1));
        i %= out.length + 1;
        out.splice(i++, 0, n);
      }
      return String.fromCodePoint(...out);
    }
    const mapLabels = (domain, f) => domain.split('@').map((part) => part.split(/[.。．｡]/).map(f).join('.')).join('@');
    return {
      version: '2.1.0', ucs2: { decode: ucs2decode, encode: ucs2encode }, encode, decode,
      toASCII: (d) => mapLabels(d, (l) => (/[^\0-\x7F]/.test(l) ? 'xn--' + encode(l) : l)),
      toUnicode: (d) => mapLabels(d, (l) => (/^xn--/i.test(l) ? decode(l.slice(4).toLowerCase()) : l)),
    };
  });
  defineBuiltin('inspector', () => ({
    open() {}, close() {}, url: () => undefined, waitForDebugger: unsupportedFn('inspector.waitForDebugger'),
    console: G.console,
    Session: class Session extends EventEmitter { connect() {} connectToMainThread() {} disconnect() {} post(m, p, cb) { cb = typeof p === 'function' ? p : cb; if (cb) process.nextTick(cb, notSupported('the inspector')); } },
    Network: {},
  }));
  defineBuiltin('domain', () => {
    const create = () => {
      const d = new EventEmitter();
      Object.assign(d, {
        members: [],
        run(fn, ...args) { try { return fn.apply(this, args); } catch (e) { d.emit('error', e); return undefined; } },
        add(m) { d.members.push(m); }, remove(m) { d.members = d.members.filter((x) => x !== m); },
        bind: (fn) => function (...args) { return d.run(() => fn.apply(this, args)); },
        intercept: (fn) => function (err, ...args) { if (err) { d.emit('error', err); return undefined; } return fn.apply(this, args); },
        enter() {}, exit() {}, dispose() {},
      });
      return d;
    };
    return { create, createDomain: create, active: null };
  });
  for (const name of ['dgram', 'repl', 'trace_events', 'wasi', 'sqlite', 'test']) {
    defineBuiltin(name, () => new Proxy({}, { get: (t, k) => (k === '__esModule' || typeof k === 'symbol' ? undefined : unsupportedFn(`${name}.${String(k)}`)) }));
  }

  // fetch and its classes: Headers works; fetch itself fails, as with no network (docs/node-isolate.md).
  class Headers {
    constructor(init) {
      this._map = new Map();
      if (init instanceof Headers) for (const [k, v] of init) this.append(k, v);
      else if (Array.isArray(init)) for (const [k, v] of init) this.append(k, v);
      else if (init) for (const k of Object.keys(init)) this.append(k, init[k]);
    }
    append(k, v) { k = String(k).toLowerCase(); const old = this._map.get(k); this._map.set(k, old === undefined ? String(v) : `${old}, ${v}`); }
    set(k, v) { this._map.set(String(k).toLowerCase(), String(v)); }
    get(k) { const v = this._map.get(String(k).toLowerCase()); return v === undefined ? null : v; }
    has(k) { return this._map.has(String(k).toLowerCase()); }
    delete(k) { this._map.delete(String(k).toLowerCase()); }
    getSetCookie() { const v = this.get('set-cookie'); return v === null ? [] : [v]; }
    forEach(f, thisArg) { for (const [k, v] of this) f.call(thisArg, v, k, this); }
    *entries() { yield* [...this._map.entries()].sort((a, b) => (a[0] < b[0] ? -1 : 1)); }
    *keys() { for (const [k] of this.entries()) yield k; }
    *values() { for (const [, v] of this.entries()) yield v; }
    [Symbol.iterator]() { return this.entries(); }
    get [Symbol.toStringTag]() { return 'Headers'; }
  }
  class Body {
    _initBody(body) {
      this._body = body == null ? null : typeof body === 'string' ? Buffer.from(body) : body instanceof Blob ? body._bytes : ArrayBuffer.isView(body) ? toBuffer(new Uint8Array(body.buffer, body.byteOffset, body.byteLength)) : body instanceof ArrayBuffer ? Buffer.from(body) : Buffer.from(String(body));
      this.bodyUsed = false;
    }
    get body() { return null; }
    async arrayBuffer() { const b = this._consume(); return b.buffer.slice(b.byteOffset, b.byteOffset + b.length); }
    async bytes() { return new Uint8Array(this._consume()); }
    async text() { return this._consume().toString('utf8'); }
    async json() { return JSON.parse(await this.text()); }
    async blob() { return new Blob([this._consume()], { type: this.headers.get('content-type') || '' }); }
    _consume() {
      if (this.bodyUsed) throw new TypeError('Body is unusable: Body has already been read');
      this.bodyUsed = true;
      return this._body || Buffer.alloc(0);
    }
  }
  class Request extends Body {
    constructor(input, init = {}) {
      super();
      this.url = input instanceof Request ? input.url : String(input);
      this.method = (init.method || (input instanceof Request ? input.method : 'GET')).toUpperCase();
      this.headers = new Headers(init.headers || (input instanceof Request ? input.headers : undefined));
      this.signal = init.signal || null;
      this.redirect = init.redirect || 'follow';
      this.cache = init.cache || 'default';
      this.credentials = init.credentials || 'same-origin';
      this.integrity = init.integrity || '';
      this._initBody(init.body);
    }
    clone() { return new Request(this, { body: this._body, headers: this.headers, method: this.method }); }
  }
  class Response extends Body {
    constructor(body, init = {}) {
      super();
      this.status = init.status === undefined ? 200 : init.status;
      this.statusText = init.statusText || '';
      this.headers = new Headers(init.headers);
      this.ok = this.status >= 200 && this.status < 300;
      this.redirected = false;
      this.type = 'default';
      this.url = '';
      this._initBody(body);
    }
    clone() { return new Response(this._body, this); }
    static error() { const r = new Response(null, { status: 0 }); r.type = 'error'; return r; }
    static json(data, init) { const r = new Response(JSON.stringify(data), init); r.headers.set('content-type', 'application/json'); return r; }
    static redirect(url, status = 302) { return new Response(null, { status, headers: { location: String(url) } }); }
  }
  class FormData {
    constructor() { this._entries = []; }
    append(k, v) { this._entries.push([String(k), v]); }
    set(k, v) { this.delete(k); this.append(k, v); }
    get(k) { const e = this._entries.find((x) => x[0] === k); return e ? e[1] : null; }
    getAll(k) { return this._entries.filter((x) => x[0] === k).map((x) => x[1]); }
    has(k) { return this._entries.some((x) => x[0] === k); }
    delete(k) { this._entries = this._entries.filter((x) => x[0] !== k); }
    *entries() { yield* this._entries; }
    [Symbol.iterator]() { return this.entries(); }
  }
  async function fetch(input) {
    const url = input instanceof Request ? input.url : String(input);
    if (url.startsWith('data:')) {
      const comma = url.indexOf(',');
      const meta = url.slice(5, comma);
      const data = url.slice(comma + 1);
      const bytes = meta.endsWith(';base64') ? Buffer.from(data, 'base64') : Buffer.from(decodeURIComponent(data));
      return new Response(bytes, { headers: { 'content-type': meta.replace(/;base64$/, '') || 'text/plain;charset=US-ASCII' } });
    }
    throw Object.assign(new TypeError('fetch failed'), { cause: notSupported(`fetch (${url})`) });
  }

  // WebSocket, a global since Node 22: it never connects, as with no network (as fetch; docs/node-isolate.md). What
  // reads it (the extension host's proxy patch, `class extends WebSocket`) has its class and its prototype.
  class WebSocket extends EventTarget {
    constructor(url, protocols) {
      super();
      let u;
      try { u = new URL(String(url)); } catch { throw fail('SyntaxError', `Failed to construct 'WebSocket': The URL '${url}' is invalid.`); }
      if (u.protocol === 'http:') u.protocol = 'ws:';
      else if (u.protocol === 'https:') u.protocol = 'wss:';
      if (u.protocol !== 'ws:' && u.protocol !== 'wss:') throw fail('SyntaxError', `Failed to construct 'WebSocket': The URL's scheme must be either 'http', 'https', 'ws', or 'wss'. '${u.protocol}' is not allowed.`);
      if (u.hash) throw fail('SyntaxError', `Failed to construct 'WebSocket': The URL contains a fragment identifier ('${u.hash}').`);
      this.url = u.href;
      this.protocol = '';
      this.extensions = '';
      this.bufferedAmount = 0;
      this.binaryType = 'blob';
      this.readyState = 0;
      this.onopen = this.onmessage = this.onerror = this.onclose = null;
      void protocols;
      setTimeout(() => {
        if (this.readyState === 3) return;
        this.readyState = 3;
        this.dispatchEvent(new Event('error'));
        this.dispatchEvent(Object.assign(new Event('close'), { code: 1006, reason: '', wasClean: false }));
      }, 0);
    }
    send() {
      if (this.readyState === 0) throw fail('InvalidStateError', "Failed to execute 'send' on 'WebSocket': Still in CONNECTING state.");
    }
    close() {
      if (this.readyState < 2) this.readyState = 2;
    }
  }
  ['CONNECTING', 'OPEN', 'CLOSING', 'CLOSED'].forEach((name, value) => {
    Object.defineProperty(WebSocket, name, { value, enumerable: true });
    Object.defineProperty(WebSocket.prototype, name, { value, enumerable: true });
  });

  {
    const define = (name, value) => Object.defineProperty(G, name, { value, writable: true, configurable: true, enumerable: false });
    define('Blob', Blob);
    define('File', File);
    define('MessageChannel', MessageChannel);
    define('MessagePort', MessagePort);
    define('BroadcastChannel', BroadcastChannel);
    define('Headers', Headers);
    define('Request', Request);
    define('Response', Response);
    define('FormData', FormData);
    define('fetch', fetch);
    define('WebSocket', WebSocket);
    for (const [name, value] of Object.entries(webStreams)) define(name, value);
    Object.defineProperty(G, 'crypto', { get: () => builtin('crypto').webcrypto, set(v) { define('crypto', v); }, configurable: true, enumerable: false });
  }
