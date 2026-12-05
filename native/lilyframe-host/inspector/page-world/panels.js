// The inspector's helpers in the inspected page's world (docs/inspector.md, "Network" and "Application"). The host
// installs them when the inspector opens, or before the page's scripts when the inspector opens with the page
// (FrogLight's --inspect), so that the page's first requests are seen too (inspect_panels.rs).
//
// `__lilyInspectNet` records what the page asks of the network: fetch, XMLHttpRequest and WebSocket, with their
// headers, their timings and the start of their bodies. `__lilyInspectApp` reads and changes the page's storage: local
// and session storage, cookies, IndexedDB. Each takes a JSON text and answers one: `{ok: true, …}` or
// `{ok: false, error}`. Every function of ours is named `lilyInspect…`, so that a request's initiator (the first frame
// of its stack that is not ours) skips them.
(() => {
  'use strict';
  const G = globalThis;
  if (G.__lilyInspectNet) return;
  const define = (o, name, value) => Object.defineProperty(o, name, { value, writable: true, configurable: true, enumerable: false });
  const clock = () => (G.performance && typeof G.performance.now === 'function' ? G.performance.now() : Date.now());
  const message = (e) => String((e && e.message) || e);

  // ---- Network.

  const MAX_RECORDS = 1000;
  const MAX_BODY = 1 << 20;
  const MAX_REQUEST = 64 * 1024;
  const MAX_FRAMES = 200;
  const FRAME_TEXT = 2048;
  const records = new Map();
  const bodies = new Map();
  const frames = new Map();
  const dirty = new Set();
  const sockets = new WeakMap();
  let next = 1;
  let recording = true;

  const TEXT_TYPE = /^(text\/|application\/(json|javascript|ecmascript|xml|x-www-form-urlencoded)|image\/svg\+xml)|[+/](json|xml)$/i;

  const absolute = (u) => {
    try { return new URL(String(u), G.document ? G.document.baseURI : undefined).href; } catch (e) { return String(u); }
  };
  const mimeOf = (type) => String(type || '').split(';')[0].trim().toLowerCase();

  function lilyInspectInitiator() {
    let stack = '';
    try { stack = String(new Error().stack || ''); } catch (e) { return ''; }
    const lines = stack.split('\n').map((l) => l.trim()).filter((l) => l && !/^Error\b/.test(l));
    // Our frames, then the wrapper the page called (fetch, send, WebSocket), then the page's.
    let i = 0;
    while (i < lines.length && /lilyInspect/.test(lines[i])) i++;
    const line = lines[i + 1] || '';
    return line.replace(/^at\s+/, '').slice(0, 200);
  }

  function lilyInspectPairs(h) {
    const out = [];
    if (!h) return out;
    try {
      if (Array.isArray(h)) for (const [k, v] of h) out.push([String(k), String(v)]);
      else if (typeof h.forEach === 'function') h.forEach((v, k) => out.push([String(k), String(v)]));
      else for (const k of Object.keys(h)) out.push([k, String(h[k])]);
    } catch (e) {}
    return out;
  }

  function lilyInspectHeaderText(text) {
    const out = [];
    for (const line of String(text || '').split(/\r?\n/)) {
      const at = line.indexOf(':');
      if (at > 0) out.push([line.slice(0, at).trim(), line.slice(at + 1).trim()]);
    }
    return out;
  }

  function lilyInspectRequestBody(b) {
    if (b === undefined || b === null) return '';
    try {
      if (typeof b === 'string') return b.length > MAX_REQUEST ? b.slice(0, MAX_REQUEST) + '…' : b;
      if (G.URLSearchParams && b instanceof G.URLSearchParams) return String(b);
      if (G.FormData && b instanceof G.FormData) {
        const parts = [];
        b.forEach((v, k) => parts.push(k + '=' + (typeof v === 'string' ? v : '[file ' + (v.name || '') + ']')));
        return parts.join('&');
      }
      if (b instanceof ArrayBuffer || ArrayBuffer.isView(b)) return '[' + b.byteLength + ' bytes]';
      if (G.Blob && b instanceof G.Blob) return '[blob, ' + b.size + ' bytes]';
      if (G.ReadableStream && b instanceof G.ReadableStream) return '[stream]';
    } catch (e) {}
    return String(b).slice(0, 200);
  }

  function lilyInspectBegin(kind, method, url, headers, body) {
    if (!recording) return null;
    const r = {
      id: 'r' + next++, kind, method, url: String(url), start: clock(), end: 0, wall: Date.now(), state: 'pending',
      status: 0, statusText: '', mime: '', size: 0, requestHeaders: headers || [], responseHeaders: [],
      requestBody: lilyInspectRequestBody(body), initiator: lilyInspectInitiator(), error: '',
    };
    records.set(r.id, r);
    while (records.size > MAX_RECORDS) {
      const old = records.keys().next().value;
      records.delete(old);
      bodies.delete(old);
      frames.delete(old);
      dirty.delete(old);
    }
    dirty.add(r.id);
    return r;
  }

  const changed = (r) => { if (records.has(r.id)) dirty.add(r.id); };
  function lilyInspectFinish(r, state) {
    r.state = state;
    r.end = clock();
    changed(r);
  }
  function lilyInspectFail(r, e) {
    r.error = message(e) || 'net::ERR_FAILED';
    lilyInspectFinish(r, 'failed');
  }

  const encoder = G.TextEncoder ? new G.TextEncoder() : null;
  const encode = (text) => (encoder ? encoder.encode(String(text)) : new Uint8Array(0));
  function lilyInspectDecode(bytes) {
    try { return new G.TextDecoder().decode(bytes); } catch (e) { return String.fromCharCode.apply(null, Array.from(bytes.subarray(0, 65536))); }
  }
  function lilyInspectBase64(bytes) {
    let s = '';
    for (let i = 0; i < bytes.length; i += 0x8000) s += String.fromCharCode.apply(null, Array.from(bytes.subarray(i, i + 0x8000)));
    return G.btoa(s);
  }
  const looksText = (bytes) => { for (let i = 0; i < Math.min(bytes.length, 1024); i++) if (bytes[i] === 0) return false; return true; };

  function lilyInspectKeep(r, bytes, total) {
    r.size = total;
    const kept = { size: total, truncated: bytes.length < total };
    if (TEXT_TYPE.test(r.mime) || (!r.mime.startsWith('image/') && looksText(bytes))) kept.text = lilyInspectDecode(bytes);
    else kept.base64 = lilyInspectBase64(bytes);
    bodies.set(r.id, kept);
  }

  // A response's body, read from its copy: at most MAX_BODY of it kept, all of it counted.
  function lilyInspectRead(copy) {
    const join = (chunks, length) => {
      const out = new Uint8Array(length);
      let at = 0;
      for (const c of chunks) { out.set(c, at); at += c.length; }
      return out;
    };
    const body = copy.body;
    if (!body || typeof body.getReader !== 'function') {
      return copy.arrayBuffer().then((b) => { const u = new Uint8Array(b); return [u.subarray(0, MAX_BODY), u.length]; });
    }
    const reader = body.getReader();
    const chunks = [];
    let kept = 0;
    let total = 0;
    const pump = () => reader.read().then(({ done, value }) => {
      if (done) return [join(chunks, kept), total];
      const v = value instanceof Uint8Array ? value : new Uint8Array(value);
      total += v.length;
      if (kept < MAX_BODY) {
        const part = v.subarray(0, MAX_BODY - kept);
        chunks.push(part);
        kept += part.length;
      }
      return pump();
    });
    return pump();
  }

  function lilyInspectResponse(r, res) {
    try {
      r.status = res.status;
      r.statusText = res.statusText || '';
      r.responseHeaders = lilyInspectPairs(res.headers);
      r.mime = mimeOf(res.headers && res.headers.get ? res.headers.get('content-type') : '');
      if (res.url) r.url = res.url;
      r.redirected = !!res.redirected;
      r.state = 'loading';
      changed(r);
      let copy = null;
      try { copy = res.clone(); } catch (e) {}
      if (!copy) { lilyInspectFinish(r, 'done'); return; }
      lilyInspectRead(copy).then(([bytes, total]) => { lilyInspectKeep(r, bytes, total); lilyInspectFinish(r, 'done'); }, () => lilyInspectFinish(r, 'done'));
    } catch (e) {
      lilyInspectFinish(r, 'done');
    }
  }

  const nativeFetch = G.fetch;
  if (typeof nativeFetch === 'function') {
    define(G, 'fetch', function fetch(input, init) {
      let r = null;
      try {
        const req = G.Request && input instanceof G.Request ? input : null;
        const url = req ? req.url : absolute(input && typeof input === 'object' && 'href' in input ? input.href : input);
        const method = String((init && init.method) || (req && req.method) || 'GET').toUpperCase();
        r = lilyInspectBegin('fetch', method, url, lilyInspectPairs((init && init.headers) || (req && req.headers)), init && init.body);
      } catch (e) {}
      let p;
      try { p = Reflect.apply(nativeFetch, this, arguments); } catch (e) { if (r) lilyInspectFail(r, e); throw e; }
      if (!r || !p || typeof p.then !== 'function') return p;
      return p.then((res) => { lilyInspectResponse(r, res); return res; }, (e) => { lilyInspectFail(r, e); throw e; });
    });
  }

  function lilyInspectXhrDone(r, xhr, failure) {
    try {
      r.status = xhr.status;
      r.statusText = xhr.statusText || '';
      r.responseHeaders = lilyInspectHeaderText(xhr.getAllResponseHeaders());
      r.mime = mimeOf(xhr.getResponseHeader('content-type'));
      if (xhr.responseURL) r.url = xhr.responseURL;
      if (failure || !xhr.status) {
        r.error = failure || 'net::ERR_FAILED';
        lilyInspectFinish(r, 'failed');
        return;
      }
      let bytes = null;
      const type = xhr.responseType;
      if (type === '' || type === 'text') bytes = encode(xhr.responseText);
      else if (type === 'json') bytes = encode(JSON.stringify(xhr.response));
      else if (type === 'arraybuffer' && xhr.response) bytes = new Uint8Array(xhr.response);
      else if (type === 'blob' && xhr.response) r.size = xhr.response.size;
      if (bytes) lilyInspectKeep(r, bytes.subarray(0, MAX_BODY), bytes.length);
      lilyInspectFinish(r, 'done');
    } catch (e) {
      lilyInspectFinish(r, 'done');
    }
  }

  const XHR = G.XMLHttpRequest;
  if (typeof XHR === 'function' && XHR.prototype) {
    const P = XHR.prototype;
    const xhrOpen = P.open;
    const xhrSend = P.send;
    const xhrHeader = P.setRequestHeader;
    const asked = new WeakMap();
    define(P, 'open', function open(method, url) {
      asked.set(this, { method: String(method || 'GET').toUpperCase(), url: absolute(url), headers: [] });
      return Reflect.apply(xhrOpen, this, arguments);
    });
    define(P, 'setRequestHeader', function setRequestHeader(name, value) {
      const out = Reflect.apply(xhrHeader, this, arguments);
      const a = asked.get(this);
      if (a) a.headers.push([String(name), String(value)]);
      return out;
    });
    define(P, 'send', function send(body) {
      const a = asked.get(this) || { method: 'GET', url: '', headers: [] };
      const r = lilyInspectBegin('xhr', a.method, a.url, a.headers.slice(), body);
      if (r) {
        const xhr = this;
        let failure = '';
        for (const type of ['error', 'abort', 'timeout']) xhr.addEventListener(type, () => { failure = type === 'error' ? 'net::ERR_FAILED' : type; });
        xhr.addEventListener('loadend', () => lilyInspectXhrDone(r, xhr, failure));
      }
      try { return Reflect.apply(xhrSend, this, arguments); } catch (e) { if (r) lilyInspectFail(r, e); throw e; }
    });
  }

  function lilyInspectFrame(r, dir, data) {
    let size = 0;
    let text = '';
    let binary = false;
    if (typeof data === 'string') {
      size = encode(data).length;
      text = data.length > FRAME_TEXT ? data.slice(0, FRAME_TEXT) + '…' : data;
    } else if (data instanceof ArrayBuffer || ArrayBuffer.isView(data)) {
      size = data.byteLength;
      binary = true;
    } else if (G.Blob && data instanceof G.Blob) {
      size = data.size;
      binary = true;
    }
    const list = frames.get(r.id) || [];
    list.push({ dir, t: clock(), size, text, binary });
    if (list.length > MAX_FRAMES) list.shift();
    frames.set(r.id, list);
    r.frameCount = (r.frameCount || 0) + 1;
    r.size += size;
    changed(r);
  }

  function lilyInspectSocket(ws) {
    const r = lilyInspectBegin('websocket', 'GET', ws.url, [], null);
    if (!r) return;
    r.frameCount = 0;
    sockets.set(ws, r);
    ws.addEventListener('open', () => {
      r.status = 101;
      r.statusText = 'Switching Protocols';
      r.state = 'open';
      r.protocol = ws.protocol || '';
      changed(r);
    });
    ws.addEventListener('message', (e) => lilyInspectFrame(r, 'in', e.data));
    ws.addEventListener('error', () => { r.error = 'net::ERR_CONNECTION_FAILED'; changed(r); });
    ws.addEventListener('close', (e) => {
      r.closeCode = e.code;
      r.closeReason = e.reason || '';
      lilyInspectFinish(r, r.status ? 'closed' : 'failed');
    });
  }

  const WS = G.WebSocket;
  if (typeof WS === 'function' && WS.prototype) {
    const wsSend = WS.prototype.send;
    const Socket = function WebSocket() {
      if (!new.target) throw new TypeError("Failed to construct 'WebSocket': Please use the 'new' operator.");
      const ws = Reflect.construct(WS, arguments, new.target === Socket ? WS : new.target);
      try { lilyInspectSocket(ws); } catch (e) {}
      return ws;
    };
    Socket.prototype = WS.prototype;
    Object.setPrototypeOf(Socket, WS);
    define(G, 'WebSocket', Socket);
    if (typeof wsSend === 'function') {
      define(WS.prototype, 'send', function send(data) {
        const r = sockets.get(this);
        if (r) lilyInspectFrame(r, 'out', data);
        return Reflect.apply(wsSend, this, arguments);
      });
    }
  }

  define(G, '__lilyInspectNet', function lilyInspectNet(arg) {
    try {
      const m = JSON.parse(arg || '{}');
      switch (m.op) {
        case 'drain': {
          const out = [];
          for (const id of dirty) {
            const r = records.get(id);
            if (r) out.push(r);
          }
          dirty.clear();
          return JSON.stringify({ ok: true, records: out, recording });
        }
        case 'body': {
          const r = records.get(m.id);
          if (!r) throw new Error('the page no longer keeps this request (it keeps its last ' + MAX_RECORDS + ')');
          if (r.kind === 'websocket') return JSON.stringify({ ok: true, frames: frames.get(r.id) || [] });
          const b = bodies.get(r.id);
          return JSON.stringify(Object.assign({ ok: true, mime: r.mime }, b || { size: r.size, none: true }));
        }
        case 'clear':
          records.clear();
          bodies.clear();
          frames.clear();
          dirty.clear();
          return JSON.stringify({ ok: true });
        case 'record':
          recording = m.on !== false;
          return JSON.stringify({ ok: true, recording });
      }
      throw new Error('unknown operation ' + m.op);
    } catch (e) {
      return JSON.stringify({ ok: false, error: message(e) });
    }
  });

  // ---- Application: the page's storage.

  const MAX_VALUE = 64 * 1024;

  function lilyInspectArea(kind) {
    let s = null;
    try { s = kind === 'local' ? G.localStorage : kind === 'session' ? G.sessionStorage : null; } catch (e) { throw new Error('the page may not use its ' + kind + ' storage: ' + message(e)); }
    if (!s) throw new Error('the page has no ' + kind + ' storage');
    return s;
  }

  function lilyInspectItems(s) {
    const items = [];
    let bytes = 0;
    for (let i = 0; i < s.length; i++) {
      const key = s.key(i);
      if (key === null) continue;
      const value = String(s.getItem(key) ?? '');
      bytes += (key.length + value.length) * 2;
      items.push(value.length > MAX_VALUE ? { key, value: value.slice(0, MAX_VALUE), size: value.length, truncated: true } : { key, value, size: value.length });
    }
    return { items, bytes };
  }

  function lilyInspectCookies() {
    const text = G.document ? String(G.document.cookie || '') : '';
    const items = [];
    for (const part of text.split(';')) {
      const p = part.trim();
      if (!p) continue;
      const eq = p.indexOf('=');
      const key = eq < 0 ? '' : p.slice(0, eq);
      const value = eq < 0 ? p : p.slice(eq + 1);
      items.push({ key, value, size: key.length + value.length });
    }
    return { items, bytes: text.length };
  }

  const setCookie = (key, value) => { G.document.cookie = (key ? key + '=' : '') + value + '; path=/'; };
  const removeCookie = (key) => { G.document.cookie = (key ? key + '=' : '') + '; max-age=0; path=/'; };

  function lilyInspectList(kind) {
    return kind === 'cookies' ? lilyInspectCookies() : lilyInspectItems(lilyInspectArea(kind));
  }

  // A value as a short text, as DevTools previews objects (a key, a record of IndexedDB).
  function lilyInspectPreview(v, depth = 0) {
    if (v === undefined) return 'undefined';
    if (v === null) return 'null';
    const t = typeof v;
    if (t === 'string') return JSON.stringify(v.length > 400 ? v.slice(0, 400) + '…' : v);
    if (t === 'number' || t === 'boolean' || t === 'bigint') return String(v);
    if (v instanceof Date) return Number.isNaN(v.getTime()) ? 'Invalid Date' : v.toISOString();
    if (v instanceof ArrayBuffer) return 'ArrayBuffer(' + v.byteLength + ')';
    if (ArrayBuffer.isView(v)) return (v.constructor && v.constructor.name || 'View') + '(' + (v.length ?? v.byteLength) + ')';
    if (G.Blob && v instanceof G.Blob) return (G.File && v instanceof G.File ? 'File ' + JSON.stringify(v.name) + ' ' : 'Blob ') + v.size + ' bytes';
    if (depth > 2) return Array.isArray(v) ? '[…]' : '{…}';
    try {
      if (Array.isArray(v)) return '[' + v.slice(0, 30).map((x) => lilyInspectPreview(x, depth + 1)).join(', ') + (v.length > 30 ? ', …' : '') + ']';
      if (v instanceof Map) return 'Map(' + v.size + ') {' + [...v].slice(0, 20).map(([k, x]) => lilyInspectPreview(k, depth + 1) + ' => ' + lilyInspectPreview(x, depth + 1)).join(', ') + '}';
      if (v instanceof Set) return 'Set(' + v.size + ') {' + [...v].slice(0, 20).map((x) => lilyInspectPreview(x, depth + 1)).join(', ') + '}';
      const keys = Object.keys(v);
      return '{' + keys.slice(0, 30).map((k) => k + ': ' + lilyInspectPreview(v[k], depth + 1)).join(', ') + (keys.length > 30 ? ', …' : '') + '}';
    } catch (e) {
      return String(v);
    }
  }
  const short = (text) => (text.length > 2000 ? text.slice(0, 2000) + '…' : text);

  // A record's value as JSON can carry it, for the panel's tree: what JSON has no word for becomes its preview's text.
  // Bounded (six levels, a hundred keys or items each); none when it would still be too long to send.
  function lilyInspectPlain(v, depth = 0) {
    if (v === null || typeof v === 'number' || typeof v === 'boolean' || typeof v === 'string') return v;
    if (typeof v !== 'object' || v instanceof Date || v instanceof ArrayBuffer || ArrayBuffer.isView(v) || (G.Blob && v instanceof G.Blob)) return lilyInspectPreview(v);
    if (depth > 5) return Array.isArray(v) ? '[…]' : '{…}';
    if (Array.isArray(v)) return v.slice(0, 100).map((x) => lilyInspectPlain(x, depth + 1));
    if (v instanceof Map) return Object.fromEntries([...v].slice(0, 100).map(([k, x]) => [lilyInspectPreview(k), lilyInspectPlain(x, depth + 1)]));
    if (v instanceof Set) return [...v].slice(0, 100).map((x) => lilyInspectPlain(x, depth + 1));
    const out = {};
    for (const k of Object.keys(v).slice(0, 100)) out[k] = lilyInspectPlain(v[k], depth + 1);
    return out;
  }
  function lilyInspectTree(v) {
    if (v === null || typeof v !== 'object') return undefined;
    try {
      const plain = lilyInspectPlain(v);
      return JSON.stringify(plain).length <= 20000 ? plain : undefined;
    } catch (e) {
      return undefined;
    }
  }

  // A key of IndexedDB as JSON and back, to delete the record it names.
  function lilyInspectEncodeKey(k) {
    if (typeof k === 'number') return { n: k };
    if (typeof k === 'string') return { s: k };
    if (k instanceof Date) return { d: k.getTime() };
    if (Array.isArray(k)) return { a: k.map(lilyInspectEncodeKey) };
    if (k instanceof ArrayBuffer) return { b: Array.from(new Uint8Array(k)) };
    if (ArrayBuffer.isView(k)) return { b: Array.from(new Uint8Array(k.buffer, k.byteOffset, k.byteLength)) };
    return { s: String(k) };
  }
  function lilyInspectDecodeKey(e) {
    if (!e || typeof e !== 'object') throw new Error('no key');
    if ('n' in e) return e.n;
    if ('s' in e) return e.s;
    if ('d' in e) return new Date(e.d);
    if ('a' in e) return e.a.map(lilyInspectDecodeKey);
    if ('b' in e) return new Uint8Array(e.b).buffer;
    throw new Error('no key');
  }

  const settle = (request) => new Promise((resolve, reject) => {
    request.onsuccess = () => resolve(request.result);
    request.onerror = () => reject(request.error || new Error('the request failed'));
  });

  // A database opened as it is: one that does not exist is not made (its upgrade is called off).
  function lilyInspectOpen(name) {
    return new Promise((resolve, reject) => {
      const request = G.indexedDB.open(name);
      let missing = false;
      request.onupgradeneeded = () => { missing = true; try { request.transaction.abort(); } catch (e) {} };
      request.onsuccess = () => resolve(request.result);
      request.onerror = () => reject(missing ? new Error('there is no database ' + name) : request.error || new Error('cannot open ' + name));
      request.onblocked = () => reject(new Error(name + ' is held by another connection'));
    });
  }

  async function lilyInspectDatabases() {
    if (!G.indexedDB) return { databases: [], none: true };
    const list = await G.indexedDB.databases();
    const out = [];
    for (const d of list) {
      const entry = { name: d.name, version: d.version, stores: [] };
      try {
        const db = await lilyInspectOpen(d.name);
        try {
          const names = Array.from(db.objectStoreNames);
          if (names.length) {
            const tx = db.transaction(names, 'readonly');
            const counts = names.map((n) => settle(tx.objectStore(n).count()));
            for (const n of names) {
              const s = tx.objectStore(n);
              entry.stores.push({ name: n, keyPath: s.keyPath, autoIncrement: !!s.autoIncrement, indexes: Array.from(s.indexNames), count: 0 });
            }
            const values = await Promise.all(counts);
            values.forEach((c, i) => { entry.stores[i].count = c; });
          }
        } finally {
          db.close();
        }
      } catch (e) {
        entry.error = message(e);
      }
      out.push(entry);
    }
    return { databases: out };
  }

  async function lilyInspectEntries(m) {
    const db = await lilyInspectOpen(m.db);
    try {
      const store = db.transaction([m.store], 'readonly').objectStore(m.store);
      const total = settle(store.count());
      const offset = Math.max(0, m.offset | 0);
      const limit = Math.min(500, Math.max(1, (m.limit | 0) || 100));
      const rows = await new Promise((resolve, reject) => {
        const out = [];
        let skipped = offset === 0;
        const cursor = store.openCursor();
        cursor.onerror = () => reject(cursor.error);
        cursor.onsuccess = () => {
          const c = cursor.result;
          if (!c) { resolve(out); return; }
          if (!skipped) { skipped = true; c.advance(offset); return; }
          out.push({ key: short(lilyInspectPreview(c.key)), primaryKey: lilyInspectEncodeKey(c.primaryKey), value: short(lilyInspectPreview(c.value)), tree: lilyInspectTree(c.value) });
          if (out.length >= limit) resolve(out);
          else c.continue();
        };
      });
      return { rows, total: await total, offset, keyPath: store.keyPath };
    } finally {
      db.close();
    }
  }

  async function lilyInspectWrite(m, change) {
    const db = await lilyInspectOpen(m.db);
    try {
      const tx = db.transaction([m.store], 'readwrite');
      const done = new Promise((resolve, reject) => {
        tx.oncomplete = () => resolve();
        tx.onerror = () => reject(tx.error || new Error('the change failed'));
        tx.onabort = () => reject(tx.error || new Error('the change was called off'));
      });
      change(tx.objectStore(m.store));
      await done;
      return { done: true };
    } finally {
      db.close();
    }
  }

  function lilyInspectDrop(name) {
    return new Promise((resolve, reject) => {
      const request = G.indexedDB.deleteDatabase(name);
      request.onsuccess = () => resolve({ done: true });
      request.onerror = () => reject(request.error || new Error('cannot delete ' + name));
    });
  }

  function lilyInspectIdb(m) {
    if (!G.indexedDB) return Promise.reject(new Error('the page has no IndexedDB'));
    switch (m.action) {
      case 'list': return lilyInspectDatabases();
      case 'entries': return lilyInspectEntries(m);
      case 'deleteEntry': return lilyInspectWrite(m, (s) => s.delete(lilyInspectDecodeKey(m.key)));
      case 'clear': return lilyInspectWrite(m, (s) => s.clear());
      case 'delete': return lilyInspectDrop(m.db);
      case 'deleteAll': return G.indexedDB.databases().then((list) => Promise.all(list.map((d) => lilyInspectDrop(d.name)))).then((l) => ({ deleted: l.length }));
    }
    return Promise.reject(new Error('unknown action ' + m.action));
  }

  // IndexedDB answers later: its work is a ticket, asked again (`idbResult`) until it is done.
  const tickets = new Map();
  let nextTicket = 1;
  function lilyInspectTicket(promise) {
    const ticket = nextTicket++;
    tickets.set(ticket, { done: false });
    promise.then((value) => tickets.set(ticket, { done: true, value }), (e) => tickets.set(ticket, { done: true, error: message(e) }));
    return ticket;
  }

  define(G, '__lilyInspectApp', function lilyInspectApp(arg) {
    try {
      const m = JSON.parse(arg || '{}');
      const kind = m.kind;
      switch (m.op) {
        case 'list':
          return JSON.stringify(Object.assign({ ok: true, kind }, lilyInspectList(kind)));
        case 'usage': {
          const usage = {};
          for (const k of ['local', 'session', 'cookies']) {
            try { const l = lilyInspectList(k); usage[k] = { count: l.items.length, bytes: l.bytes }; } catch (e) { usage[k] = { count: 0, bytes: 0, error: message(e) }; }
          }
          return JSON.stringify({ ok: true, usage, indexedDB: !!G.indexedDB });
        }
        case 'set': {
          const key = String(m.key ?? '');
          const value = String(m.value ?? '');
          if (kind === 'cookies') {
            if (m.old !== undefined && m.old !== key) removeCookie(String(m.old));
            setCookie(key, value);
          } else {
            const s = lilyInspectArea(kind);
            if (m.old !== undefined && m.old !== key) s.removeItem(String(m.old));
            s.setItem(key, value);
          }
          return JSON.stringify({ ok: true });
        }
        case 'remove':
          if (kind === 'cookies') removeCookie(String(m.key ?? ''));
          else lilyInspectArea(kind).removeItem(String(m.key));
          return JSON.stringify({ ok: true });
        case 'clear':
          if (kind === 'cookies') for (const c of lilyInspectCookies().items) removeCookie(c.key);
          else lilyInspectArea(kind).clear();
          return JSON.stringify({ ok: true });
        case 'idb':
          return JSON.stringify({ ok: true, ticket: lilyInspectTicket(lilyInspectIdb(m)) });
        case 'idbResult': {
          const t = tickets.get(m.ticket);
          if (!t) throw new Error('no such ticket');
          if (t.done) tickets.delete(m.ticket);
          return JSON.stringify(Object.assign({ ok: true }, t));
        }
      }
      throw new Error('unknown operation ' + m.op);
    } catch (e) {
      return JSON.stringify({ ok: false, error: message(e) });
    }
  });
})();
