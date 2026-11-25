  // ---- IndexedDB 3 (w3c.github.io/IndexedDB): the Web IDL surface (factory, connections, transactions, requests,
  // stores, indexes, cursors, key ranges, events) over the bridge's engine in Rust (src/idb: storage and its journal,
  // keys' order, indexes, the transactions' scheduling and undo), reached through __dom.idb(op, ArrayBuffer). Values are
  // cloned with structuredCloneValue (the window's structuredClone) and written as bytes (value.rs has the layout);
  // keys are bytes whose order is IndexedDB's (key.rs). Requests run in tasks of this event loop, never synchronously.
  // Storage is the host's to give (lfjs_set_capabilities, its "storage"); without it open() throws SecurityError. ----

  // (var: read by the hooks in 05-events, 07-window and 09-host, which may run before this file has.)
  var idbImpl = null;
  var idbFrame = realmMain ? null : '';
  // The surface is made the first time the page reaches for it (an IndexedDB global, navigator.storage.estimate): a page
  // that never does pays nothing for it (about 170 KB of QuickJS objects a world, measured).
  function idbSetup() {
    if (idbImpl !== null) return idbImpl;
    idbImpl = idbCreate();
    for (const [name, value] of Object.entries(idbImpl.globals)) {
      const d = Object.getOwnPropertyDescriptor(G, name);
      if (d && d.get === idbLazy.get(name)) Object.defineProperty(G, name, { value, writable: true, configurable: true, enumerable: false });
    }
    return idbImpl;
  }
  // (05-events' get the parent: a request's transaction, a transaction's connection.)
  function idbParent(target) { return idbImpl === null ? null : idbImpl.parent(target); }
  // (07-window's checkpoint, after the microtasks: "cleanup Indexed Database transactions".)
  function idbCleanup() { if (idbImpl !== null) idbImpl.cleanup(); }
  function idbEstimate() { return idbSetup().estimate(); }
  // Where this realm's databases are: the top's own (''), an iframe realm's origin pinned when it first loaded, or none.
  function storageOrigin(url) {
    try {
      const u = new URL(url);
      if (u.protocol === 'file:') return 'file://';
      if (u.origin && u.origin !== 'null') return u.origin;
    } catch {}
    return false;
  }
  // (09-host's __lily_load calls it: an iframe realm's first load is its parent's doing, before any of its scripts.)
  function idbLoaded(url) {
    if (idbFrame === null) idbFrame = storageOrigin(url);
  }
  // The globals, until the page first reads one: what they will be, made then (WebIDL's data properties from then on).
  const idbLazy = new Map();
  for (const name of ['indexedDB', 'IDBFactory', 'IDBDatabase', 'IDBTransaction', 'IDBRequest', 'IDBOpenDBRequest', 'IDBObjectStore',
    'IDBIndex', 'IDBCursor', 'IDBCursorWithValue', 'IDBKeyRange', 'IDBVersionChangeEvent', 'DOMStringList']) {
    const get = () => { idbSetup(); return G[name]; };
    idbLazy.set(name, get);
    Object.defineProperty(G, name, {
      get, set(value) { Object.defineProperty(G, name, { value, writable: true, configurable: true, enumerable: false }); },
      configurable: true, enumerable: false,
    });
  }

  function idbCreate() {
    const idbNative = N.idb;
    const IDB = { INFO: 1, OPEN: 2, OTHERS: 3, UPGRADE: 4, CLOSE_PENDING: 5, CLOSE: 6, DELETE_INFO: 7, DELETE: 8, DATABASES: 9,
      TXN_NEW: 10, TXN_START: 11, TXN_COMMIT: 12, TXN_ABORT: 13, SCHEMA: 14, CREATE_STORE: 20, DELETE_STORE: 21, RENAME_STORE: 22,
      CREATE_INDEX: 23, DELETE_INDEX: 24, RENAME_INDEX: 25, GENERATE_KEY: 30, PUT: 31, GET: 32, GET_ALL: 33, COUNT: 34,
      DELETE_RANGE: 35, CLEAR: 36, CURSOR: 37 };
    const NO_INDEX = 0xFFFFFFFF;
    const EMPTY_BYTES = new Uint8Array(0);

    // -- Bytes in and out. --
    class IdbWriter {
      constructor(size = 64) { this.buf = new Uint8Array(size); this.view = new DataView(this.buf.buffer); this.n = 0; }
      room(k) {
        if (this.n + k <= this.buf.length) return;
        let size = this.buf.length * 2;
        while (size < this.n + k) size *= 2;
        const b = new Uint8Array(size);
        b.set(this.buf.subarray(0, this.n));
        this.buf = b;
        this.view = new DataView(b.buffer);
      }
      u8(v) { this.room(1); this.buf[this.n++] = v; return this; }
      u32(v) { this.room(4); this.view.setUint32(this.n, v >>> 0, true); this.n += 4; return this; }
      f64(v) { this.room(8); this.view.setFloat64(this.n, v, true); this.n += 8; return this; }
      bytes(b) { this.u32(b.length); this.room(b.length); this.buf.set(b, this.n); this.n += b.length; return this; }
      raw(b) { this.room(b.length); this.buf.set(b, this.n); this.n += b.length; return this; }
      str(s) {
        const n = s.length;
        this.room(4 + n);
        const at = this.n + 4;
        let i = 0;
        for (; i < n; i++) {
          const c = s.charCodeAt(i);
          if (c > 255) break;
          this.buf[at + i] = c;
        }
        if (i === n) {
          this.view.setUint32(this.n, n * 2, true);
          this.n = at + n;
          return this;
        }
        this.room(4 + 2 * n);
        this.view.setUint32(this.n, n * 2 + 1, true);
        let p = this.n + 4;
        const b = this.buf;
        for (let j = 0; j < n; j++) { const c = s.charCodeAt(j); b[p++] = c & 255; b[p++] = c >> 8; }
        this.n = p;
        return this;
      }
      take() { return this.buf.slice(0, this.n); }
      finish() { return this.buf.buffer.slice(0, this.n); }
    }
    const damagedData = () => fail('UnknownError', 'The stored data could not be read.');
    class IdbReader {
      constructor(bytes) { this.buf = bytes; this.view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength); this.p = 0; }
      need(k) { if (k < 0 || this.p + k > this.buf.length) throw damagedData(); }
      u8() { this.need(1); return this.buf[this.p++]; }
      u32() { this.need(4); const v = this.view.getUint32(this.p, true); this.p += 4; return v; }
      f64() { this.need(8); const v = this.view.getFloat64(this.p, true); this.p += 8; return v; }
      bytes() { const n = this.u32(); this.need(n); const b = this.buf.subarray(this.p, this.p + n); this.p += n; return b; }
      str() {
        const h = this.u32();
        const n = h >>> 1;
        const parts = [];
        if (h & 1) {
          this.need(2 * n);
          const units = new Uint16Array(n);
          for (let i = 0; i < n; i++) units[i] = this.buf[this.p + 2 * i] | (this.buf[this.p + 2 * i + 1] << 8);
          this.p += 2 * n;
          for (let i = 0; i < n; i += 8192) parts.push(String.fromCharCode.apply(null, units.subarray(i, i + 8192)));
        } else {
          this.need(n);
          for (let i = 0; i < n; i += 8192) parts.push(String.fromCharCode.apply(null, this.buf.subarray(this.p + i, this.p + Math.min(n, i + 8192))));
          this.p += n;
        }
        return parts.join('');
      }
    }
    const idbErrorOf = (name, message) => name === 'TypeError' ? new TypeError(message) : new DOMException(message, name);
    function idbCall(op, w) {
      const out = idbNative(op, w ? w.finish() : new ArrayBuffer(0));
      const r = new IdbReader(new Uint8Array(out));
      if (r.u8() === 1) { const name = r.str(); throw idbErrorOf(name, r.str()); }
      return r;
    }

    // -- Keys (key.rs's bytes): conversion, comparison, and back to values. --
    const keyScratch = new DataView(new ArrayBuffer(8));
    function keyNumber(w, tag, x) {
      if (x === 0) x = 0;
      keyScratch.setFloat64(0, x);
      let hi = keyScratch.getUint32(0), lo = keyScratch.getUint32(4);
      if (hi & 0x80000000) { hi = ~hi >>> 0; lo = ~lo >>> 0; } else hi = (hi | 0x80000000) >>> 0;
      w.u8(tag);
      w.room(8);
      w.view.setUint32(w.n, hi);
      w.view.setUint32(w.n + 4, lo);
      w.n += 8;
    }
    function keyString(w, s) {
      w.room(s.length * 3 + 2);
      const b = w.buf;
      let n = w.n;
      b[n++] = 0x30;
      for (let i = 0; i < s.length; i++) {
        const u = s.charCodeAt(i);
        if (u <= 0x7E) b[n++] = u + 1;
        else if (u <= 0x407E) { const v = u - 0x7F; b[n++] = 0x80 | (v >> 8); b[n++] = v & 255; }
        else { const v = u - 0x407F; b[n++] = 0xC0; b[n++] = v >> 8; b[n++] = v & 255; }
      }
      b[n++] = 0;
      w.n = n;
    }
    function keyBinary(w, bytes) {
      w.room(bytes.length * 2 + 2);
      const b = w.buf;
      let n = w.n;
      b[n++] = 0x40;
      for (let i = 0; i < bytes.length; i++) { b[n++] = 1; b[n++] = bytes[i]; }
      b[n++] = 0;
      w.n = n;
    }
    const dateTime = (x) => { try { return Date.prototype.getTime.call(x); } catch { return undefined; } };
    const bufferLength = Object.getOwnPropertyDescriptor(ArrayBuffer.prototype, 'byteLength').get;
    const isArrayBuffer = (x) => { try { bufferLength.call(x); return true; } catch { return false; } };
    // The bytes a buffer source holds (a copy).
    function sourceBytes(x) {
      if (ArrayBuffer.isView(x)) return new Uint8Array(x.buffer, x.byteOffset, x.byteLength).slice();
      return new Uint8Array(x).slice();
    }
    // IndexedDB 3, "convert a value to a key": its bytes appended, false when invalid (a getter's exception propagates).
    function keyInto(w, input, seen) {
      if (typeof input === 'number') { if (input !== input) return false; keyNumber(w, 0x10, input); return true; }
      if (typeof input === 'string') { keyString(w, input); return true; }
      if (input === null || typeof input !== 'object') return false;
      const t = dateTime(input);
      if (t !== undefined) { if (t !== t) return false; keyNumber(w, 0x20, t); return true; }
      if (isArrayBuffer(input) || ArrayBuffer.isView(input)) { keyBinary(w, sourceBytes(input)); return true; }
      if (Array.isArray(input)) {
        if (seen.includes(input) || seen.length >= 256) return false;
        const len = Math.min(Math.max(0, Math.floor(Number(input.length)) || 0), 2 ** 32 - 1);
        seen.push(input);
        w.u8(0x50);
        for (let i = 0; i < len; i++) {
          if (!Object.prototype.hasOwnProperty.call(input, i)) return false;
          if (!keyInto(w, input[i], seen)) return false;
        }
        w.u8(0);
        return true;
      }
      return false;
    }
    // A value's key bytes, or null when it is not a valid key.
    function toKey(input) {
      const w = new IdbWriter(16);
      return keyInto(w, input, []) ? w.take() : null;
    }
    function toKeyOrThrow(input) {
      const k = toKey(input);
      if (k === null) throw fail('DataError', 'The parameter is not a valid key.');
      return k;
    }
    function compareBytes(a, b) {
      const n = Math.min(a.length, b.length);
      for (let i = 0; i < n; i++) if (a[i] !== b[i]) return a[i] < b[i] ? -1 : 1;
      return a.length === b.length ? 0 : a.length < b.length ? -1 : 1;
    }
    // A key's bytes back to a value (IndexedDB 3, "convert a key to a value"): [value, end].
    function keyValueAt(b, p) {
      const tag = b[p++];
      if (tag === 0x10 || tag === 0x20) {
        let hi = (b[p] << 24 | b[p + 1] << 16 | b[p + 2] << 8 | b[p + 3]) >>> 0;
        let lo = (b[p + 4] << 24 | b[p + 5] << 16 | b[p + 6] << 8 | b[p + 7]) >>> 0;
        if (hi & 0x80000000) hi = (hi & 0x7FFFFFFF) >>> 0; else { hi = ~hi >>> 0; lo = ~lo >>> 0; }
        keyScratch.setUint32(0, hi);
        keyScratch.setUint32(4, lo);
        const x = keyScratch.getFloat64(0);
        return [tag === 0x10 ? x : new Date(x), p + 8];
      }
      if (tag === 0x30) {
        const units = [];
        for (;;) {
          const c = b[p++];
          if (c === 0 || c === undefined) break;
          if (c <= 0x7F) units.push(c - 1);
          else if (c <= 0xBF) { units.push((((c & 0x3F) << 8) | b[p]) + 0x7F); p++; }
          else { units.push(((b[p] << 8) | b[p + 1]) + 0x407F); p += 2; }
        }
        let s = '';
        for (let i = 0; i < units.length; i += 8192) s += String.fromCharCode.apply(null, units.slice(i, i + 8192));
        return [s, p];
      }
      if (tag === 0x40) {
        const out = [];
        while (b[p] === 1) { out.push(b[p + 1]); p += 2; }
        return [new Uint8Array(out).buffer, p + 1];
      }
      if (tag === 0x50) {
        const out = [];
        while (b[p] !== 0 && p < b.length) { const [v, q] = keyValueAt(b, p); out.push(v); p = q; }
        return [out, p + 1];
      }
      throw damagedData();
    }
    const keyValue = (b) => keyValueAt(b, 0)[0];

    // -- Key paths. --
    const IDENTIFIER = /^[$_\p{ID_Start}][$‌‍\p{ID_Continue}]*$/u;
    const validPathString = (s) => s === '' || s.split('.').every((id) => IDENTIFIER.test(id));
    const validKeyPath = (p) => typeof p === 'string' ? validPathString(p) : Array.isArray(p) && p.length > 0 && p.every((s) => typeof s === 'string' && validPathString(s));
    // WebIDL's (DOMString or sequence<DOMString>)?.
    function keyPathArg(p) {
      if (p === undefined || p === null) return null;
      if (typeof p === 'object' && typeof p[Symbol.iterator] === 'function' && !(p instanceof String)) return Array.from(p, String);
      return String(p);
    }
    const FAILURE = Symbol('failure');
    // IndexedDB 3, "evaluate a key path on a value".
    function evaluateKeyPath(value, path) {
      if (Array.isArray(path)) {
        const result = [];
        for (const item of path) {
          const key = evaluateKeyPath(value, item);
          if (key === FAILURE) return FAILURE;
          result.push(key);
        }
        return result;
      }
      if (path === '') return value;
      for (const id of path.split('.')) {
        if (typeof value === 'string' && id === 'length') value = value.length;
        else if (Array.isArray(value) && id === 'length') value = value.length;
        else if (value instanceof File && id === 'name') value = value.name;
        else if (value instanceof File && id === 'lastModified') value = value.lastModified;
        else if (value instanceof Blob && id === 'size') value = value.size;
        else if (value instanceof Blob && id === 'type') value = value.type;
        else {
          if (value === null || typeof value !== 'object') return FAILURE;
          if (!Object.prototype.hasOwnProperty.call(value, id)) return FAILURE;
          value = value[id];
          if (value === undefined) return FAILURE;
        }
      }
      return value;
    }
    // "extract a key from a value using a key path": key bytes, FAILURE, or null (invalid).
    function extractKey(value, path) {
      const r = evaluateKeyPath(value, path);
      if (r === FAILURE) return FAILURE;
      return toKey(r);
    }
    function canInjectKey(value, path) {
      const ids = path.split('.');
      ids.pop();
      for (const id of ids) {
        if (value === null || typeof value !== 'object') return false;
        if (!Object.prototype.hasOwnProperty.call(value, id)) return true;
        value = value[id];
      }
      return value !== null && typeof value === 'object';
    }
    function injectKey(value, key, path) {
      const ids = path.split('.');
      const last = ids.pop();
      for (const id of ids) {
        if (!Object.prototype.hasOwnProperty.call(value, id)) Object.defineProperty(value, id, { value: {}, writable: true, enumerable: true, configurable: true });
        value = value[id];
      }
      Object.defineProperty(value, last, { value: keyValue(key), writable: true, enumerable: true, configurable: true });
    }

    // -- Values: the clone as bytes (value.rs's layout) and back. --
    const VIEW_KINDS = ['Int8Array', 'Uint8Array', 'Uint8ClampedArray', 'Int16Array', 'Uint16Array', 'Int32Array', 'Uint32Array',
      'Float32Array', 'Float64Array', 'BigInt64Array', 'BigUint64Array', 'DataView', 'Float16Array'];
    const ERROR_NAMES = ['Error', 'EvalError', 'RangeError', 'ReferenceError', 'SyntaxError', 'TypeError', 'URIError'];
    function serializeValue(value) {
      const w = new IdbWriter(256);
      w.u8(1);
      const memory = new Map();
      const write = (v) => {
        switch (typeof v) {
          case 'undefined': w.u8(0); return;
          case 'boolean': w.u8(v ? 3 : 2); return;
          case 'number': w.u8(4).f64(v); return;
          case 'string': w.u8(5).str(v); return;
          case 'bigint': w.u8(6).str(v.toString()); return;
        }
        if (v === null) { w.u8(1); return; }
        if (memory.has(v)) { w.u8(24).u32(memory.get(v)); return; }
        memory.set(v, memory.size);
        const tag = Object.prototype.toString.call(v);
        switch (tag) {
          case '[object Date]': w.u8(7).f64(v.getTime()); return;
          case '[object RegExp]': w.u8(8).str(v.source).str(v.flags); return;
          case '[object Boolean]': w.u8(9).u8(Boolean.prototype.valueOf.call(v) ? 1 : 0); return;
          case '[object Number]': w.u8(10).f64(Number.prototype.valueOf.call(v)); return;
          case '[object String]': w.u8(11).str(String.prototype.valueOf.call(v)); return;
          case '[object BigInt]': w.u8(12).str(BigInt.prototype.valueOf.call(v).toString()); return;
          case '[object ArrayBuffer]': w.u8(18).bytes(new Uint8Array(v)); return;
          case '[object Map]': w.u8(16).u32(v.size); for (const [k, x] of v) { write(k); write(x); } return;
          case '[object Set]': w.u8(17).u32(v.size); for (const x of v) write(x); return;
          case '[object Array]': {
            const keys = Object.keys(v);
            let dense = keys.length === v.length;
            for (let i = 0; dense && i < v.length; i++) if (!Object.prototype.hasOwnProperty.call(v, i)) dense = false;
            if (dense) { w.u8(15).u32(v.length); for (let i = 0; i < v.length; i++) write(v[i]); return; }
            w.u8(14).u32(v.length).u32(keys.length);
            for (const k of keys) { w.str(k); write(v[k]); }
            return;
          }
        }
        if (ArrayBuffer.isView(v)) {
          const kind = v instanceof DataView ? 11 : VIEW_KINDS.indexOf(v.constructor && v.constructor.name);
          w.u8(19).u8(kind < 0 ? 1 : kind).u32(v.byteOffset).u32(kind === 11 ? v.byteLength : v.length);
          write(v.buffer);
          return;
        }
        if (v instanceof File) { const d = blobData.get(v); w.u8(21).str(d.type).str(v.name).f64(v.lastModified).bytes(d.bytes); return; }
        if (v instanceof Blob) { const d = blobData.get(v); w.u8(20).str(d.type).bytes(d.bytes); return; }
        if (v instanceof DOMException) { w.u8(23).str(v.name).str(v.message); return; }
        if (tag === '[object Error]') {
          w.u8(22).str(ERROR_NAMES.includes(v.name) ? v.name : 'Error').str(String(v.message ?? ''));
          if (typeof v.stack === 'string') w.u8(1).str(v.stack); else w.u8(0);
          return;
        }
        const keys = Object.keys(v);
        w.u8(13).u32(keys.length);
        for (const k of keys) { w.str(k); write(v[k]); }
      };
      write(value);
      return w.take();
    }
    // Bytes from the store (perhaps a damaged file's) back to a value: every count checked, a damaged value an error.
    function deserializeValue(bytes) {
      const r = new IdbReader(bytes);
      if (r.u8() !== 1) throw damagedData();
      const objects = [];
      const count = () => { const n = r.u32(); if (n > r.buf.length - r.p) throw damagedData(); return n; };
      const read = () => {
        const tag = r.u8();
        switch (tag) {
          case 0: return undefined;
          case 1: return null;
          case 2: return false;
          case 3: return true;
          case 4: return r.f64();
          case 5: return r.str();
          case 6: try { return BigInt(r.str()); } catch { throw damagedData(); }
          case 24: { const i = r.u32(); if (i >= objects.length || objects[i] === undefined) throw damagedData(); return objects[i]; }
        }
        const at = objects.length;
        objects.push(undefined);
        let o;
        switch (tag) {
          case 7: o = new Date(r.f64()); break;
          case 8: { const source = r.str(); try { o = new RegExp(source, r.str()); } catch { throw damagedData(); } break; }
          case 9: o = Object(r.u8() === 1); break;
          case 10: o = Object(r.f64()); break;
          case 11: o = Object(r.str()); break;
          case 12: try { o = Object(BigInt(r.str())); } catch { throw damagedData(); } break;
          case 13: { o = {}; objects[at] = o; const n = count(); for (let i = 0; i < n; i++) { const k = r.str(); Object.defineProperty(o, k, { value: read(), writable: true, enumerable: true, configurable: true }); } return o; }
          case 14: { const length = r.u32(); o = new Array(length); objects[at] = o; const n = count(); for (let i = 0; i < n; i++) { const k = r.str(); Object.defineProperty(o, k, { value: read(), writable: true, enumerable: true, configurable: true }); } return o; }
          case 15: { const n = count(); o = new Array(n); objects[at] = o; for (let i = 0; i < n; i++) o[i] = read(); return o; }
          case 16: { o = new Map(); objects[at] = o; const n = count(); for (let i = 0; i < n; i++) { const k = read(); o.set(k, read()); } return o; }
          case 17: { o = new Set(); objects[at] = o; const n = count(); for (let i = 0; i < n; i++) o.add(read()); return o; }
          case 18: o = r.bytes().slice().buffer; break;
          case 19: {
            const kind = r.u8(), offset = r.u32(), length = r.u32();
            const buffer = read();
            const C = G[VIEW_KINDS[kind]];
            if (typeof C !== 'function' || !isArrayBuffer(buffer)) throw damagedData();
            try { o = new C(buffer, offset, length); } catch { throw damagedData(); }
            break;
          }
          case 20: { const type = r.str(); o = new Blob([r.bytes()], { type }); break; }
          case 21: { const type = r.str(), name = r.str(), lastModified = r.f64(); o = new File([r.bytes()], name, { type, lastModified }); break; }
          case 22: {
            const name = r.str(), message = r.str();
            const C = { EvalError, RangeError, ReferenceError, SyntaxError, TypeError, URIError }[name] || Error;
            o = new C(message);
            if (r.u8() === 1) o.stack = r.str();
            break;
          }
          case 23: { const name = r.str(); o = new DOMException(r.str(), name); break; }
          default: throw damagedData();
        }
        objects[at] = o;
        return o;
      };
      const value = read();
      if (r.p !== bytes.length) throw damagedData();
      return value;
    }

    // -- Objects' internal state, and constructing the interfaces (none has a constructor for page script). --
    const I = new WeakMap();
    let idbConstructing = 0;
    const illegal = () => new TypeError('Illegal constructor');
    function make(C, record) {
      idbConstructing++;
      try { const o = new C(); I.set(o, record); return o; } finally { idbConstructing--; }
    }
    const rec = (o, kind) => {
      const r = I.get(o);
      if (!r || (kind && r.kind !== kind)) throw new TypeError('Illegal invocation');
      return r;
    };

    class DOMStringList {
      constructor() { if (!idbConstructing) throw illegal(); }
      get length() { return rec(this, 'list').names.length; }
      item(index) { const n = rec(this, 'list').names; index = Number(index) >>> 0; return index < n.length ? n[index] : null; }
      contains(string) { return rec(this, 'list').names.includes(String(string)); }
      [Symbol.iterator]() { return rec(this, 'list').names.values(); }
    }
    function stringList(names) {
      const o = make(DOMStringList, { kind: 'list', names });
      names.forEach((name, i) => Object.defineProperty(o, i, { value: name, enumerable: true, configurable: true }));
      return o;
    }
    const sortedNames = (names) => names.slice().sort((a, b) => (a < b ? -1 : a > b ? 1 : 0));

    // -- Key ranges. --
    class IDBKeyRange {
      constructor() { if (!idbConstructing) throw illegal(); }
      get lower() { const r = rec(this, 'range'); return r.lower === null ? undefined : keyValue(r.lower); }
      get upper() { const r = rec(this, 'range'); return r.upper === null ? undefined : keyValue(r.upper); }
      get lowerOpen() { return rec(this, 'range').lowerOpen; }
      get upperOpen() { return rec(this, 'range').upperOpen; }
      includes(key) {
        const r = rec(this, 'range');
        if (arguments.length < 1) throw new TypeError("Failed to execute 'includes' on 'IDBKeyRange': 1 argument required.");
        return rangeHas(r, toKeyOrThrow(key));
      }
      static only(value) {
        if (arguments.length < 1) throw new TypeError("Failed to execute 'only' on 'IDBKeyRange': 1 argument required.");
        const k = toKeyOrThrow(value);
        return newRange(k, k, false, false);
      }
      static lowerBound(lower, open = false) {
        if (arguments.length < 1) throw new TypeError("Failed to execute 'lowerBound' on 'IDBKeyRange': 1 argument required.");
        return newRange(toKeyOrThrow(lower), null, !!open, true);
      }
      static upperBound(upper, open = false) {
        if (arguments.length < 1) throw new TypeError("Failed to execute 'upperBound' on 'IDBKeyRange': 1 argument required.");
        return newRange(null, toKeyOrThrow(upper), true, !!open);
      }
      static bound(lower, upper, lowerOpen = false, upperOpen = false) {
        if (arguments.length < 2) throw new TypeError("Failed to execute 'bound' on 'IDBKeyRange': 2 arguments required.");
        const l = toKeyOrThrow(lower), u = toKeyOrThrow(upper);
        const c = compareBytes(l, u);
        if (c > 0 || (c === 0 && (lowerOpen || upperOpen))) throw fail('DataError', 'The lower key is greater than the upper key.');
        return newRange(l, u, !!lowerOpen, !!upperOpen);
      }
    }
    const newRange = (lower, upper, lowerOpen, upperOpen) => make(IDBKeyRange, { kind: 'range', lower, upper, lowerOpen, upperOpen });
    const UNBOUNDED = { kind: 'range', lower: null, upper: null, lowerOpen: true, upperOpen: true };
    function rangeHas(r, k) {
      if (r.lower !== null) { const c = compareBytes(r.lower, k); if (c > 0 || (c === 0 && r.lowerOpen)) return false; }
      if (r.upper !== null) { const c = compareBytes(r.upper, k); if (c < 0 || (c === 0 && r.upperOpen)) return false; }
      return true;
    }
    // "convert a value to a key range".
    function toRange(value, nullDisallowed) {
      if (value !== null && typeof value === 'object' && I.get(value)?.kind === 'range') return I.get(value);
      if (value === undefined || value === null) {
        if (nullDisallowed) throw fail('DataError', 'No key or key range was given.');
        return UNBOUNDED;
      }
      const k = toKeyOrThrow(value);
      return { kind: 'range', lower: k, upper: k, lowerOpen: false, upperOpen: false };
    }
    function writeRange(w, r) {
      w.u8((r.lower !== null ? 1 : 0) | (r.upper !== null ? 2 : 0) | (r.lowerOpen ? 4 : 0) | (r.upperOpen ? 8 : 0));
      if (r.lower !== null) w.bytes(r.lower);
      if (r.upper !== null) w.bytes(r.upper);
    }

    function idbFrameOrThrow() {
      if (typeof idbFrame !== 'string') throw fail('SecurityError', 'Access to IndexedDB is denied in this context (an opaque origin).');
      return idbFrame;
    }
    function storageInfo() {
      const r = idbCall(IDB.INFO, new IdbWriter().str(idbFrameOrThrow()));
      return { available: r.u8() === 1, usage: r.f64(), quota: r.f64() };
    }
    function checkStorage() {
      if (!storageInfo().available) throw fail('SecurityError', 'Access to IndexedDB is denied for this page (no storage was given to it).');
    }
    function estimateNow() {
      try {
        const info = storageInfo();
        if (info.available) return Promise.resolve({ usage: info.usage, quota: info.quota });
      } catch {}
      return Promise.resolve({ usage: 0, quota: 0 });
    }

    // -- Events. --
    const IDBVersionChangeEvent = eventInterface('IDBVersionChangeEvent', Event, { oldVersion: 0, newVersion: null });
    // An event at an IndexedDB target: whether a listener threw, and whether it was canceled.
    function dispatchIdb(target, event) {
      let threw = false;
      const report = ownHooks.report;
      ownHooks.report = (e) => { threw = true; report(e); };
      let ok;
      try { ok = fireEvent(target, event); } finally { ownHooks.report = report; }
      return { ok, threw };
    }
    function parentOf(target) {
      const r = I.get(target);
      if (!r) return null;
      if (r.kind === 'request') return r.tx ? r.tx.object : null;
      if (r.kind === 'tx') return r.db;
      return null;
    }

    // -- Transactions: their life on this event loop; the engine schedules and stores. --
    const cleanupList = [];
    function cleanupNow() {
      if (cleanupList.length === 0) return;
      for (const t of cleanupList.splice(0)) {
        if (t.state === 'active') t.state = 'inactive';
        scheduleTx(t);
      }
    }
    const waitingTxs = new Set();
    let pollTimer = 0;
    function pollSoon() {
      if (pollTimer) return;
      pollTimer = addInternalTimer(() => { pollTimer = 0; for (const t of [...waitingTxs]) scheduleTx(t); wakeQueues(); }, 16);
    }
    function scheduleTx(t) {
      if (t.scheduled || t.state === 'finished') return;
      t.scheduled = true;
      queueTask(() => { t.scheduled = false; runTx(t); });
    }
    function runTx(t) {
      if (t.state === 'finished') return;
      if (!t.started) {
        let r;
        try { r = idbCall(IDB.TXN_START, new IdbWriter().f64(t.id)).u8(); } catch (e) { abortTx(t, e instanceof DOMException ? e : fail('UnknownError', String(e))); return; }
        if (r !== 1) {
          waitingTxs.add(t);
          if (r === 2) pollSoon();
          return;
        }
        t.started = true;
        waitingTxs.delete(t);
      }
      while (t.requests.length && t.state !== 'finished') executeRequest(t, t.requests.shift());
      if (t.state === 'finished') return;
      if (t.requests.length === 0 && (t.state === 'inactive' || t.state === 'committing')) commitTx(t);
    }
    function txFinished(t) {
      t.conn.transactions.delete(t);
      waitingTxs.delete(t);
      for (const other of [...waitingTxs]) if (other.conn.name === t.conn.name) scheduleTx(other);
      maybeClosed(t.conn);
    }
    function commitTx(t) {
      if (t.state === 'finished') return;
      t.state = 'committing';
      try {
        idbCall(IDB.TXN_COMMIT, new IdbWriter().f64(t.id));
      } catch (e) {
        abortTx(t, e instanceof DOMException ? e : fail('UnknownError', String(e)), true);
        return;
      }
      t.state = 'finished';
      queueTask(() => {
        if (t.mode === 'versionchange') t.conn.upgradeTx = null;
        dispatchIdb(t.object, new Event('complete'));
        if (t.mode === 'versionchange' && t.openRequest) I.get(t.openRequest).tx = null;
        txFinished(t);
        if (t.onFinished) t.onFinished(false);
      });
    }
    // "abort a transaction" (error: the transaction's error, or null).
    function abortTx(t, error, engineAborted) {
      if (t.state === 'finished') return;
      if (!engineAborted) { try { idbCall(IDB.TXN_ABORT, new IdbWriter().f64(t.id)); } catch {} }
      if (t.mode === 'versionchange') revertSchema(t);
      t.state = 'finished';
      if (error) t.error = error;
      const pending = t.requestList.filter((q) => !I.get(q).done);
      t.requests.length = 0;
      for (const q of pending) {
        const r = I.get(q);
        queueTask(() => {
          r.done = true;
          r.result = undefined;
          r.error = fail('AbortError', 'The transaction was aborted.');
          dispatchIdb(q, new Event('error', { bubbles: true, cancelable: true }));
        });
      }
      queueTask(() => {
        if (t.mode === 'versionchange') t.conn.upgradeTx = null;
        dispatchIdb(t.object, new Event('abort', { bubbles: true }));
        if (t.mode === 'versionchange' && t.openRequest) {
          const r = I.get(t.openRequest);
          r.tx = null;
        }
        txFinished(t);
        if (t.onFinished) t.onFinished(true);
      });
    }
    function newTx(conn, mode, scope, durability, id) {
      const t = { kind: 'tx', id, conn, db: conn.object, mode, scope, durability, state: 'active', started: mode === 'versionchange',
        scheduled: false, requests: [], requestList: [], error: null, stores: new Map(), openRequest: null, onFinished: null, before: null };
      t.object = make(IDBTransaction, t);
      conn.transactions.add(t);
      cleanupList.push(t);
      scheduleTx(t);
      return t;
    }
    // A request placed on a transaction ("asynchronously execute a request"); `request` when it is a cursor's again.
    function placeRequest(t, source, operation, request) {
      if (!request) request = make(IDBRequest, { kind: 'request', source, tx: t, done: false, result: undefined, error: null, operation: null });
      const r = I.get(request);
      r.operation = operation;
      r.done = false;
      r.tx = t;
      t.requests.push(request);
      t.requestList.push(request);
      scheduleTx(t);
      return request;
    }
    function executeRequest(t, request) {
      const r = I.get(request);
      let result, error = null;
      try { result = r.operation(); } catch (e) { error = e instanceof DOMException ? e : fail('UnknownError', e && e.message ? e.message : String(e)); }
      r.done = true;
      if (error) { r.result = undefined; r.error = error; fireError(t, request); }
      else { r.result = result; r.error = null; fireSuccess(t, request); }
    }
    function fireSuccess(t, request) {
      if (t.state === 'inactive') t.state = 'active';
      const { threw } = dispatchIdb(request, new Event('success'));
      checkpoint();
      if (t.state === 'active') t.state = 'inactive';
      if (threw) abortTx(t, fail('AbortError', 'An exception was thrown in an event handler.'));
    }
    function fireError(t, request) {
      if (t.state === 'inactive') t.state = 'active';
      const { ok, threw } = dispatchIdb(request, new Event('error', { bubbles: true, cancelable: true }));
      checkpoint();
      if (t.state === 'active') t.state = 'inactive';
      if (threw) abortTx(t, fail('AbortError', 'An exception was thrown in an event handler.'));
      else if (ok) abortTx(t, I.get(request).error);
    }
    // An upgrade aborted: the connection's object stores and indexes as they were before it.
    function revertSchema(t) {
      const conn = t.conn;
      conn.version = t.oldVersion;
      const before = t.before;
      for (const s of conn.stores) if (!before.has(s)) { s.deleted = true; for (const i of s.indexes) i.deleted = true; }
      conn.stores = [...before.keys()];
      for (const [s, b] of before) {
        s.deleted = false;
        s.name = b.name;
        for (const i of s.indexes) if (!b.indexes.has(i)) i.deleted = true;
        s.indexes = [...b.indexes.keys()];
        for (const [i, name] of b.indexes) { i.deleted = false; i.name = name; }
      }
    }
    function txActive(t) {
      if (t.state !== 'active') throw fail('TransactionInactiveError', 'The transaction is not active.');
    }
    // A value cloned while its transaction is inactive (a getter cannot place a request meanwhile).
    function cloneDuring(t, value) {
      t.state = 'inactive';
      try { return structuredCloneValue(value); } finally { if (t.state === 'inactive') t.state = 'active'; }
    }

    // -- Connections. --
    const connections = new Map(); // engine id -> connection record (this world's open ones)
    function readSchema(r) {
      const version = r.f64();
      const stores = [];
      const keyPath = () => {
        const kind = r.u8();
        if (kind === 0) return null;
        if (kind === 1) return r.str();
        const n = r.u32();
        const l = [];
        for (let i = 0; i < n; i++) l.push(r.str());
        return l;
      };
      for (let n = r.u32(); n > 0; n--) {
        const s = { id: r.u32(), name: r.str(), keyPath: keyPath(), autoIncrement: r.u8() === 1, indexes: [], deleted: false };
        for (let m = r.u32(); m > 0; m--) s.indexes.push({ id: r.u32(), name: r.str(), keyPath: keyPath(), unique: r.u8() === 1, multiEntry: r.u8() === 1, deleted: false, store: s });
        stores.push(s);
      }
      return { version, stores };
    }
    function writeKeyPath(w, p) {
      if (p === null) w.u8(0);
      else if (typeof p === 'string') w.u8(1).str(p);
      else { w.u8(2).u32(p.length); for (const s of p) w.str(s); }
    }
    function maybeClosed(conn) {
      if (!conn.closePending || conn.closed || conn.transactions.size) return;
      conn.closed = true;
      connections.delete(conn.id);
      try { idbCall(IDB.CLOSE, new IdbWriter().f64(conn.id)); } catch {}
      wakeQueues();
    }
    function closeConnection(conn) {
      if (conn.closePending) return;
      conn.closePending = true;
      try { idbCall(IDB.CLOSE_PENDING, new IdbWriter().f64(conn.id)); } catch {}
      maybeClosed(conn);
    }

    // -- The connection queues: open and deleteDatabase requests of one name, one at a time. --
    const queues = new Map(); // name -> [item]
    function enqueue(name, item) {
      let q = queues.get(name);
      if (!q) queues.set(name, q = []);
      q.push(item);
      if (q.length === 1) queueTask(() => stepQueue(name));
    }
    function wakeQueues() {
      for (const [name, q] of queues) if (q.length && q[0].waiting) { q[0].waiting = false; queueTask(() => stepQueue(name)); }
    }
    function nextInQueue(name) {
      const q = queues.get(name);
      if (!q) return;
      q.shift();
      if (q.length) queueTask(() => stepQueue(name));
      else queues.delete(name);
    }
    function finishRequest(request, result, error, event) {
      const r = I.get(request);
      r.done = true;
      r.result = result;
      r.error = error;
      r.tx = null;
      dispatchIdb(request, event || (error ? new Event('error', { bubbles: true, cancelable: true }) : new Event('success')));
    }
    // Fires versionchange at this world's other open connections; whether others (any world's) remain open.
    function notifyOthers(mine, oldVersion, newVersion) {
      for (const id of mine) {
        const c = connections.get(id);
        if (!c || c.closePending) continue;
        dispatchIdb(c.object, new IDBVersionChangeEvent('versionchange', { oldVersion, newVersion }));
        checkpoint();
      }
    }
    function othersOf(conn) {
      const r = idbCall(IDB.OTHERS, new IdbWriter().f64(conn.id));
      const mine = [];
      for (let n = r.u32(); n > 0; n--) mine.push(r.f64());
      const otherWorlds = r.u32();
      return { mine, otherWorlds, all: r.u32() };
    }
    function stepQueue(name) {
      const q = queues.get(name);
      if (!q || !q.length) return;
      const item = q[0];
      try {
        if (item.kind === 'open') stepOpen(name, item);
        else stepDelete(name, item);
      } catch (e) {
        finishRequest(item.request, undefined, e instanceof DOMException ? e : fail('UnknownError', String(e)));
        nextInQueue(name);
      }
    }
    function stepOpen(name, item) {
      const request = item.request;
      if (item.phase === 'start') {
        let r;
        try {
          r = idbCall(IDB.OPEN, new IdbWriter().str(item.frame).str(name).f64(item.version === undefined ? -1 : item.version));
        } catch (e) {
          finishRequest(request, undefined, e);
          nextInQueue(name);
          return;
        }
        const id = r.f64(), dbVersion = r.f64(), target = r.f64();
        const schema = readSchema(r);
        const conn = { kind: 'conn', id, name, version: dbVersion, stores: schema.stores, closePending: false, closed: false,
          transactions: new Set(), upgradeTx: null };
        conn.object = make(IDBDatabase, conn);
        connections.set(id, conn);
        item.conn = conn;
        item.oldVersion = dbVersion;
        item.target = target;
        if (dbVersion >= target) {
          finishRequest(request, conn.object, null);
          nextInQueue(name);
          return;
        }
        const o = othersOf(conn);
        notifyOthers(o.mine, dbVersion, target);
        if (othersOf(conn).all > 0) dispatchIdb(request, new IDBVersionChangeEvent('blocked', { oldVersion: dbVersion, newVersion: target }));
        item.phase = 'wait';
      }
      if (item.phase === 'wait') {
        const o = othersOf(item.conn);
        if (o.all > 0) {
          item.waiting = true;
          if (o.otherWorlds > 0 || o.all > o.mine.length) pollSoon();
          return;
        }
        item.phase = 'upgrade';
        runUpgrade(name, item);
      }
    }
    // "upgrade a database".
    function runUpgrade(name, item) {
      const conn = item.conn, request = item.request;
      const id = idbCall(IDB.UPGRADE, new IdbWriter().f64(conn.id).f64(item.target)).f64();
      const before = new Map(conn.stores.map((s) => [s, { name: s.name, indexes: new Map(s.indexes.map((i) => [i, i.name])) }]));
      const t = newTx(conn, 'versionchange', [], 'default', id);
      t.oldVersion = item.oldVersion;
      t.before = before;
      t.openRequest = request;
      conn.upgradeTx = t;
      conn.version = item.target;
      const r = I.get(request);
      r.result = conn.object;
      r.tx = t;
      r.done = true;
      t.onFinished = (aborted) => {
        if (aborted) {
          closeConnection(conn);
          finishRequest(request, undefined, fail('AbortError', 'The upgrade transaction was aborted.'));
        } else if (conn.closePending) {
          finishRequest(request, undefined, fail('AbortError', 'The connection was closed during the upgrade.'));
        } else {
          finishRequest(request, conn.object, null);
        }
        nextInQueue(name);
      };
      // the upgradeneeded event, with the transaction active
      const { threw } = dispatchIdb(request, new IDBVersionChangeEvent('upgradeneeded', { oldVersion: item.oldVersion, newVersion: item.target }));
      checkpoint();
      if (t.state === 'active') t.state = 'inactive';
      if (threw) abortTx(t, fail('AbortError', 'An exception was thrown in the upgradeneeded handler.'));
      else scheduleTx(t);
    }
    function stepDelete(name, item) {
      const request = item.request;
      const info = () => {
        const r = idbCall(IDB.DELETE_INFO, new IdbWriter().str(item.frame).str(name));
        const exists = r.u8() === 1, version = r.f64();
        const mine = [];
        for (let n = r.u32(); n > 0; n--) mine.push(r.f64());
        const otherWorlds = r.u32();
        return { exists, version, mine, otherWorlds, all: r.u32() };
      };
      if (item.phase === 'start') {
        const i = info();
        item.oldVersion = i.version;
        if (!i.exists && i.all === 0) { deleteNow(name, item); return; }
        notifyOthers(i.mine, i.version, null);
        if (info().all > 0) dispatchIdb(request, new IDBVersionChangeEvent('blocked', { oldVersion: i.version, newVersion: null }));
        item.phase = 'wait';
      }
      const i = info();
      if (i.all > 0) {
        item.waiting = true;
        if (i.otherWorlds > 0 || i.all > i.mine.length) pollSoon();
        return;
      }
      deleteNow(name, item);
    }
    function deleteNow(name, item) {
      let old;
      try {
        old = idbCall(IDB.DELETE, new IdbWriter().str(item.frame).str(name)).f64();
      } catch (e) {
        finishRequest(item.request, undefined, e);
        nextInQueue(name);
        return;
      }
      finishRequest(item.request, undefined, null, new IDBVersionChangeEvent('success', { oldVersion: old, newVersion: null }));
      nextInQueue(name);
    }

    // -- The interfaces. --
    const DIRECTIONS = ['next', 'nextunique', 'prev', 'prevunique'];
    function directionArg(d) {
      d = d === undefined ? 'next' : String(d);
      if (!DIRECTIONS.includes(d)) throw new TypeError(`The provided value '${d}' is not a valid enum value of type IDBCursorDirection.`);
      return d;
    }
    // WebIDL [EnforceRange] unsigned long.
    function enforceRange(v, what) {
      const n = Number(v);
      if (!Number.isFinite(n) || Math.trunc(n) < 0 || Math.trunc(n) > 4294967295) throw new TypeError(`The ${what} is outside the range of an unsigned long.`);
      return Math.trunc(n);
    }
    function versionArg(v) {
      const n = Number(v);
      if (!Number.isFinite(n) || Math.trunc(n) < 1 || Math.trunc(n) > Number.MAX_SAFE_INTEGER) throw new TypeError('The version is not a valid unsigned long long greater than 0.');
      return Math.trunc(n);
    }
    const nameArg = (v, what) => {
      if (v === undefined) throw new TypeError(`Failed to execute '${what}': 1 argument required, but only 0 present.`);
      return String(v);
    };

    class IDBFactory {
      constructor() { if (!idbConstructing) throw illegal(); }
      open(name, version) {
        rec(this, 'factory');
        name = nameArg(name, 'open');
        if (version !== undefined) version = versionArg(version);
        const frame = idbFrameOrThrow();
        checkStorage();
        const request = make(IDBOpenDBRequest, { kind: 'request', source: null, tx: null, done: false, result: undefined, error: null });
        enqueue(name, { kind: 'open', request, version, frame, phase: 'start' });
        return request;
      }
      deleteDatabase(name) {
        rec(this, 'factory');
        name = nameArg(name, 'deleteDatabase');
        const frame = idbFrameOrThrow();
        checkStorage();
        const request = make(IDBOpenDBRequest, { kind: 'request', source: null, tx: null, done: false, result: undefined, error: null });
        enqueue(name, { kind: 'delete', request, frame, phase: 'start' });
        return request;
      }
      databases() {
        rec(this, 'factory');
        return new Promise((resolve, reject) => {
          let frame;
          try { frame = idbFrameOrThrow(); checkStorage(); } catch (e) { reject(e); return; }
          queueTask(() => {
            try {
              const r = idbCall(IDB.DATABASES, new IdbWriter().str(frame));
              const out = [];
              for (let n = r.u32(); n > 0; n--) out.push({ name: r.str(), version: r.f64() });
              resolve(out);
            } catch (e) { reject(e); }
          });
        });
      }
      cmp(first, second) {
        rec(this, 'factory');
        if (arguments.length < 2) throw new TypeError("Failed to execute 'cmp' on 'IDBFactory': 2 arguments required.");
        const a = toKeyOrThrow(first), b = toKeyOrThrow(second);
        return compareBytes(a, b);
      }
    }

    class IDBRequest extends EventTarget {
      constructor() { if (!idbConstructing) throw illegal(); super(); }
      get result() { const r = rec(this, 'request'); if (!r.done) throw fail('InvalidStateError', 'The request has not finished.'); return r.result; }
      get error() { const r = rec(this, 'request'); if (!r.done) throw fail('InvalidStateError', 'The request has not finished.'); return r.error; }
      get source() { return rec(this, 'request').source; }
      get transaction() { const t = rec(this, 'request').tx; return t ? t.object : null; }
      get readyState() { return rec(this, 'request').done ? 'done' : 'pending'; }
    }
    class IDBOpenDBRequest extends IDBRequest {}
    defineHandlers(IDBRequest.prototype, ['success', 'error']);
    defineHandlers(IDBOpenDBRequest.prototype, ['blocked', 'upgradeneeded']);

    class IDBDatabase extends EventTarget {
      constructor() { if (!idbConstructing) throw illegal(); super(); }
      get name() { return rec(this, 'conn').name; }
      get version() { return rec(this, 'conn').version; }
      get objectStoreNames() { return stringList(sortedNames(rec(this, 'conn').stores.map((s) => s.name))); }
      transaction(storeNames, mode = 'readonly', options = {}) {
        const conn = rec(this, 'conn');
        if (arguments.length < 1) throw new TypeError("Failed to execute 'transaction' on 'IDBDatabase': 1 argument required.");
        const names = typeof storeNames === 'object' && storeNames !== null && typeof storeNames[Symbol.iterator] === 'function' && !(storeNames instanceof String)
          ? Array.from(storeNames, String) : [String(storeNames)];
        mode = String(mode);
        if (mode !== 'readonly' && mode !== 'readwrite') throw new TypeError(`The provided value '${mode}' is not a valid enum value of type IDBTransactionMode.`);
        const durability = options && options.durability !== undefined ? String(options.durability) : 'default';
        if (!['default', 'strict', 'relaxed'].includes(durability)) throw new TypeError(`The provided value '${durability}' is not a valid enum value of type IDBTransactionDurability.`);
        if (conn.upgradeTx && conn.upgradeTx.state !== 'finished') throw fail('InvalidStateError', 'A version change transaction is running.');
        if (conn.closePending) throw fail('InvalidStateError', 'The database connection is closing.');
        const scope = [];
        for (const n of names) {
          const s = conn.stores.find((x) => x.name === n);
          if (!s) throw fail('NotFoundError', 'One of the specified object stores was not found.');
          if (!scope.includes(s)) scope.push(s);
        }
        if (scope.length === 0) throw fail('InvalidAccessError', 'The transaction scope is empty.');
        const w = new IdbWriter().f64(conn.id).u8(mode === 'readwrite' ? 1 : 0).u8(durability === 'strict' ? 1 : 0).u32(scope.length);
        for (const s of scope) w.u32(s.id);
        const id = idbCall(IDB.TXN_NEW, w).f64();
        return newTx(conn, mode, scope, durability, id).object;
      }
      close() { closeConnection(rec(this, 'conn')); }
      createObjectStore(name, options = {}) {
        const conn = rec(this, 'conn');
        name = nameArg(name, 'createObjectStore');
        const keyPath = keyPathArg(options ? options.keyPath : undefined);
        const autoIncrement = !!(options && options.autoIncrement);
        const t = conn.upgradeTx;
        if (!t || t.state === 'finished') throw fail('InvalidStateError', 'Not in a version change transaction.');
        txActive(t);
        if (keyPath !== null && !validKeyPath(keyPath)) throw fail('SyntaxError', 'The keyPath is not a valid key path.');
        if (conn.stores.some((s) => s.name === name)) throw fail('ConstraintError', 'An object store of that name exists.');
        if (autoIncrement && (keyPath === '' || Array.isArray(keyPath))) throw fail('InvalidAccessError', 'An auto-incremented store cannot have an empty or array key path.');
        const w = new IdbWriter().f64(t.id).str(name);
        writeKeyPath(w, keyPath);
        w.u8(autoIncrement ? 1 : 0);
        const id = idbCall(IDB.CREATE_STORE, w).u32();
        const s = { id, name, keyPath, autoIncrement, indexes: [], deleted: false };
        conn.stores.push(s);
        return storeHandle(t, s);
      }
      deleteObjectStore(name) {
        const conn = rec(this, 'conn');
        name = nameArg(name, 'deleteObjectStore');
        const t = conn.upgradeTx;
        if (!t || t.state === 'finished') throw fail('InvalidStateError', 'Not in a version change transaction.');
        txActive(t);
        const s = conn.stores.find((x) => x.name === name);
        if (!s) throw fail('NotFoundError', 'No object store of that name.');
        idbCall(IDB.DELETE_STORE, new IdbWriter().f64(t.id).u32(s.id));
        conn.stores = conn.stores.filter((x) => x !== s);
        s.deleted = true;
        for (const i of s.indexes) i.deleted = true;
      }
    }
    defineHandlers(IDBDatabase.prototype, ['abort', 'close', 'error', 'versionchange']);

    class IDBTransaction extends EventTarget {
      constructor() { if (!idbConstructing) throw illegal(); super(); }
      get objectStoreNames() {
        const t = rec(this, 'tx');
        return stringList(sortedNames((t.mode === 'versionchange' ? t.conn.stores : t.scope).map((s) => s.name)));
      }
      get mode() { return rec(this, 'tx').mode; }
      get durability() { return rec(this, 'tx').durability; }
      get db() { return rec(this, 'tx').db; }
      get error() { return rec(this, 'tx').error; }
      objectStore(name) {
        const t = rec(this, 'tx');
        name = nameArg(name, 'objectStore');
        if (t.state === 'finished') throw fail('InvalidStateError', 'The transaction has finished.');
        const s = (t.mode === 'versionchange' ? t.conn.stores : t.scope).find((x) => x.name === name && !x.deleted);
        if (!s) throw fail('NotFoundError', 'The specified object store was not found.');
        return storeHandle(t, s);
      }
      commit() {
        const t = rec(this, 'tx');
        if (t.state !== 'active') throw fail('InvalidStateError', 'The transaction is not active.');
        t.state = 'committing';
        scheduleTx(t);
      }
      abort() {
        const t = rec(this, 'tx');
        if (t.state === 'committing' || t.state === 'finished') throw fail('InvalidStateError', 'The transaction has finished or is committing.');
        t.state = 'inactive';
        abortTx(t, null);
      }
    }
    defineHandlers(IDBTransaction.prototype, ['abort', 'complete', 'error']);

    function storeHandle(t, s) {
      let h = t.stores.get(s);
      if (!h) { h = make(IDBObjectStore, { kind: 'store', tx: t, meta: s, indexes: new Map(), keyPathObject: undefined }); t.stores.set(s, h); }
      return h;
    }
    function indexHandle(store, i) {
      const sr = I.get(store);
      let h = sr.indexes.get(i);
      if (!h) { h = make(IDBIndex, { kind: 'index', store, tx: sr.tx, meta: i, keyPathObject: undefined }); sr.indexes.set(i, h); }
      return h;
    }
    const keyPathOut = (r) => {
      const p = r.meta.keyPath;
      if (!Array.isArray(p)) return p;
      if (!r.keyPathObject) r.keyPathObject = p.slice();
      return r.keyPathObject;
    };
    function liveStore(r) {
      if (r.meta.deleted) throw fail('InvalidStateError', 'The object store has been deleted.');
    }
    function liveIndex(r) {
      if (r.meta.deleted || r.meta.store.deleted) throw fail('InvalidStateError', 'The index or its object store has been deleted.');
    }
    function writableTx(t) {
      if (t.mode === 'readonly') throw fail('ReadOnlyError', 'The transaction is read-only.');
    }
    // The read operations over a store or an index (source: the IDBObjectStore or IDBIndex).
    function readValue(bytes) { return bytes.length ? deserializeValue(bytes) : undefined; }
    function getOp(t, storeMeta, indexMeta, range, what) {
      return () => {
        const w = new IdbWriter().f64(t.id).u32(storeMeta.id).u32(indexMeta ? indexMeta.id : NO_INDEX);
        writeRange(w, range);
        const r = idbCall(IDB.GET, w.u8(what));
        if (!r.u8()) return undefined;
        const b = r.bytes();
        return what === 1 ? keyValue(b) : readValue(b);
      };
    }
    function getAllOp(t, storeMeta, indexMeta, range, count, what) {
      return () => {
        const w = new IdbWriter().f64(t.id).u32(storeMeta.id).u32(indexMeta ? indexMeta.id : NO_INDEX);
        writeRange(w, range);
        const r = idbCall(IDB.GET_ALL, w.u32(count).u8(what).u8(0));
        const out = [];
        for (let n = r.u32(); n > 0; n--) { const b = r.bytes(); out.push(what === 1 ? keyValue(b) : readValue(b)); }
        return out;
      };
    }
    function countOp(t, storeMeta, indexMeta, range) {
      return () => {
        const w = new IdbWriter().f64(t.id).u32(storeMeta.id).u32(indexMeta ? indexMeta.id : NO_INDEX);
        writeRange(w, range);
        return idbCall(IDB.COUNT, w).f64();
      };
    }
    // "store a record into an object store".
    function storeRecordOp(t, s, clone, key, noOverwrite) {
      return () => {
        if (s.autoIncrement && key === null) {
          const k = idbCall(IDB.GENERATE_KEY, new IdbWriter().f64(t.id).u32(s.id)).f64();
          key = toKey(k);
          if (s.keyPath !== null) injectKey(clone, key, s.keyPath);
        }
        const bytes = serializeValue(clone);
        idbCall(IDB.PUT, new IdbWriter().f64(t.id).u32(s.id).bytes(key).bytes(bytes).u8(noOverwrite ? 1 : 0));
        return keyValue(key);
      };
    }
    function deleteOp(t, s, range) {
      return () => {
        const w = new IdbWriter().f64(t.id).u32(s.id);
        writeRange(w, range);
        idbCall(IDB.DELETE_RANGE, w);
        return undefined;
      };
    }
    function getAllArgs(query, count) {
      const range = toRange(query, false);
      return { range, count: count === undefined ? 0 : enforceRange(count, 'count') };
    }

    class IDBObjectStore {
      constructor() { if (!idbConstructing) throw illegal(); }
      get name() { return rec(this, 'store').meta.name; }
      set name(value) {
        const r = rec(this, 'store');
        value = String(value);
        const t = r.tx;
        if (t.mode !== 'versionchange') throw fail('InvalidStateError', 'Not in a version change transaction.');
        liveStore(r);
        txActive(t);
        if (r.meta.name === value) return;
        if (t.conn.stores.some((s) => s.name === value)) throw fail('ConstraintError', 'An object store of that name exists.');
        idbCall(IDB.RENAME_STORE, new IdbWriter().f64(t.id).u32(r.meta.id).str(value));
        r.meta.name = value;
      }
      get keyPath() { return keyPathOut(rec(this, 'store')); }
      get indexNames() { return stringList(sortedNames(rec(this, 'store').meta.indexes.map((i) => i.name))); }
      get transaction() { return rec(this, 'store').tx.object; }
      get autoIncrement() { return rec(this, 'store').meta.autoIncrement; }
      put(value, key) {
        if (arguments.length < 1) throw new TypeError("Failed to execute 'put' on 'IDBObjectStore': 1 argument required.");
        return addOrPut(this, value, key, arguments.length > 1, false);
      }
      add(value, key) {
        if (arguments.length < 1) throw new TypeError("Failed to execute 'add' on 'IDBObjectStore': 1 argument required.");
        return addOrPut(this, value, key, arguments.length > 1, true);
      }
      delete(query) {
        const r = rec(this, 'store');
        if (arguments.length < 1) throw new TypeError("Failed to execute 'delete' on 'IDBObjectStore': 1 argument required.");
        liveStore(r);
        txActive(r.tx);
        writableTx(r.tx);
        const range = toRange(query, true);
        return placeRequest(r.tx, this, deleteOp(r.tx, r.meta, range));
      }
      clear() {
        const r = rec(this, 'store');
        liveStore(r);
        txActive(r.tx);
        writableTx(r.tx);
        const t = r.tx, s = r.meta;
        return placeRequest(t, this, () => { idbCall(IDB.CLEAR, new IdbWriter().f64(t.id).u32(s.id)); return undefined; });
      }
      get(query) {
        const r = rec(this, 'store');
        if (arguments.length < 1) throw new TypeError("Failed to execute 'get' on 'IDBObjectStore': 1 argument required.");
        liveStore(r);
        txActive(r.tx);
        return placeRequest(r.tx, this, getOp(r.tx, r.meta, null, toRange(query, true), 0));
      }
      getKey(query) {
        const r = rec(this, 'store');
        if (arguments.length < 1) throw new TypeError("Failed to execute 'getKey' on 'IDBObjectStore': 1 argument required.");
        liveStore(r);
        txActive(r.tx);
        return placeRequest(r.tx, this, getOp(r.tx, r.meta, null, toRange(query, true), 1));
      }
      getAll(query, count) {
        const r = rec(this, 'store');
        liveStore(r);
        txActive(r.tx);
        const a = getAllArgs(query, count);
        return placeRequest(r.tx, this, getAllOp(r.tx, r.meta, null, a.range, a.count, 0));
      }
      getAllKeys(query, count) {
        const r = rec(this, 'store');
        liveStore(r);
        txActive(r.tx);
        const a = getAllArgs(query, count);
        return placeRequest(r.tx, this, getAllOp(r.tx, r.meta, null, a.range, a.count, 1));
      }
      count(query) {
        const r = rec(this, 'store');
        liveStore(r);
        txActive(r.tx);
        return placeRequest(r.tx, this, countOp(r.tx, r.meta, null, toRange(query, false)));
      }
      openCursor(query, direction) { return openCursor(this, query, direction, false); }
      openKeyCursor(query, direction) { return openCursor(this, query, direction, true); }
      index(name) {
        const r = rec(this, 'store');
        name = nameArg(name, 'index');
        liveStore(r);
        if (r.tx.state === 'finished') throw fail('InvalidStateError', 'The transaction has finished.');
        const i = r.meta.indexes.find((x) => x.name === name);
        if (!i) throw fail('NotFoundError', 'The specified index was not found.');
        return indexHandle(this, i);
      }
      createIndex(name, keyPath, options = {}) {
        const r = rec(this, 'store');
        if (arguments.length < 2) throw new TypeError("Failed to execute 'createIndex' on 'IDBObjectStore': 2 arguments required.");
        name = String(name);
        // (DOMString or sequence<DOMString>), not nullable: null and undefined are the strings "null", "undefined"
        keyPath = typeof keyPath === 'object' && keyPath !== null && typeof keyPath[Symbol.iterator] === 'function' && !(keyPath instanceof String)
          ? Array.from(keyPath, String) : String(keyPath);
        const unique = !!(options && options.unique), multiEntry = !!(options && options.multiEntry);
        const t = r.tx;
        if (t.mode !== 'versionchange') throw fail('InvalidStateError', 'Not in a version change transaction.');
        liveStore(r);
        txActive(t);
        if (r.meta.indexes.some((i) => i.name === name)) throw fail('ConstraintError', 'An index of that name exists.');
        if (!validKeyPath(keyPath)) throw fail('SyntaxError', 'The keyPath is not a valid key path.');
        if (multiEntry && Array.isArray(keyPath)) throw fail('InvalidAccessError', 'A multiEntry index cannot have an array key path.');
        const w = new IdbWriter().f64(t.id).u32(r.meta.id).str(name);
        writeKeyPath(w, keyPath);
        const resp = idbCall(IDB.CREATE_INDEX, w.u8(unique ? 1 : 0).u8(multiEntry ? 1 : 0));
        const id = resp.u32(), failed = resp.u8() === 1;
        const i = { id, name, keyPath, unique, multiEntry, deleted: false, store: r.meta };
        r.meta.indexes.push(i);
        if (failed) queueTask(() => abortTx(t, fail('ConstraintError', 'A unique index met the same key twice.')));
        return indexHandle(this, i);
      }
      deleteIndex(name) {
        const r = rec(this, 'store');
        name = nameArg(name, 'deleteIndex');
        const t = r.tx;
        if (t.mode !== 'versionchange') throw fail('InvalidStateError', 'Not in a version change transaction.');
        liveStore(r);
        txActive(t);
        const i = r.meta.indexes.find((x) => x.name === name);
        if (!i) throw fail('NotFoundError', 'The specified index was not found.');
        idbCall(IDB.DELETE_INDEX, new IdbWriter().f64(t.id).u32(r.meta.id).u32(i.id));
        r.meta.indexes = r.meta.indexes.filter((x) => x !== i);
        i.deleted = true;
      }
    }
    // IDBObjectStore's "add or put".
    function addOrPut(store, value, key, keyGiven, noOverwrite) {
      const r = rec(store, 'store');
      const t = r.tx, s = r.meta;
      liveStore(r);
      txActive(t);
      writableTx(t);
      if (s.keyPath !== null && keyGiven && key !== undefined) throw fail('DataError', 'The object store uses in-line keys and the key parameter was provided.');
      if (s.keyPath === null && !s.autoIncrement && (!keyGiven || key === undefined)) throw fail('DataError', 'The object store uses out-of-line keys and has no key generator and the key parameter was not provided.');
      let k = null;
      if (keyGiven && key !== undefined) k = toKeyOrThrow(key);
      const clone = cloneDuring(t, value);
      if (s.keyPath !== null) {
        const kpk = extractKey(clone, s.keyPath);
        if (kpk === null) throw fail('DataError', 'Evaluating the object store\'s key path yielded a value that is not a valid key.');
        if (kpk !== FAILURE) k = kpk;
        else if (!s.autoIncrement) throw fail('DataError', 'Evaluating the object store\'s key path did not yield a value.');
        else if (!canInjectKey(clone, s.keyPath)) throw fail('DataError', 'A generated key could not be inserted into the value.');
      }
      return placeRequest(t, store, storeRecordOp(t, s, clone, k, noOverwrite));
    }

    class IDBIndex {
      constructor() { if (!idbConstructing) throw illegal(); }
      get name() { return rec(this, 'index').meta.name; }
      set name(value) {
        const r = rec(this, 'index');
        value = String(value);
        const t = r.tx;
        if (t.mode !== 'versionchange') throw fail('InvalidStateError', 'Not in a version change transaction.');
        liveIndex(r);
        txActive(t);
        if (r.meta.name === value) return;
        if (r.meta.store.indexes.some((i) => i.name === value)) throw fail('ConstraintError', 'An index of that name exists.');
        idbCall(IDB.RENAME_INDEX, new IdbWriter().f64(t.id).u32(r.meta.store.id).u32(r.meta.id).str(value));
        r.meta.name = value;
      }
      get objectStore() { return rec(this, 'index').store; }
      get keyPath() { return keyPathOut(rec(this, 'index')); }
      get multiEntry() { return rec(this, 'index').meta.multiEntry; }
      get unique() { return rec(this, 'index').meta.unique; }
      get(query) {
        const r = rec(this, 'index');
        if (arguments.length < 1) throw new TypeError("Failed to execute 'get' on 'IDBIndex': 1 argument required.");
        liveIndex(r);
        txActive(r.tx);
        return placeRequest(r.tx, this, getOp(r.tx, r.meta.store, r.meta, toRange(query, true), 0));
      }
      getKey(query) {
        const r = rec(this, 'index');
        if (arguments.length < 1) throw new TypeError("Failed to execute 'getKey' on 'IDBIndex': 1 argument required.");
        liveIndex(r);
        txActive(r.tx);
        return placeRequest(r.tx, this, getOp(r.tx, r.meta.store, r.meta, toRange(query, true), 1));
      }
      getAll(query, count) {
        const r = rec(this, 'index');
        liveIndex(r);
        txActive(r.tx);
        const a = getAllArgs(query, count);
        return placeRequest(r.tx, this, getAllOp(r.tx, r.meta.store, r.meta, a.range, a.count, 0));
      }
      getAllKeys(query, count) {
        const r = rec(this, 'index');
        liveIndex(r);
        txActive(r.tx);
        const a = getAllArgs(query, count);
        return placeRequest(r.tx, this, getAllOp(r.tx, r.meta.store, r.meta, a.range, a.count, 1));
      }
      count(query) {
        const r = rec(this, 'index');
        liveIndex(r);
        txActive(r.tx);
        return placeRequest(r.tx, this, countOp(r.tx, r.meta.store, r.meta, toRange(query, false)));
      }
      openCursor(query, direction) { return openCursor(this, query, direction, false); }
      openKeyCursor(query, direction) { return openCursor(this, query, direction, true); }
    }

    // -- Cursors. --
    const DIRECTION_CODES = { next: 0, nextunique: 1, prev: 2, prevunique: 3 };
    function openCursor(source, query, direction, keyOnly) {
      const sr = I.get(source);
      if (!sr || (sr.kind !== 'store' && sr.kind !== 'index')) throw new TypeError('Illegal invocation');
      const isIndex = sr.kind === 'index';
      if (isIndex) liveIndex(sr); else liveStore(sr);
      txActive(sr.tx);
      const range = toRange(query, false);
      direction = directionArg(direction);
      const c = { kind: 'cursor', source, tx: sr.tx, store: isIndex ? sr.meta.store : sr.meta, index: isIndex ? sr.meta : null, direction, range,
        keyOnly, position: null, osp: null, key: null, primaryKey: null, value: undefined, gotValue: false, request: null,
        keyCache: undefined, primaryKeyCache: undefined };
      const cursor = make(keyOnly ? IDBCursor : IDBCursorWithValue, c);
      const request = placeRequest(sr.tx, source, () => iterate(c, cursor, null, null, 1));
      c.request = request;
      return request;
    }
    // "iterate a cursor": the cursor, or null past the end.
    function iterate(c, cursor, key, primaryKey, count) {
      const w = new IdbWriter().f64(c.tx.id).u32(c.store.id).u32(c.index ? c.index.id : NO_INDEX).u8(DIRECTION_CODES[c.direction]);
      writeRange(w, c.range);
      w.bytes(c.position || EMPTY_BYTES).bytes(c.osp || EMPTY_BYTES).bytes(key || EMPTY_BYTES).bytes(primaryKey || EMPTY_BYTES).u32(count).u8(c.keyOnly ? 0 : 1);
      const r = idbCall(IDB.CURSOR, w);
      c.keyCache = c.primaryKeyCache = undefined;
      if (!r.u8()) {
        c.key = null;
        if (c.index) c.osp = null;
        if (!c.keyOnly) c.value = undefined;
        return null;
      }
      const k = r.bytes().slice(), pk = r.bytes().slice();
      c.position = k;
      c.key = k;
      c.primaryKey = pk;
      if (c.index) c.osp = pk;
      if (!c.keyOnly) c.value = readValue(r.bytes());
      c.gotValue = true;
      return cursor;
    }
    function cursorChecks(c) {
      txActive(c.tx);
      if (c.store.deleted || (c.index && c.index.deleted)) throw fail('InvalidStateError', 'The cursor\'s source has been deleted.');
    }
    function again(cursor, c, key, primaryKey, count) {
      c.gotValue = false;
      placeRequest(c.tx, cursor, () => iterate(c, cursor, key, primaryKey, count), c.request);
      I.get(c.request).source = c.source;
    }
    class IDBCursor {
      constructor() { if (!idbConstructing) throw illegal(); }
      get source() { return rec(this, 'cursor').source; }
      get direction() { return rec(this, 'cursor').direction; }
      get key() {
        const c = rec(this, 'cursor');
        if (c.key === null) return undefined;
        if (c.keyCache === undefined) c.keyCache = keyValue(c.key);
        return c.keyCache;
      }
      get primaryKey() {
        const c = rec(this, 'cursor');
        if (c.key === null) return undefined;
        if (c.primaryKeyCache === undefined) c.primaryKeyCache = keyValue(c.primaryKey);
        return c.primaryKeyCache;
      }
      get request() { return rec(this, 'cursor').request; }
      advance(count) {
        const c = rec(this, 'cursor');
        count = enforceRange(count, 'count');
        if (count === 0) throw new TypeError("Failed to execute 'advance' on 'IDBCursor': A count argument with value 0 (zero) was supplied, must be greater than 0.");
        cursorChecks(c);
        if (!c.gotValue) throw fail('InvalidStateError', 'The cursor is being iterated or has iterated past its end.');
        again(this, c, null, null, count);
      }
      continue(key) {
        const c = rec(this, 'cursor');
        cursorChecks(c);
        if (!c.gotValue) throw fail('InvalidStateError', 'The cursor is being iterated or has iterated past its end.');
        let k = null;
        if (key !== undefined) {
          k = toKeyOrThrow(key);
          const cmp = compareBytes(k, c.position);
          if ((c.direction === 'next' || c.direction === 'nextunique') && cmp <= 0) throw fail('DataError', 'The parameter is less than or equal to this cursor\'s position.');
          if ((c.direction === 'prev' || c.direction === 'prevunique') && cmp >= 0) throw fail('DataError', 'The parameter is greater than or equal to this cursor\'s position.');
        }
        again(this, c, k, null, 1);
      }
      continuePrimaryKey(key, primaryKey) {
        const c = rec(this, 'cursor');
        if (arguments.length < 2) throw new TypeError("Failed to execute 'continuePrimaryKey' on 'IDBCursor': 2 arguments required.");
        cursorChecks(c);
        if (!c.index) throw fail('InvalidAccessError', 'The cursor\'s source is not an index.');
        if (c.direction !== 'next' && c.direction !== 'prev') throw fail('InvalidAccessError', 'The cursor\'s direction is not next or prev.');
        if (!c.gotValue) throw fail('InvalidStateError', 'The cursor is being iterated or has iterated past its end.');
        const k = toKeyOrThrow(key), pk = toKeyOrThrow(primaryKey);
        const cmp = compareBytes(k, c.position), pcmp = compareBytes(pk, c.osp);
        if (c.direction === 'next' && (cmp < 0 || (cmp === 0 && pcmp <= 0))) throw fail('DataError', 'The key is before this cursor\'s position.');
        if (c.direction === 'prev' && (cmp > 0 || (cmp === 0 && pcmp >= 0))) throw fail('DataError', 'The key is after this cursor\'s position.');
        again(this, c, k, pk, 1);
      }
      update(value) {
        const c = rec(this, 'cursor');
        if (arguments.length < 1) throw new TypeError("Failed to execute 'update' on 'IDBCursor': 1 argument required.");
        txActive(c.tx);
        writableTx(c.tx);
        if (c.store.deleted || (c.index && c.index.deleted)) throw fail('InvalidStateError', 'The cursor\'s source has been deleted.');
        if (!c.gotValue) throw fail('InvalidStateError', 'The cursor is being iterated or has iterated past its end.');
        if (c.keyOnly) throw fail('InvalidStateError', 'The cursor is a key cursor.');
        const clone = cloneDuring(c.tx, value);
        const effective = c.index ? c.primaryKey : c.key;
        if (c.store.keyPath !== null) {
          const kpk = extractKey(clone, c.store.keyPath);
          if (kpk === FAILURE || kpk === null || compareBytes(kpk, effective) !== 0) throw fail('DataError', 'The effective object store uses in-line keys and the key would change.');
        }
        return placeRequest(c.tx, this, storeRecordOp(c.tx, c.store, clone, effective, false));
      }
      delete() {
        const c = rec(this, 'cursor');
        txActive(c.tx);
        writableTx(c.tx);
        if (c.store.deleted || (c.index && c.index.deleted)) throw fail('InvalidStateError', 'The cursor\'s source has been deleted.');
        if (!c.gotValue) throw fail('InvalidStateError', 'The cursor is being iterated or has iterated past its end.');
        if (c.keyOnly) throw fail('InvalidStateError', 'The cursor is a key cursor.');
        const effective = c.index ? c.primaryKey : c.key;
        return placeRequest(c.tx, this, deleteOp(c.tx, c.store, { lower: effective, upper: effective, lowerOpen: false, upperOpen: false }));
      }
    }
    class IDBCursorWithValue extends IDBCursor {
      get value() { return rec(this, 'cursor').value; }
    }

    const indexedDBObject = make(IDBFactory, { kind: 'factory' });
    const globals = { indexedDB: indexedDBObject, IDBFactory, IDBDatabase, IDBTransaction, IDBRequest, IDBOpenDBRequest, IDBObjectStore,
      IDBIndex, IDBCursor, IDBCursorWithValue, IDBKeyRange, IDBVersionChangeEvent, DOMStringList };
    // (made after 09-host tagged the other interfaces: these say their names themselves)
    for (const [name, C] of Object.entries(globals)) {
      if (typeof C === 'function' && !Object.prototype.hasOwnProperty.call(C.prototype, Symbol.toStringTag))
        Object.defineProperty(C.prototype, Symbol.toStringTag, { value: name, configurable: true });
    }
    return { globals, cleanup: cleanupNow, parent: parentOf, estimate: estimateNow };
  }
