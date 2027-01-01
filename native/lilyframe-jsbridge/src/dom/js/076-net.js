  // ---- The network (src/net): fetch, XMLHttpRequest and WebSocket to other origins than the page's site, over the
  // system's HTTP stack, when the host granted the 'net' capability (src/caps.rs). Requests run natively and never
  // block this thread: their events wait in the world's inbox and come in as tasks, polled at each turn of the event
  // loop while something is under way (nextDue asks the host to come back soon meanwhile). Every check that matters
  // (the origins allowed, the local network, ports, headers, methods, sizes, each redirection) is native: what this
  // file passes is not trusted. A same-origin request, and any request when 'net' is not granted, stays the host's
  // (its fetch operation: the site's own files). ----

  const NET_POLL_MS = 8;
  const CloseEventClass = G.CloseEvent;
  let netRealmId = 0;
  const netHandlers = new Map(); // request or socket id -> (event, payload) => void
  const netRealm = () => netRealmId || (netRealmId = +hostCall('net.realm'));
  const netActive = () => netHandlers.size > 0;
  // Bytes travel as binary strings (one character per byte) through the bridge's operations.
  function bytesToBinary(bytes) {
    if (nativeBinary) return nativeBinary(bytes);
    let s = '';
    for (let i = 0; i < bytes.length; i += 0x8000) s += String.fromCharCode.apply(null, bytes.subarray(i, i + 0x8000));
    return s;
  }
  // What came back since the last turn, each event a task of its own. Bytes come apart from the events' text, as
  // ArrayBuffers (`net.bytes`). A turn that brought much stops there: a download faster than its page would otherwise
  // keep this loop, and the page's frames, waiting.
  const NET_TURN_BYTES = 1 << 20;
  function netPoll() {
    if (!netHandlers.size) return;
    let brought = 0;
    for (let round = 0; round < 16 && brought < NET_TURN_BYTES; round++) {
      const text = hostCall('net.poll.raw', String(netRealm()));
      if (!text) return;
      let at = 0;
      while (at < text.length) {
        const nl = text.indexOf('\n', at);
        if (nl < 0) break;
        const ev = JSON.parse(text.slice(at, nl));
        const start = nl + 1;
        at = ev.raw ? start : start + ev.n;
        const bytes = ev.raw ? new Uint8Array(hostCall('net.bytes')) : null;
        brought += ev.n;
        const handler = netHandlers.get(ev.id);
        if (!handler) continue;
        const payload = ev.n === 0 ? null : bytes || text.slice(start, at);
        queueTask(() => handler(ev, payload));
      }
    }
  }
  // Whether what the page asks for in the clear is mixed content: its address is https:, or that of the page that made an
  // about:blank or about:srcdoc one.
  const pageSecure = () => /^https:/i.test(isAbout(currentURL()) ? addressOrigin() : currentURL());
  // Whether a request goes over the network (another origin, http or https, 'net' granted) rather than to the host.
  // `request`: its mode and credentials. A page from the web's goes there as CORS has it (src/net/cors.rs: checked
  // natively, on the answer) and without credentials only: the bridge's network carries none. One with its cookies, an
  // opaque one, an image's, are its app's main process's, which has its session's cookies and CORS of its own.
  // Nor does any of a page whose session listens to its requests (webRequest, `protocol.handle('https')`: `page.filtered`): all are its main
  // process's, which cancels them and changes their headers.
  const filtered = () => hostCall('page.filtered') === '1';
  function netRoute(url, request = null) {
    // (So is one that outlives its page, and this network with it.)
    if (corsPage && (request === null || request.mode !== 'cors' || request.credentials === 'include' || request.keepalive)) return false;
    if (!/^https?:/i.test(url)) return false;
    let origin;
    try { origin = new URL(url).origin; } catch { return false; }
    return origin !== ownOrigin() && hasCapability('net') && !filtered();
  }
  // A cross-origin http(s) address the host did not serve, 'net' not granted: the error says why.
  function netRefusal(url) {
    if (!/^https?:/i.test(url) || hasCapability('net')) return null;
    let origin;
    try { origin = new URL(url).origin; } catch { return null; }
    return origin === ownOrigin() ? null : capabilityError('net', `Failed to fetch ${origin}`).message;
  }
  // What this network is told of where a page under CORS asks from, as its script asks: its address, or the one its script
  // says instead (`s.referrer`), and by which policy it is said: the request's own, else its page's, which the host knows
  // with what its answer said (`page.says`). src/net/cors.rs judges what goes out.
  function asksFrom(s) {
    if (!corsPage) return null;
    const here = currentURL();
    const from = s.referrer !== undefined && s.referrer !== 'about:client' ? s.referrer : isAbout(here) ? addressOrigin() + '/' : here;
    return { from, policy: hostCall('page.says', s.referrerPolicy || '') || '' };
  }
  // The bridge's refusal ("NotAllowedError: …") as its name and message.
  function netErrorParts(e) {
    const text = e && e.message !== undefined ? String(e.message) : String(e);
    const m = /^(\w+Error): ([\s\S]*)$/.exec(text);
    return m ? [m[1], m[2]] : ['NetworkError', text];
  }
  // A request over the network: its events to `on` (head, data, upload, end, error). Returns its id; throws the bridge's
  // refusal (the capability, the origin, a forbidden method, a header with CR or LF).
  let netTakesPieces;
  function netRequest(url, method, headers, bytes, options, on) {
    const list = [];
    for (const [k, v] of headers) list.push([k, v]);
    if (!list.some(([k]) => k === 'user-agent')) list.push(['user-agent', pageUserAgent || defaultUserAgent]);
    if (!list.some(([k]) => k === 'accept')) list.push(['accept', '*/*']);
    if (!list.some(([k]) => k === 'accept-language')) list.push(['accept-language', pageLanguages.map((tag, i) => i ? `${tag};q=${(1 - i / 10).toFixed(1)}` : tag).join(',')]);
    const head = JSON.stringify({ realm: netRealm(), url, method, headers: list, redirect: options.redirect || 'follow', secure: pageSecure(), upload: !!options.upload, ...options.from });
    // (`bytes`: the request's own, or a blob's record. A large body goes as its pieces, which nobody writes any more: the
    // network reads them where they are.)
    const blob = bytes instanceof BlobRecord;
    let body = bytes || new Uint8Array(0);
    if (body.length >= BLOB_PIECE && (netTakesPieces ??= hostCall('net.pieces') === '1')) body = blob ? bytes.pieces : [bytes];
    else if (blob) body = bytes.bytes;
    const id = +hostCallBytes('net.send', head + '\n', body);
    const handler = (ev, payload) => {
      if (ev.e === 'end' || ev.e === 'error') netHandlers.delete(id);
      // (Why CORS refused an answer is the console's to say, never the page's to know.)
      if (ev.console) hostCall('console', ['error', ev.console]);
      const f = on[ev.e];
      if (f) f(ev, payload);
    };
    handler.request = true;
    netHandlers.set(id, handler);
    return id;
  }
  function netAbort(id) {
    if (id && netHandlers.delete(id)) hostCall('net.abort', String(id));
  }
  // How many of its requests are under way (its sockets, open for as long as the page, are not awaited).
  function netAwaited() {
    let n = 0;
    for (const h of netHandlers.values()) if (h.request) n++;
    return n;
  }
  // This realm goes (its iframe removed or navigated): its requests and sockets end, and the bridge drops what they left
  // waiting, so that nobody's unread events hold the world's budget (audit M2, R5).
  function netCloseRealm() {
    netHandlers.clear();
    if (netRealmId) hostCall('net.realm.close', String(netRealmId));
  }

  // A response's body that comes: a stream fed as its bytes do. `gone`: its page reads no more of it.
  function bodyComing(gone) {
    let controller = null;
    const told = (f) => { try { f(controller); } catch { /* cancelled, or over */ } };
    return {
      stream: new ReadableStream({ start(c) { controller = c; }, cancel: gone }),
      data: (chunk) => told((c) => c.enqueue(chunk)),
      end: () => told((c) => c.close()),
      fail: (e) => told((c) => c.error(e)),
    };
  }
  // The Response of a head that came (`headers`: its pairs), its body to come.
  function responseComing(ev, stream) {
    const opaque = ev.type === 'opaque';
    const response = new Response(null, { status: 200, headers: opaque ? [] : ev.headers });
    Object.assign(responseState.get(response), { status: ev.status, statusText: ev.statusText, url: opaque ? '' : ev.url, type: ev.type, redirected: ev.redirected });
    if (stream) bodies.set(response, { bytes: null, used: false, stream });
    return response;
  }
  // fetch's network half: a Response as soon as the head is here, its body a stream fed as the bytes come.
  function netFetch(s, bytes, from = asksFrom(s)) {
    const signal = s.signal;
    return new Promise((resolve, reject) => {
      let id = 0, body = null, settled = false, finished = false;
      const fault = (e) => {
        finished = true;
        if (!settled) { settled = true; reject(e); } else if (body) body.fail(e);
      };
      try {
        id = netRequest(s.url, s.method, s.headers, bytes, { redirect: s.redirect, from }, {
          head(ev) {
            if (settled) return;
            settled = true;
            if (ev.opaque) {
              resolve(responseComing({ headers: [], status: 0, statusText: '', url: s.url, type: 'opaqueredirect', redirected: false }));
              return;
            }
            body = bodyComing(() => { finished = true; netAbort(id); });
            resolve(responseComing({ ...ev, type: 'cors' }, body.stream));
          },
          data(ev, chunk) { if (body) body.data(chunk); },
          end() { finished = true; if (body) body.end(); },
          // (A page under CORS learns nothing more, as in a browser: whether an address of this machine answers.)
          error(ev) { fault(new TypeError(corsPage ? 'Failed to fetch' : `Failed to fetch: ${ev.message}`)); },
        });
      } catch (e) {
        const why = `Failed to fetch: ${netErrorParts(e)[1]}`;
        if (corsPage) hostCall('console', ['error', why]);
        reject(new TypeError(corsPage ? 'Failed to fetch' : why));
        return;
      }
      abortAlgorithms(signal).push(() => {
        if (finished) return;
        netAbort(id);
        fault(signal.reason);
      });
    });
  }

  // XMLHttpRequest's network half (asynchronous only: the bridge never blocks its thread).
  function netXhrSend(xhr, s, bytes) {
    if (!s.async) throw fail('InvalidAccessError', 'A synchronous XMLHttpRequest to the network is not supported: the bridge never blocks its thread.');
    const on = xhrComing(xhr, s, bytes ? bytes.length : 0);
    fireEvent(xhr, on.progress('loadstart', 0, 0));
    if (on.uploads) fireEvent(xhr.upload, on.progress('loadstart', 0, bytes.length));
    let id;
    try {
      id = netRequest(s.url, s.method, s.headers, bytes, { upload: on.uploads, from: asksFrom(s) }, on);
    } catch (e) {
      queueTask(() => on.fault('error'));
      return;
    }
    s.netId = id;
    if (xhr.timeout > 0) {
      s.netTimer = addInternalTimer(() => {
        s.netTimer = 0;
        if (s.readyState === 4 || s.aborted || s.netId !== id) return;
        netAbort(id);
        on.fault('timeout');
      }, xhr.timeout);
    }
  }
  // What an XMLHttpRequest does of an answer that comes in pieces, the network's or the host's (07-window.js): the events of its states, its
  // bytes kept as they came. `sending`: the bytes it sends, its upload's events with them.
  function xhrComing(xhr, s, sending) {
    const upload = xhr.upload;
    let uploadDone = sending === 0;
    // (What came is joined when the page reads it, not at each arrival: a download of many megabytes was copied whole
    // at every chunk of it.)
    const chunks = [];
    let loaded = 0, total = 0, told = 0, toldAt = -Infinity;
    const progress = (type, l, t) => new ProgressEvent(type, { lengthComputable: t > 0, loaded: l, total: t });
    const finishUpload = (type) => {
      if (uploadDone) return;
      uploadDone = true;
      if (type === 'load') fireEvent(upload, progress('progress', sending, sending));
      fireEvent(upload, progress(type, type === 'load' ? sending : 0, type === 'load' ? sending : 0));
      fireEvent(upload, progress('loadend', type === 'load' ? sending : 0, type === 'load' ? sending : 0));
    };
    const stopTimer = () => { if (s.netTimer) { timers.delete(s.netTimer); s.netTimer = 0; } };
    const fault = (type) => {
      stopTimer();
      s.netId = 0;
      Object.assign(s, { readyState: 4, status: 0, statusText: '', response: null, parts: null, responseHeaders: {} });
      fireEvent(xhr, new Event('readystatechange'));
      finishUpload(type);
      fireEvent(xhr, progress(type, 0, 0));
      fireEvent(xhr, progress('loadend', 0, 0));
    };
    return {
      uploads: !uploadDone, progress, fault,
      upload(ev) { if (!uploadDone && ev.loaded < ev.total) fireEvent(upload, progress('progress', ev.loaded, ev.total)); },
      head(ev) {
        if (s.aborted) return;
        finishUpload('load');
        const headers = {};
        for (const [k, v] of ev.headers) headers[k] = k in headers ? headers[k] + ', ' + v : v;
        total = Number(headers['content-length']) || 0;
        Object.assign(s, { status: ev.status, statusText: ev.statusText, responseHeaders: headers, url: ev.url, readyState: 2 });
        fireEvent(xhr, new Event('readystatechange'));
      },
      data(ev, chunk) {
        if (s.aborted) return;
        chunks.push(chunk);
        loaded += chunk.length;
        s.parts = chunks;
        s.readyState = 3;
        // At most every 50 ms or so, as the standard has it (process body chunk).
        const now = Date.now();
        if (now - toldAt < 50) return;
        toldAt = now;
        told = loaded;
        fireEvent(xhr, new Event('readystatechange'));
        fireEvent(xhr, progress('progress', loaded, total));
      },
      end() {
        if (s.aborted) return;
        stopTimer();
        s.netId = 0;
        s.parts = chunks;
        if (told < loaded) fireEvent(xhr, progress('progress', loaded, total));
        if (s.aborted || s.parts !== chunks) return;
        s.readyState = 4;
        fireEvent(xhr, new Event('readystatechange'));
        fireEvent(xhr, progress('load', loaded, total));
        fireEvent(xhr, progress('loadend', loaded, total));
      },
      error() { if (!s.aborted) fault('error'); },
    };
  }

  // ---- WebSocket. ----

  const socketStates = new WeakMap();
  const socketOf = (ws) => {
    const s = socketStates.get(ws);
    if (!s) throw new TypeError('Illegal invocation');
    return s;
  };
  const utf8Length = (text) => new TextEncoderImpl().encode(text).length;
  class WebSocket extends EventTarget {
    constructor(url, protocols = []) {
      if (arguments.length < 1) throw new TypeError("Failed to construct 'WebSocket': 1 argument required, but only 0 present.");
      super();
      let u;
      try { u = new URL(String(url), documentBaseURL(N.main())); } catch { throw fail('SyntaxError', `Failed to construct 'WebSocket': The URL '${url}' is invalid.`); }
      if (u.protocol === 'http:') u.protocol = 'ws:';
      else if (u.protocol === 'https:') u.protocol = 'wss:';
      if (u.protocol !== 'ws:' && u.protocol !== 'wss:') throw fail('SyntaxError', `Failed to construct 'WebSocket': The URL's scheme must be either 'http', 'https', 'ws', or 'wss'. '${u.protocol.slice(0, -1)}' is not allowed.`);
      if (u.hash) throw fail('SyntaxError', `Failed to construct 'WebSocket': The URL contains a fragment identifier ('${u.hash}'). Fragment identifiers are not allowed in WebSocket URLs.`);
      const list = typeof protocols === 'string' ? [protocols] : Array.from(protocols, String);
      for (const p of list) if (!/^[!#$%&'*+\-.^_`|~0-9A-Za-z]+$/.test(p)) throw fail('SyntaxError', `Failed to construct 'WebSocket': The subprotocol '${p}' is invalid.`);
      if (new Set(list).size !== list.length) throw fail('SyntaxError', "Failed to construct 'WebSocket': The subprotocols contain duplicates.");
      const where = `${u.protocol}//${u.host}`;
      requireCapability('net', `new WebSocket('${where}')`);
      const st = { id: 0, url: u.href, origin: where, readyState: 0, protocol: '', binaryType: 'blob', buffered: 0, failed: false };
      const opens = (headers) => {
        st.id = +hostCall('net.ws.open', JSON.stringify({ realm: netRealm(), url: u.href, protocols: list, secure: pageSecure(), origin: ownOrigin(), headers }));
        netHandlers.set(st.id, happens);
      };
      const happens = (ev, payload) => {
        switch (ev.e) {
          case 'open':
            if (st.readyState !== 0) return;
            st.readyState = 1;
            st.protocol = ev.protocol || '';
            fireEvent(this, new Event('open'));
            return;
          case 'message': {
            if (st.readyState !== 1) return;
            let data = payload === null ? (ev.binary ? new Uint8Array(0) : '') : payload;
            if (ev.binary) data = st.binaryType === 'arraybuffer' ? data.buffer : new Blob([data]);
            fireEvent(this, new MessageEvent('message', { data, origin: where }));
            return;
          }
          case 'sent':
            st.buffered = Math.max(0, st.buffered - ev.amount);
            return;
          case 'error':
            st.failed = true;
            fireEvent(this, new Event('error'));
            return;
          case 'close':
            netHandlers.delete(st.id);
            if (st.closedWhileConnecting && !st.failed) fireEvent(this, new Event('error'));
            st.readyState = 3;
            fireEvent(this, new CloseEventClass('close', { wasClean: !!ev.clean, code: ev.code, reason: ev.reason || '' }));
            return;
        }
      };
      if (filtered()) {
        // (Its session's listeners first: whether it goes, and with which headers.)
        const lost = () => { happens({ e: 'error' }); happens({ e: 'close', code: 1006 }); };
        const asked = (r) => {
          if (st.readyState !== 0 || !r || r.status !== 101) { lost(); return; }
          try { opens(Object.entries(r.headers || {})); } catch (e) { hostCall('console', ['error', `WebSocket connection to '${u.href}' failed: ${netErrorParts(e)[1]}`]); lost(); }
        };
        const request = { url: u.href, method: 'GET', headers: {}, body: null, socket: true };
        if (!hostRequestLater(request, asked)) queueTask(() => asked(hostJson('fetch', request)));
      } else {
        try {
          opens([]);
        } catch (e) {
          const [name, message] = netErrorParts(e);
          throw fail(name === 'NetworkError' ? 'SecurityError' : name, `Failed to construct 'WebSocket': ${message}`);
        }
      }
      socketStates.set(this, st);
    }
    get url() { return socketOf(this).url; }
    get readyState() { return socketOf(this).readyState; }
    get bufferedAmount() { return socketOf(this).buffered; }
    get protocol() { return socketOf(this).protocol; }
    get extensions() { return ''; }
    get binaryType() { return socketOf(this).binaryType; }
    set binaryType(v) { if (v === 'blob' || v === 'arraybuffer') socketOf(this).binaryType = v; }
    send(data) {
      const st = socketOf(this);
      if (arguments.length < 1) throw new TypeError("Failed to execute 'send' on 'WebSocket': 1 argument required, but only 0 present.");
      if (st.readyState === 0) throw fail('InvalidStateError', "Failed to execute 'send' on 'WebSocket': Still in CONNECTING state.");
      let bytes = null, text = null;
      if (data instanceof ArrayBuffer) bytes = new Uint8Array(data.slice(0));
      else if (ArrayBuffer.isView(data)) bytes = new Uint8Array(data.buffer.slice(data.byteOffset, data.byteOffset + data.byteLength));
      else if (data instanceof Blob) bytes = blobData.get(data).bytes;
      else text = String(data);
      const size = bytes ? bytes.length : utf8Length(text);
      st.buffered += size;
      if (st.readyState !== 1) return;
      try {
        hostCall('net.ws.send', `${st.id} ${bytes ? 'b' : 't'}\n${bytes ? bytesToBinary(bytes) : text}`);
      } catch {
        // More waiting to be sent than the host allows: the connection fails (an error, then a close), as a browser's.
        st.readyState = 2;
        st.closedWhileConnecting = true;
        hostCall('net.abort', String(st.id));
      }
    }
    close(code, reason) {
      const st = socketOf(this);
      if (code !== undefined) {
        code = Number(code);
        if (!Number.isInteger(code) || (code !== 1000 && (code < 3000 || code > 4999)))
          throw fail('InvalidAccessError', `Failed to execute 'close' on 'WebSocket': The close code must be either 1000, or between 3000 and 4999. ${code} is neither.`);
      }
      if (reason !== undefined) {
        reason = String(reason);
        if (utf8Length(reason) > 123) throw fail('SyntaxError', "Failed to execute 'close' on 'WebSocket': The close reason must not be greater than 123 UTF-8 bytes.");
      }
      if (st.readyState >= 2) return;
      if (st.readyState === 0) {
        // Failing the connection: an error, then a close (1006), as the native side ends it.
        st.readyState = 2;
        st.closedWhileConnecting = true;
        hostCall('net.abort', String(st.id));
        return;
      }
      st.readyState = 2;
      hostCall('net.ws.close', `${st.id} ${code === undefined ? 0 : code} ${reason === undefined ? '' : reason}`);
    }
  }
  constants(WebSocket, { CONNECTING: 0, OPEN: 1, CLOSING: 2, CLOSED: 3 });
  defineHandlers(WebSocket.prototype, ['open', 'message', 'error', 'close']);
