'use strict';
// protocol and session: the app's custom schemes (a page of `app://…`, `vscode-file://…`), and the sessions' surface.
//
// A scheme's handler answers a request (`respond`): with a file (`registerFileProtocol`'s callback with a path,
// `protocol.handle` answering with `net.fetch` of a `file:` URL), or with bytes (a Response's body, a buffer, a string,
// a stream), a status and headers. What a window loads as a file (a page, its scripts, styles and images: the window's
// REQUEST `protocol`) is that file, or the bytes written to the scheme's spool: a folder that mirrors the scheme's
// addresses (fluxer-app://app/assets/a.js is <spool>/fluxer-app/app/assets/a.js), so that a page served from it reads
// its relative addresses from the same place, each asked of the handler as it is needed (the window maps them back:
// `schemeSite`). A page's fetch() of the scheme is the handler's answer itself, its method and body included (the
// window's REQUEST `protocol-fetch`), never spooled. The spool is the process's own and goes with it.
//
// A window's request of the scheme goes through its session's webRequest listeners first, as Electron's does
// (onBeforeRequest, onBeforeSendHeaders, onHeadersReceived; the others are told): an app may add a header its handler
// checks (Fluxer's handler answers only requests carrying the secret its onBeforeSendHeaders adds for its own window),
// cancel a request, or change a response's headers. Their details name the window (webContents, webContentsId, its
// main frame) and the resource's type.
//
// Sessions keep what the app sets (preloads, permission handlers, the user agent) and give it back; their network side
// (cookies, cache, proxy) is not LilyFrame's: the calls are accepted and answer empty.

const { EventEmitter } = require('node:events');
const { fileURLToPath } = require('node:url');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { Readable } = require('node:stream');

const lazy = {
  get app() {
    return require('./app.cjs').app;
  },
  get net() {
    return require('./system.cjs').net;
  },
};

const privileged = new Map(); // scheme → privileges

/**
 * The schemes registered as privileged with this privilege (`standard`, `secure`), lower-cased, as Chromium keeps them.
 * A window's page is told them (its INIT): a standard scheme's address has an origin of its own there
 * (`app://host`, not an opaque one), and a page of a secure scheme is a secure context.
 */
function schemesWith(privilege) {
  return [...privileged].filter(([, p]) => p && p[privilege] === true).map(([scheme]) => scheme.toLowerCase());
}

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

  /**
   * The handler's answer to a request of `url` ({ method, headers, body }): { file } when it is a file, else { status,
   * statusText, headers, bytes }; null when no handler of this protocol serves the scheme.
   */
  async respond(url, { method = 'GET', headers = {}, body = null } = {}) {
    let scheme;
    try {
      scheme = new URL(url).protocol.slice(0, -1);
    } catch {
      return null;
    }
    const h = this._handlers.get(scheme);
    if (!h) return null;
    const upper = String(method || 'GET').toUpperCase();
    const hasBody = body != null && upper !== 'GET' && upper !== 'HEAD';
    if (h.kind === 'handle') {
      const response = await h.fn(new Request(url, { method: upper, headers, body: hasBody ? body : undefined, duplex: 'half' }));
      if (!response) return { status: 404, statusText: 'Not Found', headers: {}, bytes: Buffer.alloc(0) };
      if (response.unboundFilePath) return { file: response.unboundFilePath };
      if (typeof response.url === 'string' && response.url.startsWith('file:')) {
        if (response.body) response.body.cancel().catch(() => {});
        return { file: fileURLToPath(response.url) };
      }
      const bytes = upper === 'HEAD' || !response.body ? Buffer.alloc(0) : Buffer.from(await response.arrayBuffer());
      return { status: response.status, statusText: response.statusText || '', headers: Object.fromEntries(response.headers), bytes };
    }
    if (h.kind === 'http') return null;
    // (The callback protocols: registerFileProtocol and its buffer, string and stream kinds, as Electron calls them.)
    const request = { url, method: upper, referrer: '', headers: { ...headers }, uploadData: hasBody ? [{ type: 'rawData', bytes: Buffer.from(body) }] : [] };
    const answer = await new Promise((resolve) => {
      let done = false;
      const callback = (a) => {
        if (done) return;
        done = true;
        resolve(a);
      };
      try {
        const r = h.fn(request, callback);
        if (r && typeof r.then === 'function') r.then(callback, () => callback(null));
      } catch {
        callback(null);
      }
    });
    return callbackAnswer(h.kind, answer);
  }

  /** The file `url` (of a custom scheme) is for a window, as its handler says: its path (a spooled one for bytes), or null. */
  async resolveToFile(url) {
    let answer;
    try {
      answer = await this.respond(url);
    } catch {
      return null;
    }
    if (!answer) return null;
    if (answer.file) return answer.file;
    if (answer.status < 200 || answer.status > 299) return null;
    return spool(url, answer.bytes);
  }
}

/** A callback protocol's answer, as respond() gives it (Electron's ProtocolResponse: a path, data, or an object of them). */
async function callbackAnswer(kind, a) {
  const notFound = { status: 404, statusText: 'Not Found', headers: {}, bytes: Buffer.alloc(0) };
  if (a == null || (typeof a === 'object' && typeof a.error === 'number' && a.error < 0)) return notFound;
  const object = typeof a === 'object' && !Buffer.isBuffer(a) && !(a instanceof Uint8Array) && !(a instanceof Readable);
  const o = object ? a : {};
  if (kind === 'file') {
    const file = typeof a === 'string' ? a : o.path;
    return typeof file === 'string' ? { file } : notFound;
  }
  const status = Number(o.statusCode) || 200;
  const headers = {};
  for (const [k, v] of Object.entries(o.headers || {})) headers[k.toLowerCase()] = Array.isArray(v) ? v.join(', ') : String(v);
  if (o.mimeType && !headers['content-type']) headers['content-type'] = o.charset ? `${o.mimeType}; charset=${o.charset}` : String(o.mimeType);
  const data = object ? o.data : a;
  let bytes;
  if (data == null) bytes = Buffer.alloc(0);
  else if (typeof data === 'string') bytes = Buffer.from(data, o.charset === 'latin1' ? 'latin1' : 'utf8');
  else if (Buffer.isBuffer(data) || data instanceof Uint8Array) bytes = Buffer.from(data);
  else if (typeof data.pipe === 'function' || typeof data[Symbol.asyncIterator] === 'function') {
    const parts = [];
    for await (const chunk of data) parts.push(Buffer.from(chunk));
    bytes = Buffer.concat(parts);
  } else bytes = Buffer.from(String(data));
  return { status, statusText: status === 200 ? 'OK' : '', headers, bytes };
}

let spoolRoot = null;

/** The process's spool folder (made when first needed, gone when the process ends). */
function spoolFolder() {
  if (spoolRoot) return spoolRoot;
  spoolRoot = fs.mkdtempSync(path.join(os.tmpdir(), 'unbound-electron-schemes-'));
  const root = spoolRoot;
  process.once('exit', () => {
    try {
      fs.rmSync(root, { recursive: true, force: true });
    } catch {}
  });
  return spoolRoot;
}

/**
 * The folder a scheme's host is mirrored in (`<spool>/<scheme>/<host>`: a page there reads its relative addresses
 * from it), and the address it stands for (`<scheme>://<host>`); null for an address it cannot hold.
 */
function spoolSite(url) {
  let u;
  try {
    u = new URL(url);
  } catch {
    return null;
  }
  const scheme = u.protocol.slice(0, -1);
  const host = u.host || '_';
  if (!/^[a-z][a-z0-9+.-]*$/i.test(scheme) || /[/\\]|^\.\.?$/.test(host)) return null;
  return { root: path.join(spoolFolder(), scheme, host), base: `${scheme}://${u.host}`, pathname: u.pathname };
}

/**
 * The bytes a handler answered for `url`, written where the spool mirrors it (a path ending in `/`: its index.html);
 * where that cannot be (a file where a folder is needed, or the reverse), under the spool's .other folder.
 */
function spool(url, bytes) {
  const site = spoolSite(url);
  if (!site) return null;
  let rel;
  try {
    rel = decodeURIComponent(site.pathname);
  } catch {
    rel = site.pathname;
  }
  if (rel === '' || rel.endsWith('/')) rel += 'index.html';
  const file = path.join(site.root, ...rel.split('/').filter((p) => p && p !== '.' && p !== '..'));
  const inside = path.relative(site.root, file);
  const write = (to) => {
    fs.mkdirSync(path.dirname(to), { recursive: true });
    fs.writeFileSync(to, bytes);
    return to;
  };
  if (inside && !inside.startsWith('..') && !path.isAbsolute(inside)) {
    try {
      return write(file);
    } catch {}
  }
  const name = require('node:crypto').createHash('sha256').update(url).digest('hex').slice(0, 32) + path.extname(file);
  try {
    return write(path.join(spoolFolder(), '.other', name));
  } catch {
    return null;
  }
}

const protocol = new Protocol();

/** A glob of match patterns as a regular expression: `*` any run of characters, everything else itself. */
function globRegExp(glob) {
  return new RegExp(`^${glob.split('*').map((part) => part.replace(/[.+?^${}()|[\]\\]/g, '\\$&')).join('.*')}$`);
}

// Does `url` match the match pattern `pattern`, as Electron's webRequest filters read them (Chromium's: `<all_urls>`,
// `*://*.example.com/*`, `app://*/*`)? A scheme of `*` is http, https, ws or wss; a host of `*` any, `*.host` it and
// its subdomains, a port after it that port (`:*` any); the path a glob over the path and query.
function matchesPattern(url, pattern) {
  const p = String(pattern);
  if (p === '<all_urls>') return true;
  const m = /^([^:/]+):\/\/([^/]*)(\/.*)?$/.exec(p);
  if (!m) return false;
  let u;
  try {
    u = new URL(url);
  } catch {
    return false;
  }
  const scheme = u.protocol.slice(0, -1).toLowerCase();
  if (m[1] === '*' ? !['http', 'https', 'ws', 'wss'].includes(scheme) : m[1].toLowerCase() !== scheme) return false;
  const [, host, port] = /^(.*?)(?::(\d+|\*))?$/.exec(m[2]);
  const hostname = u.hostname.toLowerCase();
  const h = host.toLowerCase();
  if (h !== '*' && h !== hostname && !(h.startsWith('*.') && (hostname === h.slice(2) || hostname.endsWith(h.slice(1))))) return false;
  if (port && port !== '*' && port !== (u.port || { http: '80', https: '443', ws: '80', wss: '443' }[scheme] || '')) return false;
  return globRegExp(m[3] || '/*').test(u.pathname + u.search);
}

/** Does a request (its details) pass a webRequest filter ({ urls, types }; none, or no urls, for every request)? */
function passesFilter(filter, details) {
  if (!filter || typeof filter !== 'object') return true;
  const urls = Array.isArray(filter.urls) ? filter.urls : [];
  if (urls.length && !urls.some((p) => matchesPattern(details.url, p))) return false;
  const types = Array.isArray(filter.types) ? filter.types : [];
  return !types.length || types.includes(details.resourceType);
}

let nextRequestId = 1;

class WebRequest {
  constructor() {
    this._listeners = new Map();
  }
  _set(name, filter, fn) {
    if (typeof filter === 'function') [filter, fn] = [null, filter];
    if (fn) this._listeners.set(name, { filter, fn });
    else this._listeners.delete(name);
  }
  /**
   * The answer of the listener of a blocking event (`beforeRequest`, `beforeSendHeaders`, `headersReceived`) to a
   * request: what it passes its callback (`{}` when it passes nothing or throws), null when none listens for it. As in
   * Electron, the request waits for the callback.
   */
  _blocking(name, details) {
    const l = this._listeners.get(name);
    if (!l || !passesFilter(l.filter, details)) return Promise.resolve(null);
    return new Promise((resolve) => {
      let done = false;
      const callback = (answer) => {
        if (done) return;
        done = true;
        resolve(answer && typeof answer === 'object' ? answer : {});
      };
      try {
        l.fn(details, callback);
      } catch (e) {
        process.stderr.write(`unbound-electron: a webRequest listener (${name}) threw: ${e && e.stack ? e.stack : e}\n`);
        callback({});
      }
    });
  }
  /** Tells the listener of an event that waits for nothing (`sendHeaders`, `responseStarted`, `completed`, …). */
  _notify(name, details) {
    const l = this._listeners.get(name);
    if (!l || !passesFilter(l.filter, details)) return;
    try {
      l.fn(details);
    } catch (e) {
      process.stderr.write(`unbound-electron: a webRequest listener (${name}) threw: ${e && e.stack ? e.stack : e}\n`);
    }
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

/** The protocols whose handler serves `scheme`: the default session's first, then the other sessions'. */
function protocolsFor(scheme) {
  const all = [protocol, ...[...sessions.values()].map((s) => s.protocol).filter((p) => p !== protocol)];
  return all.filter((p) => p._handlers.has(scheme));
}

/** A request's or response's headers as webRequest gives them to its listeners and takes them back. */
function headerValues(headers, asArrays) {
  const out = {};
  for (const [k, v] of Object.entries(headers || {})) {
    if (v == null) continue;
    out[k] = asArrays ? (Array.isArray(v) ? v.map(String) : [String(v)]) : Array.isArray(v) ? v.map(String).join(', ') : String(v);
  }
  return out;
}

const MAX_REDIRECTS = 5;

/**
 * The answer to a request of `url` ({ method, headers, body, context }) by a handler of its scheme (any session's; the
 * default session's first), as respond() of a protocol gives it, or { blocked } when a webRequest listener cancelled it;
 * null when no handler serves the scheme. `context` is the requester: { webContents, resourceType } (a window's page,
 * its script, its fetch); the webContents's session's webRequest listeners see the request first, as Electron's do.
 */
async function respond(url, init = {}, redirects = 0) {
  const answer = await respondOnce(url, init, redirects);
  // (UNBOUND_ELECTRON_TRACE_SCHEMES=1: each request of an app's scheme and its answer, on stderr.)
  if (process.env.UNBOUND_ELECTRON_TRACE_SCHEMES === '1') {
    const what = !answer ? 'no handler' : answer.blocked ? 'blocked' : answer.file ? `file ${answer.file}` : `${answer.status} ${answer.bytes ? answer.bytes.length : 0} bytes`;
    process.stderr.write(`unbound-electron: ${String(init.method || 'GET').toUpperCase()} ${url} (${(init.context && init.context.resourceType) || 'other'}) → ${what}\n`);
  }
  return answer;
}

async function respondOnce(url, { method = 'GET', headers = {}, body = null, context = null } = {}, redirects = 0) {
  let scheme;
  try {
    scheme = new URL(url).protocol.slice(0, -1);
  } catch {
    return null;
  }
  const handlers = protocolsFor(scheme);
  if (!handlers.length) return null;
  const wc = (context && context.webContents) || null;
  const web = ((wc && wc.session) || session.defaultSession).webRequest;
  const upper = String(method || 'GET').toUpperCase();
  let requestHeaders = headerValues(headers, false);
  if (wc && typeof wc.getUserAgent === 'function' && !Object.keys(requestHeaders).some((k) => k.toLowerCase() === 'user-agent')) {
    requestHeaders['User-Agent'] = wc.getUserAgent();
  }
  const details = {
    id: nextRequestId++,
    url,
    method: upper,
    referrer: '',
    timestamp: Date.now(),
    resourceType: (context && context.resourceType) || 'other',
    ...(wc ? { webContentsId: wc.id, webContents: wc, frame: wc.mainFrame } : {}),
    ...(body != null && upper !== 'GET' && upper !== 'HEAD' ? { uploadData: [{ type: 'rawData', bytes: Buffer.from(String(body)) }] } : {}),
  };
  const fail = () => {
    web._notify('errorOccurred', { ...details, fromCache: false, error: 'net::ERR_BLOCKED_BY_CLIENT' });
    return { blocked: true };
  };
  const before = await web._blocking('beforeRequest', { ...details });
  if (before && before.cancel) return fail();
  if (before && typeof before.redirectURL === 'string' && before.redirectURL && redirects < MAX_REDIRECTS) {
    web._notify('beforeRedirect', { ...details, redirectURL: before.redirectURL, statusCode: 307, fromCache: false });
    return respond(before.redirectURL, { method: upper, headers, body, context }, redirects + 1);
  }
  const sending = await web._blocking('beforeSendHeaders', { ...details, requestHeaders: { ...requestHeaders } });
  if (sending && sending.cancel) return fail();
  if (sending && sending.requestHeaders && typeof sending.requestHeaders === 'object') requestHeaders = headerValues(sending.requestHeaders, false);
  web._notify('sendHeaders', { ...details, requestHeaders: { ...requestHeaders } });
  let answer = null;
  for (const p of handlers) {
    answer = await p.respond(url, { method: upper, headers: requestHeaders, body });
    if (answer) break;
  }
  if (!answer) return null;
  const statusCode = answer.file ? 200 : answer.status;
  if (!answer.file) {
    const statusLine = `HTTP/1.1 ${answer.status} ${answer.statusText || ''}`.trim();
    const received = await web._blocking('headersReceived', { ...details, statusCode, statusLine, responseHeaders: headerValues(answer.headers, true) });
    if (received && received.cancel) return fail();
    if (received && received.responseHeaders && typeof received.responseHeaders === 'object') answer.headers = headerValues(received.responseHeaders, false);
  }
  const done = { ...details, statusCode, fromCache: false, ip: '', responseHeaders: headerValues(answer.headers || {}, true) };
  web._notify('responseStarted', done);
  web._notify('completed', done);
  return answer;
}

/** The file `url` (of a custom scheme) is for a window (`context` as respond's), as its handler says: its path (a
 * spooled one for bytes), or null. */
async function resolveToFile(url, context = null) {
  let answer;
  try {
    answer = await respond(url, { context });
  } catch (e) {
    process.stderr.write(`unbound-electron: the handler of ${url} threw: ${e && e.stack ? e.stack : e}\n`);
    return null;
  }
  if (!answer || answer.blocked) return null;
  if (answer.file) return answer.file;
  if (answer.status < 200 || answer.status > 299) return null;
  return spool(url, answer.bytes);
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
  schemesWith,
  spoolSite,
  matchesPattern,
  respond,
  resolveToFile,
};
