'use strict';
// The renderer's side of the Electron API, run in the page before its own scripts (FrogLight evaluates it between the
// document's load and its scripts: lilyframe-host's `Scripts::start_with_preload`).
//
// `unboundElectronRenderer` is never called in Node: its source text is put in the window's preload (preload.cjs), with
// the codec's and the window's INIT. It takes the page's `lilyframe` object first (so the page's own scripts find none),
// reaches the main process through its built-in `electron` plugin, and gives the app's preload what a sandboxed
// Electron preload has: `require('electron')` (ipcRenderer, contextBridge, webFrame, webUtils, crashReporter,
// nativeImage), `require('events' | 'timers' | 'url')`, `process`, setImmediate and clearImmediate.
//
// LilyFrame has no isolated worlds: the preload runs in the page's realm, and `contextBridge.exposeInMainWorld` defines
// the API on the page's window as it is (docs/electron-compat.md: contextIsolation is emulated, not enforced).

function unboundElectronRenderer(unboundCodec, init, unboundBridge) {
  'use strict';
  const G = globalThis;
  const lf = G.lilyframe;
  const plugin = lf && lf.plugins && lf.plugins.electron;
  if (!plugin) throw new Error('unbound-electron: this window has no link to its main process (the electron plugin)');
  const codec = unboundCodec({ encode: (bytes) => plugin.toBase64(bytes), decode: (text) => plugin.fromBase64(text) });

  // ---- A small EventEmitter (Node's surface), for ipcRenderer, process and require('events'). ----
  class EventEmitter {
    constructor() {
      Object.defineProperty(this, '_unboundEvents', { value: new Map(), enumerable: false });
    }
    _list(name) {
      let l = this._unboundEvents.get(name);
      if (!l) this._unboundEvents.set(name, (l = []));
      return l;
    }
    on(name, fn) {
      this._list(name).push({ fn, once: false });
      return this;
    }
    addListener(name, fn) {
      return this.on(name, fn);
    }
    prependListener(name, fn) {
      this._list(name).unshift({ fn, once: false });
      return this;
    }
    once(name, fn) {
      this._list(name).push({ fn, once: true });
      return this;
    }
    off(name, fn) {
      const l = this._unboundEvents.get(name);
      if (l) {
        const i = l.findIndex((e) => e.fn === fn);
        if (i >= 0) l.splice(i, 1);
      }
      return this;
    }
    removeListener(name, fn) {
      return this.off(name, fn);
    }
    removeAllListeners(name) {
      if (name === undefined) this._unboundEvents.clear();
      else this._unboundEvents.delete(name);
      return this;
    }
    listeners(name) {
      return (this._unboundEvents.get(name) || []).map((e) => e.fn);
    }
    listenerCount(name) {
      return (this._unboundEvents.get(name) || []).length;
    }
    eventNames() {
      return [...this._unboundEvents.keys()].filter((k) => this._unboundEvents.get(k).length);
    }
    setMaxListeners() {
      return this;
    }
    getMaxListeners() {
      return 0;
    }
    emit(name, ...args) {
      const l = this._unboundEvents.get(name);
      if (!l || l.length === 0) {
        if (name === 'error') throw args[0] instanceof Error ? args[0] : new Error(String(args[0]));
        return false;
      }
      for (const e of l.slice()) {
        if (e.once) this.off(name, e.fn);
        try {
          e.fn.apply(this, args);
        } catch (err) {
          console.error(err);
        }
      }
      return true;
    }
  }
  EventEmitter.EventEmitter = EventEmitter;
  EventEmitter.default = EventEmitter;

  const post = (msg) => plugin.call('send', JSON.stringify(msg));
  const setImmediate = (fn, ...args) => G.setTimeout(() => fn(...args), 0);

  // ---- What a preload run in the main process (a non-sandboxed one) exposed: renderer/bridge.cjs. ----
  const bridge = unboundBridge
    ? unboundBridge(codec, 'p', {
        post,
        call: (id, a) => {
          const answer = JSON.parse(plugin.call('sendSync', JSON.stringify({ t: 'bridge-call', id, a })) || '{}');
          if (answer.error) throw new Error(`contextBridge: ${answer.error}`);
          return answer;
        },
      })
    : null;
  const exposeRemote = (key, value) => {
    if (Object.prototype.hasOwnProperty.call(G, key)) {
      console.error(`contextBridge: Cannot bind an API on top of an existing property on the window object (${key})`);
      return;
    }
    Object.defineProperty(G, key, { value: bridge.decode(value), enumerable: true, configurable: false, writable: false });
  };
  const clearImmediate = (id) => G.clearTimeout(id);

  // ---- MessagePorts: a page port bridged to the main process by an id. ----
  // A port the main process sends (`webContents.postMessage`): a MessageChannel here, its port1 bound to the id, its
  // port2 given to the page. A port the page sends (`ipcRenderer.postMessage`): bound itself. What arrives at a bound
  // port goes to the main process; what the main process posts for its id is posted from it.
  const ports = new Map();
  let nextPort = 1;
  const bind = (id, endpoint) => {
    ports.set(id, endpoint);
    endpoint.onmessage = (e) => {
      post({ t: 'port', p: id, m: codec.encode(e.data), ports: (e.ports || []).map(adopt) });
    };
  };
  const open = (id) => {
    const channel = new G.MessageChannel();
    bind(id, channel.port1);
    return channel.port2;
  };
  const adopt = (port) => {
    if (!port || typeof port.postMessage !== 'function') throw new TypeError('unbound-electron: only MessagePorts can be transferred');
    const id = `r${nextPort++}`;
    bind(id, port);
    return id;
  };

  // ---- ipcRenderer ----
  const ipcRenderer = new EventEmitter();
  const invokes = new Map();
  let nextInvoke = 1;
  ipcRenderer.send = (channel, ...args) => {
    post({ t: 'send', ch: String(channel), a: codec.encodeArgs(args) });
  };
  ipcRenderer.invoke = (channel, ...args) =>
    new Promise((resolve, reject) => {
      const id = nextInvoke++;
      invokes.set(id, { resolve, reject, channel: String(channel) });
      post({ t: 'invoke', id, ch: String(channel), a: codec.encodeArgs(args) });
    });
  ipcRenderer.sendSync = (channel, ...args) => {
    const text = plugin.call('sendSync', JSON.stringify({ t: 'sendSync', ch: String(channel), a: codec.encodeArgs(args) }));
    const answer = JSON.parse(text || '{}');
    if (answer.error) throw new Error(answer.error);
    return codec.decode(answer.v);
  };
  ipcRenderer.postMessage = (channel, message, transfer) => {
    post({ t: 'post', ch: String(channel), m: codec.encode(message), ports: (transfer || []).map(adopt) });
  };
  ipcRenderer.sendTo = (webContentsId, channel, ...args) => {
    post({ t: 'sendTo', to: webContentsId, ch: String(channel), a: codec.encodeArgs(args) });
  };
  ipcRenderer.sendToHost = (channel, ...args) => {
    post({ t: 'send', ch: String(channel), a: codec.encodeArgs(args), host: true });
  };

  // ---- webFrame ----
  let zoomLevel = typeof init.zoomLevel === 'number' ? init.zoomLevel : 0;
  const insertedCss = new Map();
  let nextCss = 1;
  const webFrame = {
    setZoomLevel(level) {
      zoomLevel = Number(level) || 0;
      plugin.call('window', JSON.stringify({ op: 'setZoomLevel', level: zoomLevel }));
      post({ t: 'zoom', level: zoomLevel });
    },
    getZoomLevel: () => zoomLevel,
    setZoomFactor(factor) {
      if (factor > 0) webFrame.setZoomLevel(Math.log(factor) / Math.log(1.2));
    },
    getZoomFactor: () => Math.pow(1.2, zoomLevel),
    setVisualZoomLevelLimits() {},
    setSpellCheckProvider() {},
    isWordMisspelled: () => false,
    getWordSuggestions: () => [],
    insertCSS(css) {
      const key = `unbound-css-${nextCss++}`;
      const add = () => {
        const style = G.document.createElement('style');
        style.textContent = String(css);
        (G.document.head || G.document.documentElement).appendChild(style);
        insertedCss.set(key, style);
      };
      if (G.document.head || G.document.documentElement) add();
      else G.document.addEventListener('DOMContentLoaded', add, { once: true });
      return key;
    },
    removeInsertedCSS(key) {
      const style = insertedCss.get(key);
      if (style) style.remove();
      insertedCss.delete(key);
    },
    insertText(text) {
      if (typeof G.document.execCommand === 'function') G.document.execCommand('insertText', false, String(text));
    },
    executeJavaScript(code, _userGesture, callback) {
      const p = Promise.resolve().then(() => (0, G.eval)(String(code)));
      if (typeof callback === 'function') p.then((r) => callback(r, undefined), (e) => callback(undefined, e));
      return p;
    },
    executeJavaScriptInIsolatedWorld(_worldId, scripts) {
      return Promise.all((scripts || []).map((s) => Promise.resolve().then(() => (0, G.eval)(String(s.code)))));
    },
    setIsolatedWorldInfo() {},
    getResourceUsage() {
      const z = { count: 0, size: 0, liveSize: 0 };
      return { images: z, scripts: z, cssStyleSheets: z, xslStyleSheets: z, fonts: z, other: z };
    },
    clearCache() {},
    routingId: 1,
    frameToken: 'unbound-main-frame',
    parent: null,
    firstChild: null,
    nextSibling: null,
    opener: null,
    getFrameForSelector: () => null,
    findFrameByName: () => null,
    findFrameByRoutingId: () => null,
    findFrameByToken: () => null,
  };
  Object.defineProperty(webFrame, 'top', { get: () => webFrame });

  // ---- contextBridge ----
  const contextBridge = {
    exposeInMainWorld(key, api) {
      if (typeof key !== 'string' || key === '') throw new TypeError('contextBridge: the key must be a string');
      if (Object.prototype.hasOwnProperty.call(G, key)) {
        throw new Error('Cannot bind an API on top of an existing property on the window object');
      }
      Object.defineProperty(G, key, { value: api, enumerable: true, configurable: false, writable: false });
    },
    exposeInIsolatedWorld(_worldId, key, api) {
      contextBridge.exposeInMainWorld(key, api);
    },
    executeInMainWorld({ func, args } = {}) {
      return func(...(args || []));
    },
  };

  const webUtils = {
    getPathForFile: (file) => (file && (file.path || file.unboundPath)) || '',
  };
  const crashReporter = {
    addExtraParameter() {},
    removeExtraParameter() {},
    getParameters: () => ({}),
  };
  const nativeImage = {
    createEmpty: () => ({ isEmpty: () => true, toDataURL: () => '', getSize: () => ({ width: 0, height: 0 }) }),
    createFromDataURL: (url) => ({ isEmpty: () => !url, toDataURL: () => String(url), getSize: () => ({ width: 0, height: 0 }) }),
  };

  // ---- process (a sandboxed renderer's) ----
  const proc = new EventEmitter();
  const started = Date.now();
  Object.assign(proc, {
    type: 'renderer',
    platform: init.platform,
    arch: init.arch,
    versions: Object.freeze({ ...(init.versions || {}) }),
    env: { ...(init.env || {}) },
    argv: (init.argv || []).slice(),
    execArgv: [],
    execPath: init.execPath || '',
    pid: init.pid || 0,
    ppid: init.ppid || 0,
    title: 'unbound-electron renderer',
    sandboxed: true,
    contextIsolated: init.contextIsolation !== false,
    isMainFrame: true,
    cwd: () => init.cwd || '/',
    uptime: () => (Date.now() - started) / 1000,
    nextTick: (fn, ...args) => queueMicrotask(() => fn(...args)),
    hrtime: Object.assign(
      (prev) => {
        const ns = Math.round((G.performance ? G.performance.now() : Date.now()) * 1e6);
        let s = Math.floor(ns / 1e9);
        let n = ns % 1e9;
        if (prev) {
          s -= prev[0];
          n -= prev[1];
          if (n < 0) {
            s -= 1;
            n += 1e9;
          }
        }
        return [s, n];
      },
      { bigint: () => BigInt(Math.round((G.performance ? G.performance.now() : Date.now()) * 1e6)) },
    ),
    getProcessMemoryInfo: () => Promise.resolve({ private: 0, residentSet: 0, shared: 0 }),
    getSystemMemoryInfo: () => ({ total: init.totalMemoryKB || 0, free: init.freeMemoryKB || 0 }),
    getHeapStatistics: () => ({
      totalHeapSize: 0, totalHeapSizeExecutable: 0, totalPhysicalSize: 0, totalAvailableSize: 0, usedHeapSize: 0,
      heapSizeLimit: 0, mallocedMemory: 0, peakMallocedMemory: 0, doesZapGarbage: false,
    }),
    getBlinkMemoryInfo: () => ({ allocated: 0, total: 0 }),
    getCPUUsage: () => ({ percentCPUUsage: 0, cumulativeCPUUsage: 0, idleWakeupsPerSecond: 0 }),
    getCreationTime: () => started,
    getSystemVersion: () => init.systemVersion || '',
    crash() {},
    hang() {},
  });

  const electron = Object.freeze({ ipcRenderer, contextBridge, webFrame, webUtils, crashReporter, nativeImage });
  const modules = {
    __proto__: null,
    electron,
    'electron/renderer': electron,
    events: EventEmitter,
    'node:events': EventEmitter,
    timers: { setTimeout: G.setTimeout, clearTimeout: G.clearTimeout, setInterval: G.setInterval, clearInterval: G.clearInterval, setImmediate, clearImmediate },
    url: { URL: G.URL, URLSearchParams: G.URLSearchParams },
  };
  modules['node:timers'] = modules.timers;
  modules['node:url'] = modules.url;
  const require = (name) => {
    if (name in modules) return modules[name];
    const e = new Error(`module not found: ${name} (a sandboxed preload has electron, events, timers and url)`);
    e.code = 'MODULE_NOT_FOUND';
    throw e;
  };

  // ---- What the main process sends the page. ----
  const invokeError = (channel, e) => {
    const err = codec.decode(e);
    const text = err instanceof Error ? err.message : String(err);
    return new Error(`Error invoking remote method '${channel}': ${text}`);
  };
  const deliver = (msg) => {
    switch (msg && msg.t) {
      case 'send': {
        const event = { sender: ipcRenderer, senderId: msg.from || 0, ports: (msg.ports || []).map(open) };
        ipcRenderer.emit(msg.ch, event, ...codec.decodeArgs(msg.a));
        break;
      }
      case 'invoke-result': {
        const p = invokes.get(msg.id);
        if (!p) break;
        invokes.delete(msg.id);
        if (msg.ok) p.resolve(codec.decode(msg.v));
        else p.reject(invokeError(p.channel, msg.e));
        break;
      }
      case 'port': {
        const port = ports.get(msg.p);
        if (port) port.postMessage(codec.decode(msg.m), (msg.ports || []).map(open));
        break;
      }
      case 'port-close': {
        const port = ports.get(msg.p);
        if (port) port.close();
        ports.delete(msg.p);
        break;
      }
      case 'zoom':
        zoomLevel = Number(msg.level) || 0;
        break;
      case 'bridge-expose':
        if (bridge) exposeRemote(String(msg.key), msg.v);
        break;
      case 'bridge-settle':
      case 'bridge-callback':
        if (bridge) bridge.handle(msg);
        break;
      case 'exec': {
        Promise.resolve()
          .then(() => (0, G.eval)(String(msg.code)))
          .then(
            (v) => post({ t: 'exec-result', id: msg.id, ok: true, v: safeEncode(v) }),
            (e) => post({ t: 'exec-result', id: msg.id, ok: false, e: safeEncode(e instanceof Error ? e : new Error(String(e))) }),
          );
        break;
      }
    }
  };
  const safeEncode = (v) => {
    try {
      return codec.encode(v);
    } catch {
      return codec.encode(String(v));
    }
  };
  plugin.onEvent((batch) => {
    if (!Array.isArray(batch)) return;
    for (const msg of batch) {
      try {
        deliver(msg);
      } catch (e) {
        console.error(e);
      }
    }
  });

  return {
    electron,
    process: proc,
    /** Runs one of the app's preloads (its text wrapped in a function by preload.cjs). */
    runPreload(filename, fn) {
      const module = { exports: {}, filename, id: filename, loaded: false };
      const dirname = filename.replace(/[\\/][^\\/]*$/, '');
      try {
        fn.call(G, require, proc, module, module.exports, filename, dirname, G, setImmediate, clearImmediate);
        module.loaded = true;
      } catch (e) {
        console.error(`Unable to load preload script: ${filename}`);
        console.error(e);
        post({ t: 'preload-error', file: filename, e: safeEncode(e) });
      }
    },
    /** What a preload run in the main process exposed before the page's scripts (`value` encoded by its bridge). */
    exposeRemote,
    done() {
      post({ t: 'preloaded' });
    },
  };
}

module.exports = { unboundElectronRenderer };
