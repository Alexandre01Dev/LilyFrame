
  // ---- events (the vendored EventEmitter, with what Node's has since). ----

  const EventEmitter = vendorModule('events');
  const kErrorMonitor = Symbol('events.errorMonitor');
  const kCapture = Symbol.for('nodejs.rejection');
  {
    EventEmitter.errorMonitor = kErrorMonitor;
    EventEmitter.captureRejectionSymbol = kCapture;
    EventEmitter.captureRejections = false;
    const emit = EventEmitter.prototype.emit;
    EventEmitter.prototype.emit = function (type, ...args) {
      if (type === 'error' && this._events !== undefined && this._events[kErrorMonitor] !== undefined) emit.call(this, kErrorMonitor, ...args);
      return emit.call(this, type, ...args);
    };
    EventEmitter.setMaxListeners = (n = 10, ...targets) => {
      if (targets.length === 0) EventEmitter.defaultMaxListeners = n;
      for (const t of targets) if (typeof t.setMaxListeners === 'function') t.setMaxListeners(n);
    };
    EventEmitter.getMaxListeners = (t) => (typeof t.getMaxListeners === 'function' ? t.getMaxListeners() : EventEmitter.defaultMaxListeners);
    EventEmitter.getEventListeners = (t, name) => {
      if (typeof t.listeners === 'function') return t.listeners(name);
      return t[kTargetListeners] && t[kTargetListeners].get(name) ? t[kTargetListeners].get(name).map((l) => l.listener) : [];
    };
    EventEmitter.listenerCount = (e, name) => e.listenerCount(name);
    EventEmitter.addAbortListener = (signal, listener) => {
      if (signal.aborted) queueMicrotask(() => listener());
      else signal.addEventListener('abort', listener, { once: true });
      return { [Symbol.dispose || Symbol.for('nodejs.dispose')]() { signal.removeEventListener('abort', listener); } };
    };
    EventEmitter.on = function on(emitter, event, opts = {}) {
      const queue = [], waiting = [];
      let error = null, done = false;
      const listener = (...args) => (waiting.length ? waiting.shift().resolve({ value: args, done: false }) : queue.push(args));
      const onError = (e) => {
        if (waiting.length) waiting.shift().reject(e);
        else error = e;
        void iterator.return(); // (Always fulfilled: the listeners are removed before it returns.)
      };
      emitter.on(event, listener);
      if (event !== 'error') emitter.on('error', onError);
      if (opts.signal) opts.signal.addEventListener('abort', () => onError(fail('AbortError', 'The operation was aborted')), { once: true });
      const iterator = {
        next() {
          if (queue.length) return Promise.resolve({ value: queue.shift(), done: false });
          if (error) { const e = error; error = null; return Promise.reject(e); }
          if (done) return Promise.resolve({ value: undefined, done: true });
          return new Promise((resolve, reject) => waiting.push({ resolve, reject }));
        },
        return() {
          emitter.removeListener(event, listener);
          emitter.removeListener('error', onError);
          done = true;
          for (const w of waiting.splice(0)) w.resolve({ value: undefined, done: true });
          return Promise.resolve({ value: undefined, done: true });
        },
        throw(e) { error = e; return iterator.return(); },
        [Symbol.asyncIterator]() { return this; },
      };
      return iterator;
    };
  }

  // ---- EventTarget, Event, AbortController, AbortSignal (Node has them as globals). ----

  const kTargetListeners = Symbol('listeners');
  class Event {
    constructor(type, init = {}) {
      this.type = String(type);
      this.bubbles = !!init.bubbles;
      this.cancelable = !!init.cancelable;
      this.composed = !!init.composed;
      this.defaultPrevented = false;
      this.timeStamp = lf.now();
      this.target = null;
      this.currentTarget = null;
      this.eventPhase = 0;
      this.isTrusted = false;
      this._stop = false;
    }
    preventDefault() { if (this.cancelable) this.defaultPrevented = true; }
    stopPropagation() {}
    stopImmediatePropagation() { this._stop = true; }
    composedPath() { return this.target ? [this.target] : []; }
    get returnValue() { return !this.defaultPrevented; }
    get cancelBubble() { return this._stop; }
  }
  Event.NONE = 0; Event.CAPTURING_PHASE = 1; Event.AT_TARGET = 2; Event.BUBBLING_PHASE = 3;
  class CustomEvent extends Event {
    constructor(type, init = {}) { super(type, init); this.detail = init.detail === undefined ? null : init.detail; }
  }
  class EventTarget {
    constructor() { Object.defineProperty(this, kTargetListeners, { value: new Map() }); }
    addEventListener(type, listener, opts) {
      if (listener == null) return;
      const once = typeof opts === 'object' && opts !== null && !!opts.once;
      const signal = typeof opts === 'object' && opts !== null ? opts.signal : undefined;
      let list = this[kTargetListeners].get(type);
      if (!list) this[kTargetListeners].set(type, (list = []));
      if (list.some((l) => l.listener === listener)) return;
      const entry = { listener, once };
      list.push(entry);
      if (signal) signal.addEventListener('abort', () => this.removeEventListener(type, listener), { once: true });
    }
    removeEventListener(type, listener) {
      const list = this[kTargetListeners].get(type);
      if (!list) return;
      const i = list.findIndex((l) => l.listener === listener);
      if (i >= 0) list.splice(i, 1);
    }
    dispatchEvent(event) {
      event.target = this;
      event.currentTarget = this;
      event.eventPhase = 2;
      const handler = this['on' + event.type];
      const list = (this[kTargetListeners].get(event.type) || []).slice();
      if (typeof handler === 'function') list.unshift({ listener: handler, once: false });
      for (const l of list) {
        if (l.once) this.removeEventListener(event.type, l.listener);
        try {
          if (typeof l.listener === 'function') l.listener.call(this, event);
          else if (l.listener && typeof l.listener.handleEvent === 'function') l.listener.handleEvent(event);
        } catch (e) {
          queueMicrotaskSafe(() => { throw e; });
        }
        if (event._stop) break;
      }
      event.currentTarget = null;
      event.eventPhase = 0;
      return !event.defaultPrevented;
    }
  }
  class AbortSignal extends EventTarget {
    constructor() { super(); this.aborted = false; this.reason = undefined; this.onabort = null; }
    throwIfAborted() { if (this.aborted) throw this.reason; }
    static abort(reason) { const c = new AbortController(); c.abort(reason); return c.signal; }
    static timeout(ms) {
      const c = new AbortController();
      const t = setTimeout(() => c.abort(fail('TimeoutError', 'The operation was aborted due to timeout')), ms);
      t.unref();
      return c.signal;
    }
    static any(signals) {
      const c = new AbortController();
      for (const s of signals) {
        if (s.aborted) { c.abort(s.reason); break; }
        s.addEventListener('abort', () => c.abort(s.reason), { once: true });
      }
      return c.signal;
    }
  }
  class AbortController {
    constructor() { this.signal = new AbortSignal(); }
    abort(reason = fail('AbortError', 'This operation was aborted')) {
      const s = this.signal;
      if (s.aborted) return;
      s.aborted = true;
      s.reason = reason;
      s.dispatchEvent(new Event('abort'));
    }
  }

  // ---- Buffer (the vendored one, its UTF-8 and Latin-1 done by the host's natives). ----

  const bufferModule = vendorModule('buffer');
  const Buffer = bufferModule.Buffer;
  {
    const utf8Name = (e) => e === undefined || e === null || e === 'utf8' || e === 'utf-8' || (typeof e === 'string' && /^utf-?8$/i.test(e));
    const b64url = (e) => typeof e === 'string' && e.toLowerCase() === 'base64url';
    const toB64 = (s) => s.replace(/-/g, '+').replace(/_/g, '/');
    const asBuffer = (u8) => Object.setPrototypeOf(u8, Buffer.prototype);
    const from = Buffer.from;
    Buffer.from = function (value, encodingOrOffset, length) {
      if (typeof value === 'string') {
        if (utf8Name(encodingOrOffset)) return asBuffer(lf.utf8Encode(value));
        if (b64url(encodingOrOffset)) return from.call(this, toB64(value), 'base64');
        if (typeof encodingOrOffset === 'string' && /^latin-?1|binary$/i.test(encodingOrOffset)) {
          const b = Buffer.allocUnsafe(value.length);
          for (let i = 0; i < value.length; i++) b[i] = value.charCodeAt(i);
          return b;
        }
      }
      return from.apply(this, arguments);
    };
    const toString = Buffer.prototype.toString;
    const range = (b, start, end) => {
      const len = b.length;
      start = start === undefined ? 0 : Math.max(0, Math.trunc(+start) || 0);
      end = end === undefined || end > len ? len : Math.trunc(+end) || 0;
      return [start, end];
    };
    Buffer.prototype.toString = function (encoding, start, end) {
      if (utf8Name(encoding)) {
        const [s, e] = range(this, start, end);
        return e <= s ? '' : lf.utf8Decode(this, s, e);
      }
      if (typeof encoding === 'string' && /^latin-?1|binary$/i.test(encoding)) {
        const [s, e] = range(this, start, end);
        return e <= s ? '' : lf.latin1Decode(this, s, e);
      }
      if (b64url(encoding)) return toString.call(this, 'base64', start, end).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
      return toString.apply(this, arguments);
    };
    Buffer.prototype.utf8Slice = function (s, e) { return lf.utf8Decode(this, s, e); };
    Buffer.prototype.latin1Slice = function (s, e) { return lf.latin1Decode(this, s, e); };
    Buffer.prototype.asciiSlice = function (s, e) { return lf.latin1Decode(this, s, e).replace(/[\x80-\xff]/g, (c) => String.fromCharCode(c.charCodeAt(0) & 0x7f)); };
    Buffer.prototype.utf8Write = function (string, offset = 0, length) { return lf.utf8Write(String(string), this, offset >>> 0, length); };
    const write = Buffer.prototype.write;
    Buffer.prototype.write = function (string, offset, length, encoding) {
      if (typeof offset === 'string') { encoding = offset; offset = 0; length = undefined; }
      else if (typeof length === 'string') { encoding = length; length = undefined; }
      if (utf8Name(encoding)) {
        offset = offset === undefined ? 0 : offset >>> 0;
        if (offset > this.length) throw nodeError(RangeError, 'ERR_BUFFER_OUT_OF_BOUNDS', 'Attempt to access memory outside buffer bounds');
        return lf.utf8Write(String(string), this, offset, length === undefined ? undefined : length >>> 0);
      }
      // The vendored write takes a missing length as the encoding's place: it is given one.
      offset = offset === undefined ? 0 : offset >>> 0;
      if (length === undefined) length = this.length - offset;
      if (b64url(encoding)) return write.call(this, toB64(String(string)), offset, length, 'base64');
      return write.call(this, string, offset, length, encoding);
    };
    const byteLength = Buffer.byteLength;
    Buffer.byteLength = function (string, encoding) {
      if (typeof string === 'string') {
        if (utf8Name(encoding)) return lf.utf8Length(string);
        if (b64url(encoding)) return byteLength.call(this, toB64(string), 'base64');
      }
      return byteLength.apply(this, arguments);
    };
    const isEncoding = Buffer.isEncoding;
    Buffer.isEncoding = (e) => b64url(e) || isEncoding(e);
    Buffer.poolSize = 8192;
    Buffer.copyBytesFrom = (view, offset = 0, length) => {
      const bytes = new Uint8Array(view.buffer, view.byteOffset, view.byteLength);
      const per = view.BYTES_PER_ELEMENT || 1;
      return Buffer.from(bytes.slice(offset * per, length === undefined ? undefined : (offset + length) * per));
    };
    bufferModule.constants = { MAX_LENGTH: bufferModule.kMaxLength, MAX_STRING_LENGTH: (1 << 29) - 24 };
    bufferModule.kStringMaxLength = (1 << 29) - 24;
    bufferModule.atob = (s) => atobImpl(s);
    bufferModule.btoa = (s) => btoaImpl(s);
    bufferModule.isUtf8 = (v) => {
      try { new TextDecoder('utf-8', { fatal: true }).decode(v); return true; } catch { return false; }
    };
    bufferModule.isAscii = (v) => {
      const b = ArrayBuffer.isView(v) ? new Uint8Array(v.buffer, v.byteOffset, v.byteLength) : new Uint8Array(v);
      for (let i = 0; i < b.length; i++) if (b[i] > 127) return false;
      return true;
    };
    bufferModule.transcode = () => { throw notSupported('buffer.transcode'); };
  }
  // A Uint8Array the host made, as a Buffer (no copy).
  const toBuffer = (u8) => Object.setPrototypeOf(u8, Buffer.prototype);

  // ---- TextEncoder and TextDecoder: UTF-8 by the host's natives, the rest the DOM's. ----

  class TextEncoder {
    get encoding() { return 'utf-8'; }
    encode(input = '') { return lf.utf8Encode(String(input)); }
    encodeInto(source, destination) {
      const written = lf.utf8Write(String(source), destination, 0);
      // The UTF-16 units read: those of the whole characters written.
      let read = 0, bytes = 0;
      const s = String(source);
      while (read < s.length && bytes < written) {
        const c = s.codePointAt(read);
        bytes += c < 0x80 ? 1 : c < 0x800 ? 2 : c < 0x10000 ? 3 : 4;
        read += c >= 0x10000 ? 2 : 1;
      }
      return { read, written };
    }
  }
  class TextDecoder {
    constructor(label = 'utf-8', opts = {}) {
      this._impl = new TextDecoderImpl(label, opts);
      this._utf8 = this._impl.encoding === 'utf-8' && !opts.fatal;
      this._ignoreBOM = !!opts.ignoreBOM;
    }
    get encoding() { return this._impl.encoding; }
    get fatal() { return this._impl.fatal; }
    get ignoreBOM() { return this._impl.ignoreBOM; }
    decode(input, opts) {
      if (this._utf8 && !(opts && opts.stream) && !this._pending && input !== undefined) {
        const view = ArrayBuffer.isView(input) ? input : new Uint8Array(input);
        let from = 0;
        if (!this._ignoreBOM && view.byteLength >= 3) {
          const b = new Uint8Array(view.buffer, view.byteOffset, 3);
          if (b[0] === 0xef && b[1] === 0xbb && b[2] === 0xbf) from = 3;
        }
        return lf.utf8Decode(view instanceof Uint8Array ? view : new Uint8Array(view.buffer, view.byteOffset, view.byteLength), from);
      }
      this._pending = !!(opts && opts.stream);
      return this._impl.decode(input, opts);
    }
  }

  // ---- The event loop: timers, immediates, process.nextTick, the host's events. ----

  let loopRefs = 0; // what keeps the loop alive besides timers and immediates: sockets, servers, children, requests
  const loopRef = () => { loopRefs++; };
  const loopUnref = () => { loopRefs--; };

  // Requests to the host's pool (fs, dns): their callbacks, by id.
  let nextRequest = 1;
  const requests = new Map();
  function newRequest(callback) {
    const id = nextRequest++;
    requests.set(id, callback);
    loopRefs++;
    return id;
  }
  // The host's results as a promise, or to a Node callback.
  function pooled(op, args) {
    return new Promise((resolve, reject) => {
      lf.fsAsync(newRequest((e, v) => (e ? reject(e) : resolve(v))), op, ...args);
    });
  }

  // Handles (sockets, servers, pipes, children): what the host's events for their id call.
  let nextHandle = 1;
  const handles = new Map();
  function newHandle(h) {
    const id = nextHandle++;
    handles.set(id, h);
    return id;
  }

  // process.nextTick's queue, run with the microtasks after every callback the loop makes. As Node's
  // processTicksAndRejections: every tick first, those they queue included, and then the microtasks (http's Agent
  // frees a kept-alive socket on a tick that must come before the promise its response's 'end' resolved).
  let tickQueue = [];
  let ticking = false;
  function drainTicks() {
    if (ticking) return;
    ticking = true;
    try {
      do {
        while (tickQueue.length > 0) {
          const queue = tickQueue;
          tickQueue = [];
          for (let i = 0; i < queue.length; i++) {
            const t = queue[i];
            try {
              t.args === undefined ? t.callback() : t.callback(...t.args);
            } catch (e) {
              uncaught(e);
            }
          }
        }
        lf.runMicrotasks();
        processRejections();
      } while (tickQueue.length > 0);
    } finally {
      ticking = false;
    }
  }
  const queueMicrotaskSafe = (f) =>
    lf.queueMicrotask(() => {
      try { f(); } catch (e) { uncaught(e); }
    });

  // Rejected promises nobody handled: 'unhandledRejection', or (none listening) an uncaught exception, as Node does.
  const unhandled = new Map();
  const reported = new WeakSet();
  let pendingRejections = [];
  function onRejection(kind, promise, reason) {
    if (kind === 0) {
      unhandled.set(promise, reason);
      pendingRejections.push(promise);
    } else if (unhandled.has(promise)) {
      unhandled.delete(promise);
    } else if (reported.has(promise)) {
      reported.delete(promise);
      queueMicrotaskSafe(() => process.emit('rejectionHandled', promise));
    }
  }
  function processRejections() {
    while (pendingRejections.length > 0) {
      const list = pendingRejections;
      pendingRejections = [];
      for (const promise of list) {
        if (!unhandled.has(promise)) continue;
        const reason = unhandled.get(promise);
        unhandled.delete(promise);
        reported.add(promise);
        let handled = false;
        try {
          handled = process.emit('unhandledRejection', reason, promise);
        } catch (e) {
          uncaught(e);
          continue;
        }
        if (!handled) {
          let e = reason;
          if (!(reason instanceof Error)) {
            e = nodeError(Error, 'ERR_UNHANDLED_REJECTION',
              `This error originated either by throwing inside of an async function without a catch block, or by rejecting a promise which was not handled with .catch(). The promise rejected with the reason "${safeString(reason)}".`);
          }
          uncaught(e, 'unhandledRejection');
        }
        lf.runMicrotasks();
      }
    }
  }
  function safeString(v) {
    try { return typeof v === 'symbol' ? v.toString() : String(v); } catch { return '[object]'; }
  }

  let captureCallback = null;
  function uncaught(err, origin = 'uncaughtException') {
    if (exiting) return;
    if (captureCallback !== null) {
      captureCallback(err);
      return;
    }
    if (process.listenerCount('uncaughtException') > 0) {
      try {
        process.emit('uncaughtException', err, origin);
      } catch (e) {
        printError(e);
        exit(7);
      }
      return;
    }
    printError(err);
    exit(1);
  }
  function printError(err) {
    let text;
    try {
      text = err instanceof Error ? (err.stack || String(err)) : 'Uncaught ' + inspectValue(err);
    } catch {
      text = 'Uncaught exception';
    }
    lf.print(2, text + '\n');
  }

  // Timers: a heap ordered by due time (then by creation), entries left in it when cleared and skipped.
  const timerHeap = [];
  let timerSeq = 0;
  let refTimers = 0;
  const timersById = new Map();
  let nextTimerId = 1;
  const heapLess = (a, b) => a.when < b.when || (a.when === b.when && a.seq < b.seq);
  function heapPush(e) {
    timerHeap.push(e);
    let i = timerHeap.length - 1;
    while (i > 0) {
      const p = (i - 1) >> 1;
      if (!heapLess(timerHeap[i], timerHeap[p])) break;
      [timerHeap[i], timerHeap[p]] = [timerHeap[p], timerHeap[i]];
      i = p;
    }
  }
  function heapPop() {
    const top = timerHeap[0];
    const last = timerHeap.pop();
    if (timerHeap.length > 0) {
      timerHeap[0] = last;
      let i = 0;
      for (;;) {
        const l = 2 * i + 1, r = l + 1;
        let m = i;
        if (l < timerHeap.length && heapLess(timerHeap[l], timerHeap[m])) m = l;
        if (r < timerHeap.length && heapLess(timerHeap[r], timerHeap[m])) m = r;
        if (m === i) break;
        [timerHeap[i], timerHeap[m]] = [timerHeap[m], timerHeap[i]];
        i = m;
      }
    }
    return top;
  }
  const delayOf = (after) => {
    after = +after;
    return after >= 1 && after <= 0x7fffffff ? Math.trunc(after) : 1;
  };
  class Timeout {
    constructor(callback, after, args, repeat) {
      this._idleTimeout = delayOf(after);
      this._onTimeout = callback;
      this._timerArgs = args;
      this._repeat = repeat ? this._idleTimeout : null;
      this._destroyed = false;
      this._ref = true;
      this._entry = null;
      this._id = nextTimerId++;
      this._schedule();
      refTimers++;
      timersById.set(this._id, this);
    }
    _schedule() {
      this._entry = { when: lf.now() + this._idleTimeout, seq: timerSeq++, timer: this };
      heapPush(this._entry);
    }
    _stop() {
      if (this._destroyed) return;
      this._destroyed = true;
      this._entry = null;
      if (this._ref) refTimers--;
      timersById.delete(this._id);
    }
    ref() { if (!this._ref) { this._ref = true; if (!this._destroyed) refTimers++; } return this; }
    unref() { if (this._ref) { this._ref = false; if (!this._destroyed) refTimers--; } return this; }
    hasRef() { return this._ref; }
    refresh() {
      if (!this._destroyed) this._schedule();
      return this;
    }
    close() { this._stop(); return this; }
    [Symbol.toPrimitive]() { return this._id; }
    [Symbol.dispose || Symbol.for('nodejs.dispose')]() { this._stop(); }
  }
  function setTimeout(callback, after, ...args) {
    if (typeof callback !== 'function') throw invalidArgType('callback', 'of type function', callback);
    return new Timeout(callback, after, args.length ? args : undefined, false);
  }
  function setInterval(callback, after, ...args) {
    if (typeof callback !== 'function') throw invalidArgType('callback', 'of type function', callback);
    return new Timeout(callback, after, args.length ? args : undefined, true);
  }
  function clearTimeout(t) {
    if (t == null) return;
    if (t instanceof Timeout) t._stop();
    else {
      const timer = timersById.get(+t);
      if (timer) timer._stop();
    }
  }
  function runTimers(now) {
    while (timerHeap.length > 0 && timerHeap[0].when <= now) {
      const e = heapPop();
      const t = e.timer;
      if (t._entry !== e) continue;
      if (t._repeat !== null) {
        t._entry = null;
      } else {
        t._stop();
      }
      try {
        const a = t._timerArgs;
        a === undefined ? t._onTimeout.call(t) : t._onTimeout.call(t, ...a);
      } catch (err) {
        uncaught(err);
      }
      if (t._repeat !== null && !t._destroyed && t._entry === null) t._schedule();
      drainTicks();
      if (exiting) return;
      now = lf.now();
    }
  }
  function nextTimer() {
    while (timerHeap.length > 0 && timerHeap[0].timer._entry !== timerHeap[0]) heapPop();
    return timerHeap.length > 0 ? timerHeap[0].when : -1;
  }

  // Immediates: those queued before the phase began run in it.
  let immediates = [];
  let refImmediates = 0;
  class Immediate {
    constructor(callback, args) {
      this._onImmediate = callback;
      this._argv = args;
      this._destroyed = false;
      this._ref = true;
      refImmediates++;
    }
    ref() { if (!this._ref) { this._ref = true; if (!this._destroyed) refImmediates++; } return this; }
    unref() { if (this._ref) { this._ref = false; if (!this._destroyed) refImmediates--; } return this; }
    hasRef() { return this._ref; }
    _stop() { if (!this._destroyed) { this._destroyed = true; if (this._ref) refImmediates--; } }
    [Symbol.dispose || Symbol.for('nodejs.dispose')]() { this._stop(); }
  }
  function setImmediate(callback, ...args) {
    if (typeof callback !== 'function') throw invalidArgType('callback', 'of type function', callback);
    const i = new Immediate(callback, args.length ? args : undefined);
    immediates.push(i);
    return i;
  }
  function clearImmediate(i) {
    if (i instanceof Immediate) i._stop();
  }
  function runImmediates() {
    if (immediates.length === 0) return;
    const list = immediates;
    immediates = [];
    for (const i of list) {
      if (i._destroyed) continue;
      i._stop();
      try {
        i._argv === undefined ? i._onImmediate() : i._onImmediate(...i._argv);
      } catch (err) {
        uncaught(err);
      }
      drainTicks();
      if (exiting) return;
    }
  }

  const alive = () => loopRefs > 0 || refTimers > 0 || refImmediates > 0 || tickQueue.length > 0;

  // The host calls this before it waits: the timers and immediates due run; the next timer's time, 0 when there are
  // immediates, -1 for nothing to wait for but the host's events.
  function tick(now) {
    drainTicks();
    runTimers(now);
    runImmediates();
    if (exiting) return -1;
    if (!alive()) {
      try {
        process.emit('beforeExit', process.exitCode === undefined ? 0 : +process.exitCode);
      } catch (e) {
        uncaught(e);
      }
      drainTicks();
      if (!alive() && !exiting) exit(process.exitCode === undefined ? 0 : +process.exitCode | 0);
      if (exiting) return -1;
    }
    if (immediates.length > 0) return 0;
    return nextTimer();
  }

  // The host's events (mod.rs: deliver).
  function onEvent(kind, id, a, b) {
    try {
      switch (kind) {
        case 1: {
          const callback = requests.get(id);
          if (callback === undefined) break;
          requests.delete(id);
          loopRefs--;
          callback(a, b);
          break;
        }
        case 2: { const h = handles.get(id); if (h) h.onData(toBuffer(a)); break; }
        case 3: { const h = handles.get(id); if (h) h.onEnd(); break; }
        case 4: { const h = handles.get(id); if (h) h.onError(a); break; }
        case 5: { const h = handles.get(id); if (h) h.onConnect(); break; }
        case 6: { const h = handles.get(id); if (h) h.onAccept(a); break; }
        case 7: { const h = handles.get(id); if (h) h.onWritten(); break; }
        case 8: { const h = handles.get(id); if (h) h.onExit(a, b); break; }
        // The host's input (lfjs_node_input): stdin's bytes and end, a message, the channel closed.
        case 9: if (options.stdio === 'pipe') stdinPipe().onData(toBuffer(a)); break;
        case 10: if (options.stdio === 'pipe') stdinPipe().onEnd(); break;
        case 11: if (options.ipc) channelMessage(a); break;
        case 12: if (options.ipc) channelClosed(false); break;
      }
    } catch (e) {
      uncaught(e);
    }
    drainTicks();
  }

  // ---- process ----

  let exiting = false;
  function exit(code) {
    if (exiting) return lf.exit(code | 0);
    exiting = true;
    process.exitCode = code;
    try {
      process._exiting = true;
      process.emit('exit', code);
    } catch (e) {
      printError(e);
    }
    lf.exit(process.exitCode === undefined ? code | 0 : +process.exitCode | 0);
  }

  const envTarget = Object.create(null);
  for (const [k, v] of Object.entries(options.env || {})) envTarget[k] = String(v);
  const env = new Proxy(envTarget, {
    set(t, k, v) { if (typeof k === 'string') t[k] = String(v); return true; },
    defineProperty(t, k, d) { if (typeof k === 'string') t[k] = String(d.value); return true; },
  });
  const platform = info.sysname.toLowerCase() === 'darwin' ? 'darwin' : info.sysname.toLowerCase();
  const arch = { arm64: 'arm64', aarch64: 'arm64', x86_64: 'x64', amd64: 'x64', i386: 'ia32', i686: 'ia32' }[info.machine] || info.machine;
  const NODE_VERSION = '22.20.0';
  let cwd = options.cwd || info.cwd;
  const signals = info.signals;
  const signalNumber = (sig) => {
    if (sig === undefined) return signals.SIGTERM;
    if (typeof sig === 'number') return sig;
    const n = signals[sig];
    if (n === undefined) throw nodeError(TypeError, 'ERR_UNKNOWN_SIGNAL', `Unknown signal: ${sig}`);
    return n;
  };
  const execPath = options.execPath || info.hostExecPath;
  const startedAt = Date.now() - lf.now();

  function hrtime(previous) {
    const ns = lf.hrtime();
    let s = Math.floor(ns / 1e9), n = ns - s * 1e9;
    if (previous) {
      s -= previous[0];
      n -= previous[1];
      if (n < 0) { s--; n += 1e9; }
    }
    return [s, Math.round(n)];
  }
  hrtime.bigint = () => BigInt(Math.round(lf.hrtime()));

  function memoryUsage() {
    const [rss, heapTotal, heapUsed, external] = lf.memoryUsage();
    return { rss, heapTotal, heapUsed, external, arrayBuffers: 0 };
  }
  memoryUsage.rss = () => lf.memoryUsage()[0];

  const process = new EventEmitter();
  Object.defineProperty(process, Symbol.toStringTag, { value: 'process', configurable: true });
  Object.assign(process, {
    title: options.name || 'node',
    version: 'v' + NODE_VERSION,
    versions: { node: NODE_VERSION, v8: info.v8, uv: '1.51.0', modules: '127', napi: '10', lilyframe: '1' },
    arch,
    platform,
    release: { name: 'node', lts: 'Jod' },
    argv: [execPath, ...(options.main ? [options.main] : []), ...(options.args || [])],
    argv0: 'node',
    execArgv: options.execArgv || [],
    execPath,
    env,
    pid: info.pid,
    ppid: info.ppid,
    exitCode: undefined,
    config: { variables: { node_shared: false }, target_defaults: {} },
    features: { inspector: false, debug: false, uv: true, ipv6: true, tls_alpn: true, tls_sni: true, tls_ocsp: true, tls: false, cached_builtins: true, typescript: false },
    debugPort: 9229,
    noDeprecation: false,
    throwDeprecation: false,
    traceDeprecation: false,
    allowedNodeEnvironmentFlags: new Set(),
    connected: false,
    moduleLoadList: [],
    cwd: () => cwd,
    chdir(dir) {
      const to = pathModule().resolve(cwd, String(dir));
      const st = lf.fs('stat', to);
      if ((st[1] & 0o170000) !== 0o040000) throw uvError(info.errno.ENOTDIR, 'chdir', to);
      cwd = to;
    },
    exit: (code) => exit(code === undefined ? (process.exitCode === undefined ? 0 : +process.exitCode | 0) : +code | 0),
    reallyExit: (code) => lf.exit(code | 0),
    abort: () => lf.exit(134),
    kill(pid, sig) {
      pid = +pid;
      const n = signalNumber(sig);
      // The script's own process is the host's: a signal to it ends the script, not the host.
      if (pid === info.pid || pid === 0) {
        if (n !== 0) exit(128 + n);
        return true;
      }
      const errno = lf.kill(pid, n);
      if (errno !== 0) throw uvError(errno, 'kill');
      return true;
    },
    hrtime,
    memoryUsage,
    cpuUsage: (prev) => {
      const us = Math.round(lf.now() * 1000);
      return prev ? { user: us - prev.user, system: 0 - prev.system } : { user: us, system: 0 };
    },
    resourceUsage: () => ({ userCPUTime: 0, systemCPUTime: 0, maxRSS: Math.round(lf.memoryUsage()[0] / 1024), fsRead: 0, fsWrite: 0 }),
    availableMemory: () => lf.freemem(),
    constrainedMemory: () => 0,
    uptime: () => lf.now() / 1000,
    nextTick(callback, ...args) {
      if (typeof callback !== 'function') throw invalidArgType('callback', 'of type function', callback);
      tickQueue.push({ callback, args: args.length ? args : undefined });
    },
    emitWarning(warning, type, code) {
      if (typeof type === 'object' && type !== null) ({ type, code } = type);
      const w = typeof warning === 'string' ? Object.assign(new Error(warning), { name: type || 'Warning' }) : warning;
      if (code !== undefined) w.code = code;
      if (w.name === 'DeprecationWarning' && process.noDeprecation) return;
      process.nextTick(() => {
        process.emit('warning', w);
        if (!process.noProcessWarnings) lf.print(2, `(node:${info.pid}) ${code ? `[${code}] ` : ''}${w.name}: ${w.message}\n`);
      });
    },
    umask: (_mask) => info.umask, // (A mask given is not applied: the one read at start-up is kept.)
    getuid: () => info.uid,
    getgid: () => info.gid,
    geteuid: () => info.euid,
    getegid: () => info.egid,
    getgroups: () => [info.gid],
    binding(name) { throw notSupported(`process.binding('${name}')`); },
    _linkedBinding(name) { throw notSupported(`process._linkedBinding('${name}')`); },
    // N-API addons (src/node/napi.rs says which of its functions there are).
    dlopen(module, filename) {
      module.exports = lf.dlopen(String(filename), module.exports);
    },
    setUncaughtExceptionCaptureCallback(f) { captureCallback = f; },
    hasUncaughtExceptionCaptureCallback: () => captureCallback !== null,
    setSourceMapsEnabled() {},
    getActiveResourcesInfo: () => [],
    report: { getReport: () => ({ header: { glibcVersionRuntime: undefined, osName: info.sysname } }), writeReport: () => '' },
    emit: EventEmitter.prototype.emit,
    stdin: null,
    stdout: null,
    stderr: null,
  });
  Object.defineProperty(process, 'mainModule', { value: undefined, writable: true, configurable: true });
  // Node's stdout and stderr: what they write goes to the host's (when the script was started with stdio).
  function stdioStream(fd) {
    const s = new EventEmitter();
    Object.assign(s, {
      fd,
      isTTY: false,
      writable: true,
      readable: false,
      _isStdio: true,
      write(chunk, encoding, callback) {
        if (typeof encoding === 'function') callback = encoding;
        lf.print(fd, typeof chunk === 'string' ? chunk : chunk instanceof Uint8Array ? chunk : String(chunk));
        if (typeof callback === 'function') process.nextTick(callback);
        return true;
      },
      end(chunk, encoding, callback) { if (chunk != null && typeof chunk !== 'function') s.write(chunk, encoding); if (typeof chunk === 'function') chunk(); else if (typeof callback === 'function') callback(); return s; },
      cork() {}, uncork() {}, setDefaultEncoding() { return s; },
      getColorDepth: () => 1,
      hasColors: () => false,
      destroy() { return s; },
      _writableState: { objectMode: false, highWaterMark: 16384 },
    });
    return s;
  }
  process.stdout = stdioStream(1);
  process.stderr = stdioStream(2);
  // stdin, piped (`stdio: 'pipe'`: what the host gives with lfjs_node_input, lilyframe.node's write and end): a Readable,
  // as Node's net.Socket over a pipe, made when first read or given something. As libuv's handle, it keeps the loop
  // alive while it is read (flowing, or asked for), not while it is only there or paused. Otherwise nothing comes from
  // it (the host's stdin is not the script's).
  let stdinState = null;
  function stdinPipe() {
    if (stdinState !== null) return stdinState;
    const { Readable } = builtin('stream');
    let refd = false, ended = false;
    const ref = (on) => {
      on = on && !ended;
      if (on === refd) return;
      refd = on;
      if (on) loopRefs++;
      else loopRefs--;
    };
    const stdin = new Readable({ read() { ref(true); } });
    const pause = stdin.pause;
    Object.assign(stdin, {
      fd: 0, isTTY: false,
      pause() { ref(false); return pause.call(stdin); },
      unref() { ref(false); return stdin; }, ref() { return stdin; }, setRawMode() { return stdin; },
    });
    stdin.on('close', () => { ended = true; ref(false); });
    stdinState = {
      stream: stdin,
      onData: (bytes) => { if (!ended) stdin.push(bytes); },
      onEnd: () => { if (ended) return; ended = true; ref(false); stdin.push(null); },
    };
    return stdinState;
  }
  if (options.stdio === 'pipe') {
    Object.defineProperty(process, 'stdin', { get: () => stdinPipe().stream, set(v) { stdinState = { stream: v, onData() {}, onEnd() {} }; }, enumerable: true, configurable: true });
  } else {
    const stdin = new EventEmitter();
    Object.assign(stdin, {
      fd: 0, isTTY: false, readable: true, writable: false,
      setEncoding() { return stdin; }, pause() { return stdin; }, resume() { return stdin; }, read: () => null,
      unref() { return stdin; }, ref() { return stdin; }, destroy() { return stdin; }, pipe: (d) => d, setRawMode() { return stdin; },
    });
    process.stdin = stdin;
  }
  Object.setPrototypeOf(process, EventEmitter.prototype);
  // The channel to the host (`ipc`: lilyframe.node's send and messages), as a child `fork` started with `serialization:
  // 'json'` has it: process.send, the 'message' and 'disconnect' events, process.connected, process.channel. As Node's,
  // it keeps the loop alive while 'message' or 'disconnect' has listeners (and channel.unref() was not called).
  let channelListeners = 0, channelRefd = false, channelHeld = true;
  function channelRef() {
    const want = process.connected && channelHeld && channelListeners > 0;
    if (want === channelRefd) return;
    channelRefd = want;
    if (want) loopRefs++;
    else loopRefs--;
  }
  function channelMessage(text) {
    if (!process.connected) return;
    let message;
    try {
      message = JSON.parse(text);
    } catch {
      return;
    }
    process.emit('message', message, undefined);
  }
  // The channel's end: the program's own disconnect tells the host (print 4); the host's does not come back.
  function channelClosed(mine) {
    if (!process.connected) return;
    process.connected = false;
    if (mine) lf.print(4, '');
    channelRef();
    process.nextTick(() => process.emit('disconnect'));
  }
  if (options.ipc) {
    process.connected = true;
    process.channel = {
      fd: 3,
      ref() { channelHeld = true; channelRef(); },
      unref() { channelHeld = false; channelRef(); },
    };
    process.on('newListener', (name) => {
      if (name === 'message' || name === 'disconnect') {
        channelListeners++;
        channelRef();
      }
    });
    process.on('removeListener', (name) => {
      if (name === 'message' || name === 'disconnect') {
        channelListeners--;
        channelRef();
      }
    });
    process.send = function send(message, handle, opts, callback) {
      if (typeof handle === 'function') callback = handle;
      else if (typeof opts === 'function') callback = opts;
      if (message === undefined) throw invalidArgType('message', 'one of type string, object, number, or boolean', message);
      if (!process.connected) {
        const e = nodeError(Error, 'ERR_IPC_CHANNEL_CLOSED', 'Channel closed');
        if (typeof callback === 'function') process.nextTick(callback, e);
        else process.nextTick(() => process.emit('error', e));
        return false;
      }
      lf.print(3, JSON.stringify(message));
      if (typeof callback === 'function') process.nextTick(callback, null);
      return true;
    };
    process.disconnect = function disconnect() {
      if (!process.connected) {
        process.emit('error', nodeError(Error, 'ERR_IPC_DISCONNECTED', 'IPC channel is already disconnected'));
        return;
      }
      channelClosed(true);
    };
  }
  // Node's signals reach the host, not the script: listening for them is allowed and does nothing.

  // ---- performance (perf_hooks') ----

  const performanceEntries = [];
  class PerformanceEntry {
    constructor(name, entryType, startTime, duration, detail) {
      this.name = name;
      this.entryType = entryType;
      this.startTime = startTime;
      this.duration = duration;
      this.detail = detail === undefined ? null : detail;
    }
    toJSON() { return { name: this.name, entryType: this.entryType, startTime: this.startTime, duration: this.duration, detail: this.detail }; }
  }
  class PerformanceMark extends PerformanceEntry {}
  class PerformanceMeasure extends PerformanceEntry {}
  const markTime = (m) => {
    if (m === undefined) return lf.now();
    if (typeof m === 'number') return m;
    for (let i = performanceEntries.length - 1; i >= 0; i--) if (performanceEntries[i].name === m && performanceEntries[i].entryType === 'mark') return performanceEntries[i].startTime;
    throw fail('SyntaxError', `The "${m}" performance mark has not been set`);
  };
  const performance = {
    timeOrigin: startedAt,
    now: () => lf.now(),
    mark(name, opts = {}) {
      const m = new PerformanceMark(String(name), 'mark', opts.startTime === undefined ? lf.now() : opts.startTime, 0, opts.detail);
      performanceEntries.push(m);
      if (performanceEntries.length > 10000) performanceEntries.splice(0, 1000);
      return m;
    },
    measure(name, start, end) {
      let detail, s, e;
      if (typeof start === 'object' && start !== null) {
        detail = start.detail;
        s = markTime(start.start);
        e = start.end !== undefined ? markTime(start.end) : start.duration !== undefined ? s + start.duration : lf.now();
      } else {
        s = start === undefined ? 0 : markTime(start);
        e = end === undefined ? lf.now() : markTime(end);
      }
      const m = new PerformanceMeasure(String(name), 'measure', s, e - s, detail);
      performanceEntries.push(m);
      return m;
    },
    getEntries: () => performanceEntries.slice(),
    getEntriesByName: (name, type) => performanceEntries.filter((e) => e.name === name && (type === undefined || e.entryType === type)),
    getEntriesByType: (type) => performanceEntries.filter((e) => e.entryType === type),
    clearMarks(name) { for (let i = performanceEntries.length - 1; i >= 0; i--) if (performanceEntries[i].entryType === 'mark' && (name === undefined || performanceEntries[i].name === name)) performanceEntries.splice(i, 1); },
    clearMeasures(name) { for (let i = performanceEntries.length - 1; i >= 0; i--) if (performanceEntries[i].entryType === 'measure' && (name === undefined || performanceEntries[i].name === name)) performanceEntries.splice(i, 1); },
    clearResourceTimings() {},
    eventLoopUtilization: () => ({ idle: 0, active: 0, utilization: 0 }),
    timerify: (f) => f,
    nodeTiming: { name: 'node', entryType: 'node', startTime: 0, duration: 0, nodeStart: 0, v8Start: 0, bootstrapComplete: 0, environment: 0, loopStart: 0, loopExit: -1, idleTime: 0 },
    toJSON() { return { timeOrigin: startedAt, nodeTiming: this.nodeTiming }; },
  };

  // ---- structuredClone (the serializable types, as the DOM's). ----

  function structuredClone(value, opts) {
    const seen = new Map();
    const clone = (v) => {
      if (typeof v !== 'object' || v === null) {
        if (typeof v === 'function' || typeof v === 'symbol') throw fail('DataCloneError', `${safeString(v)} could not be cloned.`);
        return v;
      }
      if (seen.has(v)) return seen.get(v);
      let out;
      if (Array.isArray(v)) { out = []; seen.set(v, out); for (let i = 0; i < v.length; i++) out[i] = clone(v[i]); return out; }
      if (v instanceof Date) out = new Date(v.getTime());
      else if (v instanceof RegExp) out = new RegExp(v.source, v.flags);
      else if (v instanceof Map) { out = new Map(); seen.set(v, out); for (const [k, x] of v) out.set(clone(k), clone(x)); return out; }
      else if (v instanceof Set) { out = new Set(); seen.set(v, out); for (const x of v) out.add(clone(x)); return out; }
      else if (v instanceof ArrayBuffer) out = v.slice(0);
      else if (ArrayBuffer.isView(v)) {
        const C = v instanceof Buffer ? Uint8Array : v.constructor;
        out = new C(v.buffer.slice(v.byteOffset, v.byteOffset + v.byteLength));
      } else if (v instanceof Error) {
        out = new (G[v.name] && G[v.name].prototype instanceof Error ? G[v.name] : Error)(v.message);
        if (v.stack) out.stack = v.stack;
        if ('cause' in v) out.cause = clone(v.cause);
      } else if (v instanceof Boolean || v instanceof Number || v instanceof String) out = Object(v.valueOf());
      else {
        if (typeof v.then === 'function' || v instanceof WeakMap || v instanceof WeakSet || v instanceof Promise) throw fail('DataCloneError', `#<${v.constructor ? v.constructor.name : 'Object'}> could not be cloned.`);
        out = {};
        seen.set(v, out);
        for (const k of Object.keys(v)) out[k] = clone(v[k]);
        return out;
      }
      seen.set(v, out);
      return out;
    };
    return clone(value);
  }

  // ---- The globals ----

  {
    const define = (name, value) => Object.defineProperty(G, name, { value, writable: true, configurable: true, enumerable: false });
    define('global', G);
    define('process', process);
    define('Buffer', Buffer);
    define('setTimeout', setTimeout);
    define('clearTimeout', clearTimeout);
    define('setInterval', setInterval);
    define('clearInterval', clearTimeout);
    define('setImmediate', setImmediate);
    define('clearImmediate', clearImmediate);
    define('queueMicrotask', (f) => {
      if (typeof f !== 'function') throw invalidArgType('callback', 'of type function', f);
      queueMicrotaskSafe(f);
    });
    define('structuredClone', structuredClone);
    define('TextEncoder', TextEncoder);
    define('TextDecoder', TextDecoder);
    define('URL', URL);
    define('URLSearchParams', URLSearchParams);
    define('atob', (s) => atobImpl(s));
    define('btoa', (s) => btoaImpl(s));
    define('DOMException', DOMException);
    define('Event', Event);
    define('CustomEvent', CustomEvent);
    define('EventTarget', EventTarget);
    define('AbortController', AbortController);
    define('AbortSignal', AbortSignal);
    define('performance', performance);
    define('PerformanceEntry', PerformanceEntry);
    define('PerformanceMark', PerformanceMark);
    define('PerformanceMeasure', PerformanceMeasure);
  }
  // The DOM's URL makes blob: URLs against the page's origin; here there is none.
  if (!G.location) Object.defineProperty(G, 'location', { value: undefined, writable: true, configurable: true });
