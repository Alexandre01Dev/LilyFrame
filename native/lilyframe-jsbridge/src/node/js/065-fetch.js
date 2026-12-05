
  // ---- fetch, Headers, Request, Response and FormData, as Node's (undici's): the Fetch Standard over this runtime's
  // http and https (042-http.js, 041-tls.js), bodies as the WHATWG streams of 075-streams.js. What it leaves out
  // (docs/node-isolate.md): compressed bodies (there is no zlib, so no accept-encoding is sent), HTTP/2, undici's own
  // options (a dispatcher), caches, and undici's 300-second headers and body timeouts. ----
  const fetchModule = (() => {
    const TOKEN = /^[!#$%&'*+\-.^_`|~0-9A-Za-z]+$/;
    const REASON_PHRASE = /^[\t\x20-\x7e\x80-\xff]*$/;
    const QUOTED_STRING = /^[\t\x20-\x7e\x80-\xff]*$/;
    const NULL_BODY_STATUS = new Set([101, 103, 204, 205, 304]);
    const REDIRECT_STATUS = new Set([301, 302, 303, 307, 308]);
    // undici's: these methods upper-cased in either case, and patch kept as it is (a warning says why).
    const METHODS_BASE = Object.assign(Object.create(null), {
      delete: 'DELETE', DELETE: 'DELETE', get: 'GET', GET: 'GET', head: 'HEAD', HEAD: 'HEAD', options: 'OPTIONS', OPTIONS: 'OPTIONS',
      post: 'POST', POST: 'POST', put: 'PUT', PUT: 'PUT', query: 'QUERY', QUERY: 'QUERY',
    });
    const METHODS = Object.assign(Object.create(null), METHODS_BASE, { patch: 'patch', PATCH: 'PATCH' });
    const FORBIDDEN_METHODS = new Set(['CONNECT', 'TRACE', 'TRACK']);
    const SAFELISTED_METHODS = new Set(['GET', 'HEAD', 'POST']);
    const REQUEST_BODY_HEADERS = ['content-encoding', 'content-language', 'content-location', 'content-type', 'content-length'];
    const kState = Symbol('state');
    const encoder = new TextEncoder();
    const utf8 = new TextDecoder();
    const utf8KeepBOM = new TextDecoder('utf-8', { ignoreBOM: true });
    const CRLF = new Uint8Array([13, 10]);
    const abortError = () => new DOMException('The operation was aborted.', 'AbortError');
    const isObject = (v) => v !== null && (typeof v === 'object' || typeof v === 'function');

    function byteString(v) {
      const s = String(v);
      for (let i = 0; i < s.length; i++) {
        const c = s.charCodeAt(i);
        if (c > 255) throw new TypeError(`Cannot convert argument to a ByteString because the character at index ${i} has a value of ${c} which is greater than 255.`);
      }
      return s;
    }
    const unsignedShort = (v) => {
      const n = Math.trunc(Number(v));
      return Number.isFinite(n) ? ((n % 65536) + 65536) % 65536 : 0;
    };

    // ---- MIME types (the MIME Sniffing Standard's parser and serializer) ----

    function parseMime(input) {
      const s = String(input).replace(/^[\t\n\f\r ]+|[\t\n\f\r ]+$/g, '');
      const slash = s.indexOf('/');
      if (slash < 0) return null;
      const type = s.slice(0, slash);
      if (!TOKEN.test(type)) return null;
      let pos = slash + 1;
      let semi = s.indexOf(';', pos);
      if (semi < 0) semi = s.length;
      const subtype = s.slice(pos, semi).replace(/[\t\n\r ]+$/, '');
      if (!TOKEN.test(subtype)) return null;
      const params = new Map();
      pos = semi;
      while (pos < s.length) {
        pos++;
        while (pos < s.length && '\t\n\r '.includes(s[pos])) pos++;
        let end = pos;
        while (end < s.length && s[end] !== ';' && s[end] !== '=') end++;
        const name = s.slice(pos, end).toLowerCase();
        pos = end;
        if (pos < s.length) {
          if (s[pos] === ';') continue;
          pos++;
        }
        if (pos >= s.length) break;
        let value = '';
        if (s[pos] === '"') {
          pos++;
          for (;;) {
            while (pos < s.length && s[pos] !== '"' && s[pos] !== '\\') value += s[pos++];
            if (pos >= s.length) break;
            const q = s[pos++];
            if (q === '\\') {
              if (pos >= s.length) { value += '\\'; break; }
              value += s[pos++];
            } else break;
          }
          while (pos < s.length && s[pos] !== ';') pos++;
        } else {
          let stop = s.indexOf(';', pos);
          if (stop < 0) stop = s.length;
          value = s.slice(pos, stop).replace(/[\t\n\r ]+$/, '');
          pos = stop;
          if (value === '') continue;
        }
        if (name !== '' && TOKEN.test(name) && QUOTED_STRING.test(value) && !params.has(name)) params.set(name, value);
      }
      return { type: type.toLowerCase(), subtype: subtype.toLowerCase(), params, get essence() { return `${this.type}/${this.subtype}`; } };
    }
    function serializeMime(m) {
      let out = m.essence;
      for (const [name, value] of m.params) out += `;${name}=${TOKEN.test(value) ? value : `"${value.replace(/(["\\])/g, '\\$1')}"`}`;
      return out;
    }
    // The body's MIME type, from its content-type header(s) (the Fetch Standard's "extract a MIME type").
    function headersMime(headers) {
      const raw = headers === null ? null : headersGet(headers, 'content-type');
      if (raw === null) return null;
      let mime = null;
      let essence = null;
      let charset = null;
      for (const value of splitHeaderValue(raw)) {
        const m = parseMime(value);
        if (m === null || m.essence === '*/*') continue;
        mime = m;
        if (m.essence !== essence) {
          charset = m.params.has('charset') ? m.params.get('charset') : null;
          essence = m.essence;
        } else if (!m.params.has('charset') && charset !== null) m.params.set('charset', charset);
      }
      return mime;
    }
    // A header's value split at commas outside of quotes ("getting, decoding, and splitting").
    function splitHeaderValue(value) {
      const values = [];
      let current = '';
      let pos = 0;
      while (pos < value.length) {
        while (pos < value.length && value[pos] !== '"' && value[pos] !== ',') current += value[pos++];
        if (pos < value.length) {
          if (value[pos] === '"') {
            const start = pos++;
            for (;;) {
              while (pos < value.length && value[pos] !== '"' && value[pos] !== '\\') pos++;
              if (pos >= value.length) break;
              if (value[pos++] === '\\') { if (pos >= value.length) break; pos++; } else break;
            }
            current += value.slice(start, pos);
            if (pos < value.length) continue;
          } else {
            pos++;
          }
        }
        values.push(current.replace(/^[\t ]+|[\t ]+$/g, ''));
        current = '';
      }
      return values;
    }

    // ---- Headers ----

    // Each Headers' list: lower-cased name -> { name (as first given), value }, and its set-cookie values apart.
    const listOf = (h) => {
      const st = isObject(h) ? h[kState] : undefined;
      if (!st || st.kind !== 'Headers') throw new TypeError('Illegal invocation');
      return st;
    };
    const headerNameError = (prefix, name) => new TypeError(`${prefix}: "${name}" is an invalid header name.`);
    const normalizeHeaderValue = (v) => v.replace(/^[\t\n\r ]+|[\t\n\r ]+$/g, '');
    const validHeaderValue = (v) => !/[\0\r\n]/.test(v);
    function listAppend(st, name, value) {
      const lower = name.toLowerCase();
      const old = st.map.get(lower);
      if (old) old.value = `${old.value}${lower === 'cookie' ? '; ' : ', '}${value}`;
      else st.map.set(lower, { name, value });
      if (lower === 'set-cookie') st.cookies.push(value);
      st.sorted = null;
    }
    function listSet(st, name, value) {
      const lower = name.toLowerCase();
      st.map.set(lower, { name, value });
      if (lower === 'set-cookie') st.cookies = [value];
      st.sorted = null;
    }
    function listDelete(st, lower) {
      if (!st.map.delete(lower)) return;
      if (lower === 'set-cookie') st.cookies = [];
      st.sorted = null;
    }
    function headersGet(h, lower) {
      const e = h[kState].map.get(lower);
      return e === undefined ? null : e.value;
    }
    function sortedEntries(st) {
      if (st.sorted) return st.sorted;
      const out = [];
      for (const name of [...st.map.keys()].sort((a, b) => (a < b ? -1 : a > b ? 1 : 0))) {
        if (name === 'set-cookie') for (const c of st.cookies) out.push([name, c]);
        else out.push([name, st.map.get(name).value]);
      }
      return (st.sorted = out);
    }
    function appendHeader(h, name, value) {
      const st = listOf(h);
      name = byteString(name);
      value = normalizeHeaderValue(byteString(value));
      if (!TOKEN.test(name)) throw headerNameError('Headers.append', name);
      if (!validHeaderValue(value)) throw new TypeError(`Headers.append: "${value}" is an invalid header value.`);
      if (st.guard === 'immutable') throw new TypeError('immutable');
      listAppend(st, name, value);
    }
    function fillHeaders(h, object) {
      if (!isObject(object)) throw new TypeError('Headers constructor: Argument 1 could not be converted to one of: sequence<sequence<ByteString>>, record<ByteString, ByteString>.');
      if (typeof object[Symbol.iterator] === 'function') {
        for (const pair of object) {
          if (!isObject(pair) || typeof pair[Symbol.iterator] !== 'function') throw new TypeError('Headers constructor: Argument 1 could not be converted to one of: sequence<sequence<ByteString>>, record<ByteString, ByteString>.');
          const p = [...pair];
          if (p.length !== 2) throw new TypeError(`Headers constructor: expected name/value pair to be length 2, found ${p.length}.`);
          appendHeader(h, p[0], p[1]);
        }
        return;
      }
      for (const key of Reflect.ownKeys(object)) {
        if (typeof key === 'symbol') continue;
        const d = Reflect.getOwnPropertyDescriptor(object, key);
        if (d && d.enumerable) appendHeader(h, key, object[key]);
      }
    }
    function newHeaders(guard, init) {
      const h = Object.create(Headers.prototype);
      h[kState] = { kind: 'Headers', map: new Map(), cookies: [], sorted: null, guard: 'none' };
      if (init !== undefined) fillHeaders(h, init);
      h[kState].guard = guard;
      return h;
    }
    function copyHeaders(from, guard) {
      const h = newHeaders('none');
      const a = from[kState];
      const b = h[kState];
      for (const [k, e] of a.map) b.map.set(k, { name: e.name, value: e.value });
      b.cookies = a.cookies.slice();
      b.guard = guard;
      return h;
    }
    class Headers {
      constructor(init = undefined) {
        this[kState] = { kind: 'Headers', map: new Map(), cookies: [], sorted: null, guard: 'none' };
        if (init !== undefined) fillHeaders(this, init);
      }
      append(name, value) { appendHeader(this, name, value); }
      delete(name) {
        const st = listOf(this);
        name = byteString(name);
        if (!TOKEN.test(name)) throw headerNameError('Headers.delete', name);
        if (st.guard === 'immutable') throw new TypeError('immutable');
        listDelete(st, name.toLowerCase());
      }
      get(name) {
        const st = listOf(this);
        name = byteString(name);
        if (!TOKEN.test(name)) throw headerNameError('Headers.get', name);
        const e = st.map.get(name.toLowerCase());
        return e === undefined ? null : e.value;
      }
      has(name) {
        const st = listOf(this);
        name = byteString(name);
        if (!TOKEN.test(name)) throw headerNameError('Headers.has', name);
        return st.map.has(name.toLowerCase());
      }
      set(name, value) {
        const st = listOf(this);
        name = byteString(name);
        value = normalizeHeaderValue(byteString(value));
        if (!TOKEN.test(name)) throw headerNameError('Headers.set', name);
        if (!validHeaderValue(value)) throw new TypeError(`Headers.set: "${value}" is an invalid header value.`);
        if (st.guard === 'immutable') throw new TypeError('immutable');
        listSet(st, name, value);
      }
      getSetCookie() { return listOf(this).cookies.slice(); }
      forEach(callback, thisArg = undefined) {
        if (typeof callback !== 'function') throw new TypeError("Headers.forEach: Argument 1 could not be converted to: Function.");
        for (const [k, v] of sortedEntries(listOf(this))) callback.call(thisArg, v, k, this);
      }
      *entries() { for (const e of sortedEntries(listOf(this))) yield e.slice(); }
      *keys() { for (const [k] of sortedEntries(listOf(this))) yield k; }
      *values() { for (const [, v] of sortedEntries(listOf(this))) yield v; }
      [Symbol.iterator]() { return this.entries(); }
      get [Symbol.toStringTag]() { return 'Headers'; }
      [Symbol.for('nodejs.util.inspect.custom')](depth, options, inspect) {
        const o = {};
        for (const [k, v] of sortedEntries(listOf(this))) o[k] = k in o ? [].concat(o[k], v) : v;
        return `Headers ${inspect(o, options)}`;
      }
    }

    // ---- Bodies: { stream, source, length, bytes } (bytes when all of it is here) ----

    function formBoundary() {
      return `----formdata-undici-0${String(Math.floor(Math.random() * 1e11)).padStart(11, '0')}`;
    }
    function multipartBytes(form, boundary) {
      const escape = (s) => s.replace(/\n/g, '%0A').replace(/\r/g, '%0D').replace(/"/g, '%22');
      const crlf = (s) => s.replace(/\r?\n|\r/g, '\r\n');
      const prefix = `--${boundary}\r\nContent-Disposition: form-data`;
      const parts = [];
      for (const [name, value] of form) {
        if (typeof value === 'string') {
          parts.push(encoder.encode(`${prefix}; name="${escape(crlf(name))}"\r\n\r\n${crlf(value)}\r\n`));
        } else {
          parts.push(encoder.encode(`${prefix}; name="${escape(crlf(name))}"${value.name ? `; filename="${escape(value.name)}"` : ''}\r\nContent-Type: ${value.type || 'application/octet-stream'}\r\n\r\n`));
          parts.push(value._bytes, CRLF);
        }
      }
      parts.push(encoder.encode(`--${boundary}--\r\n`));
      return new Uint8Array(Buffer.concat(parts));
    }
    const usedOrLocked = (stream) => {
      const rs = readableRecordOf(stream);
      return rs.disturbed || isLocked(rs);
    };
    function extractBody(object) {
      let bytes = null;
      let type = null;
      let source = null;
      let stream = null;
      if (typeof object === 'string') {
        source = object;
        bytes = encoder.encode(object);
        type = 'text/plain;charset=UTF-8';
      } else if (object instanceof URLSearchParams) {
        source = object.toString();
        bytes = encoder.encode(source);
        type = 'application/x-www-form-urlencoded;charset=UTF-8';
      } else if (object instanceof ArrayBuffer || (typeof SharedArrayBuffer === 'function' && object instanceof SharedArrayBuffer)) {
        bytes = new Uint8Array(object.slice(0));
        source = bytes;
      } else if (ArrayBuffer.isView(object)) {
        bytes = new Uint8Array(object.buffer.slice(object.byteOffset, object.byteOffset + object.byteLength));
        source = bytes;
      } else if (object instanceof FormData) {
        const boundary = formBoundary();
        bytes = multipartBytes(object, boundary);
        source = object;
        type = `multipart/form-data; boundary=${boundary}`;
      } else if (object instanceof Blob) {
        bytes = new Uint8Array(object._bytes);
        source = object;
        if (object.type) type = object.type;
      } else if (object instanceof ReadableStream || (isObject(object) && typeof object[Symbol.asyncIterator] === 'function')) {
        if (object instanceof ReadableStream) {
          if (usedOrLocked(object)) throw new TypeError('Response body object should not be disturbed or locked');
          stream = object;
        } else {
          stream = ReadableStream.from(object);
        }
      } else {
        source = String(object);
        bytes = encoder.encode(source);
        type = 'text/plain;charset=UTF-8';
      }
      if (stream === null) stream = bytesReadable(bytes);
      return [{ stream, source, length: bytes === null ? null : bytes.length, bytes }, type];
    }
    function cloneBody(body) {
      const [a, b] = body.stream.tee();
      body.stream = a;
      return { stream: b, source: body.source, length: body.length, bytes: body.bytes };
    }
    // The form a body makes (Body.formData()): multipart/form-data, as undici parses it, or urlencoded.
    function parseMultipart(input, mime) {
      const fail = (cause) => new TypeError('Failed to parse body as FormData.', { cause: new TypeError(cause) });
      const boundaryString = mime.params.get('boundary');
      if (boundaryString === undefined) throw fail('missing boundary in content-type header');
      const buf = Buffer.from(input.buffer, input.byteOffset, input.byteLength);
      const boundary = Buffer.from(`--${boundaryString}`, 'utf8');
      const isTokenByte = (c) => c < 128 && TOKEN.test(String.fromCharCode(c));
      const entries = [];
      let pos = buf.indexOf(boundary);
      if (pos === -1) throw fail('no boundary found in multipart body');
      const collect = (cond) => {
        const start = pos;
        while (pos < buf.length && cond(buf[pos])) pos++;
        return buf.subarray(start, pos);
      };
      const trim = (b, lead, trail) => {
        let a = 0;
        let z = b.length - 1;
        if (lead) while (a < b.length && (b[a] === 9 || b[a] === 32)) a++;
        if (trail) while (z > 0 && (b[z] === 9 || b[z] === 32)) z--;
        return b.subarray(a, z + 1);
      };
      const attribute = () => {
        if (buf[pos] === 59) pos++;
        collect((c) => c === 32 || c === 9);
        const name = collect((c) => isTokenByte(c) && c !== 61 && c !== 42);
        if (name.length === 0) return null;
        const extended = buf[pos] === 42;
        if (extended) pos++;
        if (buf[pos] !== 61) return null;
        pos++;
        collect((c) => c === 32 || c === 9);
        let value;
        if (extended) {
          const v = collect((c) => c !== 32 && c !== 13 && c !== 10 && c !== 59);
          if (v.subarray(0, 5).toString('latin1').toLowerCase() !== 'utf-8') throw fail("unknown encoding, expected utf-8''");
          value = decodeURIComponent(utf8.decode(v.subarray(7)));
        } else if (buf[pos] === 34) {
          pos++;
          const v = collect((c) => c !== 10 && c !== 13 && c !== 34);
          if (buf[pos] !== 34) throw fail('Closing quote not found');
          pos++;
          value = utf8.decode(v).replace(/%0A/ig, '\n').replace(/%0D/ig, '\r').replace(/%22/g, '"');
        } else {
          value = utf8.decode(collect((c) => isTokenByte(c) && c !== 59));
        }
        return { name: name.toString('latin1').toLowerCase(), value, extended };
      };
      for (;;) {
        if (buf.subarray(pos, pos + boundary.length).equals(boundary)) pos += boundary.length;
        else throw fail('expected a value starting with -- and the boundary');
        if (buf[pos] === 45 && buf[pos + 1] === 45) return entries;
        if (buf[pos] !== 13 || buf[pos + 1] !== 10) throw fail('expected CRLF');
        pos += 2;
        let name = null;
        let filename = null;
        let contentType = null;
        let encoding = null;
        for (;;) {
          if (buf[pos] === 13 && buf[pos + 1] === 10) {
            if (name === null) throw fail('header name is null');
            break;
          }
          const headerName = trim(collect((c) => c !== 10 && c !== 13 && c !== 58), true, true).toString('latin1');
          if (!TOKEN.test(headerName)) throw fail('header name does not match the field-name token production');
          if (buf[pos] !== 58) throw fail('expected :');
          pos++;
          collect((c) => c === 32 || c === 9);
          const lower = headerName.toLowerCase();
          if (lower === 'content-disposition') {
            name = filename = null;
            let extendedName = false;
            const disposition = collect(isTokenByte).toString('latin1').toLowerCase();
            if (disposition !== 'form-data') throw fail('expected form-data for content-disposition header');
            while (pos < buf.length && (buf[pos] !== 13 || buf[pos + 1] !== 10)) {
              const a = attribute();
              if (!a) break;
              if (a.name === 'name') name = a.value;
              else if (a.name === 'filename') {
                if (a.extended) { filename = a.value; extendedName = true; } else if (!extendedName) filename = a.value;
              }
            }
            if (name === null) throw fail('name attribute is required in content-disposition header');
          } else if (lower === 'content-type') {
            contentType = trim(collect((c) => c !== 10 && c !== 13), false, true).toString('latin1');
          } else if (lower === 'content-transfer-encoding') {
            encoding = trim(collect((c) => c !== 10 && c !== 13), false, true).toString('latin1');
          } else {
            collect((c) => c !== 10 && c !== 13);
          }
          if (buf[pos] !== 13 || buf[pos + 1] !== 10) throw fail('expected CRLF');
          pos += 2;
        }
        pos += 2;
        const at = buf.indexOf(boundary.subarray(2), pos);
        if (at === -1) throw fail('expected boundary after body');
        let body = buf.subarray(pos, at - 4);
        pos += body.length;
        if (encoding === 'base64') body = Buffer.from(body.toString(), 'base64');
        if (buf[pos] !== 13 || buf[pos + 1] !== 10) throw fail('expected CRLF');
        pos += 2;
        let value;
        if (filename !== null) {
          let t = contentType ?? 'text/plain';
          if (!/^[\x00-\x7f]*$/.test(t)) t = '';
          value = new File([body], filename, { type: t });
        } else {
          value = utf8KeepBOM.decode(body);
        }
        entries.push([name, value]);
      }
    }
    function formFromBytes(bytes, mime) {
      const form = new FormData();
      if (mime !== null && mime.essence === 'multipart/form-data') {
        for (const [k, v] of parseMultipart(bytes, mime)) form.append(k, v);
        return form;
      }
      if (mime !== null && mime.essence === 'application/x-www-form-urlencoded') {
        for (const [k, v] of new URLSearchParams(utf8.decode(bytes))) form.append(k, v);
        return form;
      }
      throw new TypeError('Content-Type was not one of "multipart/form-data" or "application/x-www-form-urlencoded".');
    }

    // The body methods, shared by Request and Response (both keep { body, headers } in their state).
    function bodyUnusable(st) { return st.body !== null && usedOrLocked(st.body.stream); }
    function consume(o, what, convert) {
      const st = o[kState];
      if (bodyUnusable(st)) return Promise.reject(new TypeError('Body is unusable: Body has already been read'));
      if (st.aborted) return Promise.reject(st.aborted);
      const read = st.body === null ? Promise.resolve(new Uint8Array(0)) : readAllBytes(st.body.stream);
      return read.then((bytes) => convert(bytes, st));
    }
    const bodyMethods = {
      arrayBuffer() { return consume(this, 'arrayBuffer', (b) => b.buffer.slice(b.byteOffset, b.byteOffset + b.byteLength)); },
      blob() {
        return consume(this, 'blob', (b, st) => {
          const m = headersMime(st.headers);
          return new Blob([b], { type: m === null ? '' : serializeMime(m) });
        });
      },
      bytes() { return consume(this, 'bytes', (b) => new Uint8Array(b.buffer.slice(b.byteOffset, b.byteOffset + b.byteLength))); },
      formData() { return consume(this, 'formData', (b, st) => formFromBytes(b, headersMime(st.headers))); },
      json() { return consume(this, 'json', (b) => JSON.parse(utf8.decode(b))); },
      text() { return consume(this, 'text', (b) => utf8.decode(b)); },
    };
    const bodyGetters = {
      body() { const st = this[kState]; return st.body === null ? null : st.body.stream; },
      bodyUsed() { const st = this[kState]; return st.body !== null && readableRecordOf(st.body.stream).disturbed; },
    };
    function mixBody(cls) {
      for (const [name, fn] of Object.entries(bodyMethods)) Object.defineProperty(cls.prototype, name, { value: fn, writable: true, configurable: true, enumerable: true });
      for (const [name, fn] of Object.entries(bodyGetters)) Object.defineProperty(cls.prototype, name, { get: fn, configurable: true, enumerable: true });
    }

    // ---- Request ----

    // A signal of the Request's own that follows another (undici's), the link not keeping the Request alive.
    const signalLinks = typeof FinalizationRegistry === 'function' ? new FinalizationRegistry(({ from, listener }) => from.removeEventListener('abort', listener)) : null;
    function followSignal(owner, from) {
      const ac = new AbortController();
      if (from) {
        if (from.aborted) ac.abort(from.reason);
        else {
          const ref = typeof WeakRef === 'function' ? new WeakRef(ac) : { deref: () => ac };
          const listener = () => { const c = ref.deref(); if (c) c.abort(from.reason); };
          from.addEventListener('abort', listener, { once: true });
          if (signalLinks) signalLinks.register(owner, { from, listener });
        }
      }
      return ac.signal;
    }
    const ENUMS = {
      mode: ['navigate', 'same-origin', 'no-cors', 'cors'],
      credentials: ['omit', 'same-origin', 'include'],
      cache: ['default', 'no-store', 'reload', 'no-cache', 'force-cache', 'only-if-cached'],
      redirect: ['follow', 'error', 'manual'],
      duplex: ['half'],
      priority: ['high', 'low', 'auto'],
      referrerPolicy: ['', 'no-referrer', 'no-referrer-when-downgrade', 'same-origin', 'origin', 'strict-origin', 'origin-when-cross-origin', 'strict-origin-when-cross-origin', 'unsafe-url'],
    };
    function enumValue(init, key) {
      if (init[key] === undefined) return undefined;
      const v = String(init[key]);
      if (!ENUMS[key].includes(v)) throw new TypeError(`Request constructor: ${key === 'referrerPolicy' ? 'RequestInit.referrerPolicy' : `RequestInit.${key}`} must be one of ${ENUMS[key].map((x) => `'${x}'`).join(', ')}, not '${v}'.`);
      return v;
    }
    let patchWarned = false;
    class Request {
      constructor(input, init = undefined) {
        if (init !== undefined && init !== null && !isObject(init)) throw new TypeError("Request constructor: Expected init (\"Argument 2\") to be an object.");
        init = init == null ? {} : init;
        let st;
        let signal = null;
        let fromRequest = null;
        if (input instanceof Request) {
          fromRequest = input[kState];
          st = { ...fromRequest, urlList: fromRequest.urlList.slice(), headers: null, body: null };
          signal = fromRequest.signal;
        } else {
          const text = String(input);
          let url;
          try { url = new URL(text); } catch (e) { throw new TypeError(`Failed to parse URL from ${text}`, { cause: e }); }
          if (url.username || url.password) throw new TypeError(`Request cannot be constructed from a URL that includes credentials: ${text}`);
          st = {
            kind: 'Request', method: 'GET', urlList: [url], mode: 'cors', credentials: 'same-origin', cache: 'default', redirect: 'follow',
            referrer: 'client', referrerPolicy: '', integrity: '', keepalive: false, priority: 'auto', duplex: 'half', destination: '', headers: null, body: null, aborted: null,
          };
        }
        st.kind = 'Request';
        st.aborted = null;
        if (init.window != null) throw new TypeError(`'window' option '${init.window}' must be null`);
        const mode = enumValue(init, 'mode');
        if (mode === 'navigate') throw new TypeError('Request constructor: invalid request mode navigate.');
        if (Object.keys(init).length > 0 || init.method !== undefined || init.headers !== undefined || init.body !== undefined) {
          if (st.mode === 'navigate') st.mode = 'same-origin';
          st.referrer = 'client';
          st.referrerPolicy = '';
        }
        if (init.referrer !== undefined) {
          const r = String(init.referrer);
          if (r === '') st.referrer = 'no-referrer';
          else {
            let u;
            try { u = new URL(r); } catch (e) { throw new TypeError(`Referrer "${r}" is not a valid URL.`, { cause: e }); }
            st.referrer = u.protocol === 'about:' && u.pathname === 'client' ? 'client' : u;
          }
        }
        const policy = enumValue(init, 'referrerPolicy');
        if (policy !== undefined) st.referrerPolicy = policy;
        if (mode !== undefined) st.mode = mode;
        const credentials = enumValue(init, 'credentials');
        if (credentials !== undefined) st.credentials = credentials;
        const cache = enumValue(init, 'cache');
        if (cache !== undefined) st.cache = cache;
        if (st.cache === 'only-if-cached' && st.mode !== 'same-origin') throw new TypeError("'only-if-cached' can be set only with 'same-origin' mode");
        const redirect = enumValue(init, 'redirect');
        if (redirect !== undefined) st.redirect = redirect;
        if (init.integrity != null) st.integrity = String(init.integrity);
        if (init.keepalive !== undefined) st.keepalive = Boolean(init.keepalive);
        const priority = enumValue(init, 'priority');
        if (priority !== undefined) st.priority = priority;
        if (init.method !== undefined) {
          let method = byteString(init.method);
          if (METHODS[method] !== undefined) method = METHODS[method];
          else {
            if (!TOKEN.test(method)) throw new TypeError(`'${method}' is not a valid HTTP method.`);
            const upper = method.toUpperCase();
            if (FORBIDDEN_METHODS.has(upper)) throw new TypeError(`'${method}' HTTP method is unsupported.`);
            method = METHODS_BASE[upper] ?? method;
          }
          if (!patchWarned && method === 'patch') {
            process.emitWarning('Using `patch` is highly likely to result in a `405 Method Not Allowed`. `PATCH` is much more likely to succeed.', { code: 'UNDICI-FETCH-patch' });
            patchWarned = true;
          }
          st.method = method;
        }
        if (init.signal !== undefined) signal = init.signal;
        if (signal != null && !(signal instanceof AbortSignal)) {
          throw new TypeError("Request constructor: Expected signal (\"RequestInit.signal\") to be an instance of AbortSignal.");
        }
        this[kState] = st;
        st.signal = followSignal(this, signal);
        // Headers: the input's, unless init has its own.
        st.headers = fromRequest ? copyHeaders(fromRequest.headers, 'request') : newHeaders('request');
        if (init.headers !== undefined) {
          const given = init.headers;
          st.headers = newHeaders('none');
          if (given instanceof Headers) {
            for (const [k, v] of given) listAppend(st.headers[kState], k, v);
          } else fillHeaders(st.headers, given);
          st.headers[kState].guard = 'request';
        }
        if (st.mode === 'no-cors') {
          if (!SAFELISTED_METHODS.has(st.method)) throw new TypeError(`'${st.method} is unsupported in no-cors mode.`);
          st.headers[kState].guard = 'request-no-cors';
        }
        const inputBody = fromRequest ? fromRequest.body : null;
        if ((init.body != null || inputBody != null) && (st.method === 'GET' || st.method === 'HEAD')) throw new TypeError('Request with GET/HEAD method cannot have body.');
        let initBody = null;
        if (init.body != null) {
          const [body, type] = extractBody(init.body);
          initBody = body;
          if (type && !st.headers[kState].map.has('content-type')) listAppend(st.headers[kState], 'content-type', type);
        }
        const body = initBody ?? inputBody;
        if (body != null && body.source == null) {
          if (initBody != null && init.duplex == null) throw new TypeError('RequestInit: duplex option is required when sending a body.');
          if (st.mode !== 'same-origin' && st.mode !== 'cors') throw new TypeError('If request is made from ReadableStream, mode should be "same-origin" or "cors"');
        }
        if (init.duplex !== undefined) enumValue(init, 'duplex');
        let finalBody = body;
        if (initBody == null && inputBody != null) {
          if (usedOrLocked(inputBody.stream)) throw new TypeError('Cannot construct a Request with a Request object that has already been used.');
          // The input's body moves to this Request: the input is used.
          const identity = new TransformStream();
          inputBody.stream.pipeThrough(identity);
          finalBody = { stream: identity.readable, source: inputBody.source, length: inputBody.length, bytes: inputBody.bytes };
        }
        st.body = finalBody;
      }
      get method() { return this[kState].method; }
      get url() { return this[kState].urlList[0].href; }
      get headers() { return this[kState].headers; }
      get destination() { return this[kState].destination; }
      get referrer() {
        const r = this[kState].referrer;
        return r === 'no-referrer' ? '' : r === 'client' ? 'about:client' : r.href;
      }
      get referrerPolicy() { return this[kState].referrerPolicy; }
      get mode() { return this[kState].mode; }
      get credentials() { return this[kState].credentials; }
      get cache() { return this[kState].cache; }
      get redirect() { return this[kState].redirect; }
      get integrity() { return this[kState].integrity; }
      get keepalive() { return this[kState].keepalive; }
      get isReloadNavigation() { return false; }
      get isHistoryNavigation() { return false; }
      get signal() { return this[kState].signal; }
      get duplex() { return 'half'; }
      clone() {
        const st = this[kState];
        if (bodyUnusable(st)) throw new TypeError('unusable');
        const copy = Object.create(Request.prototype);
        copy[kState] = { ...st, urlList: st.urlList.slice(), headers: copyHeaders(st.headers, st.headers[kState].guard), body: st.body === null ? null : cloneBody(st.body) };
        copy[kState].signal = followSignal(copy, st.signal);
        return copy;
      }
      get [Symbol.toStringTag]() { return 'Request'; }
    }
    mixBody(Request);

    // ---- Response ----

    function newResponse(fields) {
      const r = Object.create(Response.prototype);
      r[kState] = {
        kind: 'Response', type: 'default', status: 200, statusText: '', urlList: [], body: null, headers: null, aborted: null, ...fields,
      };
      if (r[kState].headers === null) r[kState].headers = newHeaders('response');
      return r;
    }
    function initializeResponse(r, init, body) {
      const st = r[kState];
      if (init.status != null && (init.status = unsignedShort(init.status), init.status < 200 || init.status > 599)) {
        throw new RangeError('init["status"] must be in the range of 200 to 599, inclusive.');
      }
      if (init.statusText != null && !REASON_PHRASE.test(String(init.statusText))) throw new TypeError('Invalid statusText');
      if (init.status != null) st.status = init.status;
      if (init.statusText != null) st.statusText = byteString(init.statusText);
      if (init.headers !== undefined) fillHeaders(st.headers, init.headers);
      if (body) {
        if (NULL_BODY_STATUS.has(st.status)) throw new TypeError(`Response constructor: Invalid response status code ${st.status}`);
        st.body = body[0];
        if (body[1] && !st.headers[kState].map.has('content-type')) listAppend(st.headers[kState], 'content-type', body[1]);
      }
    }
    const responseInit = (init) => {
      if (init === undefined || init === null) return {};
      if (!isObject(init)) throw new TypeError("Response constructor: Expected init (\"Argument 2\") to be an object.");
      return { status: init.status, statusText: init.statusText, headers: init.headers };
    };
    class Response {
      constructor(body = null, init = undefined) {
        const i = responseInit(init);
        this[kState] = { kind: 'Response', type: 'default', status: 200, statusText: '', urlList: [], body: null, headers: newHeaders('response'), aborted: null };
        initializeResponse(this, i, body === null ? null : extractBody(body));
      }
      static error() {
        return newResponse({ type: 'error', status: 0, headers: newHeaders('immutable') });
      }
      static json(data, init = undefined) {
        const text = JSON.stringify(data);
        if (text === undefined) throw new TypeError('Value is not JSON serializable');
        const r = newResponse({});
        initializeResponse(r, responseInit(init), [extractBody(text)[0], 'application/json']);
        return r;
      }
      static redirect(url, status = 302) {
        let parsed;
        try { parsed = new URL(String(url)); } catch (e) { throw new TypeError(`Failed to parse URL from ${url}`, { cause: e }); }
        status = unsignedShort(status);
        if (!REDIRECT_STATUS.has(status)) throw new RangeError(`Invalid status code ${status}`);
        const r = newResponse({ status });
        listSet(r[kState].headers[kState], 'location', parsed.href);
        r[kState].headers[kState].guard = 'immutable';
        return r;
      }
      get type() { return this[kState].type; }
      get url() {
        const list = this[kState].urlList;
        if (list.length === 0) return '';
        const u = list[list.length - 1];
        return u.hash ? u.href.slice(0, -u.hash.length) : u.href.replace(/#$/, '');
      }
      get redirected() { return this[kState].urlList.length > 1; }
      get status() { return this[kState].status; }
      get ok() { const s = this[kState].status; return s >= 200 && s <= 299; }
      get statusText() { return this[kState].statusText; }
      get headers() { return this[kState].headers; }
      clone() {
        const st = this[kState];
        if (bodyUnusable(st)) throw new TypeError('Response.clone: Body has already been consumed.');
        const copy = Object.create(Response.prototype);
        copy[kState] = { ...st, urlList: st.urlList.slice(), headers: copyHeaders(st.headers, st.headers[kState].guard), body: st.body === null ? null : cloneBody(st.body) };
        return copy;
      }
      get [Symbol.toStringTag]() { return 'Response'; }
    }
    mixBody(Response);

    // ---- FormData ----

    const formEntry = (name, value, filename) => {
      name = String(name);
      if (value instanceof Blob) {
        if (!(value instanceof File) || filename !== undefined) {
          value = new File([value], filename !== undefined ? String(filename) : (value instanceof File ? value.name : 'blob'), { type: value.type, lastModified: value.lastModified });
        }
      } else value = String(value);
      return [name, value];
    };
    class FormData {
      constructor(form = undefined) {
        if (form !== undefined) throw new TypeError("FormData constructor: Argument 1 could not be converted to: undefined.");
        this[kState] = [];
      }
      append(name, value, filename = undefined) { this[kState].push(formEntry(name, value, filename)); }
      delete(name) { name = String(name); this[kState] = this[kState].filter((e) => e[0] !== name); }
      get(name) { name = String(name); const e = this[kState].find((x) => x[0] === name); return e ? e[1] : null; }
      getAll(name) { name = String(name); return this[kState].filter((x) => x[0] === name).map((x) => x[1]); }
      has(name) { name = String(name); return this[kState].some((x) => x[0] === name); }
      set(name, value, filename = undefined) {
        const entry = formEntry(name, value, filename);
        const list = this[kState];
        const i = list.findIndex((x) => x[0] === entry[0]);
        if (i < 0) { list.push(entry); return; }
        list[i] = entry;
        this[kState] = list.filter((x, j) => j <= i || x[0] !== entry[0]);
      }
      *entries() { for (const e of this[kState]) yield [e[0], e[1]]; }
      *keys() { for (const e of this[kState]) yield e[0]; }
      *values() { for (const e of this[kState]) yield e[1]; }
      forEach(callback, thisArg = undefined) { for (const [k, v] of this) callback.call(thisArg, v, k, this); }
      [Symbol.iterator]() { return this.entries(); }
      get [Symbol.toStringTag]() { return 'FormData'; }
    }

    // ---- fetch ----

    const networkError = (reason) => ({ error: reason instanceof Error ? reason : new Error(reason ? String(reason) : reason) });
    const socketError = (message) => Object.assign(new Error(message), { name: 'SocketError', code: 'UND_ERR_SOCKET' });

    // data: URLs (the Fetch Standard's data: URL processor).
    function dataURL(url) {
      let input = url.hash ? url.href.slice(0, -url.hash.length) : url.href.replace(/#$/, '');
      input = input.slice(5);
      const comma = input.indexOf(',');
      if (comma < 0) return null;
      let mimeType = input.slice(0, comma).replace(/^[\t\n\f\r ]+|[\t\n\f\r ]+$/g, '');
      let body = percentDecodeBytes(encoder.encode(input.slice(comma + 1)));
      if (/;(?:\u0020*)base64$/ui.test(mimeType)) {
        const text = Buffer.from(body).toString('latin1').replace(/[\t\n\f\r ]/g, '');
        let len = text.length;
        if (len % 4 === 0 && text.charCodeAt(len - 1) === 61) { len--; if (text.charCodeAt(len - 1) === 61) len--; }
        if (len % 4 === 1 || /[^+/0-9A-Za-z]/.test(text.slice(0, len))) return null;
        body = new Uint8Array(Buffer.from(text, 'base64'));
        mimeType = mimeType.slice(0, -6).replace(/(\u0020+)$/u, '').slice(0, -1);
      }
      if (mimeType.startsWith(';')) mimeType = `text/plain${mimeType}`;
      const m = parseMime(mimeType) ?? parseMime('text/plain;charset=US-ASCII');
      return { mime: serializeMime(m), body };
    }
    function percentDecodeBytes(bytes) {
      const hex = (c) => (c >= 48 && c <= 57) || (c >= 65 && c <= 70) || (c >= 97 && c <= 102);
      const out = new Uint8Array(bytes.length);
      let n = 0;
      for (let i = 0; i < bytes.length; i++) {
        const c = bytes[i];
        if (c === 37 && i + 2 < bytes.length && hex(bytes[i + 1]) && hex(bytes[i + 2])) {
          out[n++] = Number.parseInt(String.fromCharCode(bytes[i + 1], bytes[i + 2]), 16);
          i += 2;
        } else out[n++] = c;
      }
      return out.subarray(0, n);
    }

    // Kept-alive connections, one Agent per scheme (undici keeps a pool per origin; its idle sockets do not hold the
    // process open, and neither do these: Agent.keepSocketAlive unrefs them).
    const agents = {};
    const agentFor = (scheme) => (agents[scheme] ??= new (builtin(scheme === 'https:' ? 'https' : 'http').Agent)({ keepAlive: true }));
    const sameOrigin = (a, b) => a.protocol === b.protocol && a.hostname === b.hostname && a.port === b.port;

    // The response body: a byte stream over the IncomingMessage, read as the reader pulls (its pauses are the
    // backpressure).
    function messageStream(res, fetchState) {
      let c = null;
      const stream = createReadable(() => undefined, () => {
        if (!fetchState.done) res.resume();
        return Promise.resolve(undefined);
      }, () => {
        fetchState.finish();
        res.destroy();
        return Promise.resolve(undefined);
      }, 65536, (chunk) => chunk.byteLength, true);
      c = readableRecordOf(stream).controller;
      fetchState.errorBody = (e) => controllerError(c, e);
      res.on('data', (chunk) => {
        if (!controllerCanCloseOrEnqueue(c)) return;
        controllerEnqueue(c, new Uint8Array(chunk.buffer, chunk.byteOffset, chunk.byteLength));
        const size = controllerDesiredSize(c);
        if (size !== null && size <= 0) res.pause();
      });
      res.on('end', () => {
        fetchState.finish();
        controllerClose(c);
      });
      res.on('error', (e) => {
        if (fetchState.done) return;
        fetchState.finish();
        const cause = e && e.code === 'ECONNRESET' && e.message === 'aborted' ? socketError('other side closed') : e;
        controllerError(c, new TypeError('terminated', { cause }));
      });
      return stream;
    }

    function httpFetch(st, fetchState) {
      return new Promise((resolve) => {
        const url = st.urlList[st.urlList.length - 1];
        const headers = st.headers[kState];
        const has = (n) => headers.map.has(n);
        // What undici adds (fetching, HTTP-network-or-cache fetch).
        if (!has('accept')) listAppend(headers, 'accept', '*/*');
        if (!has('accept-language')) listAppend(headers, 'accept-language', '*');
        const body = st.body;
        let length = body === null ? null : body.length;
        if (body === null && (st.method === 'POST' || st.method === 'PUT' || st.method === 'PATCH' || st.method === 'QUERY')) length = 0;
        if (length !== null && !has('content-length')) listAppend(headers, 'content-length', String(length));
        listSet(headers, 'sec-fetch-mode', st.mode);
        if (!has('user-agent')) listAppend(headers, 'user-agent', 'node');
        if (st.cache === 'no-cache' && !has('cache-control')) listAppend(headers, 'cache-control', 'max-age=0');
        if (st.cache === 'no-store' || st.cache === 'reload') {
          if (!has('pragma')) listAppend(headers, 'pragma', 'no-cache');
          if (!has('cache-control')) listAppend(headers, 'cache-control', 'no-cache');
        }
        if (has('range')) listAppend(headers, 'accept-encoding', 'identity');
        listDelete(headers, 'host');
        if (body !== null && body.bytes === null && !has('content-length') && !has('transfer-encoding')) listAppend(headers, 'transfer-encoding', 'chunked');
        const out = {};
        for (const [k, e] of headers.map) out[e.name] = k === 'set-cookie' ? headers.cookies.slice() : e.value;
        const scheme = url.protocol;
        let req;
        try {
          req = builtin(scheme === 'https:' ? 'https' : 'http').request({
            protocol: scheme,
            hostname: url.hostname.startsWith('[') ? url.hostname.slice(1, -1) : url.hostname,
            port: url.port || (scheme === 'https:' ? 443 : 80),
            path: `${url.pathname}${url.search}`,
            method: st.method,
            headers: out,
            agent: agentFor(scheme),
          });
        } catch (e) {
          resolve(networkError(e));
          return;
        }
        fetchState.req = req;
        let settled = false;
        const settle = (v) => { if (!settled) { settled = true; resolve(v); } };
        req.on('error', (e) => {
          if (fetchState.aborted) return;
          settle(networkError(e));
        });
        req.on('response', (res) => {
          if (fetchState.aborted) { res.destroy(); return; }
          fetchState.res = res;
          settle({ res });
        });
        if (body === null) req.end();
        else if (body.bytes !== null) req.end(Buffer.from(body.bytes.buffer, body.bytes.byteOffset, body.bytes.byteLength));
        else {
          // A stream (or an async iterable made one): written as it comes, chunked.
          let reader;
          try { reader = body.stream.getReader(); } catch (e) { req.destroy(e); settle(networkError(e)); return; }
          const pump = () => {
            reader.read().then(({ done, value }) => {
              if (fetchState.aborted || req.destroyed) { reader.cancel().catch(() => {}); return; }
              if (done) { req.end(); return; }
              if (!(value instanceof Uint8Array)) {
                const e = new TypeError('Received non-Uint8Array chunk');
                req.destroy(e);
                settle(networkError(e));
                return;
              }
              if (req.write(Buffer.from(value.buffer, value.byteOffset, value.byteLength))) pump();
              else req.once('drain', pump);
            }, (e) => {
              req.destroy(e);
              settle(networkError(e));
            });
          };
          pump();
        }
      });
    }

    // One fetch: the request, its redirects, then the response (the Fetch Standard's main fetch, HTTP fetch and
    // HTTP-redirect fetch, as undici does them).
    function fetching(request) {
      const st = request[kState];
      const signal = st.signal;
      return new Promise((resolve, reject) => {
        const fetchState = {
          done: false, aborted: false, req: null, res: null, response: null, errorBody: null,
          finish() {
            if (this.done) return;
            this.done = true;
            signal.removeEventListener('abort', onAbort);
          },
        };
        const onAbort = () => {
          if (fetchState.done) return;
          const error = signal.reason ?? abortError();
          fetchState.aborted = true;
          fetchState.finish();
          if (st.body !== null && !usedOrLocked(st.body.stream)) st.body.stream.cancel(error).catch(() => {});
          if (fetchState.response) {
            fetchState.response[kState].aborted = error;
            if (fetchState.errorBody) fetchState.errorBody(error);
          }
          if (fetchState.res) fetchState.res.destroy();
          if (fetchState.req) fetchState.req.destroy();
          reject(error);
        };
        if (signal.aborted) {
          const error = signal.reason ?? abortError();
          if (st.body !== null && !usedOrLocked(st.body.stream)) st.body.stream.cancel(error).catch(() => {});
          reject(error);
          return;
        }
        signal.addEventListener('abort', onAbort, { once: true });
        const fail = (e) => {
          if (fetchState.aborted) return;
          fetchState.finish();
          reject(new TypeError('fetch failed', { cause: e.error }));
        };
        const deliver = (response) => {
          if (fetchState.aborted) return;
          fetchState.response = response;
          if (response[kState].body === null) fetchState.finish();
          resolve(response);
        };
        let redirectCount = 0;
        const step = () => {
          const url = st.urlList[st.urlList.length - 1];
          switch (url.protocol) {
            case 'about:': fail(networkError('about scheme is not supported')); return;
            case 'blob:': {
              if (url.search.length !== 0) { fail(networkError('NetworkError when attempting to fetch resource.')); return; }
              const blob = bufferModule.resolveObjectURL(url.href);
              if (st.method !== 'GET' || !(blob instanceof Blob)) { fail(networkError('invalid method')); return; }
              const r = newResponse({ statusText: 'OK', urlList: st.urlList.slice(), type: 'basic', headers: newHeaders('none') });
              listSet(r[kState].headers[kState], 'content-length', String(blob.size));
              listSet(r[kState].headers[kState], 'content-type', blob.type);
              r[kState].headers[kState].guard = 'immutable';
              r[kState].body = extractBody(blob)[0];
              deliver(r);
              return;
            }
            case 'data:': {
              const d = dataURL(url);
              if (d === null) { fail(networkError('failed to fetch the data URL')); return; }
              const r = newResponse({ statusText: 'OK', urlList: st.urlList.slice(), type: 'basic', headers: newHeaders('none') });
              listSet(r[kState].headers[kState], 'content-type', d.mime);
              r[kState].headers[kState].guard = 'immutable';
              r[kState].body = { stream: bytesReadable(d.body), source: d.body, length: d.body.length, bytes: d.body };
              deliver(r);
              return;
            }
            case 'file:': fail(networkError('not implemented... yet...')); return;
            case 'http:':
            case 'https:': break;
            default: fail(networkError('unknown scheme')); return;
          }
          httpFetch(st, fetchState).then((got) => {
            if (fetchState.aborted) return;
            if (got.error) { fail(got); return; }
            const res = got.res;
            const status = res.statusCode;
            const raw = res.rawHeaders;
            const location = REDIRECT_STATUS.has(status) ? res.headers.location : undefined;
            if (location !== undefined && st.redirect !== 'manual') {
              res.resume();
              fetchState.res = null;
              if (st.redirect === 'error') { fail(networkError('unexpected redirect')); return; }
              let next;
              try { next = new URL(Buffer.from(String(location), 'latin1').toString('utf8'), url); } catch (e) { fail(networkError(e)); return; }
              if (!next.hash && url.hash) next.hash = url.hash;
              if (next.protocol !== 'http:' && next.protocol !== 'https:') { fail(networkError('URL scheme must be a HTTP(S) scheme')); return; }
              if (redirectCount === 20) { fail(networkError('redirect count exceeded')); return; }
              redirectCount++;
              if (st.mode === 'cors' && (next.username || next.password) && !sameOrigin(url, next)) { fail(networkError('cross origin not allowed for request mode "cors"')); return; }
              if (status !== 303 && st.body !== null && st.body.source == null) { fail(networkError()); return; }
              if (((status === 301 || status === 302) && st.method === 'POST') || (status === 303 && st.method !== 'GET' && st.method !== 'HEAD')) {
                st.method = 'GET';
                st.body = null;
                for (const n of REQUEST_BODY_HEADERS) listDelete(st.headers[kState], n);
              }
              if (!sameOrigin(url, next)) for (const n of ['authorization', 'proxy-authorization', 'cookie', 'host']) listDelete(st.headers[kState], n);
              if (st.body !== null) st.body = extractBody(st.body.source)[0];
              st.urlList.push(next);
              step();
              return;
            }
            const headers = newHeaders('none');
            const hs = headers[kState];
            for (let i = 0; i + 1 < raw.length; i += 2) listAppend(hs, raw[i], raw[i + 1]);
            hs.guard = 'immutable';
            const r = newResponse({ type: 'basic', status, statusText: res.statusMessage || '', urlList: st.urlList.slice(), headers });
            if (NULL_BODY_STATUS.has(status) || st.method === 'HEAD' || st.method === 'CONNECT') {
              res.resume();
              res.on('end', () => fetchState.finish());
            } else {
              r[kState].body = { stream: messageStream(res, fetchState), source: null, length: null, bytes: null };
            }
            deliver(r);
          }).catch((e) => fail(networkError(e)));
        };
        step();
      });
    }

    async function fetch(input, init = undefined) {
      if (arguments.length < 1) throw new TypeError('fetch: 1 argument required, but only 0 present.');
      return fetching(new Request(input, init));
    }

    return { Headers, Request, Response, FormData, fetch };
  })();
  {
    const define = (name, value) => Object.defineProperty(G, name, { value, writable: true, configurable: true, enumerable: false });
    for (const name of ['Headers', 'Request', 'Response', 'FormData', 'fetch']) define(name, fetchModule[name]);
  }
