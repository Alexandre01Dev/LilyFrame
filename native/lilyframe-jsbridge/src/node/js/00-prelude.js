(function (natives, optionsText) {
  'use strict';
  // LilyFrame's node runtime (src/node/mod.rs): Node's API for a script run on an isolate of the bridge's, over the
  // natives the host gives it (`natives`, kept as `lf`). The script's options (`optionsText`, JSON): main, args,
  // execPath, execArgv, env, cwd. docs/node-isolate.md says what it has of Node and what it lacks.
  //
  // The parts, in order: this prelude (errors, the builtin modules' table, the vendored modules' require), the DOM's
  // URL, TextEncoder and base64 (shared with 07-window.js), the vendored npm modules (vendor.js), then process and the
  // event loop (01), util, os, path, url (02), fs (03), net (04), child_process (05), the smaller modules (06), and the
  // module loaders, CommonJS and ESM (07). 99-end runs the main script.

  const G = globalThis;
  const lf = natives;
  const options = JSON.parse(optionsText);
  const info = JSON.parse(lf.info());
  const hasOwn = (o, k) => Object.prototype.hasOwnProperty.call(o, k);
  const ObjectFreeze = Object.freeze;
  // The bridge's UTF-8 natives, as src/dom/js/01-core.js names them for 07-window.js's TextEncoder and TextDecoder.
  const nativeUtf8 = G.__lily_utf8;
  const nativeFromUtf8 = G.__lily_from_utf8;

  // ---- DOMException (Node has it; the DOM's URL and base64 throw it). ----

  const DOM_CODES = {
    IndexSizeError: 1, HierarchyRequestError: 3, WrongDocumentError: 4, InvalidCharacterError: 5, NoModificationAllowedError: 7,
    NotFoundError: 8, NotSupportedError: 9, InvalidStateError: 11, SyntaxError: 12, InvalidModificationError: 13, NamespaceError: 14,
    InvalidAccessError: 15, TypeMismatchError: 17, SecurityError: 18, NetworkError: 19, AbortError: 20, URLMismatchError: 21,
    QuotaExceededError: 22, TimeoutError: 23, InvalidNodeTypeError: 24, DataCloneError: 25,
  };
  class DOMException extends Error {
    constructor(message = '', name = 'Error') {
      super(String(message));
      Object.defineProperty(this, 'name', { value: String(name), writable: true, configurable: true });
      Object.defineProperty(this, 'code', { value: DOM_CODES[name] || 0, writable: true, configurable: true });
    }
  }
  const fail = (name, message) => new DOMException(message || name, name);
  // A URL that does not parse (the DOM's URL throws it: src/dom/js/01-core.js has Chrome's): Node's ERR_INVALID_URL,
  // with the input (and the base) it was given.
  const invalidURL = (input, base, what) => {
    const e = new TypeError('Invalid URL');
    Object.defineProperty(e, 'code', { value: 'ERR_INVALID_URL', writable: true, enumerable: true, configurable: true });
    e.input = String(input);
    if (base !== undefined && what !== 'href') e.base = String(base);
    return e;
  };

  function systemUUID() {
    const b = new Uint8Array(16);
    lf.randomFill(b);
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    let h = '';
    for (let i = 0; i < 16; i++) h += (b[i] < 16 ? '0' : '') + b[i].toString(16);
    return `${h.slice(0, 8)}-${h.slice(8, 12)}-${h.slice(12, 16)}-${h.slice(16, 20)}-${h.slice(20)}`;
  }

  // ---- Node's errors: an Error with its `code`. ----

  function nodeError(Base, code, message) {
    const e = new Base(message);
    Object.defineProperty(e, 'code', { value: code, writable: true, enumerable: true, configurable: true });
    return e;
  }
  function describe(v) {
    if (v == null) return ` ${v}`;
    if (typeof v === 'function') return ` function ${v.name}`;
    if (typeof v === 'object') return v.constructor && v.constructor.name ? ` an instance of ${v.constructor.name}` : ` ${typeof v}`;
    let s = String(v);
    if (s.length > 28) s = s.slice(0, 25) + '...';
    return ` type ${typeof v} (${typeof v === 'string' ? `'${s}'` : s})`;
  }
  const invalidArgType = (name, expected, actual) =>
    nodeError(TypeError, 'ERR_INVALID_ARG_TYPE', `The "${name}" argument must be ${expected}. Received${describe(actual)}`);
  const notSupported = (what) =>
    nodeError(Error, 'ERR_LILYFRAME_UNSUPPORTED', `${what} is not supported by LilyFrame's node runtime`);
  const errnoNames = Object.create(null);
  for (const k of Object.keys(info.errno)) errnoNames[info.errno[k]] = k;
  // An error as libuv's: `code: message, syscall 'path'`.
  function uvError(errno, syscall, path, dest) {
    const code = errnoNames[errno] || 'UNKNOWN';
    let m = `${code}: ${syscall}`;
    if (path != null) m += ` '${path}'`;
    if (dest != null) m += ` -> '${dest}'`;
    const e = new Error(m);
    e.errno = -errno;
    e.code = code;
    e.syscall = syscall;
    if (path != null) e.path = path;
    if (dest != null) e.dest = dest;
    return e;
  }

  // ---- The builtin modules: each made when it is first required. ----

  const builtinFactories = new Map();
  const builtinCache = new Map();
  function defineBuiltin(name, factory) {
    builtinFactories.set(name, factory);
  }
  const bareBuiltin = (name) => (name.startsWith('node:') ? name.slice(5) : name);
  const isBuiltin = (name) => builtinFactories.has(bareBuiltin(String(name)));
  function builtin(name) {
    name = bareBuiltin(name);
    let m = builtinCache.get(name);
    if (m !== undefined) return m;
    const f = builtinFactories.get(name);
    if (f === undefined) return undefined;
    m = f();
    builtinCache.set(name, m);
    return m;
  }

  // ---- The vendored npm modules' require (vendor.js): within their packages, and the names VENDOR_ALIAS gives. ----

  const vendorCache = new Map();
  function joinVendor(dir, spec) {
    const parts = dir ? dir.split('/') : [];
    for (const p of spec.split('/')) {
      if (p === '..') parts.pop();
      else if (p !== '.' && p !== '') parts.push(p);
    }
    return parts.join('/') + (spec.endsWith('/') ? '/' : '');
  }
  function resolveVendor(spec, dir) {
    const base = spec.startsWith('.') ? joinVendor(dir, spec) : spec;
    for (const c of [base, base + '.js', base + '/index.js']) {
      if (hasOwn(VENDOR_ALIAS, c)) return VENDOR_ALIAS[c];
      if (hasOwn(VENDOR, c)) return c;
    }
    throw new Error(`Cannot find the vendored module '${spec}' (from ${dir})`);
  }
  function vendor(key) {
    if (key === null) return {};
    let module = vendorCache.get(key);
    if (module !== undefined) return module.exports;
    module = { exports: {}, id: key, loaded: false };
    vendorCache.set(key, module);
    const dir = key.slice(0, key.lastIndexOf('/'));
    const require = (spec) => {
      // A Node module the vendored code asks for by its own name is the runtime's.
      if (spec === 'process' || spec === 'process/') return G.process;
      return vendor(resolveVendor(spec, dir));
    };
    VENDOR[key].call(module.exports, module.exports, require, module, `/lilyframe/node/${key}`, `/lilyframe/node/${dir}`);
    module.loaded = true;
    return module.exports;
  }
  const vendorModule = (name) => vendor(resolveVendor(name, ''));
