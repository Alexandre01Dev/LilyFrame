  // ---- Workers: a dedicated worker's global scope in a realm of its own (no DOM: __lily_new_worker_realm), run on
  // this realm's event loop (tasks and timers interleaved with the page's, not in parallel). Its scope is made here:
  // postMessage, onmessage, importScripts, close, location, and the page's own fetch, timers, encoders, URL, Blob,
  // MessageChannel... A message is cloned into the realm that receives it (its ArrayBuffers, arrays and objects that
  // realm's), what the transfer list names passed as itself (a MessagePort), so instanceof holds on both sides. ----

  // A value cloned with the receiving realm's constructors (its global `realm`); `memory` maps what is already done,
  // and what is transferred to itself.
  function cloneInto(value, realm, memory) {
    if (value === null || (typeof value !== 'object' && typeof value !== 'function')) {
      if (typeof value === 'symbol') throw fail('DataCloneError', 'A symbol could not be cloned.');
      return value;
    }
    if (memory.has(value)) return memory.get(value);
    if (typeof value === 'function') throw fail('DataCloneError', `${value.name || 'A function'} could not be cloned.`);
    if (value instanceof MessagePort) throw fail('DataCloneError', 'A MessagePort could not be cloned without being transferred.');
    const R = realm;
    const tag = Object.prototype.toString.call(value);
    let out;
    switch (tag) {
      case '[object ArrayBuffer]': {
        out = new R.ArrayBuffer(value.byteLength);
        new R.Uint8Array(out).set(new Uint8Array(value));
        break;
      }
      case '[object Array]': {
        out = new R.Array(value.length);
        memory.set(value, out);
        for (const k of Object.keys(value)) out[k] = cloneInto(value[k], realm, memory);
        return out;
      }
      case '[object Map]': {
        out = new R.Map();
        memory.set(value, out);
        for (const [k, v] of value) out.set(cloneInto(k, realm, memory), cloneInto(v, realm, memory));
        return out;
      }
      case '[object Set]': {
        out = new R.Set();
        memory.set(value, out);
        for (const v of value) out.add(cloneInto(v, realm, memory));
        return out;
      }
      case '[object Date]': out = new R.Date(value.getTime()); break;
      case '[object RegExp]': out = new R.RegExp(value.source, value.flags); break;
      case '[object Boolean]': case '[object Number]': case '[object String]': case '[object BigInt]':
        out = R.Object(value.valueOf()); break;
      case '[object Error]': {
        const C = R[value.name] && typeof R[value.name] === 'function' ? R[value.name] : R.Error;
        out = new C(value.message);
        if (value.stack) out.stack = value.stack;
        break;
      }
      default:
        if (ArrayBuffer.isView(value) || (R.ArrayBuffer && R.ArrayBuffer.isView(value))) {
          const buffer = cloneInto(value.buffer, realm, memory);
          const name = value.constructor && value.constructor.name;
          out = name === 'DataView' ? new R.DataView(buffer, value.byteOffset, value.byteLength)
            : new (R[name] || R.Uint8Array)(buffer, value.byteOffset, value.length);
          break;
        }
        if (value instanceof Blob || value instanceof DOMException || imageDataSlots.has(value) || bitmapSlots.has(value)) { out = structuredCloneValue(value); break; }
        if (offscreenSlots.has(value)) throw fail('DataCloneError', 'An OffscreenCanvas could not be cloned because it was not transferred.');
        if (tag === '[object WebAssembly.Module]') {
          // (one compiled module, a Module object of the receiving realm's: V8 bridge only)
          if (typeof R.__lily_wasm_adopt !== 'function') throw fail('DataCloneError', 'A WebAssembly.Module could not be cloned.');
          out = R.__lily_wasm_adopt(value);
          break;
        }
        if (tag !== '[object Object]') throw fail('DataCloneError', `${tag} could not be cloned.`);
        out = new R.Object();
        memory.set(value, out);
        for (const k of Object.keys(value)) out[k] = cloneInto(value[k], realm, memory);
        return out;
    }
    memory.set(value, out);
    return out;
  }
  // A message for the realm whose global is `realm`: { data, ports }; the ports transferred now belong to that realm.
  messageInto = (message, transfer, realm) => {
    const list = transfer && typeof transfer === 'object' && !Array.isArray(transfer) && transfer.transfer ? transfer.transfer : transfer;
    const memory = new Map();
    const ports = [];
    // (A port passes as itself; an ArrayBuffer is copied into the receiving realm all the same: realms cannot share one.)
    for (const t of list || []) {
      if (t instanceof MessagePort) { memory.set(t, t); ports.push(t); portRealm(t, realm); }
      // An OffscreenCanvas (the placeholder canvas it shows in goes on showing it) and an ImageBitmap move.
      else if (offscreenSlots.has(t)) memory.set(t, transferOffscreen(t));
      else if (bitmapSlots.has(t)) memory.set(t, cloneBitmap(t, true));
    }
    return { data: cloneInto(message, realm, memory), ports };
  };

  const workerState = new WeakMap(); // Worker -> { global, scope, closed, href }
  // What a worker's global scope shares with the page (the same objects: they work across realms).
  const WORKER_SHARED = ['setTimeout', 'setInterval', 'clearTimeout', 'clearInterval', 'queueMicrotask', 'fetch',
    'Request', 'Response', 'Headers', 'URL', 'URLSearchParams', 'Blob', 'File', 'FileReader', 'TextEncoder', 'TextDecoder',
    'crypto', 'performance', 'structuredClone', 'atob', 'btoa', 'MessageChannel', 'MessagePort', 'MessageEvent', 'Event',
    'EventTarget', 'ErrorEvent', 'CustomEvent', 'AbortController', 'AbortSignal', 'DOMException', 'XMLHttpRequest',
    'ReadableStream', 'WritableStream', 'TransformStream', 'BroadcastChannel', 'navigator', 'indexedDB', 'caches',
    'TextEncoderStream', 'TextDecoderStream', 'CompressionStream', 'DecompressionStream', 'FormData', 'ImageData',
    'OffscreenCanvas', 'OffscreenCanvasRenderingContext2D', 'ImageBitmap', 'createImageBitmap', 'CanvasGradient', 'CanvasPattern',
    'Path2D', 'TextMetrics', 'WebSocket', 'requestAnimationFrame', 'cancelAnimationFrame'];

  // A script's text by its address: a blob: URL's own bytes, a file of the site through the host.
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

  // The worker's global scope on `global` (its realm's global object), for `worker`.
  function makeWorkerScope(worker, state, name) {
    const g = state.global;
    const scope = new EventTarget();
    state.scope = scope;
    for (const k of WORKER_SHARED) if (G[k] !== undefined && g[k] === undefined) g[k] = G[k];
    // Its own console (a worker may replace its methods: VS Code's extension host sends its logs to the page, whose console
    // would then send them back) and the page's performance (the engine's own has no marks).
    // What the worker puts in place of a method still runs, and the host still prints the line (an extension host's logs
    // otherwise go only to its output channel).
    g.console = Object.create(null);
    for (const k of Object.keys(console)) {
      if (typeof console[k] !== 'function') continue;
      let replaced = null;
      const own = (...args) => { console[k](...args); if (replaced) replaced(...args); };
      Object.defineProperty(g.console, k, { get: () => own, set: (f) => { replaced = typeof f === 'function' ? f : null; }, enumerable: true, configurable: true });
    }
    g.performance = G.performance;
    g.Worker = Worker;
    // The module loader asks the realm that imports for these (resolving, sources, import.meta.url): the page's.
    for (const k of ['__lily_resolve', '__lily_module_source', '__lily_module_url']) {
      if (G[k]) Object.defineProperty(g, k, { value: G[k], configurable: true, writable: false, enumerable: false });
    }
    // Its own channels: their ports are used in the worker (what they receive is its realm's).
    g.MessageChannel = class MessageChannel extends G.MessageChannel {
      constructor() { super(); portRealm(this.port1, g); portRealm(this.port2, g); }
    };
    g.self = g;
    g.name = name;
    g.location = Object.freeze(Object.assign(Object.create(null), (() => {
      const u = new URL(state.href);
      return { href: u.href, origin: u.origin, protocol: u.protocol, host: u.host, hostname: u.hostname, port: u.port, pathname: u.pathname, search: u.search, hash: u.hash, toString: () => u.href };
    })()));
    g.addEventListener = (type, listener, options) => scope.addEventListener(type, listener, options);
    g.removeEventListener = (type, listener, options) => scope.removeEventListener(type, listener, options);
    g.dispatchEvent = (event) => scope.dispatchEvent(event);
    for (const type of ['message', 'messageerror', 'error']) {
      Object.defineProperty(g, 'on' + type, { get: () => handlerOf(scope, type), set: (v) => setHandler(scope, type, v), configurable: true });
    }
    g.postMessage = (message, transfer) => {
      if (state.closed) return;
      const { data, ports } = messageInto(message, transfer, G);
      queueTask(() => { if (!state.closed) fireEvent(worker, new MessageEvent('message', { data, ports })); });
    };
    g.close = () => { state.closed = true; };
    g.importScripts = (...urls) => {
      for (const u of urls) {
        const href = new URL(String(u), state.href).href;
        const text = workerScriptText(href);
        if (text === undefined) throw fail('NetworkError', `${href} could not be loaded.`);
        g.__lily_eval(text, href, false);
      }
    };
  }

  class Worker extends EventTarget {
    constructor(url, options = {}) {
      super();
      if (arguments.length === 0) throw new TypeError("Failed to construct 'Worker': 1 argument required, but only 0 present.");
      if (!newWorkerRealm) throw fail('NotSupportedError', 'Workers are not available here.');
      const href = new URL(String(url), documentBaseURL(N.main())).href;
      const type = options && options.type === 'module' ? 'module' : 'classic';
      const state = { global: newWorkerRealm(), scope: null, closed: false, href };
      workerState.set(this, state);
      makeWorkerScope(this, state, options && options.name !== undefined ? String(options.name) : '');
      const worker = this;
      const failed = (e) => {
        hostCall('console', ['error', `Worker ${href}: ${e && (e.stack || e.message) || e}`]);
        fireEvent(worker, new ErrorEvent('error', { message: String(e && e.message || e), error: e, filename: href }));
      };
      queueTask(() => {
        if (state.closed) return;
        const text = workerScriptText(href);
        if (text === undefined) { failed(new Error(`${href} could not be loaded`)); return; }
        try {
          const r = state.global.__lily_eval(text, href, type === 'module');
          if (r && typeof r.then === 'function') r.then(undefined, failed);
        } catch (e) {
          failed(e);
        }
      });
    }
    postMessage(message, transfer) {
      const s = workerState.get(this);
      if (s.closed) return;
      const { data, ports } = messageInto(message, transfer, s.global);
      queueTask(() => { if (!s.closed) fireEvent(s.scope, new MessageEvent('message', { data, ports })); });
    }
    terminate() { workerState.get(this).closed = true; }
    get onmessage() { return handlerOf(this, 'message'); }
    set onmessage(v) { setHandler(this, 'message', v); }
    get onmessageerror() { return handlerOf(this, 'messageerror'); }
    set onmessageerror(v) { setHandler(this, 'messageerror', v); }
    get onerror() { return handlerOf(this, 'error'); }
    set onerror(v) { setHandler(this, 'error', v); }
  }
