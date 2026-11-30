'use strict';
// protocol and session: the app's custom schemes (a page of `app://…`, `vscode-file://…`), and the sessions' surface.
//
// A scheme's handler is asked for the file a URL is (`registerFileProtocol`'s callback with a path, or `protocol.handle`
// answering with `net.fetch` of a `file:` URL): the window loads that file, and its page's requests for that scheme are
// asked the same way (the window's REQUEST `protocol`). A handler that answers with bytes instead of a file (a buffer, a
// string, a stream) is not supported yet: docs/electron-compat.md.
//
// Sessions keep what the app sets (preloads, permission handlers, webRequest listeners, the user agent) and give it
// back; their network side (cookies, cache, proxy) is not LilyFrame's: the calls are accepted and answer empty.

const { EventEmitter } = require('node:events');
const { fileURLToPath } = require('node:url');

const lazy = {
  get app() {
    return require('./app.cjs').app;
  },
  get net() {
    return require('./system.cjs').net;
  },
};

const privileged = new Map(); // scheme → privileges

class Protocol {
  constructor() {
    this._handlers = new Map(); // scheme → { kind, fn }
  }
  registerSchemesAsPrivileged(list) {
    for (const s of list || []) if (s && s.scheme) privileged.set(String(s.scheme), { ...(s.privileges || {}) });
  }
  _register(kind, scheme, fn) {
    if (this._handlers.has(scheme)) return false;
    this._handlers.set(String(scheme), { kind, fn });
    return true;
  }
  registerFileProtocol(scheme, fn) {
    return this._register('file', scheme, fn);
  }
  registerBufferProtocol(scheme, fn) {
    return this._register('buffer', scheme, fn);
  }
  registerStringProtocol(scheme, fn) {
    return this._register('string', scheme, fn);
  }
  registerHttpProtocol(scheme, fn) {
    return this._register('http', scheme, fn);
  }
  registerStreamProtocol(scheme, fn) {
    return this._register('stream', scheme, fn);
  }
  unregisterProtocol(scheme) {
    return this._handlers.delete(scheme);
  }
  isProtocolRegistered(scheme) {
    return this._handlers.has(scheme);
  }
  handle(scheme, fn) {
    if (this._handlers.has(scheme) && this._handlers.get(scheme).kind === 'handle') {
      throw new Error(`Failed to register protocol: ${scheme}`);
    }
    this._handlers.set(String(scheme), { kind: 'handle', fn });
  }
  unhandle(scheme) {
    this._handlers.delete(scheme);
  }
  isProtocolHandled(scheme) {
    return this._handlers.has(scheme) || scheme === 'file' || scheme === 'http' || scheme === 'https';
  }
  interceptFileProtocol() {
    return true;
  }
  interceptBufferProtocol() {
    return true;
  }
  interceptStringProtocol() {
    return true;
  }
  interceptHttpProtocol() {
    return true;
  }
  interceptStreamProtocol() {
    return true;
  }
  uninterceptProtocol() {
    return true;
  }
  isProtocolIntercepted() {
    return false;
  }

  /** The file `url` (of a custom scheme) is, as its handler says: its path, or null. */
  async resolveToFile(url) {
    let scheme;
    try {
      scheme = new URL(url).protocol.slice(0, -1);
    } catch {
      return null;
    }
    const h = this._handlers.get(scheme);
    if (!h) return null;
    const request = { url, method: 'GET', referrer: '', headers: {}, uploadData: [] };
    if (h.kind === 'file') {
      return new Promise((resolve) => {
        let done = false;
        const callback = (answer) => {
          if (done) return;
          done = true;
          if (typeof answer === 'string') resolve(answer);
          else if (answer && typeof answer.path === 'string') resolve(answer.path);
          else resolve(null);
        };
        try {
          const r = h.fn(request, callback);
          if (r && typeof r.then === 'function') r.then(callback, () => callback(null));
        } catch {
          callback(null);
        }
      });
    }
    if (h.kind === 'handle') {
      const response = await h.fn(new Request(url));
      if (response && response.unboundFilePath) return response.unboundFilePath;
      if (response && typeof response.url === 'string' && response.url.startsWith('file:')) return fileURLToPath(response.url);
      return null;
    }
    return null;
  }
}

const protocol = new Protocol();

class WebRequest {
  constructor() {
    this._listeners = new Map();
  }
  _set(name, filter, fn) {
    if (typeof filter === 'function') [filter, fn] = [null, filter];
    if (fn) this._listeners.set(name, { filter, fn });
    else this._listeners.delete(name);
  }
  onBeforeRequest(f, fn) {
    this._set('beforeRequest', f, fn);
  }
  onBeforeSendHeaders(f, fn) {
    this._set('beforeSendHeaders', f, fn);
  }
  onSendHeaders(f, fn) {
    this._set('sendHeaders', f, fn);
  }
  onHeadersReceived(f, fn) {
    this._set('headersReceived', f, fn);
  }
  onResponseStarted(f, fn) {
    this._set('responseStarted', f, fn);
  }
  onBeforeRedirect(f, fn) {
    this._set('beforeRedirect', f, fn);
  }
  onCompleted(f, fn) {
    this._set('completed', f, fn);
  }
  onErrorOccurred(f, fn) {
    this._set('errorOccurred', f, fn);
  }
}

const sessions = new Map();

class Session extends EventEmitter {
  constructor(partition) {
    super();
    this.partition = partition;
    this.protocol = partition === '' ? protocol : new Protocol();
    this.webRequest = new WebRequest();
    this._preloads = [];
    this._userAgent = '';
    this._spellcheck = false;
    this.cookies = Object.assign(new EventEmitter(), {
      get: () => Promise.resolve([]),
      set: () => Promise.resolve(),
      remove: () => Promise.resolve(),
      flushStore: () => Promise.resolve(),
    });
    this.serviceWorkers = Object.assign(new EventEmitter(), { getAllRunning: () => ({}), getFromVersionID: () => null });
    this.extensions = Object.assign(new EventEmitter(), { getAllExtensions: () => [], loadExtension: () => Promise.reject(new Error('unbound-electron: no extensions')), removeExtension() {}, getExtension: () => null });
    this.netLog = { startLogging: () => Promise.resolve(), stopLogging: () => Promise.resolve(), currentlyLogging: false };
    this.availableSpellCheckerLanguages = [];
    this.storagePath = null;
    this.isPersistent = () => partition === '' || String(partition).startsWith('persist:');
  }
  static fromPartition(partition = '') {
    const key = String(partition);
    if (!sessions.has(key)) sessions.set(key, new Session(key));
    return sessions.get(key);
  }
  static fromPath(p) {
    return Session.fromPartition(`path:${p}`);
  }
  get defaultSession() {
    return Session.fromPartition('');
  }
  setPreloads(list) {
    this._preloads = (list || []).map(String);
  }
  getPreloads() {
    return this._preloads.slice();
  }
  registerPreloadScript(script) {
    const id = `unbound-preload-${this._preloads.length + 1}`;
    if (script && script.filePath && (script.type === undefined || script.type === 'frame')) this._preloads.push(String(script.filePath));
    return id;
  }
  unregisterPreloadScript() {}
  getPreloadScripts() {
    return this._preloads.map((filePath, i) => ({ id: `unbound-preload-${i + 1}`, type: 'frame', filePath }));
  }
  setPermissionRequestHandler(fn) {
    this._permissionRequest = fn;
  }
  setPermissionCheckHandler(fn) {
    this._permissionCheck = fn;
  }
  setDevicePermissionHandler(fn) {
    this._devicePermission = fn;
  }
  setDisplayMediaRequestHandler(fn) {
    this._displayMedia = fn;
  }
  setCertificateVerifyProc(fn) {
    this._certificateVerify = fn;
  }
  setBluetoothPairingHandler() {}
  setUSBProtectedClassesHandler() {}
  setUserAgent(ua) {
    this._userAgent = String(ua);
  }
  /** The session's user agent: the one it was given, else the app's fallback (app.userAgentFallback), as Electron's. */
  getUserAgent() {
    return this._userAgent || lazy.app.userAgentFallback;
  }
  setProxy() {
    return Promise.resolve();
  }
  resolveProxy() {
    return Promise.resolve('DIRECT');
  }
  forceReloadProxyConfig() {
    return Promise.resolve();
  }
  closeAllConnections() {
    return Promise.resolve();
  }
  resolveHost(host) {
    return require('node:dns').promises.lookup(host, { all: true }).then((list) => ({ endpoints: list.map((a) => ({ address: a.address, family: a.family === 6 ? 'ipv6' : 'ipv4' })) }));
  }
  clearCache() {
    return Promise.resolve();
  }
  clearStorageData() {
    return Promise.resolve();
  }
  clearCodeCaches() {
    return Promise.resolve();
  }
  clearHostResolverCache() {
    return Promise.resolve();
  }
  clearAuthCache() {
    return Promise.resolve();
  }
  flushStorageData() {}
  getCacheSize() {
    return Promise.resolve(0);
  }
  setSpellCheckerEnabled(v) {
    this._spellcheck = !!v;
  }
  isSpellCheckerEnabled() {
    return this._spellcheck;
  }
  setSpellCheckerLanguages() {}
  getSpellCheckerLanguages() {
    return [];
  }
  setSpellCheckerDictionaryDownloadURL() {}
  listWordsInSpellCheckerDictionary() {
    return Promise.resolve([]);
  }
  addWordToSpellCheckerDictionary() {
    return false;
  }
  removeWordFromSpellCheckerDictionary() {
    return false;
  }
  setCodeCachePath() {}
  setSSLConfig() {}
  enableNetworkEmulation() {}
  disableNetworkEmulation() {}
  preconnect() {}
  downloadURL() {}
  createInterruptedDownload() {}
  getStoragePath() {
    return this.storagePath;
  }
  getSharedDictionaryUsageInfo() {
    return Promise.resolve([]);
  }
  fetch(input, init) {
    return lazy.net.fetch(input, init);
  }
  loadExtension() {
    return Promise.reject(new Error('unbound-electron: no extensions'));
  }
  getAllExtensions() {
    return [];
  }
}

const session = {
  get defaultSession() {
    return Session.fromPartition('');
  },
  fromPartition: (p, _options) => Session.fromPartition(p),
  fromPath: (p) => Session.fromPath(p),
  Session,
};

module.exports = {
  protocol,
  session,
  Protocol,
  Session,
  privileged,
  /** The file `url` is for the windows (any session's handler for its scheme; the default session's first). */
  async resolveToFile(url) {
    const first = await protocol.resolveToFile(url);
    if (first) return first;
    for (const s of sessions.values()) {
      if (s.protocol === protocol) continue;
      const p = await s.protocol.resolveToFile(url);
      if (p) return p;
    }
    return null;
  },
};
