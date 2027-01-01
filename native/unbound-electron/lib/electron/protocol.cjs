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
// http and https are the network's (lib/electron/network.cjs), unless the requester's session intercepts the scheme
// (`protocol.handle('https')`): a window's page from the web, its files and its fetches are requested by this process,
// through the same webRequest listeners, with the session's cookies (lib/electron/cookies.cjs) and user agent, their
// redirects followed. The page from the web is spooled as an app's scheme's page is (`<spool>/https/<host>`), so that
// its relative addresses are asked here as it needs them.
//
// Sessions keep what the app sets (preloads, permission handlers, the user agent) and give it back, and keep their
// cookies; the rest of their network side (cache, proxy, host resolver) is not LilyFrame's: the calls are accepted and
// answer empty.

const { EventEmitter } = require('node:events');
const { fileURLToPath } = require('node:url');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { Readable } = require('node:stream');
const { CookieStore } = require('./cookies.cjs');
const { CompileCache, mayKeep } = require('./compile-cache.cjs');
const { HttpCache, PreflightCache } = require('./http-cache.cjs');
const { DomStorage } = require('./dom-storage.cjs');
const { TO_WINDOW } = require('../transport.cjs');

const lazy = {
  get app() {
    return require('./app.cjs').app;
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

/** Who hears that what a session listens to of the web may have changed (windows.cjs: its windows are told). */
const hearing = new Set();
const heard = () => hearing.forEach((hear) => hear());
/** A Map that says when it changes. */
class Said extends Map {
  set(key, value) {
    super.set(key, value);
    heard();
    return this;
  }
  delete(key) {
    const was = super.delete(key);
    if (was) heard();
    return was;
  }
}

class Protocol {
  constructor() {
    this._handlers = new Said(); // scheme → { kind, fn }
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
const SPOOL = 'unbound-electron-schemes-';

/** Removes from `folder` the spools of processes that ended without removing theirs: a folder (not a link) of this user,
 *  of that name, whose process is there no more. */
async function dropLeftovers(folder) {
  for (const name of await fs.promises.readdir(folder)) {
    const [, pid] = /^unbound-electron-schemes-([1-9]\d*)-[A-Za-z0-9]{6}$/.exec(name) || [];
    if (!pid || isRunning(Number(pid))) continue;
    const at = path.join(folder, name);
    const is = await fs.promises.lstat(at).catch(() => null);
    if (is && is.isDirectory() && (!process.getuid || is.uid === process.getuid())) await fs.promises.rm(at, { recursive: true, force: true }).catch(() => {});
  }
}
function isRunning(pid) {
  try {
    process.kill(pid, 0);
    return true;
  } catch (e) {
    return e.code !== 'ESRCH';
  }
}

/** The process's spool folder (made when first needed, gone when the process ends), its user's alone; named after the
 *  process, for the next one to know it when this one crashed. */
function spoolFolder() {
  if (spoolRoot) return spoolRoot;
  spoolRoot = fs.mkdtempSync(path.join(os.tmpdir(), `${SPOOL}${process.pid}-`));
  const root = spoolRoot;
  setTimeout(() => dropLeftovers(os.tmpdir()).catch(() => {}), 5000).unref();
  process.once('exit', () => {
    try {
      fs.rmSync(root, { recursive: true, force: true });
    } catch {}
  });
  return spoolRoot;
}

let documents = 0;
/** A document of the web's own folder in the spool (`spoolSite`'s `within`), and its end, once no page reads it. What the
 *  document names (its sheets, scripts, pictures, fonts) is in it too, apart (`filesOf`), and goes with it: read again
 *  as long as the page is there (a picture decoded again, a sheet cascaded again), and by no other page. */
const kept = new Set();

/** The files whose names go once their page holds them (lilyframe-host's cold::hold), and how many answers named each: a
 *  private page's and those of an answer that says `no-store`. Not a font's nor a film's, which the page opens again by
 *  their names: theirs go with the page. A window's document is kept in memory then (`unnamed`): another process may
 *  open it (a view's page drawn by its window), its file written again (`nameAgain`). */
const nameless = new Map();
const unnamed = new Map();
const sessionOf = (context) => (context && (context.webContents || context).session) || session.defaultSession;
const staysOffDisk = (answer, context) =>
  HELD.test(String(headerOf(answer.headers, 'content-type'))) && (answer.noStore || !sessionOf(context)._restFiles);
const HELD = /^\s*(?:text\/|image\/|application\/(?:x-)?(?:javascript|ecmascript|json)\b)/i;
const isNameless = (file) => nameless.has(file);
function dropName(file) {
  const answers = nameless.get(file);
  if (!answers) return;
  if (answers > 1) nameless.set(file, answers - 1);
  else {
    nameless.delete(file);
    if (unnamed.has(file)) unnamed.set(file, fs.readFileSync(file));
    fs.rmSync(file, { force: true });
  }
}
function nameAgain(file) {
  if (unwritten.has(file)) return;
  const bytes = unnamed.get(file);
  if (!bytes || nameless.has(file)) return;
  fs.writeFileSync(file, bytes, { mode: 0o600, flag: 'wx' });
  nameless.set(file, 1);
}

/**
 * The files of pages given to their windows before they are written (Windows alone), by path: { bytes, number, nameless,
 * links (the windows that have it), failed }. Written first, each was opened by its page a moment later, which waits there
 * for what the system does of a file just made, its antivirus's reading of it for one: some 10 ms a file, 0.8 s of the
 * 1.4 s GitHub's scripts took to start. They go by the window's link instead (`giveTo`, the transport's FILE), then to the
 * disk once the page is no longer coming (`writeLater`), and the windows are told (WRITTEN): their bytes stay in no
 * process's memory. A `nameless` one is never written.
 */
const unwritten = new Map();
/** What was written so, by its path in lower case: the disk has one file for two addresses that differ by their case. */
const spelled = new Map();
const LATER = process.platform === 'win32' && process.env.UNBOUND_ELECTRON_FILES_FIRST !== '1';
/** How long after a file came those there are written. */
const WRITTEN_AFTER = 4000;
let numbered = 0;
let writing = null;
const isUnwritten = (file) => unwritten.has(file);
/** `file` on the disk now, for one that reads it there. */
function writeNow(file) {
  const later = unwritten.get(file);
  if (!later) return;
  unwritten.delete(file);
  fs.mkdirSync(path.dirname(file), { recursive: true, mode: 0o700 });
  fs.writeFileSync(file, later.bytes, { mode: 0o600 });
  if (later.nameless) nameless.set(file, (nameless.get(file) || 0) + 1);
}
/** What the answer that names `file` to the window of `link` says of it (`hold`), its bytes sent before when it is not
 *  written yet; written now for a window that does not take them so. */
function giveTo(link, file) {
  const later = unwritten.get(file);
  if (later && link && link.giveFile && link.giveFile(later.number, file, later.bytes)) {
    if (!later.nameless) later.links.add(link);
    else {
      unwritten.delete(file);
      if (unnamed.has(file)) unnamed.set(file, later.bytes);
    }
    return {};
  }
  writeNow(file);
  return isNameless(file) ? { hold: true } : {};
}
function writeLater() {
  if (writing) return;
  writing = setTimeout(async () => {
    const told = new Map();
    for (const [file, later] of [...unwritten]) {
      if (later.nameless || later.failed || unwritten.get(file) !== later) continue;
      const name = file.toLowerCase();
      if ((spelled.get(name) || file) !== file) {
        later.failed = true;
        continue;
      }
      spelled.set(name, file);
      try {
        await fs.promises.mkdir(path.dirname(file), { recursive: true, mode: 0o700 });
        await fs.promises.writeFile(file, later.bytes, { mode: 0o600 });
      } catch {
        // (A folder where a file is, or the reverse: its windows keep its bytes.)
        later.failed = true;
        continue;
      }
      // (Its page gone meanwhile, its folder with it: not made again.)
      const folder = path.join(spoolFolder(), '.documents', path.relative(path.join(spoolFolder(), '.documents'), file).split(path.sep)[0]);
      if (!kept.has(folder)) {
        await fs.promises.rm(folder, { recursive: true, force: true }).catch(() => {});
        continue;
      }
      // (Another answer came at the same path: that one is written in its turn.)
      if (unwritten.get(file) !== later) continue;
      unwritten.delete(file);
      for (const link of later.links) told.set(link, [...(told.get(link) || []), [file, later.number]]);
    }
    for (const [link, files] of told) if (!link.closed) link.sendJson(TO_WINDOW.WRITTEN, files);
    writing = null;
    if ([...unwritten.values()].some((later) => !later.nameless && !later.failed)) writeLater();
  }, WRITTEN_AFTER);
  writing.unref();
}
function documentFolder() {
  const folder = path.join(spoolFolder(), '.documents', String(++documents));
  kept.add(folder);
  return folder;
}
const filesOf = (folder) => folder && path.join(folder, '.files');
function dropDocument(folder) {
  kept.delete(folder);
  for (const [name, file] of spelled) if (folder && file.startsWith(folder + path.sep)) spelled.delete(name);
  for (const names of [nameless, unnamed, unwritten]) for (const file of names.keys()) if (folder && file.startsWith(folder + path.sep)) names.delete(file);
  if (folder && spoolRoot && path.dirname(folder) === path.join(spoolRoot, '.documents')) fs.rm(folder, { recursive: true, force: true }, () => {});
}

/**
 * The folder a scheme's host is mirrored in (`<spool>/<scheme>/<host>`: a page there reads its relative addresses
 * from it), and the address it stands for (`<scheme>://<host>`); null for an address it cannot hold. `within`: a folder
 * of its own for a document, in place of the spool every page shares.
 */
function spoolSite(url, within = null) {
  let u;
  try {
    u = new URL(url);
  } catch {
    return null;
  }
  const scheme = u.protocol.slice(0, -1);
  const host = u.host || '_';
  if (!/^[a-z][a-z0-9+.-]*$/i.test(scheme) || /[/\\]|^\.\.?$/.test(host)) return null;
  // (A port's colon, and an IPv6 address's, as a name Windows allows: `127.0.0.1!8080`.)
  return { root: path.join(within || spoolFolder(), scheme, host.replace(/:/g, '!')), base: `${scheme}://${u.host}`, pathname: u.pathname, search: u.search };
}

/**
 * A name of an address as a file's. A page is named to its window with its query and its fragment after it: a `?` and a `#`
 * that are the name's own (`/a%23b`) are written otherwise, or the window looked for `/a` and closed. So are a `:` and a `\`,
 * which it takes for a drive's and for what parts two names (`/a:b/` closed its window); and, on Windows, what
 * the system refuses in a name: it takes none of `< > : " | ? * \\`, no control character, and drops a
 * last dot or space. Each is at its place in U+F000 to U+F07F, as Cygwin and WSL write them. The window reads the address
 * back (lilyframe-compiler's site.rs, `scheme_site_address`). `/wiki/File:a.png` was the stream `a.png` of a file `File`:
 * its window closed; `/a|b` was a page whose `location` was another.
 */
const REFUSED = process.platform === 'win32' ? /[<>:"|?*#\\\x01-\x1f]|[. ]$/g : /[?#:\\]/g;
const fileName = (name) => name.replace(REFUSED, (c) => String.fromCharCode(0xf000 + c.charCodeAt(0)));

/**
 * The bytes a handler answered for `url`, written where the spool mirrors it (a path ending in `/`: its index.html);
 * where that cannot be (a file where a folder is needed, or the reverse), under its site's .other folder. With
 * `options.query`, an address with a query has a file of its own beside the one its path names (`image~<hash>` for
 * `/image?id=2`, its extension kept): another resource, as a browser's cache keys it. Only a page's subresource takes
 * it: a document's address is read back from its place in the mirror (its query kept apart), so it keeps its path's.
 * Two documents of one path (two searches, opened together) were then one file, the last one written, and both windows
 * showed that one: a document is in a folder of its own (`options.within`).
 */
function spool(url, bytes, options = {}) {
  const site = spoolSite(url, options.within);
  if (!site) return null;
  let rel;
  try {
    rel = decodeURIComponent(site.pathname);
  } catch {
    rel = site.pathname;
  }
  if (rel === '' || rel.endsWith('/')) rel += 'index.html';
  const names = rel.split('/').filter((p) => p && p !== '.' && p !== '..').map(fileName);
  // (Before, `/image?id=1` and `/image?id=2` were one file, the one written last: a page's two pictures drawn alike,
  // the host's store keeping the first one's decoded under that path.)
  if (options.query && site.search && names.length) {
    const last = names[names.length - 1];
    const ext = path.extname(last);
    const hash = require('node:crypto').createHash('sha256').update(site.search).digest('hex').slice(0, 16);
    names[names.length - 1] = `${last.slice(0, last.length - ext.length)}~${hash}${ext}`;
  }
  const file = path.join(site.root, ...names);
  const inside = path.relative(site.root, file);
  const write = (to) => {
    if (LATER && options.later && options.within) {
      unwritten.set(to, { bytes, number: ++numbered, nameless: !!options.nameless, links: new Set(), failed: false });
      if (!options.nameless) writeLater();
      return to;
    }
    unwritten.delete(to);
    fs.mkdirSync(path.dirname(to), { recursive: true, mode: 0o700 });
    // (A page may hold the one before it: another file, not that one written over.)
    if (options.nameless) fs.rmSync(to, { force: true });
    fs.writeFileSync(to, bytes, { mode: 0o600, flag: options.nameless ? 'wx' : 'w' });
    if (options.nameless) nameless.set(to, (nameless.get(to) || 0) + 1);
    return to;
  };
  if (inside && !inside.startsWith('..') && !path.isAbsolute(inside)) {
    try {
      return write(file);
    } catch {}
  }
  const name = require('node:crypto').createHash('sha256').update(url).digest('hex').slice(0, 32) + path.extname(file);
  // (In its site's folder: whose it is, the window knows by its place (`kept_at_its_origin`): an iframe of the page's own
  // site, at `/embed/player` after a file was `/embed`, is its page's to reach.)
  for (const folder of [site.root, options.within || spoolFolder()]) {
    try {
      return write(path.join(folder, '.other', name));
    } catch {}
  }
  return null;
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

/** Whether a filter may let an address of the web through: it has no pattern, or one of the web's schemes or of any (`*`, `<all_urls>`). */
const mayBeWeb = (filter) => !(filter && Array.isArray(filter.urls) && filter.urls.length) || filter.urls.some((p) => /^(?:<all_urls>|\*|https?|wss?)/i.test(String(p)));

class WebRequest {
  constructor() {
    this._listeners = new Said();
  }
  /** Whether one of its listeners hears of requests of the web. */
  get _ofWeb() {
    return [...this._listeners.values()].some((l) => mayBeWeb(l.filter));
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

/** A session's HTTP cache until the application says something of it: Chromium's switches. */
function usualCache() {
  const { commandLine } = lazy.app;
  if (commandLine.hasSwitch('disable-http-cache')) return null;
  const most = Number(commandLine.getSwitchValue('disk-cache-size'));
  return most > 0 ? { maxBytes: most } : {};
}

/** Where a persistent session keeps `name` (its cookies, its pages' localStorage; null for an in-memory one): in its
 *  folder of the app's user data. */
function sessionFile(partition, name) {
  const p = String(partition);
  if (p.startsWith('path:')) return path.join(p.slice(5), name);
  if (p !== '' && !p.startsWith('persist:')) return null;
  const userData = lazy.app.getPath('userData');
  if (!userData) return null;
  return p === '' ? path.join(userData, name) : path.join(userData, 'Partitions', encodeURIComponent(p.slice(8)), name);
}

class Session extends EventEmitter {
  constructor(partition) {
    super();
    this.partition = partition;
    this.protocol = partition === '' ? protocol : new Protocol();
    this.webRequest = new WebRequest();
    this._preloads = [];
    this._userAgent = '';
    this._spellcheck = false;
    // (Its cookies: what the servers its windows' pages are loaded from set, what their pages' document.cookie reads and
    // writes, kept in its folder of the app's user data when it is persistent: lib/electron/cookies.cjs.)
    this.cookies = new CookieStore(() => sessionFile(partition, 'unbound-cookies.json'));
    // (Its pages' localStorage: lib/electron/dom-storage.cjs.)
    this._localStorage = new DomStorage(() => sessionFile(partition, 'unbound-local-storage'));
    // (What its pages' compilations leave for their next load, when it is asked for: lib/electron/compile-cache.cjs.)
    this._compiled = new CompileCache(() => sessionFile(partition, 'compiled'));
    // (What servers let it keep of their answers: lib/electron/http-cache.cjs.)
    this._http = new HttpCache(() => sessionFile(partition, 'http-cache'), usualCache);
    this._preflights = new PreflightCache();
    this.serviceWorkers = Object.assign(new EventEmitter(), { getAllRunning: () => ({}), getFromVersionID: () => null });
    this.extensions = Object.assign(new EventEmitter(), { getAllExtensions: () => [], loadExtension: () => Promise.reject(new Error('unbound-electron: no extensions')), removeExtension() {}, getExtension: () => null });
    this.netLog = { startLogging: () => Promise.resolve(), stopLogging: () => Promise.resolve(), currentlyLogging: false };
    this.availableSpellCheckerLanguages = [];
    this.storagePath = null;
    this.isPersistent = () => partition === '' || /^(persist|path):/.test(String(partition));
    this._saysRestFiles = null;
    this._refusesCache = false;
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
  /** Whether what its pages ask of the web is all this process's to ask: a webRequest listener hears of it, or a handler answers it. Their
   *  windows' own network carries the rest (windows.cjs says it to them, `filtered`). */
  get _filtersWeb() {
    return this.webRequest._ofWeb || [...WEB].some((scheme) => this.protocol._handlers.has(scheme));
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
  /** unbound-electron's own (http-cache.cjs): `{ folder, maxBytes }` for its HTTP cache, or null for none. On in the session's own folder otherwise. */
  setHttpCache(options) {
    this._http.set(options);
    this._refusesCache = !options;
  }
  clearCache() {
    this._preflights.clear();
    return this._http.clear();
  }
  /** (Of what it may clear, the pages' localStorage: of `options.origin` only when it is given, unless `options.storages`
   *  leaves it out. What servers let it keep is `clearCache`'s to empty, as in Electron.) */
  clearStorageData(options) {
    const { origin, storages } = options || {};
    if (!Array.isArray(storages) || !storages.length || storages.includes('localstorage')) {
      let of;
      try {
        of = origin === undefined ? undefined : new URL(String(origin)).origin;
      } catch {}
      this._localStorage.clear(of === undefined || of === 'null' ? origin : of);
    }
    return Promise.resolve();
  }
  clearCodeCaches() {
    return Promise.resolve();
  }
  /** unbound-electron's own: whether the pictures of its pages at rest may be put away in a file with no name (never those
   *  an answer sends `no-store`, nor any of such a page's). Not said, only when it keeps its answers on a disk already
   *  (`setHttpCache`): never in memory, nor in a private window whose profile is a folder that goes with it. */
  setRestFiles(allowed) {
    this._saysRestFiles = !!allowed;
  }
  /** Whether what its pages bring may stay on the disk once they are gone, in the caches all pages share (their fonts
   *  decoded, their scripts compiled): not for a session in memory, nor one told to keep no answer (`setHttpCache(null)`)
   *  or nothing at rest. An app that says nothing has them, as Chromium has its own. */
  get _keeps() {
    return this.isPersistent() && !this._refusesCache && this._saysRestFiles !== false;
  }
  get _restFiles() {
    return this._saysRestFiles ?? (this.isPersistent() && this._http.asked);
  }
  /** unbound-electron's own (compile-cache.cjs): `{ folder, maxBytes }`, or null for none. */
  setCompileCache(options) {
    this._compiled.set(options);
  }
  clearCompileCache() {
    return this._compiled.clear();
  }
  clearHostResolverCache() {
    return Promise.resolve();
  }
  clearAuthCache() {
    return Promise.resolve();
  }
  flushStorageData() {
    this._localStorage.flush();
  }
  getCacheSize() {
    return this._http.size();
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
  /** Electron's: a connection opened ahead to `options.url`'s origin (one, whatever `numSockets` asks). */
  preconnect(options) {
    if (!options || typeof options.url !== 'string') throw new TypeError('Must pass a valid URL to preconnect');
    if (!this.protocol._handlers.has('https')) require('./network.cjs').preconnect(options.url);
  }
  downloadURL() {}
  createInterruptedDownload() {}
  getStoragePath() {
    return this.storagePath;
  }
  getSharedDictionaryUsageInfo() {
    return Promise.resolve([]);
  }
  /** Electron's session.fetch: a fetch through this session (system.cjs's fetchWithSession, net-fetch.ts's). */
  fetch(input, init) {
    return require('./system.cjs').fetchWithSession(input, init, this);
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

/** How many times a listener's redirectURL may send a request elsewhere, and a server's redirects (Chromium's 20). */
const MAX_REDIRECTS = 5;
const MAX_NETWORK_REDIRECTS = 20;

/** A page's Content-Security-Policy holds for its requests, at every address a redirect leads to (`refusedByPolicy`).
 *  UNBOUND_ELECTRON_TRACE_POLICY=1: what it would refuse is told on stderr, and nothing is refused. */
const TRACES_POLICIES = process.env.UNBOUND_ELECTRON_TRACE_POLICY === '1';

/** An address on the application's own output, without its query nor what follows, nor a name and a password: they may be the user's. */
const shownAddress = (address) => String(address).split(/[?#]/)[0].replace(/^([a-z][a-z0-9+.-]*:\/\/)[^/]*@/i, '$1').slice(0, 300);
/** A line for that output, each address of the web in it so: where a request was sent on to among them. */
const shownText = (text) => String(text).replace(/\bhttps?:\/\/[^\s"]+/gi, (at) => {
  const end = /['),.;:]*$/.exec(at)[0];
  return shownAddress(at.slice(0, at.length - end.length)) + end;
});

/** What Chromium's console calls what a directive judges (159, test/fixtures/policy-text). */
const ASKED_FOR = {
  'script-src-elem': 'Loading the script ',
  'style-src-elem': 'Loading the stylesheet ',
  'img-src': 'Loading the image ',
  'font-src': 'Loading the font ',
  'media-src': 'Loading media from  ',
  'worker-src': 'Creating a worker from ',
  'frame-src': 'Framing ',
  'connect-src': 'Connecting to ',
};

/** What the console says of a request `why` (csp.cjs's `refusal`) refuses, asked for as `name`'s. An iframe's is told by the
 *  browser and not by its page: no more of its address than the origin, no word that names no address, in its own order. */
function policySays({ name: by, words }, name, url) {
  const framed = name === 'frame-src';
  const { sourceOf } = require('./csp.cjs');
  const said = framed ? words.filter((word) => /^(?:\*|'self'|'none')$/i.test(word) || sourceOf(word)) : words;
  const instead = by === name ? '' : ` Note that '${name}' was not explicitly set, so '${by}' is used as a fallback.`;
  const what = `${ASKED_FOR[name]}'${framed ? `${new URL(url).origin}/` : url}' violates the following Content Security Policy directive: "${[by, ...said].join(' ')}".`;
  return framed ? `${what} The request has been blocked.${instead}` : `${what}${instead} The action has been blocked.`;
}

/** Why the policy of the document that asks refuses a request to `url`, as its console says it; null when it does not.
 *  `sent`: sent on there. (Before the session's listeners hear of it, as Blink asks its document first.) */
function refusedByPolicy(url, init, sent) {
  const { context } = init;
  if (!context || context.browser || context.resourceType === 'mainFrame') return null;
  // (`subFrame`: an iframe's document its page's own script holds, asked for as a file.)
  const what = destinationOf(init) || (context.resourceType === 'subFrame' ? 'iframe' : null);
  // (An iframe's page is judged by the document it is in (`heldBy`), whoever sent it there; a window's own by none.)
  const asker = context.page && !context.frame ? context.page : context.frame || context.webContents || {};
  const by = context.heldBy || { policies: context.policies || asker._policies, url: context.initiator };
  if (!by.policies || !by.policies.length || !URL.canParse(url)) return null;
  // (A scheme its app registered to be out of their reach: `bypassCSP`.)
  if (privileged.get(new URL(url).protocol.slice(0, -1))?.bypassCSP === true) return null;
  const { FOR, refusal } = require('./csp.cjs');
  const name = FOR[what];
  // ('self' is the address the policy came with, in a sandbox too, where its page has no origin.)
  const why = name ? refusal(by.policies, name, url, URL.canParse(by.url) ? by.url : null, sent, !TRACES_POLICIES) : null;
  if (TRACES_POLICIES) {
    const line = why ? `${name} by ${why.name} ${why.words.join(' ')}` : name ? '' : 'not judged, its page does not say what for';
    if (line) process.stderr.write(`unbound-electron: policy ${shownAddress(by.url)} -> ${shownAddress(url)}${sent ? ' (sent on)' : ''}: ${line}\n`);
    return null;
  }
  return why && policySays(why, name, url);
}

/** Whether a request is of the app's own page: one at an address of an app's scheme or of a file, or a document it made, which asks
 *  at its address (a srcdoc's, a blob: worker). Any other is not, one that does not say where it is from included: a page of
 *  the web, a document of no origin (a sandbox, a data: address) whoever made it. */
const isOwn = (initiator, context) => !!context && !context.opaque && /^(?!(?:https?|data|blob|about|javascript):)[a-z][a-z0-9+.-]*:/i.test(initiator);

/** The origin a page of the app's own scheme asks the web from, as Chromium says it: `app://host` for a standard scheme, `null` for any
 *  other. None (null) for a file: Electron gives its pages every origin's answers (its fuse grantFileProtocolExtraPrivileges). */
function ownOrigin(initiator, context) {
  const [, scheme, host] = (isOwn(initiator, context) && /^([a-z][a-z0-9+.-]*):\/*([^/?#]*)/i.exec(initiator)) || [];
  if (!scheme || /^file$/i.test(scheme)) return null;
  return host && schemesWith('standard').includes(scheme.toLowerCase()) ? `${scheme}://${host}`.toLowerCase() : 'null';
}

/** Why what reads `url` of an app's scheme for a page of `origin` that is not the app's own (`fetches`: its script's fetch) is not
 *  asked for, as the console says it; null when it is (CORS judges the answer then). By the scheme's privileges, each false
 *  unless the app says it (`registerSchemesAsPrivileged`), and never where a server sent it on (Fetch, « HTTP-redirect fetch »). */
function notFetched(url, scheme, origin, mode, { fetches, sentOn }) {
  const [, { supportFetchAPI, corsEnabled } = {}] = [...privileged].find(([name]) => name.toLowerCase() === scheme) || [];
  if (sentOn) return `Fetch API cannot load ${url}. Redirect to a scheme that is not HTTP(S).`;
  if (mode === 'same-origin') return `Fetch API cannot load ${url}. Request mode is "same-origin" but the URL's origin is not same as the request origin ${origin}.`;
  if (fetches && supportFetchAPI !== true) return `Fetch API cannot load ${url}. URL scheme "${scheme}" is not supported.`;
  if (corsEnabled === true || mode === 'no-cors') return null;
  const enabled = ['http', 'https', 'data', ...[...privileged].filter(([, p]) => p.corsEnabled === true).map(([s]) => s)];
  return `Access to fetch at '${url}' from origin '${origin}' has been blocked by CORS policy: Cross origin requests are only supported for protocol schemes: ${enabled.join(', ')}.`;
}

/** The schemes the network answers when the requester's session does not intercept them. */
const WEB = new Set(['http', 'https']);

/**
 * The mode and destination Blink fetches a file a page names with, by its webRequest type (what asked for it:
 * windows.cjs's typeAsked): a classic script, a style sheet and an image no-cors (the HTML spec's
 * fetches without a crossorigin attribute), a font cors (CSS Fonts: css_font_face_src_value.cc asks it anonymous).
 * `other` does not say what the file is for, and is sent no Fetch Metadata.
 */
const SUBRESOURCE = {
  script: { mode: 'no-cors', destination: 'script' },
  stylesheet: { mode: 'no-cors', destination: 'style' },
  image: { mode: 'no-cors', destination: 'image' },
  font: { mode: 'cors', destination: 'font' },
};
/** Those one type is not enough for (`context.askedAs`): a worker's own script, and what a player plays. */
const ASKED_AS = {
  __proto__: null,
  worker: { mode: 'same-origin', destination: 'worker' },
  video: { mode: 'no-cors', destination: 'video' },
  audio: { mode: 'no-cors', destination: 'audio' },
};
/** A module, or a script with a `crossorigin` attribute (`context.module`, its credentials): what it exports is its page's to read, so another origin's is CORS's to let
 *  through. */
const MODULE = { mode: 'cors', destination: 'script' };
/** An img with a `crossorigin` attribute (`context.picture`, its credentials; `no-cors` without one). */
const PICTURE = { mode: 'cors', destination: 'image' };
/** The credentials of a file asked under CORS by the page's markup (`MODULE`, `PICTURE`); none for any other. */
const underCors = (context) => (context && (context.module || (context.picture !== 'no-cors' && context.picture))) || null;
/** The mode and destination of a request for a file its page names; null for any other, and where nobody said what it is for. */
function subresourceOf({ mode, context }) {
  if (mode || (context && context.fromPage)) return null;
  if (underCors(context)) return context.module ? MODULE : PICTURE;
  return (context && (ASKED_AS[context.askedAs] || SUBRESOURCE[context.resourceType])) || null;
}
/** What a request is for, as Fetch names it, or null: what its Sec-Fetch-Dest says, and what a policy judges it by. */
function destinationOf(init) {
  const file = subresourceOf(init);
  return init.destination || (init.context && init.context.fromPage ? 'empty' : file && file.destination) || null;
}

/**
 * The answer to a request of `url` ({ method, headers, body, context, … }) as respond() of a protocol gives it
 * ({ file } or { status, statusText, headers, bytes }, with the address answered, `url`, and `redirected`), { blocked }
 * when a webRequest listener cancelled it, { failed: { errno, code } } when the network failed it (Chromium's code),
 * null when nothing serves its scheme. An app's scheme is answered by a handler of any session (the default session's
 * first); http and https by the requester's session's handler (`protocol.handle('https')`) when it has one, else by the
 * network (lib/electron/network.cjs), its cookies the session's.
 *
 * `context` is the requester: { webContents, frame (an iframe's WebFrameMain: `details.frame`; its page's main frame
 * without one), resourceType, initiator (the page's address), opaque (the frame's origin is opaque: requests made
 * from `null`), page (the page that asks for what outlives it: { url, referrerPolicy, left (once its window shows another) },
 * taken for its webContents' own page), fromPage (a page's own
 * fetch: the headers it may not set left out), onRedirect(url, status) (false cancels) }; the webContents's session's
 * webRequest listeners see the request first, as Electron's do. A page's fetch also gives `credentials` ('omit',
 * 'same-origin', 'include') and `mode` ('cors', 'no-cors', 'same-origin', 'navigate'): another origin's answer is
 * then CORS's to let through.
 */
async function respond(url, init = {}, redirects = 0) {
  const asked = Date.now();
  const answer = await respondOnce(url, init, redirects);
  // (UNBOUND_ELECTRON_TRACE_SCHEMES=1: each request of an app's scheme or of the network and its answer, on stderr, how
  // long it took and when it came.)
  if (process.env.UNBOUND_ELECTRON_TRACE_SCHEMES === '1') {
    const what = !answer
      ? 'no handler'
      : answer.blocked
        ? 'blocked'
        : answer.failed
          ? `failed net::${answer.failed.code} (${answer.failed.errno})`
          : answer.file
            ? `file ${answer.file}`
            : answer.redirected && answer.url && answer.url !== url
              ? `redirected to ${answer.url}`
              : answer.stream
                ? `${answer.status} streamed`
                : `${answer.status} ${answer.bytes ? answer.bytes.length : 0} bytes`;
    process.stderr.write(`unbound-electron: ${String(init.method || 'GET').toUpperCase()} ${url} (${(init.context && init.context.resourceType) || 'other'}) → ${what} in ${Date.now() - asked} ms, clock ${Date.now()}\n`);
  }
  return answer;
}

/** A body on its way that nobody reads, read to its end (its connection serves again), and kept when its answer may be
 *  (http-cache.cjs's `keep`). */
function readOver({ stream, keep }) {
  if (!keep) return void stream.resume();
  let kept = [];
  let size = 0;
  stream.on('data', (bytes) => {
    size += bytes.length;
    if (size > keep.most) kept = null;
    else if (kept) kept.push(bytes);
  });
  stream.on('end', () => kept && keep.write(Buffer.concat(kept, size)));
}

/** The value of a header of an object of them, by its name in any case ('' when absent). */
function headerOf(headers, name) {
  const key = Object.keys(headers || {}).find((k) => k.toLowerCase() === name);
  return key === undefined ? '' : headers[key];
}

/** An address's site: its scheme and its registrable domain. */
function siteAt(address) {
  try {
    const u = new URL(address);
    return `${u.protocol}//${require('./public-suffix.cjs').domainAndRegistry(u.hostname) || u.host}`;
  } catch {
    return '';
  }
}

/** The site of the page at `top`, and that of the iframe at `own` in it when it is another. */
function sitesOf(top, own = top) {
  return [...new Set([top, own].map(siteAt))].join(' ');
}

/** The sites a request is made for, by which the HTTP cache keeps its answer (Chromium's network isolation key): its
 *  window's page's, a window's page's own for the page itself; and the iframe's it is for, or whose document it is. */
function siteOf(url, context, initiator) {
  const { webContents: wc, resourceType, frame, coming, page } = context || {};
  // (`coming`: the page on its way that names it, its window still on the one before.)
  const top = resourceType === 'mainFrame' ? url : coming || (page && page.url) || (wc && wc.getURL && wc.getURL()) || initiator || url;
  // (A document of no origin has answers of its own: those the user's cookies brought are not for it.)
  return sitesOf(top, resourceType === 'subFrame' ? url : frame ? initiator : top) + (context && context.opaque && resourceType !== 'subFrame' ? ' null' : '');
}

/** Whose entries of the caches all pages share (keep.rs) the page at `top` has, or the iframe at `own` in it: 32
 *  hexadecimal digits of their sites (`sitesOf`), as the HTTP cache's. */
function cacheSite(top, own = top) {
  return require('node:crypto').createHash('sha256').update(sitesOf(top, own)).digest('hex').slice(0, 32);
}

/**
 * How a request of `url` stands to the site of its address, for its cookies' SameSite (cookies.cjs's NEAR), as net's
 * ComputeSameSiteContextForRequest finds it from the request's site for cookies and its initiator. `context` is the
 * requester, as respond's. A window's page: `strict` when its app, its user or a page of the site takes it there, else
 * `lax`, or `lax-unsafe` for a POST. Anything a page asks (its files, its fetches, an iframe's document; its script's
 * document.cookie): `strict` when every frame from the one that asks to the window's page is of the site, else `cross`;
 * a frame of an opaque origin is of none. The addresses a request was sent on by do not count, as Chromium counts them no
 * more. The main process's own requests are their site's (electron_api_url_loader.cc). `navigates`: the request is for a
 * window's page or an iframe's document (`context.frame` that iframe), by `method`.
 */
function sameSiteOf(url, context, { navigates = false, method = 'GET' } = {}) {
  const wc = context && context.webContents;
  if (!wc || context.browser) return 'strict';
  const { originRelation } = require('./network.cjs');
  const near = (address) => originRelation(url, address) !== 'cross-site';
  if (navigates && context.resourceType === 'mainFrame') {
    if (!context.initiator || near(context.initiator)) return 'strict';
    return /^(GET|HEAD|OPTIONS|TRACE)$/.test(method) ? 'lax' : 'lax-unsafe';
  }
  // (An iframe's document is asked by the frame around it, whatever the iframe showed or is to be.)
  if (context.opaque && !navigates) return 'cross';
  // (`_apart`: within a page of an opaque origin that has no frame of its own.)
  for (let f = context.frame; f && f !== wc.mainFrame; f = f.parent) {
    if (f._apart || ((f !== context.frame || !navigates) && (f._opaque || !near(f.url)))) return 'cross';
  }
  const page = context.coming || (context.page && context.page.url) || (wc.getURL && wc.getURL()) || context.initiator;
  return !page || (near(page) && (!context.initiator || near(context.initiator))) ? 'strict' : 'cross';
}

/** An object of headers without the one named `name` (in any case). */
function withoutHeader(headers, name) {
  const out = {};
  for (const [k, v] of Object.entries(headers || {})) if (k.toLowerCase() !== name) out[k] = v;
  return out;
}

async function respondOnce(url, init = {}, redirects = 0) {
  const against = refusedByPolicy(url, init, redirects > 0);
  if (against) return { failed: require('./network.cjs').failure('BLOCKED_BY_CSP'), console: against, byPolicy: true };
  const { method = 'GET', headers = {}, body = null, context = null } = init;
  let parsed;
  try {
    parsed = new URL(url);
  } catch {
    return null;
  }
  const scheme = parsed.protocol.slice(0, -1).toLowerCase();
  const wc = (context && context.webContents) || null;
  const ses = (wc && wc.session) || (context && context.session) || session.defaultSession;
  const web = ses.webRequest;
  const isWeb = WEB.has(scheme);
  // (The main process's own request (net.fetch, net.request: `context.browser`), as Electron's SimpleURLLoaderWrapper
  // makes it: no Accept or Referer of the browser's, and the session's handlers skipped when it asks
  // (`bypassCustomProtocolHandlers`, electron_api_url_loader.cc).)
  const browser = !!(context && context.browser);
  // (http and https: the requester's session's own interception, else the network; an app's scheme: any session's.)
  const handlers = init.bypassCustomProtocolHandlers ? [] : isWeb ? (ses.protocol._handlers.has(scheme) ? [ses.protocol] : []) : protocolsFor(scheme);
  if (!handlers.length && !isWeb) return null;
  // Creating sessions, installing handlers and opening local files don't need
  // Node's HTTP agents. Load them only when we have a request to handle.
  const network = require('./network.cjs');
  const upper = String(method || 'GET').toUpperCase();
  const resourceType = (context && context.resourceType) || 'other';
  const fromPage = !!(context && context.fromPage);
  const initiator = (context && context.initiator) || '';
  // (A frame of an opaque origin, a sandbox's without allow-same-origin (`context.opaque`): its requests made from the
  // origin `null`, as Chromium's, every address another origin's: same-origin credentials send no cookie, CORS asks
  // the answer to allow `null`, a same-origin mode fails.)
  // (`cors`: the origin of a request a redirect sent on under CORS, which holds to its end (Fetch's HTTP-redirect fetch):
  // back at its page's own origin too, and `null` once one other origin sent it to another.)
  const pageOrigin = init.cors || (context && context.opaque ? 'null' : network.originOf(initiator) || (isWeb ? ownOrigin(initiator, context) : null));
  const crossOrigin = !!init.cors || (!!pageOrigin && parsed.origin !== pageOrigin);
  // (What the request is for: a page's fetch its own mode, destination `empty`; a navigation `navigate` (loadPage);
  // a file the page names the mode and destination Blink fetches it with, by its type.)
  const subresource = subresourceOf(init);
  const mode = init.mode || (fromPage ? 'cors' : subresource ? subresource.mode : 'no-cors');
  const destination = destinationOf(init);
  const credentials = init.credentials || (subresource && underCors(context)) || (fromPage || (subresource && mode === 'cors') ? 'same-origin' : 'include');
  const withCookies = credentials === 'include' || (credentials === 'same-origin' && !crossOrigin);
  // (Which of them, by their SameSite; an answer that is a window's page may set any (ComputeSameSiteContextForResponse).)
  const site = isWeb && withCookies ? sameSiteOf(url, context, { navigates: mode === 'navigate', method: upper }) : 'cross';
  const setting = { site: mode === 'navigate' && resourceType === 'mainFrame' ? 'strict' : site };
  // (CORS: a page's own request to another origin, and a font of another origin, unless the window's webSecurity is
  // off.)
  const webSecurity = !(wc && wc._prefs && wc._prefs.webSecurity === false);
  // (An app's scheme too, for what a page reads, a fetch, a module, a worker: another origin's to any but the app's own pages
  // (`isOwn`), as Chromium has it of any scheme `corsEnabled`; its privileges say what may be fetched at all. Not told by
  // `crossOrigin`: an app's address has the origin `null` too, as a sandboxed page's or a data: one's, which read it so.)
  const reads = fromPage || (!!subresource && mode !== 'no-cors');
  const foreign = !isWeb && reads && webSecurity && !browser && !isOwn(initiator, context);
  if (foreign) {
    const why = notFetched(url, scheme, pageOrigin || 'null', mode, { fetches: fromPage, sentOn: redirects > 0 });
    if (why) return { failed: network.failure('FAILED'), console: why };
  }
  const cors = foreign ? mode === 'cors' : isWeb && (fromPage || !!subresource) && crossOrigin && webSecurity && mode === 'cors';
  if (isWeb && fromPage && crossOrigin && webSecurity && mode === 'same-origin') {
    return { failed: network.failure('FAILED'), console: `Fetch API cannot load ${url}. Request mode is "same-origin" but the URL's origin is not same as the request origin ${pageOrigin}.` };
  }

  let requestHeaders = {};
  for (const [k, v] of Object.entries(headerValues(headers, false))) {
    if (!(isWeb && fromPage && network.forbiddenRequestHeader(k))) requestHeaders[k] = v;
  }
  const has = (name) => Object.keys(requestHeaders).some((k) => k.toLowerCase() === name);
  if (!has('user-agent')) {
    if (wc && typeof wc.getUserAgent === 'function') requestHeaders['User-Agent'] = wc.getUserAgent();
    else if (isWeb) requestHeaders['User-Agent'] = ses.getUserAgent();
  }
  let referrer = '';
  let policy = '';
  let first = '';
  let posts;
  if (isWeb) {
    // (What a browser adds: what it accepts, its languages, where the request comes from, the session's cookies.)
    if (!has('accept') && !browser) requestHeaders['Accept'] = network.ACCEPT[resourceType] || '*/*';
    if (!has('accept-language')) {
      let locale = 'en-US';
      try {
        locale = lazy.app.getLocale() || locale;
      } catch {}
      requestHeaders['Accept-Language'] = network.acceptLanguage(locale);
    }
    // (The document's own policy, unless the request has one; a document of an opaque origin says nothing of itself.)
    const document = mode === 'navigate' ? null : (context && context.frame) || wc;
    const page = context && context.page && !context.frame ? context.page : null;
    policy = network.policyFor(context && context.coming ? { _referrerPolicy: context.referrerPolicy } : page || document, init.referrerPolicy || (context ? context.said : undefined));
    first = init.firstPolicy ?? policy;
    const from = init.referrer !== undefined ? init.referrer : context && context.opaque ? '' : initiator;
    referrer = (from && network.referrerFor(from, url, policy)) || '';
    if (referrer) requestHeaders['Referer'] = referrer;
    // (A font's and a module's say it to their page's own site too, as Blink's.)
    const says = cors || (!!subresource && mode === 'cors') || (fromPage && upper !== 'GET' && upper !== 'HEAD');
    if (pageOrigin && says) requestHeaders['Origin'] = pageOrigin;
    // (A navigation that posts: its initiator's origin; `null` for the browser's own (navigation_request.cc,
    // AddAdditionalRequestHeaders) and where it has no referrer to say. Sent on, it says the same whatever the policy of
    // the answer that sends it on, and `null` from the first that sends it to another origin.)
    if (mode === 'navigate' && upper !== 'GET' && upper !== 'HEAD' && !has('origin')) requestHeaders['Origin'] = posts = init.posts ?? ((referrer && pageOrigin) || 'null');
    if (withCookies) {
      const cookie = ses.cookies.header(url, { site });
      // (The store's cookies in place of a Cookie header the request was given, as URLRequestHttpJob sets it.)
      if (cookie) {
        requestHeaders = withoutHeader(requestHeaders, 'cookie');
        requestHeaders['Cookie'] = cookie;
      }
    }
    // (What the network service adds before the session's listeners see the request (sec_header_helpers.cc,
    // url_request_http_job.cc): Fetch Metadata, for a request whose destination is known, and Accept-Encoding. A
    // redirect to an address that is not potentially trustworthy carries none of the Sec- headers of the hops before.)
    const chain = Array.isArray(init.urlChain) ? init.urlChain : [];
    const meta = destination ? network.fetchMetadata(url, { chain, initiator: context && context.opaque ? 'null' : initiator || null, mode, destination, userActivation: !!init.userActivation }) : null;
    if (meta) {
      // (Sec-Fetch-User only for a request with the user's activation: a request's own is removed, as
      // SetSecFetchUserHeader does.)
      if (!meta['Sec-Fetch-User']) requestHeaders = withoutHeader(requestHeaders, 'sec-fetch-user');
      for (const [k, v] of Object.entries(meta)) {
        if (k === 'Sec-Fetch-Mode' && has('sec-fetch-mode')) continue;
        requestHeaders = withoutHeader(requestHeaders, k.toLowerCase());
        requestHeaders[k] = v;
      }
    } else if (chain.length && !network.potentiallyTrustworthy(url)) {
      for (const k of Object.keys(requestHeaders)) if (/^sec-(fetch|ch)-/i.test(k)) delete requestHeaders[k];
    }
    const encoding = network.acceptEncoding(url, requestHeaders);
    if (encoding) requestHeaders['Accept-Encoding'] = encoding;
  }
  const details = {
    id: init.id || nextRequestId++,
    url,
    method: upper,
    referrer,
    timestamp: Date.now(),
    resourceType,
    // (Not Electron's: the origin of the page that asks, as Chromium's own webRequest has it. A page on its way asks before
    // its window's address is its own.)
    ...(initiator ? { initiator: network.originOf(initiator) } : {}),
    // (The frame it is for: an iframe's own WebFrameMain when one asks, its page's main frame otherwise; null for a page
    // that was left, as Electron has it of a frame that is gone.)
    ...(wc ? { webContentsId: wc.id, webContents: wc, frame: context && context.page && context.page.left ? null : (context && context.frame) || wc.mainFrame } : {}),
    ...(body != null && upper !== 'GET' && upper !== 'HEAD' ? { uploadData: [{ type: 'rawData', bytes: Buffer.isBuffer(body) ? body : Buffer.from(String(body)) }] } : {}),
  };
  let answer = null;
  // (A body on its way that nobody will read: its request ended.)
  const unread = () => answer && answer.stream && answer.stream.destroy();
  const fail = () => {
    unread();
    web._notify('errorOccurred', { ...details, fromCache: false, error: 'net::ERR_BLOCKED_BY_CLIENT' });
    return { blocked: true };
  };
  const failNetwork = (f, message) => {
    unread();
    web._notify('errorOccurred', { ...details, fromCache: false, error: `net::${f.code}` });
    return message ? { failed: f, console: message } : { failed: f };
  };
  // (Another address the request goes to instead, as the same request: a listener's redirectURL, a server's redirect.)
  const redirect = async (to, statusCode, responseHeaders, next) => {
    web._notify('beforeRedirect', { ...details, redirectURL: to, statusCode, fromCache: false, ip: '', responseHeaders: responseHeaders || {} });
    if (context && typeof context.onRedirect === 'function' && (await context.onRedirect(to, statusCode)) === false) {
      return failNetwork(network.failure('ABORTED'));
    }
    // (Its chain of addresses goes with it: Sec-Fetch-Site is the furthest of them from the initiator.)
    const urlChain = [...(Array.isArray(init.urlChain) ? init.urlChain : []), url];
    // (What it said it came from is what it goes on saying, or less, by the policy of the answer that sends it on when that
    // one has its own.)
    const said = isWeb ? { referrer, referrerPolicy: network.referrerPolicyOf(responseHeaders) || policy, firstPolicy: first, posts: posts && network.originOf(to) === parsed.origin ? posts : posts && 'null' } : {};
    const answer = await respond(to, { ...init, ...said, ...next, id: details.id, urlChain }, redirects + 1);
    if (answer && !answer.blocked && !answer.failed) answer.redirected = true;
    return answer;
  };

  const before = await web._blocking('beforeRequest', { ...details });
  if (before && before.cancel) return fail();
  if (before && typeof before.redirectURL === 'string' && before.redirectURL && redirects < MAX_REDIRECTS) {
    return redirect(before.redirectURL, 307, null, {});
  }
  const sending = await web._blocking('beforeSendHeaders', { ...details, requestHeaders: { ...requestHeaders } });
  if (sending && sending.cancel) return fail();
  if (sending && sending.requestHeaders && typeof sending.requestHeaders === 'object') requestHeaders = headerValues(sending.requestHeaders, false);
  web._notify('sendHeaders', { ...details, requestHeaders: { ...requestHeaders } });

  // (CORS's preflight, for a request that is not a simple one: OPTIONS, over the network, which the page never sees.)
  if (cors) {
    const pageHeaders = {};
    for (const [k, v] of Object.entries(headerValues(headers, false))) if (!network.forbiddenRequestHeader(k)) pageHeaders[k] = v;
    const { needed, names } = network.preflightNeeds(upper, pageHeaders);
    // (An app's handler is asked no OPTIONS of the browser's own: what needs one is refused.)
    if (needed && foreign) return { failed: network.failure('FAILED'), console: `Access to fetch at '${url}' from origin '${pageOrigin || 'null'}' has been blocked by CORS policy: Response to preflight request doesn't pass access control check: No 'Access-Control-Allow-Origin' header is present on the requested resource.` };
    if (needed) {
      const preflightHeaders = { Accept: '*/*', Origin: pageOrigin, 'Access-Control-Request-Method': upper, 'User-Agent': headerOf(requestHeaders, 'user-agent') || ses.getUserAgent() };
      if (names.length) preflightHeaders['Access-Control-Request-Headers'] = names.join(',');
      if (referrer) preflightHeaders['Referer'] = referrer;
      // (A preflight's own Fetch Metadata: mode cors, the destination of the page's fetch it is for, empty.)
      Object.assign(preflightHeaders, network.fetchMetadata(url, { chain: Array.isArray(init.urlChain) ? init.urlChain : [], initiator: context && context.opaque ? 'null' : initiator, mode: 'cors', destination: 'empty' }) || {});
      preflightHeaders['Accept-Encoding'] = network.acceptEncoding(url, preflightHeaders);
      // (One answered a moment ago for this origin and address is not asked again, if it allows this request too.)
      const key = JSON.stringify([siteOf(url, context, initiator), pageOrigin, credentials, url]);
      const before = ses._preflights.get(key);
      if (!before || network.preflightCheck(url, pageOrigin, credentials, upper, names, before.status, before.headers)) {
        let pre;
        try {
          pre = await network.send(url, { method: 'OPTIONS', headers: preflightHeaders });
        } catch (e) {
          return failNetwork(network.netError(e));
        }
        const refused = network.preflightCheck(url, pageOrigin, credentials, upper, names, pre.status, pre.headers);
        if (refused) return failNetwork(network.failure('FAILED'), refused);
        ses._preflights.set(key, pre.status, pre.headers);
      }
    }
  }

  for (const p of handlers) {
    answer = await p.respond(url, { method: upper, headers: requestHeaders, body });
    if (answer) break;
  }
  if (!answer && !isWeb) return null;
  // (headersReceived, asked once an answer: as its headers come where they are heard (a page's: `heard`), as Electron asks
  // it, else once it is there.)
  const askReceived = (status, statusText, headers, cookies) => {
    const responseHeaders = headerValues(headers, true);
    if (cookies.length) responseHeaders['set-cookie'] = cookies.slice();
    return web._blocking('headersReceived', { ...details, statusCode: status, statusLine: `HTTP/1.1 ${status} ${statusText || ''}`.trim(), responseHeaders });
  };
  let receivedAhead = null;
  if (!answer) {
    const refused = new AbortController();
    try {
      // (`cache`: a reload's, its Cache-Control the network's to add (http_network_transaction.cc).)
      // (`stream`: the main process's own request, or a page's ('page'), its body given as it comes (network.send).)
      // (A page loaded again without its cache (reloadIgnoringCache) loads all it names so.)
      const cache = init.cache || (wc && wc._ignoreCache && !(context && context.page) && wc.isLoading() ? 'bypass' : null);
      // (A page's answer, heard as it comes (early.cjs), once the listener has let it through as it is; refused, its body is
      // not waited for. A redirect's and a 304's are asked with their whole answer. The cookies it sets go with what it
      // names, as Chromium's network service keeps them at the headers.)
      let held = null;
      let silent = false;
      const heard = init.heard && {
        head(at, status, statusText, headers, cookies) {
          held = null;
          silent = status >= 300 && status < 400;
          if (silent) return;
          const pieces = (held = []);
          // (Its headers as its whole answer will have them, decoded.)
          const shown = withoutHeader(withoutHeader(headers, 'content-length'), 'content-encoding');
          const decision = askReceived(status, statusText, shown, cookies);
          receivedAhead = { status, decision };
          decision.then((received) => {
            if (held !== pieces) return;
            held = null;
            silent = !!(received && (received.cancel || received.responseHeaders));
            if (received && received.cancel) refused.abort();
            if (silent) return;
            if (withCookies) for (const line of cookies) ses.cookies.setFromHeader(at, line, setting);
            init.heard.head(at, status, headers);
            for (const piece of pieces) init.heard.body(piece);
          });
        },
        body(chunk) {
          if (held) held.push(chunk);
          else if (!silent) init.heard.body(chunk);
        },
      };
      const signal = heard ? (init.signal ? AbortSignal.any([init.signal, refused.signal]) : refused.signal) : init.signal || null;
      const asked = { method: upper, headers: requestHeaders, body, cache, signal, stream: init.stream || false, heard: heard || null };
      answer = await ses._http.send(siteOf(url, context, initiator), url, asked, network.send);
      // (One that fails before it is read is its reader's to hear of, then.)
      if (answer.stream) answer.stream.on('error', () => {});
    } catch (e) {
      if (refused.signal.aborted) return fail();
      return failNetwork({ ...network.netError(e), ...(e && e.unboundCut ? { cut: true } : {}) });
    }
  }
  const statusCode = answer.file ? 200 : answer.status;
  let setCookies = Array.isArray(answer.setCookies) ? answer.setCookies : [];
  if (!answer.file) {
    // (A handler's Set-Cookie headers, one line each, as the network's are.)
    if (isWeb && !answer.setCookies && answer.headers && headerOf(answer.headers, 'set-cookie')) {
      setCookies = String(headerOf(answer.headers, 'set-cookie')).split(/\n/).filter(Boolean);
      answer.headers = withoutHeader(answer.headers, 'set-cookie');
    }
    const ahead = receivedAhead && receivedAhead.status === answer.status && !answer.fromCache;
    const received = await (ahead ? receivedAhead.decision : askReceived(answer.status, answer.statusText, answer.headers, setCookies));
    if (received && received.cancel) return fail();
    if (received && received.responseHeaders && typeof received.responseHeaders === 'object') {
      const changed = received.responseHeaders;
      if (isWeb) {
        const lines = headerOf(changed, 'set-cookie');
        setCookies = lines === '' ? [] : (Array.isArray(lines) ? lines : [lines]).map(String);
        answer.headers = headerValues(withoutHeader(changed, 'set-cookie'), false);
      } else answer.headers = headerValues(changed, false);
    }
  }
  delete answer.setCookies;
  // (The main process's own request reads its Set-Cookie lines, as a trusted loader's response head has them.)
  if (browser && setCookies.length) answer.setCookies = setCookies.slice();
  // (The session keeps what the server set, for every request that carries cookies, as Chromium's store does.)
  if (isWeb && withCookies) for (const line of setCookies) ses.cookies.setFromHeader(url, line, setting);
  const done = { ...details, statusCode, fromCache: !!answer.fromCache, ip: '', responseHeaders: headerValues(answer.headers || {}, true) };
  // (A server's redirect, followed as fetch follows it: 303, and 301 or 302 of a POST, become GET without a body.)
  const location = !answer.file && isWeb && [301, 302, 303, 307, 308].includes(answer.status) ? String(headerOf(answer.headers, 'location') || '') : '';
  // (A page's fetch that wants none fails at the first, and one that is to see it is told that there is one, never where it leads.)
  if (location && init.redirect === 'error') return failNetwork(network.failure('FAILED'));
  if (location && init.redirect === 'told') {
    if (answer.stream) readOver(answer);
    return { status: 0, statusText: '', headers: {}, bytes: Buffer.alloc(0), url, sentOn: true };
  }
  if (location && init.redirect !== 'manual') {
    let to;
    try {
      to = new URL(location, url);
    } catch {
      return failNetwork(network.failure('INVALID_REDIRECT'));
    }
    if (!WEB.has(to.protocol.slice(0, -1)) && !privileged.has(to.protocol.slice(0, -1))) return failNetwork(network.failure('UNSAFE_REDIRECT'));
    if (redirects >= MAX_NETWORK_REDIRECTS) return failNetwork(network.failure('TOO_MANY_REDIRECTS'));
    const toGet = (answer.status === 303 && upper !== 'HEAD') || ((answer.status === 301 || answer.status === 302) && upper === 'POST');
    let nextHeaders = headers;
    if (toGet) nextHeaders = withoutHeader(withoutHeader(withoutHeader(headers, 'content-type'), 'content-language'), 'content-encoding');
    // (Under CORS each answer on the way is the page's origin's to be sent on by, as the last is its to read.)
    let under = init.cors || null;
    if (cors) {
      const refused = network.corsCheck(url, pageOrigin, credentials, answer.status, answer.headers || {});
      if (refused) return failNetwork(network.failure('FAILED'), refused);
      if (to.username || to.password) return failNetwork(network.failure('FAILED'), `Access to fetch at '${to.href}' (redirected from '${url}') from origin '${pageOrigin}' has been blocked by CORS policy: Redirect location '${to.href}' contains a username and password, which is disallowed for cross-origin requests.`);
      under = parsed.origin !== pageOrigin && to.origin !== parsed.origin ? 'null' : pageOrigin;
    }
    // (Credentials meant for one origin do not follow the request to another.)
    if (to.origin !== parsed.origin) nextHeaders = withoutHeader(nextHeaders, 'authorization');
    // (A streamed redirect's body is read to its end and dropped, its connection kept.)
    if (answer.stream) readOver(answer);
    return redirect(to.href, answer.status, done.responseHeaders, { method: toGet ? 'GET' : upper, body: toGet ? null : body, headers: nextHeaders, cors: under });
  }
  if (mode === 'navigate') answer.posted = upper === 'POST';
  // (Another origin's private answer named as a script, a picture or a film: refused as Chromium's Opaque Response Blocking
  // refuses it, orb.cjs. A fetch's is opaque, below: Chromium's, refused, is an empty one too.)
  if (isWeb && crossOrigin && webSecurity && !browser && mode === 'no-cors' && destination !== 'empty' &&
    (await require('./orb.cjs').keepsFrom(answer, (name) => String(headerOf(answer.headers, name) || ''), destination === 'video' || destination === 'audio'))) {
    if (answer.stream) readOver(answer);
    return failNetwork(network.failure('BLOCKED_BY_ORB'));
  }
  // (A media element's request (destination video or audio, asked by the host's player alone): what its bytes are of the
  // file (`behind`), which tells the player where they go and the page nothing.)
  const media = destination === 'video' || destination === 'audio';
  const behind = media && !answer.file ? { behind: { status: answer.status, range: String(headerOf(answer.headers, 'content-range') || '') } } : {};
  const noStore = isWeb && !mayKeep(answer.headers);
  if (cors) {
    const refused = network.corsCheck(url, pageOrigin || 'null', credentials, answer.status, answer.headers || {});
    if (refused) return failNetwork(network.failure('FAILED'), refused);
    answer.headers = network.exposedHeaders(answer.headers || {}, credentials);
    answer.cors = true;
    Object.assign(answer, behind);
  } else if (foreign && mode === 'no-cors' && destination === 'empty') {
    answer = { status: 0, statusText: '', headers: {}, bytes: Buffer.alloc(0), opaque: true };
  } else if (isWeb && fromPage && crossOrigin && webSecurity && mode === 'no-cors') {
    // (Another origin's answer to a no-cors request: opaque, nothing of it the page's to read. An image's (destination
    // image: only the JS bridge's img asks so, never a page's fetch) keeps its bytes for the bridge's decoder, as Blink's
    // renderer decodes another origin's image; the page reads nothing of it, and a canvas it is drawn into is tainted.)
    // (A media element's too: its bytes go to the player.)
    // (Whole, or as they come (`stream`): both are given, or an img's script would read a picture of 0 x 0.)
    const decoded = destination === 'image' || media;
    const bytes = decoded && Buffer.isBuffer(answer.bytes) ? answer.bytes : Buffer.alloc(0);
    // (A fetch's is read to its end and dropped.)
    const { stream, length, keep } = answer;
    if (stream && !decoded) readOver(answer);
    answer = { status: 0, statusText: '', headers: {}, bytes, opaque: true, ...behind, ...(stream && decoded ? { stream, length, keep } : {}) };
  }
  if (noStore) answer.noStore = true;
  // (A picture the page may read, on a canvas, and not only show: one CORS let through, or whose every address on its way
  // was its page's own origin's, wherever it ended. Not said, it is not.)
  if (isWeb && context && context.picture) {
    answer.readable = !webSecurity || !!answer.cors || [...(Array.isArray(init.urlChain) ? init.urlChain : []), url].every((u) => network.originOf(u) === pageOrigin);
  }
  web._notify('responseStarted', done);
  // (A page's body that comes as it is read: over once it is, or its failure said (`ended`).)
  if (answer.stream && fromPage) answer.ended = (e) => (e ? web._notify('errorOccurred', { ...details, fromCache: false, error: `net::${network.netError(e).code}` }) : web._notify('completed', done));
  else web._notify('completed', done);
  answer.url = url;
  // (A page's `document.referrer`: never more than its navigation was asked with, whatever the answers that sent it on said
  // of the request itself.)
  answer.referrer = (referrer && network.referrerFor(referrer, url, first)) || '';
  return answer;
}

/**
 * What a session's listeners say of a WebSocket its page is about to open at `url`, as Chromium asks them before the handshake: the headers they
 * add or change, null when one cancels it. (They hear of no answer to it: its window makes the handshake.)
 */
async function socketAsked(url, context) {
  const wc = context.webContents;
  const web = wc.session.webRequest;
  const network = require('./network.cjs');
  const origin = context.opaque ? 'null' : network.originOf(context.initiator) || ownOrigin(context.initiator, context) || 'file://';
  const details = { id: nextRequestId++, url, method: 'GET', referrer: '', timestamp: Date.now(), resourceType: 'webSocket', webContentsId: wc.id, webContents: wc, frame: context.frame || wc.mainFrame };
  const cancelled = (said) => {
    if (!said || !said.cancel) return false;
    web._notify('errorOccurred', { ...details, fromCache: false, error: 'net::ERR_BLOCKED_BY_CLIENT' });
    return true;
  };
  if (cancelled(await web._blocking('beforeRequest', { ...details }))) return null;
  const own = { Origin: origin, 'User-Agent': wc.getUserAgent() };
  const sending = await web._blocking('beforeSendHeaders', { ...details, requestHeaders: { ...own } });
  if (cancelled(sending)) return null;
  const requestHeaders = sending && sending.requestHeaders && typeof sending.requestHeaders === 'object' ? headerValues(sending.requestHeaders, false) : own;
  web._notify('sendHeaders', { ...details, requestHeaders: { ...requestHeaders } });
  return Object.fromEntries(Object.entries(requestHeaders).filter(([name, value]) => own[name] !== value));
}

/** What the console of a browser says of a page's request that failed: CORS's refusal, or the network's error; on stderr
 * with the address, which `console-message` has as its source, but for its query (`shownText`). */
function toldFailed(url, { failed, console: why }, context) {
  const said = why || `Failed to load resource: net::${failed.code}`;
  const wc = context && context.webContents;
  const left = context && context.page && context.page.left;
  if (wc && !wc._destroyed && typeof wc._event === 'function') wc.emit('console-message', wc._event({ level: 'error', message: said, lineNumber: 0, sourceId: String(url) }, left && { frame: left }), 3, said, 0, String(url));
  const [text, shown] = [shownText(said), shownAddress(url)];
  process.stderr.write(`unbound-electron: ${text}${text.includes(shown) ? '' : ` (${shown})`}\n`);
}

/** Whether the document an iframe asked for says it is not to be shown within pages of the origins `ancestors` (framing.cjs),
 *  the reason written as Chromium's console has it; false for what no iframe asked (none given). */
function refusedIn(ancestors, url, answer) {
  if (!ancestors) return false;
  const why = require('./framing.cjs').refusal(url, answer.headers, ancestors);
  if (why) process.stderr.write(`unbound-electron: ${why}\n`);
  return !!why;
}

/** The types a module may be of: JavaScript's. (Not those an import may ask for by its attributes, JSON's or CSS's: no engine here reads `with { type }`,
 *  and the text of one was run as a script's.) */
const MODULE_TYPE = require('./served-as.cjs').JAVASCRIPT;

/** The file `url` (of a custom scheme) is for a window (`context` as respond's), as its handler says: its path (a
 * spooled one for bytes, with the files of the context's `document`, a folder, or in the mirror every page shares), or
 * null. `told.keep`: whether what is made of it may be kept (`_keeps`), by what its own answer says of storing it. */
async function resolveToFile(url, context = null, told = {}) {
  let answer;
  try {
    answer = await respond(url, { context });
  } catch (e) {
    process.stderr.write(`unbound-electron: the handler of ${url} threw: ${e && e.stack ? e.stack : e}\n`);
    return null;
  }
  // (Any file of the web a page names, as Chromium says it: a module that did not come, and the page's script with it, was
  // lost without a word. Nothing of a request the page let go of, but a picture's.)
  const web = !!context && /^https?:/i.test(url);
  if (answer && answer.failed && context && (context.picture || answer.byPolicy || (web && answer.failed.code !== 'ERR_ABORTED'))) toldFailed(url, answer, context);
  if (!answer || answer.blocked || answer.failed) return null;
  if (web && answer.status >= 400) toldFailed(answer.url || url, { console: `Failed to load resource: the server responded with a status of ${answer.status} (${answer.statusText || ''})` }, context);
  if (context && refusedIn(context.ancestors, answer.url || url, answer)) return null;
  told.keep = sessionOf(context)._keeps && !answer.noStore && mayKeep(answer.headers);
  // (What its window goes by for the scripts of the page: `readable`, theirs to read; `passing`, not to be stored.)
  if (context && context.picture) told.picture = { ...(answer.readable ? { readable: true } : {}), ...(answer.noStore ? { passing: true } : {}) };
  if (answer.file) return answer.file;
  const type = String(headerOf(answer.headers, 'content-type') || '').split(';')[0].trim().toLowerCase();
  // (A picture is one whatever its status says: a server's 404 that is a picture is shown, and fires its `load` (Blink's
  // ImageResource). Any other answer in error is no file.)
  const well = answer.status >= 200 && answer.status <= 299;
  const pictured = context && ((context.picture && answer.bytes && answer.bytes.length) || (type.startsWith('image/') && /^(image|other)$/.test(context.resourceType)));
  if (!well && !pictured) return null;
  // (A module of the web is one by its type alone, a page's error in its place none: "Expected a JavaScript-or-Wasm
  // module script but the server responded with a MIME type of…".)
  if (context && context.module && /^https?:/i.test(answer.url || url) && !MODULE_TYPE.test(type)) {
    toldFailed(answer.url || url, { console: `Failed to load module script: Expected a JavaScript-or-Wasm module script but the server responded with a MIME type of "${type}". Strict MIME type checking is enforced for module scripts per HTML spec.` }, context);
    return null;
  }
  // (Nor is a script, a worker's or a sheet of the web what says it is something else.)
  const { originOf } = require('./network.cjs');
  const other = web && !context.module && require('./served-as.cjs').refusedAs(context.askedAs, answer.url || url, answer.headers, context.quirks && originOf(answer.url || url) === originOf(context.initiator));
  if (other) {
    toldFailed(answer.url || url, { console: other.why }, context);
    if (!other.empty) return null;
  }
  // (Its page gone meanwhile: written, it would stay.)
  const page = context && context.document;
  if (page && !kept.has(page)) return null;
  // (A page's subresource, by the type it is asked as: an address with a query is a file of its own (`spool`); a window's
  // page, an iframe's document, and a file asked for no request in particular, at their path's place.)
  const subresource = !!(context && context.resourceType && !['mainFrame', 'subFrame'].includes(context.resourceType));
  // (A module CORS let through is read from a folder of its own, gone with its page as the documents of its iframes: in the
  // one all share, the same address asked with the user's cookies would be written over it, and read by the page that was
  // let read only the other.)
  // (So is a picture CORS let through, and one that came with an error: neither is what the address is for the others.)
  const apart = (answer.cors && underCors(context)) || !well || other ? documentFolder() : null;
  const folders = apart && context.webContents && context.webContents._documents;
  if (folders) folders.push(apart);
  // (`context.later`: whoever asks gives it to its window by `giveTo`. Not a font's nor a film's, which the page opens by
  // their names.)
  const later = !!(context && context.later && page && HELD.test(type));
  // (A sheet that styles nothing is in a folder of its own: another page's, in quirks mode, has what the address holds.)
  return spool(answer.url || url, other ? Buffer.alloc(0) : answer.bytes, { query: subresource, within: apart || filesOf(page), nameless: page && staysOffDisk(answer, context), later });
}

/**
 * A window's page from the web (`loadURL('https://…')`): requested as a browser navigates (through the window's
 * session: its webRequest listeners, its interception of the scheme, its cookies), its redirects followed, its body
 * written where a mirror of its own has its address. { file, folder (that mirror's, `options.folder` or a new one:
 * `dropDocument` once the page is gone; none for a file of the disk), url (the address it ended at), status, statusText,
 * referrer (what its last request said it came from: its `document.referrer`) }, or
 * { failed: { errno, code, cut } } (Chromium's: `ERR_NAME_NOT_RESOLVED`, -105; `cut`: it had begun to come). An answer of any status is the page, as
 * Chromium shows a server's 404 page. `options`: { method, headers, body, referrer, onRedirect(url, status),
 * resourceType ('mainFrame', or 'subFrame' for an iframe's document, whose WebFrameMain is the context's `frame`),
 * cache ('validate' for a reload or a post, 'bypass' for reloadIgnoringCache), userActivation }. The context's
 * `initiator` is the address of the document that started the navigation (none for the app's own loadURL).
 */
async function loadPage(url, context = {}, options = {}) {
  const network = require('./network.cjs');
  let answer;
  try {
    answer = await respond(url, {
      method: options.method || 'GET',
      headers: options.headers || {},
      body: options.body == null ? null : options.body,
      referrer: options.referrer || '',
      referrerPolicy: options.referrerPolicy || '',
      // (A navigation: mode navigate, its destination the document or the iframe it is for; a reload's cache;
      // Sec-Fetch-User only for one the user's gesture started.)
      mode: 'navigate',
      destination: options.resourceType === 'subFrame' ? 'iframe' : 'document',
      cache: options.cache || null,
      signal: options.signal || null,
      userActivation: !!options.userActivation,
      heard: options.heard || null,
      // (A window's page, or an iframe's document: `subFrame`, its frame in the context.)
      context: { ...context, resourceType: options.resourceType || 'mainFrame', onRedirect: options.onRedirect, heldBy: options.heldBy || null },
    });
  } catch (e) {
    process.stderr.write(`unbound-electron: loading ${shownAddress(url)}: ${shownText(e && e.stack ? e.stack : e)}\n`);
    return { failed: network.failure('FAILED') };
  }
  if (!answer) return { failed: network.failure('UNKNOWN_URL_SCHEME') };
  if (answer.blocked) return { failed: network.failure('BLOCKED_BY_CLIENT') };
  if (answer.failed) {
    if (answer.byPolicy) toldFailed(url, answer, context);
    return { failed: answer.failed };
  }
  const at = answer.url || url;
  // (An iframe's document that may not be shown in the pages around it: judged here, nothing of it kept for the page.)
  if (refusedIn(options.ancestors, at, answer)) return { failed: network.failure('BLOCKED_BY_RESPONSE') };
  const referrer = answer.referrer || '';
  if (answer.file) return { file: answer.file, url: at, status: 200, statusText: 'OK', headers: {}, referrer };
  const folder = options.folder || documentFolder();
  const nameless = staysOffDisk(answer, context);
  // (`options.later`: as `resolveToFile`'s. Its folder is there, which its window looks for.)
  const file = spool(at, answer.bytes, { within: folder, nameless, later: options.later });
  if (file && isUnwritten(file)) fs.mkdirSync(path.dirname(file), { recursive: true, mode: 0o700 });
  if (file && nameless && options.resourceType !== 'subFrame') unnamed.set(file, null);
  if (!file) return { failed: network.failure('FAILED') };
  return { file, folder, url: at, status: answer.status, statusText: answer.statusText || '', headers: answer.headers || {}, referrer, posted: !!answer.posted, quirks: require('./served-as.cjs').inQuirks(answer.bytes) };
}

/** The page put where one of the web did not answer (Chromium's error page, which Electron leaves empty): nothing at the
 *  address `url`, as loadPage gives a page; none of it kept for that address. null when it cannot be written. */
function emptyPage(url) {
  const folder = documentFolder();
  const file = spool(url, Buffer.from('<!doctype html>'), { within: folder });
  if (file) return { file, folder, url, status: 0, statusText: '', headers: { 'cache-control': 'no-store' }, referrer: '', empty: true };
  dropDocument(folder);
  return null;
}

/** The session that options name (`webPreferences`, a request's): `session`, else `partition`, else the default one
 *  (web_contents.cc, net-client-request.ts). */
function sessionNamed({ session: given, partition } = {}) {
  if (given instanceof Session) return given;
  return Session.fromPartition(typeof partition === 'string' ? partition : '');
}

const session = {
  get defaultSession() {
    return Session.fromPartition('');
  },
  fromPartition: (p, _options) => Session.fromPartition(p),
  fromPath: (p) => Session.fromPath(p),
  Session,
};

/** The policies the answer of the document at `url` holds it to. */
function policiesHeld(headers, url) {
  const policies = require('./csp.cjs').policiesIn(headers);
  if (TRACES_POLICIES) process.stderr.write(`unbound-electron: policies of ${shownAddress(url)}: ${policies.map((p) => [...p.directives.keys()].join(' ')).join(', ') || 'none'}\n`);
  return policies;
}

/** Their text, for the page's own bridge, which holds what it asks over its own network to them; '' while they are only traced. */
const policyText = (headers) => (TRACES_POLICIES ? '' : require('./csp.cjs').valueOf(headers, 'content-security-policy') || '');

module.exports = {
  policiesHeld,
  policyText,
  protocol,
  session,
  Protocol,
  Session,
  sessionNamed,
  privileged,
  schemesWith,
  spoolSite,
  cacheSite,
  matchesPattern,
  respond,
  socketAsked,
  hearing,
  resolveToFile,
  toldFailed,
  sameSiteOf,
  loadPage,
  emptyPage,
  documentFolder,
  filesOf,
  dropDocument,
  dropLeftovers,
  isNameless,
  dropName,
  giveTo,
  isUnwritten,
  writeNow,
  nameAgain,
  spool,
  originOf(url) {
    return require('./network.cjs').originOf(url);
  },
};
