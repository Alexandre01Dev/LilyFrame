'use strict';
// A window's preloads that are not sandboxed (`webPreferences.sandbox: false`, or `nodeIntegration: true` without
// `sandbox: true`, with contextIsolation): Electron gives them Node, all of it. Here they run in the main process, in a
// scope of their own for each page the window loads (`NodePreload`), with:
//   - `require`: Node's modules (`fs`, `child_process`, `original-fs`, …, the app's own files, resolved from the
//     preload's folder), but `electron` is the renderer's (`ipcRenderer`, `contextBridge`, `webFrame`, `webUtils`,
//     `crashReporter`, `nativeImage`) and `process` the preload's;
//   - `process`: the main process's, seen as a renderer's (`type` 'renderer', `sandboxed` false, its own events:
//     'loaded' is emitted once the preloads ran, as Electron emits it);
//   - `window` (also `self`, `global`, `globalThis`): a global of the preload's own, whose missing names are the main
//     process's globals; with `document`, `location` and `navigator` as small stand-ins of the page's (no DOM: the
//     page is in FrogLight). `window`'s 'load' and `document`'s 'DOMContentLoaded' come with the page's
//     did-finish-load.
// `ipcRenderer` reaches the window's `ipcMain` and `webContents.ipc` in this process, and what the main process sends the
// window (`webContents.send`) reaches its listeners; values are cloned as the IPC clones them (codec.cjs).
// `contextBridge.exposeInMainWorld` gives the page its value through the window's link (renderer/bridge.cjs): what is
// exposed while the preload runs is defined before the page's scripts (preload.cjs), what is exposed later when it
// arrives.
//
// Not as in Electron (docs/electron-compat.md): the preload shares the main process's Node (its module cache, its
// `process.env`, its uncaught errors), modules it requires get the main process's `electron`, `ipcRenderer.sendSync`
// answers only what a listener answers before it returns, and there is no DOM.

const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const vm = require('node:vm');
const Module = require('node:module');
const { EventEmitter } = require('node:events');
const { codec } = require('./codec.cjs');
const { unboundBridge } = require('./renderer/bridge.cjs');

/** Whether the preloads of a window of these web preferences run with Node (here, in the main process). */
function nodePreloads(prefs) {
  if (!prefs || prefs.contextIsolation === false) return false;
  if (prefs.sandbox === false) return true;
  return prefs.nodeIntegration === true && prefs.sandbox !== true;
}

const ELECTRON_NAMES = new Set(['electron', 'electron/renderer', 'electron/common']);
const PROCESS_NAMES = new Set(['process', 'node:process']);
const clone = (args) => codec.decodeArgs(codec.encodeArgs(args));

/** The `location` of a page at `url` (a snapshot, as its preload ran). */
function locationOf(url) {
  let u;
  try {
    u = new URL(url || 'about:blank');
  } catch {
    u = new URL('about:blank');
  }
  const loc = {};
  for (const k of ['href', 'origin', 'protocol', 'host', 'hostname', 'port', 'pathname', 'search', 'hash']) loc[k] = u[k];
  loc.toString = () => u.href;
  loc.assign = loc.replace = loc.reload = () => {};
  return loc;
}

/**
 * The listeners of a stand-in's events (`window`'s, `document`'s): one that throws is said on stderr, never an uncaught
 * error of the main process (as Node's EventTarget would make it).
 */
class Listeners {
  constructor() {
    this._map = new Map();
  }
  add(name, fn, options) {
    if (!fn) return;
    const list = this._map.get(name) || [];
    if (!list.some((l) => l.fn === fn)) list.push({ fn, once: !!(options && options.once) });
    this._map.set(name, list);
  }
  remove(name, fn) {
    const list = this._map.get(name);
    if (list) this._map.set(name, list.filter((l) => l.fn !== fn));
  }
  dispatch(event) {
    for (const l of (this._map.get(event.type) || []).slice()) {
      if (l.once) this.remove(event.type, l.fn);
      try {
        if (typeof l.fn === 'function') l.fn(event);
        else if (l.fn && typeof l.fn.handleEvent === 'function') l.fn.handleEvent(event);
      } catch (e) {
        process.stderr.write(`unbound-electron: a preload's ${event.type} listener threw: ${(e && e.stack) || e}\n`);
      }
    }
    return true;
  }
}

/**
 * `members` defined on `target` as its own (not assigned: what it inherits from the main process's `process` or global
 * may be read-only, or accessors).
 */
function own(target, members) {
  for (const [k, v] of Object.entries(members)) Object.defineProperty(target, k, { value: v, writable: true, enumerable: true, configurable: true });
}

const NAVIGATOR_PLATFORM = { win32: 'Win32', darwin: 'MacIntel', linux: 'Linux x86_64' };

class NodePreload {
  /**
   * `wc` the window's WebContents, `files` its preloads (absolute paths), `init` its renderer init (preload.cjs), `ipcMain`
   * the app's, `fromId` a WebContents by its id.
   */
  constructor(wc, files, init, { ipcMain, fromId }) {
    this._wc = wc;
    this._files = files;
    this._init = init;
    this._ipcMain = ipcMain;
    this._fromId = fromId;
    this._exposed = new Map();
    this._attached = false;
    this._disposed = false;
    this._listeners = [];
    this.bridge = unboundBridge(codec, 'm', {
      post: (msg) => this._toPage(msg),
      call: (id, a) => {
        this._toPage({ t: 'bridge-callback', id, a });
        return null;
      },
    });
    this.ipcRenderer = this._ipcRenderer();
    this.process = this._process();
    this.electron = Object.freeze({
      ipcRenderer: this.ipcRenderer,
      contextBridge: this._contextBridge(),
      webFrame: this._webFrame(),
      webUtils: { getPathForFile: (file) => (file && (file.path || file.unboundPath)) || '' },
      crashReporter: { addExtraParameter() {}, removeExtraParameter() {}, getParameters: () => ({}) },
      nativeImage: require('./electron/system.cjs').nativeImage,
    });
    this.global = this._global();
  }

  /** Runs the preloads: the errors of those that could not be used or threw, `{ file, error }`. */
  run() {
    const errors = [];
    for (const file of this._files) {
      try {
        this._runOne(file);
      } catch (error) {
        errors.push({ file, error });
      }
    }
    this.process.emit('loaded');
    return errors;
  }
  _runOne(file) {
    let text = fs.readFileSync(file, 'utf8');
    if (text.startsWith('#!')) text = `//${text}`;
    // (The preload's free names are looked up in its global first (`with`), then in the main process's; its own code
    // keeps its strictness, the function being its body's.)
    const wrapper = vm.runInThisContext(
      `(function (__unboundScope) { with (__unboundScope) { return function (exports, require, module, __filename, __dirname, process, global, setImmediate, clearImmediate) {\n${text}\n}; } })`,
      { filename: file, lineOffset: -1 },
    );
    const fn = wrapper(this.global);
    const nodeRequire = Module.createRequire(file);
    const require = (name) => {
      const id = String(name);
      if (ELECTRON_NAMES.has(id)) return this.electron;
      if (PROCESS_NAMES.has(id)) return this.process;
      return nodeRequire(id);
    };
    require.resolve = nodeRequire.resolve;
    require.cache = nodeRequire.cache;
    require.main = nodeRequire.main;
    const module = { exports: {}, filename: file, id: file, loaded: false, paths: Module._nodeModulePaths(path.dirname(file)), require };
    fn.call(module.exports, module.exports, require, module, file, path.dirname(file), this.process, this.global, setImmediate, clearImmediate);
    module.loaded = true;
  }

  /** What was exposed so far, `[key, encoded]` pairs, for the page's preload (preload.cjs). */
  exposed() {
    return [...this._exposed];
  }
  /** The window's page is linked (its preload sent): what is exposed from now on is sent to it. */
  attached() {
    this._attached = true;
  }
  _toPage(msg) {
    if (this._disposed || this._wc._destroyed) return;
    this._wc._win._toPage(msg);
  }

  /** A call from the page of a function the preloads exposed (`bridge-call`): the answer's text. */
  callFromPage(msg) {
    if (this._disposed) return JSON.stringify({ error: 'the preload is gone' });
    return JSON.stringify(this.bridge.call(msg.id, msg.a));
  }
  /** A message the main process sends the page: `send` reaches the preloads' ipcRenderer listeners. */
  toRenderer(msg) {
    if (this._disposed || !msg || msg.t !== 'send') return;
    const args = codec.decodeArgs(msg.a);
    setImmediate(() => {
      if (this._disposed) return;
      this.ipcRenderer.emit(msg.ch, { sender: this.ipcRenderer, senderId: msg.from || 0, ports: [] }, ...args);
    });
  }
  /** The page this scope ran for is gone (another loaded, the window closed). */
  dispose() {
    if (this._disposed) return;
    this._disposed = true;
    for (const [emitter, name, fn] of this._listeners) emitter.removeListener(name, fn);
    this._listeners = [];
    this.ipcRenderer.removeAllListeners();
    this.bridge.dispose();
  }

  _ipcRenderer() {
    const wc = this._wc;
    const ipcMain = this._ipcMain;
    const ipc = new EventEmitter();
    const later = (fn) => setImmediate(() => !this._disposed && !wc._destroyed && fn());
    ipc.send = (channel, ...args) => {
      const a = clone(args);
      later(() => wc._emitIpc(String(channel), wc._event(), a));
    };
    ipc.sendToHost = (channel, ...args) => {
      const a = clone(args);
      later(() => wc.emit('ipc-message-host', wc._event(), String(channel), ...a));
    };
    ipc.invoke = (channel, ...args) => {
      const ch = String(channel);
      const a = clone(args);
      return new Promise((resolve, reject) => {
        later(() => {
          const fail = (e) => reject(new Error(`Error invoking remote method '${ch}': ${e instanceof Error ? e.message : String(e)}`));
          const handler = wc.ipc._handlers.get(ch) || ipcMain._handlers.get(ch);
          if (!handler) return fail(new Error(`No handler registered for '${ch}'`));
          let result;
          try {
            result = handler(wc._event(), ...a);
          } catch (e) {
            return fail(e);
          }
          Promise.resolve(result).then((v) => {
            try {
              resolve(codec.decode(codec.encode(v)));
            } catch (e) {
              fail(new Error(`An object could not be cloned. (${e.message})`));
            }
          }, fail);
        });
      });
    };
    ipc.sendSync = (channel, ...args) => {
      let text;
      wc._sendSync({ ch: String(channel), a: codec.encodeArgs(args) }, (t) => {
        text = t;
      });
      if (text === undefined) return undefined;
      const answer = JSON.parse(text);
      if (answer.error) throw new Error(answer.error);
      return codec.decode(answer.v);
    };
    ipc.postMessage = (channel, message, transfer) => {
      const [m] = clone([message]);
      later(() => wc._emitIpc(String(channel), wc._event({ ports: (transfer || []).slice() }), [m]));
    };
    ipc.sendTo = (webContentsId, channel, ...args) => {
      const to = this._fromId(Number(webContentsId));
      if (to && !to._destroyed) to._win._toPage({ t: 'send', ch: String(channel), a: codec.encodeArgs(args), from: wc.id });
    };
    return ipc;
  }

  _contextBridge() {
    const expose = (key, api) => {
      if (typeof key !== 'string' || key === '') throw new TypeError('contextBridge: the key must be a string');
      if (this._exposed.has(key)) throw new Error('Cannot bind an API on top of an existing property on the window object');
      const value = this.bridge.encode(api);
      this._exposed.set(key, value);
      if (this._attached) this._toPage({ t: 'bridge-expose', key, v: value });
    };
    return {
      exposeInMainWorld: expose,
      exposeInIsolatedWorld: (_worldId, key, api) => expose(key, api),
      executeInMainWorld: ({ func, args } = {}) => this._wc.executeJavaScript(`(${String(func)})(...${JSON.stringify(args || [])})`),
    };
  }

  _webFrame() {
    const wc = this._wc;
    const css = new Map();
    let nextCss = 1;
    const webFrame = {
      setZoomLevel: (level) => wc.setZoomLevel(level),
      getZoomLevel: () => wc.getZoomLevel(),
      setZoomFactor: (factor) => wc.setZoomFactor(factor),
      getZoomFactor: () => wc.getZoomFactor(),
      setVisualZoomLevelLimits: (min, max) => {
        wc.setVisualZoomLevelLimits(min, max);
      },
      setSpellCheckProvider() {},
      isWordMisspelled: () => false,
      getWordSuggestions: () => [],
      insertCSS(text) {
        const key = `unbound-preload-css-${nextCss++}`;
        css.set(key, wc.insertCSS(String(text)));
        return key;
      },
      removeInsertedCSS(key) {
        const inserted = css.get(key);
        css.delete(key);
        if (inserted) inserted.then((k) => wc.removeInsertedCSS(k)).catch(() => {});
      },
      insertText(text) {
        wc.insertText ? wc.insertText(String(text)) : wc.executeJavaScript(`document.execCommand('insertText', false, ${JSON.stringify(String(text))})`).catch(() => {});
      },
      executeJavaScript(code, _userGesture, callback) {
        const p = wc.executeJavaScript(String(code));
        if (typeof callback === 'function') p.then((r) => callback(r, undefined), (e) => callback(undefined, e));
        return p;
      },
      executeJavaScriptInIsolatedWorld: (_worldId, scripts) => Promise.all((scripts || []).map((s) => wc.executeJavaScript(String(s.code)))),
      setIsolatedWorldInfo() {},
      getResourceUsage() {
        const z = { count: 0, size: 0, liveSize: 0 };
        return { images: z, scripts: z, cssStyleSheets: z, xslStyleSheets: z, fonts: z, other: z };
      },
      clearCache() {},
      routingId: wc.id,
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
    return webFrame;
  }

  _process() {
    // (The main process's members as its own (a bundle's `__importStar(require('process'))` copies own members only),
    // read and written through; events of its own: what the preload listens to on it is not the main process's.)
    const proc = Object.create(Object.getPrototypeOf(process));
    for (const key of Reflect.ownKeys(process)) {
      if (key === '_events' || key === '_eventsCount' || key === '_maxListeners') continue;
      const d = Object.getOwnPropertyDescriptor(process, key);
      Object.defineProperty(proc, key, {
        enumerable: d.enumerable,
        configurable: true,
        get: () => process[key],
        set: (v) => {
          process[key] = v;
        },
      });
    }
    EventEmitter.call(proc);
    const init = this._init;
    own(proc, {
      type: 'renderer',
      sandboxed: false,
      contextIsolated: true,
      isMainFrame: true,
      argv: (init.argv || []).slice(),
      execArgv: [],
      pid: init.pid || process.pid,
      ppid: process.pid,
      title: 'unbound-electron renderer',
      getProcessMemoryInfo: () => Promise.resolve({ private: 0, residentSet: 0, shared: 0 }),
      getSystemMemoryInfo: () => ({ total: Math.round(os.totalmem() / 1024), free: Math.round(os.freemem() / 1024) }),
      getHeapStatistics: () => ({
        totalHeapSize: 0, totalHeapSizeExecutable: 0, totalPhysicalSize: 0, totalAvailableSize: 0, usedHeapSize: 0,
        heapSizeLimit: 0, mallocedMemory: 0, peakMallocedMemory: 0, doesZapGarbage: false,
      }),
      getBlinkMemoryInfo: () => ({ allocated: 0, total: 0 }),
      getCPUUsage: () => ({ percentCPUUsage: 0, cumulativeCPUUsage: 0, idleWakeupsPerSecond: 0 }),
      getCreationTime: () => Date.now(),
      getSystemVersion: () => init.systemVersion || os.release(),
      crash() {},
      hang() {},
    });
    return proc;
  }

  _global() {
    const wc = this._wc;
    const g = Object.create(globalThis);
    // (The main process's global accessors (Node's `crypto`, `navigator`, …) read on it, as they insist.)
    for (const key of Reflect.ownKeys(globalThis)) {
      const d = Object.getOwnPropertyDescriptor(globalThis, key);
      if (!d.get) continue;
      Object.defineProperty(g, key, {
        enumerable: d.enumerable,
        configurable: true,
        get: () => globalThis[key],
        set: (v) => own(g, { [key]: v }),
      });
    }
    const windowEvents = new Listeners();
    const documentEvents = new Listeners();
    const on = (target) => ({
      addEventListener: (name, fn, options) => target.add(name, fn, options),
      removeEventListener: (name, fn) => target.remove(name, fn),
      dispatchEvent: (e) => target.dispatch(e),
    });
    const document = {
      ...on(documentEvents),
      readyState: 'loading',
      visibilityState: 'visible',
      hidden: false,
      prerendering: false,
      documentElement: null,
      head: null,
      body: null,
      title: '',
      get location() {
        return g.location;
      },
      get defaultView() {
        return g;
      },
    };
    const win = wc._win;
    const bounds = (win && win._bounds) || { width: 0, height: 0 };
    own(g, on(windowEvents));
    own(g, {
      document,
      location: locationOf(wc.getURL()),
      navigator: {
        userAgent: wc.getUserAgent(),
        platform: NAVIGATOR_PLATFORM[process.platform] || process.platform,
        language: 'en-US',
        languages: ['en-US'],
        onLine: true,
        hardwareConcurrency: os.cpus().length || 1,
      },
      name: '',
      opener: null,
      closed: false,
      innerWidth: bounds.width,
      innerHeight: bounds.height,
      devicePixelRatio: 1,
      close: () => wc.close && wc.close(),
    });
    for (const k of ['window', 'self', 'global', 'globalThis', 'parent', 'top', 'frames']) own(g, { [k]: g });
    // (The page's load, as Chromium tells an isolated world: DOMContentLoaded then load.)
    const loaded = () => {
      document.readyState = 'complete';
      documentEvents.dispatch(new Event('DOMContentLoaded'));
      windowEvents.dispatch(new Event('load'));
    };
    wc.on('did-finish-load', loaded);
    this._listeners.push([wc, 'did-finish-load', loaded]);
    return g;
  }
}

module.exports = { NodePreload, nodePreloads };
