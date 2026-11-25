  // ---- Workers: a dedicated worker's global scope in a realm of its own that holds no object of the realm that made it
  // (C2, security audit of 2026-11-25: a worker given the page's own setTimeout, fetch or navigator reached the page's
  // global through their constructor, and with it everything the page was granted). The engine makes the realm
  // (__lily_new_worker_realm) with a native DOM of its own and runs this same script there in worker mode
  // (`workerOptions`); its event loop is pumped by the realm that made it, on the same clock. What passes between them
  // is a string: messages are serialized here and carried by the bridge's native message ports (ports.rs), the realm
  // that sends known natively, never by the message. A MessagePort transferred to or from a worker becomes such a native
  // port on both sides. A worker reads no capability (`lily.capabilities` is `{}` there) and the bridge refuses it
  // natively the host's files, programs, clipboard and opener (trust.rs). ----

  // ---- Serialization (HTML's structured serialization, to a string): a JSON head of tagged nodes, then the bytes of the
  // ArrayBuffers, Blobs, ImageData and ImageBitmaps one after the other as binary strings. ----
  // What the canvas's and WebAssembly's objects become (audit of lily/wasm-canvas, E7: a worker given the page's own
  // OffscreenCanvas, ImageBitmap or Module reached the page's global through their constructors): their contents copied
  // by the bridge, natively, and objects of the receiving realm's own made of them there. An ImageData or ImageBitmap
  // passes as its size and its pixels; an ImageBitmap's taint is written here from this realm's own slots, never read
  // from what the page gives. A Module passes as a random token for its compiled code, parked natively (src/wasm.js,
  // V8's bridge only) and claimed once by the receiving realm. An OffscreenCanvas (transferred only) passes as its size
  // and, when it shows in a canvas element (transferControlToOffscreen), the id of a native port to the realm that holds
  // the element: the realm that draws sends its frames there (0864-canvas.js), and never holds the element.
  const SERIAL_DEPTH = 512;
  function serializeMessage(message, transferList) {
    const list = transferList && typeof transferList === 'object' && !Array.isArray(transferList) && 'transfer' in transferList ? transferList.transfer : transferList;
    const transferPorts = new Set();
    const transferBitmaps = new Set();
    const transferOffscreens = new Set();
    for (const t of list || []) {
      if (t instanceof MessagePort) {
        if (transferPorts.has(t)) throw fail('DataCloneError', 'A MessagePort is transferred twice.');
        transferPorts.add(t);
      } else if (bitmapSlots.has(t)) {
        if (transferBitmaps.has(t)) throw fail('DataCloneError', 'An ImageBitmap is transferred twice.');
        if (!bitmapSlots.get(t).px) throw fail('DataCloneError', 'An ImageBitmap could not be transferred because it was detached.');
        transferBitmaps.add(t);
      } else if (offscreenSlots.has(t)) {
        if (transferOffscreens.has(t)) throw fail('DataCloneError', 'An OffscreenCanvas is transferred twice.');
        const r = offscreenSlots.get(t);
        if (r.detached) throw fail('DataCloneError', 'An OffscreenCanvas could not be transferred because it was detached.');
        if (r.context) throw fail('InvalidStateError', 'An OffscreenCanvas could not be transferred because it had a rendering context.');
        transferOffscreens.add(t);
      } else if (!(t instanceof ArrayBuffer)) throw fail('DataCloneError', 'Only MessagePorts, ArrayBuffers, ImageBitmaps and OffscreenCanvases are transferred.');
    }
    const offscreensOut = []; // [OffscreenCanvas, its node] for each one in the message
    const parked = []; // the tokens of the Modules in the message (claimed here again, so forgotten, if it is not sent)
    const unpark = () => { for (const t of parked) wasmClone.claim(t); };
    const memory = new Map();
    const bytes = [];
    const portIds = new Map(); // port -> its native id, made once
    let next = 0;
    const binaryOf = (u8) => (nativeBinary ? nativeBinary(u8) : (() => { let s = ''; for (let i = 0; i < u8.length; i += 0x8000) s += String.fromCharCode.apply(null, u8.subarray(i, i + 0x8000)); return s; })());
    const node = (v, depth) => {
      if (v === undefined) return { u: 1 };
      if (v === null || typeof v === 'boolean' || typeof v === 'string') return v;
      if (typeof v === 'number') {
        if (Number.isNaN(v)) return { n: 'NaN' };
        if (v === Infinity) return { n: 'Infinity' };
        if (v === -Infinity) return { n: '-Infinity' };
        if (Object.is(v, -0)) return { n: '-0' };
        return v;
      }
      if (typeof v === 'bigint') return { g: v.toString() };
      if (typeof v === 'symbol') throw fail('DataCloneError', 'A symbol could not be cloned.');
      if (memory.has(v)) return { r: memory.get(v) };
      if (typeof v === 'function') throw fail('DataCloneError', `${v.name || 'A function'} could not be cloned.`);
      if (depth > SERIAL_DEPTH) throw fail('DataCloneError', 'The message is nested too deeply.');
      if (idOf(v) !== undefined || v === G) throw fail('DataCloneError', 'A DOM node could not be cloned.');
      const i = next++;
      memory.set(v, i);
      const d = depth + 1;
      const tag = Object.prototype.toString.call(v);
      if (v instanceof MessagePort) {
        if (!transferPorts.has(v)) throw fail('DataCloneError', 'A MessagePort could not be cloned without being transferred.');
        if (!portIds.has(v)) portIds.set(v, exportPort(v));
        return { t: 'P', i, id: portIds.get(v) };
      }
      switch (tag) {
        case '[object ArrayBuffer]': bytes.push(binaryOf(new Uint8Array(v))); return { t: 'B', i, d: bytes.length - 1 };
        case '[object Array]': return { t: 'A', i, l: v.length, p: Object.keys(v).map((k) => [k, node(v[k], d)]) };
        case '[object Map]': return { t: 'M', i, e: [...v].map(([k, x]) => [node(k, d), node(x, d)]) };
        case '[object Set]': return { t: 'S', i, e: [...v].map((x) => node(x, d)) };
        case '[object Date]': return { t: 'D', i, v: v.getTime() };
        case '[object RegExp]': return { t: 'R', i, s: v.source, f: v.flags };
        case '[object Boolean]': return { t: 'W', i, k: 'b', v: Boolean.prototype.valueOf.call(v) };
        case '[object Number]': return { t: 'W', i, k: 'n', v: node(Number.prototype.valueOf.call(v), d) };
        case '[object String]': return { t: 'W', i, k: 's', v: String.prototype.valueOf.call(v) };
        case '[object BigInt]': return { t: 'W', i, k: 'g', v: BigInt.prototype.valueOf.call(v).toString() };
        case '[object Error]': return { t: 'E', i, n: String(v.name), m: String(v.message), s: v.stack ? String(v.stack) : '' };
        default: break;
      }
      if (ArrayBuffer.isView(v)) {
        const c = v instanceof DataView ? 'DataView' : v.constructor && v.constructor.name;
        return { t: 'V', i, c, b: node(v.buffer, d), o: v.byteOffset, l: c === 'DataView' ? v.byteLength : v.length };
      }
      if (v instanceof DOMException) return { t: 'X', i, n: v.name, m: v.message };
      // A CryptoKey: a copy parked natively for the receiving realm, named by a random token (076-crypto.js).
      if (isCryptoKey(v)) { const k = parkCryptoKey(v); return { t: 'K', i, s: k.s, h: k.h }; }
      if (imageDataSlots.has(v)) {
        const s = imageDataSlots.get(v);
        if (s.data.byteLength !== s.width * s.height * 4) throw fail('DataCloneError', 'An ImageData could not be cloned because its data was detached.');
        bytes.push(binaryOf(new Uint8Array(s.data.buffer, s.data.byteOffset, s.data.byteLength)));
        return { t: 'G', i, w: s.width, h: s.height, d: bytes.length - 1 };
      }
      if (bitmapSlots.has(v)) {
        const s = bitmapSlots.get(v);
        if (!s.px) throw fail('DataCloneError', 'An ImageBitmap could not be cloned because it was detached.');
        bytes.push(binaryOf(new Uint8Array(s.px.buffer, s.px.byteOffset, s.px.byteLength)));
        return { t: 'I', i, w: s.w, h: s.h, c: s.clean === true ? 1 : 0, d: bytes.length - 1 };
      }
      if (offscreenSlots.has(v)) {
        if (!transferOffscreens.has(v)) throw fail('DataCloneError', 'An OffscreenCanvas could not be cloned because it was not transferred.');
        const r = offscreenSlots.get(v);
        const n = { t: 'C', i, w: r.width, h: r.height, p: '' };
        offscreensOut.push([v, n]);
        return n;
      }
      if (tag === '[object WebAssembly.Module]' && wasmClone) {
        const s = wasmClone.park(v);
        if (s === null) throw fail('DataCloneError', 'A WebAssembly.Module could not be cloned: too many wait to be received, or the world has no room left for it.');
        if (s !== undefined) { parked.push(s); return { t: 'Y', i, s }; }
      }
      if (v instanceof Blob) {
        const b = blobData.get(v);
        bytes.push(binaryOf(b.bytes));
        return v instanceof File ? { t: 'F', i, d: bytes.length - 1, y: b.type, f: v.name, lm: v.lastModified } : { t: 'F', i, d: bytes.length - 1, y: b.type };
      }
      if (tag !== '[object Object]') throw fail('DataCloneError', `${tag} could not be cloned.`);
      return { t: 'O', i, p: Object.keys(v).map((k) => [k, node(v[k], d)]) };
    };
    let tree;
    try {
      tree = node(message, 0);
    } catch (e) {
      unpark();
      throw e;
    }
    // The ports transferred though not in the message are transferred all the same.
    for (const p of transferPorts) if (!portIds.has(p)) portIds.set(p, exportPort(p));
    // The frames' port of each OffscreenCanvas in the message, transferred with it (made now for one whose placeholder
    // element is this realm's); the canvases and bitmaps transferred leave this realm once the message is posted.
    const frames = [];
    const made = [];
    for (const [o, n] of offscreensOut) {
      const r = offscreenSlots.get(o);
      if (r.placeholderPort) n.p = r.placeholderPort;
      else if (r.placeholder) { const pair = showFramesOf(r); made.push(pair.mine, pair.theirs); n.p = pair.theirs; }
      if (n.p) frames.push(n.p);
    }
    const commit = () => {
      for (const o of transferOffscreens) detachOffscreen(o);
      for (const b of transferBitmaps) { const s = bitmapSlots.get(b); s.px = null; s.w = 0; s.h = 0; }
    };
    const abort = () => { for (const id of made) closeNative(id); unpark(); };
    return { head: JSON.stringify({ v: tree, b: bytes.map((s) => s.length) }), body: bytes.join(''), ports: [...portIds.values(), ...frames], commit, abort };
  }
  // A message serialized by any realm of the world, as this realm's own values; its ports this realm's.
  function deserializeMessage(text) {
    const nl = text.indexOf('\n');
    const head = JSON.parse(nl < 0 ? text : text.slice(0, nl));
    const body = nl < 0 ? '' : text.slice(nl + 1);
    const chunks = [];
    let at = 0;
    for (const n of head.b || []) { chunks.push(body.slice(at, at + n)); at += n; }
    const bytesOf = (k) => {
      const s = chunks[k] || '';
      if (nativeBytes) return new Uint8Array(nativeBytes(s));
      const u8 = new Uint8Array(s.length);
      for (let i = 0; i < s.length; i++) u8[i] = s.charCodeAt(i);
      return u8;
    };
    const made = new Map();
    const ports = [];
    // An ImageData's or an ImageBitmap's pixels: its size's, or the message is malformed.
    const pixelsOf = (n) => {
      const w = n.w, h = n.h;
      const px = new Uint8ClampedArray(bytesOf(n.d).buffer);
      if (!Number.isInteger(w) || !Number.isInteger(h) || w <= 0 || h <= 0 || px.length !== w * h * 4) throw fail('DataCloneError', 'A malformed message.');
      return px;
    };
    const value = (n, depth) => {
      if (n === null || typeof n !== 'object') return n;
      if (depth > SERIAL_DEPTH + 2) throw fail('DataCloneError', 'The message is nested too deeply.');
      if (n.u) return undefined;
      if (n.n !== undefined) return n.n === 'NaN' ? NaN : n.n === 'Infinity' ? Infinity : n.n === '-Infinity' ? -Infinity : -0;
      if (n.g !== undefined) return BigInt(n.g);
      if (n.r !== undefined) return made.get(n.r);
      const d = depth + 1;
      let out;
      switch (n.t) {
        case 'B': out = bytesOf(n.d).buffer; break;
        case 'A': out = new Array(n.l); made.set(n.i, out); for (const [k, x] of n.p) out[k] = value(x, d); return out;
        case 'O': out = {}; made.set(n.i, out); for (const [k, x] of n.p) out[k] = value(x, d); return out;
        case 'M': out = new Map(); made.set(n.i, out); for (const [k, x] of n.e) out.set(value(k, d), value(x, d)); return out;
        case 'S': out = new Set(); made.set(n.i, out); for (const x of n.e) out.add(value(x, d)); return out;
        case 'D': out = new Date(n.v); break;
        case 'R': out = new RegExp(n.s, n.f); break;
        case 'W': out = n.k === 'b' ? Object(!!n.v) : n.k === 'n' ? Object(Number(value(n.v, d))) : n.k === 's' ? Object(String(n.v)) : Object(BigInt(n.v)); break;
        case 'E': {
          const C = { EvalError, RangeError, ReferenceError, SyntaxError, TypeError, URIError }[n.n] || Error;
          out = new C(n.m);
          if (n.s) out.stack = n.s;
          break;
        }
        case 'X': out = new DOMException(n.m, n.n); break;
        case 'V': {
          const buffer = value(n.b, d);
          const C = n.c === 'DataView' ? DataView : ({ Int8Array, Uint8Array, Uint8ClampedArray, Int16Array, Uint16Array, Int32Array, Uint32Array, Float32Array, Float64Array, BigInt64Array, BigUint64Array })[n.c] || Uint8Array;
          out = new C(buffer, n.o, n.l);
          break;
        }
        case 'F': {
          const b = new Blob([bytesOf(n.d)], { type: n.y });
          out = n.f !== undefined ? new File([b], n.f, { type: n.y, lastModified: n.lm }) : b;
          break;
        }
        case 'P': out = importPort(String(n.id)); ports.push(out); break;
        case 'K': out = claimCryptoKey(String(n.s), String(n.h)); break;
        // The canvas's objects and a Module, made here of what the sending realm's bridge wrote (0864-canvas.js's).
        case 'G': out = newImageData(n.w, n.h, 'postMessage', pixelsOf(n)); break;
        case 'I': out = makeImageBitmap(pixelsOf(n), n.w, n.h, n.c === 1); break;
        case 'C': out = adoptOffscreen(n.w, n.h, n.p ? String(n.p) : null); break;
        case 'Y':
          if (!wasmClone) throw fail('DataCloneError', 'A WebAssembly.Module could not be cloned: this engine has no WebAssembly.');
          out = wasmClone.claim(String(n.s));
          if (out === undefined) throw fail('DataCloneError', 'A malformed message.');
          break;
        default: throw fail('DataCloneError', 'A malformed message.');
      }
      made.set(n.i, out);
      return out;
    };
    return { data: value(head.v, 0), ports, kind: head.k, error: head.e };
  }

  // ---- Native message ports (ports.rs): a port whose peer is in another realm. ----
  const nativePorts = new Map(); // native id -> what receives its messages: a MessagePort, a Worker, the worker's scope
  // A port of this realm about to leave it with a message: its native id (made now for a port entangled in this realm,
  // its partner then a native port too); the port itself is neutered.
  function exportPort(port) {
    const s = portState.get(port);
    if (s.detached) throw fail('DataCloneError', 'A MessagePort was already transferred.');
    let id = s.native;
    if (id) nativePorts.delete(id);
    else {
      const [mine, theirs] = hostJson('lily.port.pair');
      id = mine;
      const other = s.other;
      if (other) {
        const os = portState.get(other);
        os.other = null;
        os.native = theirs;
        nativePorts.set(theirs, other);
      } else hostCall('lily.port.close', theirs);
    }
    s.detached = true; s.closed = true; s.other = null; s.native = null;
    return id;
  }
  // A port of another realm's that this realm now has (a message brought it).
  function importPort(id) {
    allowConstruct++;
    let p;
    try { p = new MessagePort(); } finally { allowConstruct--; }
    portState.get(p).native = id;
    nativePorts.set(id, p);
    return p;
  }
  // A message to the peer of native port `from`.
  function postNative(from, message, transfer, extra) {
    const { head, body, ports, commit, abort } = serializeMessage(message, transfer);
    const h = extra ? JSON.stringify(Object.assign(JSON.parse(head), extra)) : head;
    try {
      hostCall('lily.port.post', JSON.stringify({ from, transfer: ports }) + '\n' + h + '\n' + body);
    } catch (e) {
      abort();
      throw e;
    }
    commit();
  }
  sendNative = postNative;
  closeNative = (id) => { nativePorts.delete(id); try { hostCall('lily.port.close', id); } catch { /* gone */ } };
  // What waits for this realm's native ports, as tasks (at each pump: 07-window.js).
  portPoll = () => {
    if (!nativePorts.size) return;
    const r = hostCall('lily.port.take');
    if (!r) return;
    const nl = r.indexOf('\n');
    const list = JSON.parse(r.slice(0, nl));
    let at = nl + 1;
    for (const [to, , length] of list) {
      const text = r.slice(at, at + length);
      at += length;
      const target = nativePorts.get(to);
      if (!target) continue;
      // An OffscreenCanvas's frame, shown at once (no script of the page runs for it): a message the drawing realm
      // posted after drawing finds the placeholder showing what it drew.
      if (frameSinks.has(target)) {
        try { receive(target, deserializeMessage(text)); } catch { /* a malformed frame: dropped */ }
        continue;
      }
      let m;
      try { m = deserializeMessage(text); } catch {
        queueTask(() => fireEvent(target, new MessageEvent('messageerror', { data: null })));
        continue;
      }
      if (target instanceof MessagePort) { queueTask(() => deliverPort(target, m.data, m.ports)); continue; }
      const task = () => receive(target, m);
      task.lilyMessage = true;
      queueTask(task);
    }
  };
  portsPending = () => nativePorts.size > 0 && hostCall('lily.port.pending') !== '0';
  // A message for a Worker (from its scope) or for the worker's scope (from its Worker).
  const receivers = new WeakMap(); // Worker or scope -> (message) => void
  function receive(target, m) {
    const r = receivers.get(target);
    if (r) r(m);
  }
  // The frames of an OffscreenCanvas transferred to another realm, for the canvas element of this realm it shows in
  // (its placeholder): a native port pair, `theirs` going with the OffscreenCanvas. What arrives on `mine` is
  // [width, height, clean, pixels], written by the drawing realm's bridge (0864-canvas.js's takeCanvases), and becomes
  // the placeholder's bitmap as it is taken (portPoll); anything else is dropped, a frame not said clean is tainted.
  const frameSinks = new WeakSet();
  function showFramesOf(record) {
    const [mine, theirs] = hostJson('lily.port.pair');
    const sink = Object.create(null);
    frameSinks.add(sink);
    nativePorts.set(mine, sink);
    receivers.set(sink, (m) => {
      const d = m.data;
      if (!Array.isArray(d) || d.length !== 4) return;
      const w = d[0], h = d[1], px = d[3];
      if (!Number.isInteger(w) || !Number.isInteger(h) || w <= 0 || h <= 0 || !isUint8Clamped(px) || px.length !== w * h * 4) return;
      showFrame(record, w, h, d[2] === true, px);
    });
    return { mine, theirs };
  }

  // A script's text by its address: a blob: URL's own bytes, a data: URL, a file of the site through the host.
  function workerScriptText(href) {
    if (href.startsWith('blob:')) {
      const blob = blobURLs.get(href);
      return blob ? new TextDecoderImpl().decode(blobData.get(blob).bytes) : undefined;
    }
    if (href.startsWith('data:')) {
      const r = hostFetchData(href);
      return r ? new TextDecoderImpl().decode(r) : undefined;
    }
    const text = hostCall('script.load', sitePath(href));
    return typeof text === 'string' ? text : undefined;
  }
  function hostFetchData(href) {
    const m = /^data:([^,]*?)(;base64)?,(.*)$/s.exec(href);
    if (!m) return null;
    return m[2] ? Uint8Array.from(atobImpl(m[3]), (c) => c.charCodeAt(0)) : percentDecodeBytes(m[3]);
  }

  // ---- The Worker (in the realm that makes it). ----
  const workerJson = JSON.stringify; // on primitives only (taken at start-up)
  // A page lowered (a later load at an untrustworthy address): its workers follow it down, and theirs.
  function lowerWorkerRealms() {
    childRealms.each((entries) => { try { entries.__lily_insecure(); } catch { /* a worker gone wrong */ } }, true);
    for (const s of threadedWorkers) { try { hostCall('lily.worker.lower', s.handle); } catch { /* ended */ } }
  }
  // Workers on threads of their own (the bridge's workers.rs): each a world of its own, its messages through the native
  // ports, its requests to the host served by this realm's world. Asked once, at the first worker (not at start-up: the
  // bridge's first operation seals the host's declaration). LFJS_WORKER_THREADS=0: in realms of this world, as before.
  let threadedAnswer = null;
  const workerThreaded = () => {
    if (threadedAnswer === null) {
      try { threadedAnswer = hostCall('lily.worker.threads') === '1'; } catch { threadedAnswer = false; }
    }
    return threadedAnswer;
  };
  const threadedWorkers = new Set(); // the states of this realm's workers on threads, for lowerWorkerRealms
  const workerState = new WeakMap(); // Worker -> { port, closed, href }
  class Worker extends EventTarget {
    constructor(url, options = {}) {
      super();
      if (arguments.length === 0) throw new TypeError("Failed to construct 'Worker': 1 argument required, but only 0 present.");
      if (!newWorkerRealm && !workerThreaded()) throw fail('NotSupportedError', 'Workers are not available here.');
      const href = new URL(String(url), documentBaseURL(N.main())).href;
      const type = options && options.type === 'module' ? 'module' : 'classic';
      const name = options && options.name !== undefined ? String(options.name) : '';
      const [mine, theirs] = hostJson('lily.port.pair');
      hostCall('lily.port.give', theirs);
      const state = { port: mine, closed: false, href };
      workerState.set(this, state);
      nativePorts.set(mine, this);
      const worker = this;
      receivers.set(this, (m) => {
        if (state.closed) return;
        if (m.kind === 'error') {
          const e = m.error || {};
          fireEvent(worker, new ErrorEvent('error', { message: String(e.message || ''), filename: String(e.filename || href), lineno: e.lineno | 0, colno: e.colno | 0, cancelable: true }));
          return;
        }
        fireEvent(worker, new MessageEvent('message', { data: m.data, ports: m.ports }));
      });
      const failed = (e) => {
        hostCall('console', ['error', `Worker ${href}: ${e && (e.stack || e.message) || e}`]);
        fireEvent(worker, new ErrorEvent('error', { message: String(e && e.message || e), filename: href }));
      };
      queueTask(() => {
        if (state.closed) return;
        const source = workerScriptText(href);
        if (source === undefined) { failed(new Error(`${href} could not be loaded`)); return; }
        try {
          // Its secure context the page's, as Web Crypto decided it (076-crypto.js). The options written here, of
          // primitives: no toJSON of the page's is asked of anything.
          const options = '{"href":' + workerJson('' + href) + ',"name":' + workerJson('' + name) + ',"type":' + workerJson('' + type) +
            ',"port":' + workerJson('' + theirs) + ',"source":' + workerJson('' + source) + ',"viewport":[' + workerJson(+viewport[0]) + ',' +
            workerJson(+viewport[1]) + ',' + workerJson(+viewport[2]) + '],"secure":' + workerJson(pageSecureContext() === true) +
            ',"clock":' + workerJson(+clock) + '}';
          if (workerThreaded()) {
            // Its own world on its own thread: started there, with this clock.
            state.handle = hostCall('lily.worker.new', options);
            threadedWorkers.add(state);
            return;
          }
          const entries = newWorkerRealm(options);
          // Kept where no page code reaches them (07-window.js).
          childRealms.add(state, entries, true);
          entries.__lily_worker_start(String(clock));
        } catch (e) {
          // (A string only: nothing of the worker's realm is kept from it.)
          failed(new Error(String(e && e.message || e)));
        }
      });
    }
    postMessage(message, transfer) {
      const s = workerState.get(this);
      if (s.closed) return;
      postNative(s.port, message, transfer);
    }
    terminate() {
      const s = workerState.get(this);
      if (s.closed) return;
      s.closed = true;
      if (s.handle) {
        threadedWorkers.delete(s);
        try { hostCall('lily.worker.terminate', s.handle); } catch { /* ended */ }
      } else childRealms.delete(s);
      closeNative(s.port);
    }
    get onmessage() { return handlerOf(this, 'message'); }
    set onmessage(v) { setHandler(this, 'message', v); }
    get onmessageerror() { return handlerOf(this, 'messageerror'); }
    set onmessageerror(v) { setHandler(this, 'messageerror', v); }
    get onerror() { return handlerOf(this, 'error'); }
    set onerror(v) { setHandler(this, 'error', v); }
  }

  // ---- The worker's scope (this realm is a worker's: workerOptions). ----
  // What a dedicated worker's global scope keeps of a window's: the engine's own globals and these, each this realm's own.
  const WORKER_SCOPE = new Set(['setTimeout', 'setInterval', 'clearTimeout', 'clearInterval', 'queueMicrotask', 'fetch',
    'Request', 'Response', 'Headers', 'URL', 'URLSearchParams', 'Blob', 'File', 'FileReader', 'TextEncoder', 'TextDecoder',
    'crypto', 'Crypto', 'SubtleCrypto', 'CryptoKey', 'performance', 'structuredClone', 'atob', 'btoa', 'MessageChannel', 'MessagePort', 'MessageEvent', 'Event',
    'EventTarget', 'ErrorEvent', 'CustomEvent', 'AbortController', 'AbortSignal', 'DOMException', 'XMLHttpRequest',
    'ReadableStream', 'WritableStream', 'TransformStream', 'BroadcastChannel', 'navigator', 'indexedDB', 'caches',
    'TextEncoderStream', 'TextDecoderStream', 'CompressionStream', 'DecompressionStream', 'FormData', 'ImageData',
    'OffscreenCanvas', 'OffscreenCanvasRenderingContext2D', 'ImageBitmap', 'createImageBitmap', 'CanvasGradient', 'CanvasPattern',
    'Path2D', 'TextMetrics', 'WebSocket', 'requestAnimationFrame', 'cancelAnimationFrame', 'console', 'Worker', 'reportError',
    'PromiseRejectionEvent', 'ProgressEvent', 'CloseEvent', 'DOMParser', 'origin', 'isSecureContext',
    'addEventListener', 'removeEventListener', 'dispatchEvent']);
  function workerEntries() {
    return {
      // The scope made and its script run, the realm that made it giving its clock.
      __lily_worker_start(now) {
        const o = workerOptions;
        hostFunctions.__lily_load(JSON.stringify({ href: o.href, name: o.name, viewport: o.viewport || [0, 0, 1], secureContext: o.secure === true }));
        if (+now > clock) clock = +now;
        hostCall('lily.port.adopt', o.port);
        const scope = G;
        nativePorts.set(o.port, scope);
        let closed = false;
        receivers.set(scope, (m) => { if (!closed) fireEvent(scope, new MessageEvent('message', { data: m.data, ports: m.ports })); });
        // A window's own globals go: a worker has no document, no window, no host's files, no clipboard, no opener.
        const keep = (k) => (engineGlobals && engineGlobals.has(k)) || WORKER_SCOPE.has(k);
        for (const k of Object.getOwnPropertyNames(G)) {
          if (keep(k)) continue;
          try { delete G[k]; } catch { /* not configurable */ }
          if (k in G) try { Object.defineProperty(G, k, { value: undefined, configurable: true, writable: true }); } catch { /* kept */ }
        }
        // Its navigator: a WorkerNavigator's (no clipboard, no activation).
        const nav = {};
        for (const k of ['userAgent', 'appName', 'appCodeName', 'appVersion', 'product', 'platform', 'language', 'languages', 'onLine', 'hardwareConcurrency', 'deviceMemory', 'storage', 'userAgentData']) {
          if (navigator && navigator[k] !== undefined) nav[k] = navigator[k];
        }
        Object.defineProperty(G, 'navigator', { value: Object.freeze(nav), configurable: true, writable: false });
        const u = new URL(o.href);
        const location = Object.freeze(Object.assign(Object.create(null), {
          href: u.href, origin: u.origin, protocol: u.protocol, host: u.host, hostname: u.hostname, port: u.port, pathname: u.pathname, search: u.search, hash: u.hash,
          toString: () => u.href,
        }));
        const own = (k, value) => Object.defineProperty(G, k, { value, configurable: true, writable: true, enumerable: true });
        own('self', G);
        own('name', o.name || '');
        own('location', location);
        // (What its OffscreenCanvases drew before the message goes first: on a thread of its own, the page could take the
        // message before the frames the worker sends at the end of its turn.)
        own('postMessage', (message, transfer) => { if (!closed) { takeCanvases(); postNative(o.port, message, transfer); } });
        // (On a thread of its own, the thread ends after this turn.)
        own('close', () => { closed = true; try { hostCall('lily.worker.close'); } catch { /* in the page's world */ } });
        own('importScripts', (...urls) => {
          for (const x of urls) {
            const href = new URL(String(x), o.href).href;
            const text = workerScriptText(href);
            if (text === undefined) throw fail('NetworkError', `${href} could not be loaded.`);
            evalScript(text, href, false);
          }
        });
        for (const type of ['message', 'messageerror']) {
          Object.defineProperty(G, 'on' + type, { get: () => handlerOf(scope, type), set: (v) => setHandler(scope, type, v), configurable: true });
        }
        // Its uncaught errors are told to its Worker too (an error event there), unless its own handler took them.
        G.addEventListener('error', (e) => {
          if (e.defaultPrevented || closed) return;
          try { postNative(o.port, null, undefined, { k: 'error', e: { message: e.message, filename: e.filename, lineno: e.lineno, colno: e.colno } }); } catch { /* the page is gone */ }
        });
        const failed = (e) => {
          hostCall('console', ['error', `Worker ${o.href}: ${e && (e.stack || e.message) || e}`]);
          try { postNative(o.port, null, undefined, { k: 'error', e: { message: String(e && e.message || e), filename: o.href } }); } catch { /* gone */ }
        };
        try {
          const r = evalScript(o.source, o.href, o.type === 'module');
          if (r && typeof r.then === 'function') r.then(undefined, failed);
        } catch (e) {
          failed(e);
        }
        takeCanvases();
        return '';
      },
      // A turn of its event loop, then the frames of the OffscreenCanvases it drew into sent to the canvas elements they
      // show in (0864-canvas.js): a worker has no host of its own to give them to.
      __lily_pump(text) {
        const next = pump(+text || 0);
        takeCanvases();
        return next;
      },
      // Its page lowered to an untrustworthy address (076-crypto.js): so is this realm, and its own workers.
      __lily_insecure() {
        lowerSecureContext();
        lowerWorkerRealms();
        return '';
      },
    };
  }
