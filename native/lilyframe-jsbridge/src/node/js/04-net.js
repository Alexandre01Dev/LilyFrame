
  // ---- net: sockets (unix and TCP) and servers, on the host's threads (io.rs); dns; tls, http, https as stubs. ----

  const IPV4 = /^(25[0-5]|2[0-4]\d|1\d\d|[1-9]?\d)(\.(25[0-5]|2[0-4]\d|1\d\d|[1-9]?\d)){3}$/;
  const isIPv4 = (s) => IPV4.test(String(s));
  const isIPv6 = (s) => {
    s = String(s);
    if (!s.includes(':')) return false;
    try { return new URL(`http://[${s.replace(/%.*$/, '')}]/`).hostname.length > 0; } catch { return false; }
  };
  const isIP = (s) => (isIPv4(s) ? 4 : isIPv6(s) ? 6 : 0);

  function netModule() {
    const { Duplex } = builtin('stream');

    // connect()'s arguments, as Node takes them.
    function connectArgs(args) {
      let o = {};
      let cb;
      if (typeof args[args.length - 1] === 'function') cb = args.pop();
      const [a, b] = args;
      if (typeof a === 'object' && a !== null) o = { ...a };
      else if (typeof a === 'string' && !/^\d+$/.test(a)) o.path = a;
      else { o.port = a; if (typeof b === 'string') o.host = b; }
      return [o, cb];
    }

    class Socket extends Duplex {
      constructor(o = {}) {
        super({ allowHalfOpen: !!o.allowHalfOpen, emitClose: false, autoDestroy: true, decodeStrings: true, readable: o.readable !== false, writable: o.writable !== false });
        this._id = 0;
        this._ref = true;
        this._refed = false;
        this.connecting = false;
        this._queued = [];
        this._written = [];
        this.bytesRead = 0;
        this._bytesWritten = 0;
        this._timeoutMs = 0;
        this._idle = null;
        this._unix = false;
        this._hadError = false;
        this.allowHalfOpen = !!o.allowHalfOpen;
        this.server = null;
        // A pipe only written to (a child's stdin) is done once ended: no 'end' will come to destroy it. Like libuv's,
        // it keeps the loop alive only while it is being read.
        if (o.readable === false) {
          this._ref = false;
          this.once('finish', () => this.destroy());
        }
        if (o.handle !== undefined) this._attach(o.handle, true);
      }
      _attach(id, open) {
        this._id = id;
        handles.set(id, this._handler());
        this._loopRef(true);
        if (open) this.connecting = false;
      }
      _loopRef(on) {
        const want = on && this._ref;
        if (want && !this._refed) { this._refed = true; loopRef(); }
        else if (!want && this._refed) { this._refed = false; loopUnref(); }
      }
      _handler() {
        return {
          onConnect: () => {
            this.connecting = false;
            this._touch();
            for (const q of this._queued.splice(0)) q();
            this.emit('connect');
            this.emit('ready');
          },
          onData: (buf) => {
            this.bytesRead += buf.length;
            this._touch();
            this.push(buf);
          },
          onEnd: () => {
            // read(0), as Node's onStreamRead: a socket nobody reads (no 'data' listener, nothing buffered) ends too,
            // and so is destroyed, and its server's close can come.
            this.push(null);
            this.read(0);
          },
          onError: (e) => {
            this._hadError = true;
            this.destroy(e);
          },
          onWritten: () => {
            const cb = this._written.shift();
            this._touch();
            if (cb) cb();
          },
        };
      }
      _touch() {
        if (this._idle !== null) this._idle.refresh();
      }
      connect(...args) {
        const [o, cb] = connectArgs(args);
        if (cb) this.once('connect', cb);
        if (this._id !== 0) return this;
        this.connecting = true;
        const id = newHandle(this._handler());
        this._id = id;
        this._loopRef(true);
        if (o.path !== undefined) {
          this._unix = true;
          lf.connect(id, String(o.path), '', 0);
        } else {
          const port = Number(o.port);
          if (!(port >= 0 && port < 65536)) throw nodeError(RangeError, 'ERR_SOCKET_BAD_PORT', `Port should be >= 0 and < 65536. Received ${o.port}.`);
          lf.connect(id, null, o.host || 'localhost', port);
        }
        if (o.timeout) this.setTimeout(o.timeout);
        return this;
      }
      _write(chunk, encoding, cb) {
        if (this.connecting || this._id === 0) {
          this._queued.push(() => this._write(chunk, encoding, cb));
          return;
        }
        this._bytesWritten += chunk.length;
        if (!lf.write(this._id, chunk)) {
          cb(uvError(info.errno.EPIPE, 'write'));
          return;
        }
        this._written.push(cb);
      }
      // The writes waiting while one is on the host's writer thread, as one: a round trip per batch, not per write.
      _writev(chunks, cb) {
        if (chunks.length === 1) return this._write(chunks[0].chunk, chunks[0].encoding, cb);
        this._write(Buffer.concat(chunks.map((c) => (typeof c.chunk === 'string' ? Buffer.from(c.chunk, c.encoding) : c.chunk))), 'buffer', cb);
      }
      // Writable calls it once the last write's callback ran: nothing is on the writer thread then.
      _final(cb) {
        if (this.connecting) {
          this._queued.push(() => this._final(cb));
          return;
        }
        if (this._id !== 0) lf.shutdown(this._id);
        cb();
      }
      _read() {}
      _destroy(err, cb) {
        if (this._id !== 0) {
          lf.close(this._id);
          handles.delete(this._id);
        }
        this._loopRef(false);
        if (this._idle !== null) { this._idle.close(); this._idle = null; }
        for (const w of this._written.splice(0)) w(err || uvError(info.errno.EPIPE, 'write'));
        cb(err);
        process.nextTick(() => this.emit('close', !!err || this._hadError));
      }
      get bytesWritten() { return this._bytesWritten; }
      get pending() { return this._id === 0 || this.connecting; }
      get readyState() {
        if (this.connecting) return 'opening';
        if (this.destroyed) return 'closed';
        if (this.readable && this.writable) return 'open';
        if (this.readable) return 'readOnly';
        if (this.writable) return 'writeOnly';
        return 'closed';
      }
      get remoteAddress() { const a = this._id && !this._unix ? lf.address(this._id, true) : undefined; return a ? a[0] : undefined; }
      get remotePort() { const a = this._id && !this._unix ? lf.address(this._id, true) : undefined; return a ? a[1] : undefined; }
      get remoteFamily() { const a = this._id && !this._unix ? lf.address(this._id, true) : undefined; return a ? (a[2] === 6 ? 'IPv6' : 'IPv4') : undefined; }
      get localAddress() { const a = this._id && !this._unix ? lf.address(this._id, false) : undefined; return a ? a[0] : undefined; }
      get localPort() { const a = this._id && !this._unix ? lf.address(this._id, false) : undefined; return a ? a[1] : undefined; }
      get localFamily() { const a = this._id && !this._unix ? lf.address(this._id, false) : undefined; return a ? (a[2] === 6 ? 'IPv6' : 'IPv4') : undefined; }
      address() {
        const a = this._id && !this._unix ? lf.address(this._id, false) : undefined;
        return a ? { address: a[0], port: a[1], family: a[2] === 6 ? 'IPv6' : 'IPv4' } : {};
      }
      setNoDelay(on = true) { if (this._id && !this._unix) lf.setNoDelay(this._id, !!on); return this; }
      setKeepAlive() { return this; }
      setEncoding(e) { return super.setEncoding(e); }
      setTimeout(ms, cb) {
        this._timeoutMs = ms;
        if (this._idle !== null) { this._idle.close(); this._idle = null; }
        if (ms > 0) {
          this._idle = setTimeout(() => this.emit('timeout'), ms);
          this._idle.unref();
        }
        if (cb) this.once('timeout', cb);
        return this;
      }
      get timeout() { return this._timeoutMs || undefined; }
      ref() { this._ref = true; if (this._id && !this.destroyed) this._loopRef(true); return this; }
      unref() { this._ref = false; this._loopRef(false); return this; }
      resetAndDestroy() { return this.destroy(); }
      destroySoon() { this.end(); }
    }

    class Server extends EventEmitter {
      constructor(o, listener) {
        super();
        if (typeof o === 'function') { listener = o; o = {}; }
        this._o = o || {};
        this._id = 0;
        this._ref = true;
        this._refed = false;
        this._address = null;
        this._connections = new Set();
        this.maxConnections = undefined;
        if (listener) this.on('connection', listener);
      }
      listen(...args) {
        let cb;
        if (typeof args[args.length - 1] === 'function') cb = args.pop();
        let path = null, host = '', port = 0;
        const [a, b] = args;
        if (typeof a === 'object' && a !== null) { path = a.path ?? null; host = a.host || ''; port = a.port || 0; }
        else if (typeof a === 'string' && !/^\d+$/.test(a)) path = a;
        else { port = a === undefined || a === null ? 0 : Number(a); if (typeof b === 'string') host = b; }
        if (cb) this.once('listening', cb);
        const id = newHandle({
          onAccept: (sid) => {
            const s = new Socket({ handle: sid, allowHalfOpen: !!this._o.allowHalfOpen });
            s.server = this;
            this._connections.add(s);
            s.on('close', () => this._connections.delete(s));
            if (this._o.pauseOnConnect) s.pause();
            this.emit('connection', s);
          },
        });
        try {
          const bound = lf.listen(id, path, host, port);
          this._id = id;
          this._address = path !== null ? path : { address: host || '::', family: host && isIPv4(host) ? 'IPv4' : 'IPv6', port: bound };
          if (this._ref) { this._refed = true; loopRef(); }
          process.nextTick(() => this.emit('listening'));
        } catch (e) {
          handles.delete(id);
          process.nextTick(() => this.emit('error', e));
        }
        return this;
      }
      address() { return this._address; }
      get listening() { return this._id !== 0; }
      close(cb) {
        if (this._id === 0) {
          if (cb) process.nextTick(cb, nodeError(Error, 'ERR_SERVER_NOT_RUNNING', 'Server is not running.'));
          return this;
        }
        lf.closeServer(this._id);
        handles.delete(this._id);
        this._id = 0;
        if (this._refed) { this._refed = false; loopUnref(); }
        if (cb) this.once('close', cb);
        const done = () => process.nextTick(() => this.emit('close'));
        if (this._connections.size === 0) done();
        else {
          let left = this._connections.size;
          for (const s of this._connections) s.once('close', () => { if (--left === 0) done(); });
        }
        return this;
      }
      getConnections(cb) { process.nextTick(cb, null, this._connections.size); return this; }
      ref() { this._ref = true; if (this._id && !this._refed) { this._refed = true; loopRef(); } return this; }
      unref() { this._ref = false; if (this._refed) { this._refed = false; loopUnref(); } return this; }
      [Symbol.asyncDispose || Symbol.for('nodejs.asyncDispose')]() { return new Promise((resolve) => this.close(() => resolve())); }
    }

    const createConnection = (...args) => {
      const [o, cb] = connectArgs(args);
      const s = new Socket(o);
      return cb ? s.connect(o, cb) : s.connect(o);
    };
    return {
      Socket, Stream: Socket, Server,
      createServer: (o, listener) => new Server(o, listener),
      connect: createConnection, createConnection,
      isIP, isIPv4, isIPv6,
      getDefaultAutoSelectFamily: () => true,
      setDefaultAutoSelectFamily: () => {},
      getDefaultAutoSelectFamilyAttemptTimeout: () => 250,
      setDefaultAutoSelectFamilyAttemptTimeout: () => {},
      BlockList: class BlockList { addAddress() {} addRange() {} addSubnet() {} check() { return false; } },
      SocketAddress: class SocketAddress { constructor(o = {}) { Object.assign(this, { address: '127.0.0.1', port: 0, family: 'ipv4', flowlabel: 0 }, o); } },
    };
  }
  defineBuiltin('net', netModule);

  // ---- dns: lookup by the host's resolver (getaddrinfo, on its pool); the DNS queries are not here. ----

  defineBuiltin('dns', () => {
    let order = 'verbatim';
    const notFound = (e, host) => {
      if (e && e.syscall === 'getaddrinfo') { e.code = 'ENOTFOUND'; e.hostname = host; e.message = `getaddrinfo ENOTFOUND ${host}`; }
      return e;
    };
    function lookup(host, o, cb) {
      if (typeof o === 'function') { cb = o; o = {}; }
      if (typeof o === 'number') o = { family: o };
      o = o || {};
      const family = o.family === 'IPv4' ? 4 : o.family === 'IPv6' ? 6 : Number(o.family) || 0;
      host = host == null || host === '' ? 'localhost' : String(host);
      const literal = isIP(host);
      if (literal) {
        return process.nextTick(() => (o.all ? cb(null, [{ address: host, family: literal }]) : cb(null, host, literal)));
      }
      lf.lookup(newRequest((e, flat) => {
        if (e) return cb(notFound(e, host));
        let list = [];
        for (let i = 0; i < flat.length; i += 2) list.push({ address: flat[i], family: flat[i + 1] });
        if ((o.order || (o.verbatim === false ? 'ipv4first' : order)) === 'ipv4first') list.sort((a, b) => a.family - b.family);
        if (o.all) cb(null, list);
        else cb(null, list[0].address, list[0].family);
      }), host, family);
    }
    lookup[promisifyCustom] = (host, o) => new Promise((resolve, reject) => lookup(host, o, (e, address, family) => (e ? reject(e) : resolve(Array.isArray(address) ? address : { address, family }))));
    const unsupported = (name) => (...args) => {
      const cb = args.pop();
      const e = nodeError(Error, 'ENOTIMP', `dns.${name} is not supported by LillyFrame's node runtime`);
      if (typeof cb === 'function') process.nextTick(cb, e);
    };
    const names = ['resolve', 'resolve4', 'resolve6', 'resolveAny', 'resolveCname', 'resolveCaa', 'resolveMx', 'resolveNaptr', 'resolveNs', 'resolvePtr', 'resolveSoa', 'resolveSrv', 'resolveTxt', 'reverse', 'lookupService'];
    const dns = {
      lookup,
      setDefaultResultOrder: (o) => { order = o; },
      getDefaultResultOrder: () => order,
      getServers: () => [],
      setServers: () => {},
      ADDRCONFIG: 1024, V4MAPPED: 2048, ALL: 256,
      NODATA: 'ENODATA', FORMERR: 'EFORMERR', SERVFAIL: 'ESERVFAIL', NOTFOUND: 'ENOTFOUND', NOTIMP: 'ENOTIMP', REFUSED: 'EREFUSED',
      CONNREFUSED: 'ECONNREFUSED', TIMEOUT: 'ETIMEOUT', CANCELLED: 'ECANCELLED',
    };
    for (const n of names) dns[n] = unsupported(n);
    class Resolver { constructor() { for (const n of names) this[n] = dns[n]; } cancel() {} getServers() { return []; } setServers() {} setLocalAddress() {} }
    dns.Resolver = Resolver;
    const p = { lookup: lookup[promisifyCustom], setDefaultResultOrder: dns.setDefaultResultOrder, getDefaultResultOrder: dns.getDefaultResultOrder, getServers: () => [], setServers: () => {} };
    for (const n of names) p[n] = () => Promise.reject(nodeError(Error, 'ENOTIMP', `dns.${n} is not supported by LillyFrame's node runtime`));
    p.Resolver = class extends Resolver {};
    dns.promises = p;
    return dns;
  });
  defineBuiltin('dns/promises', () => builtin('dns').promises);

  // ---- tls, http, https: not here yet (docs/node-isolate.md). Their classes exist, for the modules that extend them;
  // a request fails as a refused connection would, asynchronously. ----

  const unsupportedRequest = (what) => nodeError(Error, 'ERR_LILYFRAME_UNSUPPORTED', `${what} is not supported by LillyFrame's node runtime yet`);
  defineBuiltin('tls', () => {
    const net = builtin('net');
    class TLSSocket extends net.Socket {
      constructor(socket, o) {
        super(o);
        this.encrypted = true;
        this.authorized = false;
        process.nextTick(() => this.destroy(unsupportedRequest('TLS')));
      }
      getPeerCertificate() { return {}; }
      getCipher() { return null; }
      getProtocol() { return null; }
    }
    class SecureContext { constructor(o) { this.context = {}; this.options = o; } }
    return {
      TLSSocket, SecureContext,
      Server: class Server extends net.Server {},
      createServer: (o, l) => new net.Server(o, l),
      connect: (...args) => {
        const s = new TLSSocket(null, {});
        if (typeof args[args.length - 1] === 'function') s.once('secureConnect', args[args.length - 1]);
        return s;
      },
      createSecureContext: (o) => new SecureContext(o),
      checkServerIdentity: () => undefined,
      getCiphers: () => [],
      rootCertificates: Object.freeze([]),
      getCACertificates: () => [],
      setDefaultCACertificates: () => {},
      DEFAULT_ECDH_CURVE: 'auto', DEFAULT_MIN_VERSION: 'TLSv1.2', DEFAULT_MAX_VERSION: 'TLSv1.3', DEFAULT_CIPHERS: '',
    };
  });
  function httpModule(https) {
    const net = builtin('net');
    const STATUS_CODES = {
      100: 'Continue', 101: 'Switching Protocols', 200: 'OK', 201: 'Created', 202: 'Accepted', 204: 'No Content', 206: 'Partial Content',
      301: 'Moved Permanently', 302: 'Found', 303: 'See Other', 304: 'Not Modified', 307: 'Temporary Redirect', 308: 'Permanent Redirect',
      400: 'Bad Request', 401: 'Unauthorized', 403: 'Forbidden', 404: 'Not Found', 405: 'Method Not Allowed', 407: 'Proxy Authentication Required',
      408: 'Request Timeout', 409: 'Conflict', 410: 'Gone', 413: 'Payload Too Large', 429: 'Too Many Requests', 500: 'Internal Server Error',
      501: 'Not Implemented', 502: 'Bad Gateway', 503: 'Service Unavailable', 504: 'Gateway Timeout',
    };
    class Agent extends EventEmitter {
      constructor(o = {}) {
        super();
        this.options = { path: null, ...o };
        this.keepAlive = !!o.keepAlive;
        this.keepAliveMsecs = o.keepAliveMsecs || 1000;
        this.maxSockets = o.maxSockets || Infinity;
        this.maxFreeSockets = o.maxFreeSockets || 256;
        this.maxTotalSockets = o.maxTotalSockets || Infinity;
        this.totalSocketCount = 0;
        this.defaultPort = https ? 443 : 80;
        this.protocol = https ? 'https:' : 'http:';
        this.requests = Object.create(null);
        this.sockets = Object.create(null);
        this.freeSockets = Object.create(null);
      }
      createConnection(o, cb) { return net.createConnection(o, cb); }
      getName(o = {}) { return `${o.host || 'localhost'}:${o.port || ''}:${o.localAddress || ''}${o.family ? ':' + o.family : ''}`; }
      addRequest(req) { process.nextTick(() => req.emit('error', unsupportedRequest(https ? 'https' : 'http'))); }
      destroy() {}
      keepSocketAlive() { return false; }
      reuseSocket() {}
    }
    class OutgoingMessage extends EventEmitter {
      constructor() { super(); this._headers = Object.create(null); this.headersSent = false; this.finished = false; this.writableEnded = false; this.destroyed = false; }
      setHeader(k, v) { this._headers[String(k).toLowerCase()] = v; return this; }
      getHeader(k) { return this._headers[String(k).toLowerCase()]; }
      getHeaders() { return { ...this._headers }; }
      getHeaderNames() { return Object.keys(this._headers); }
      hasHeader(k) { return String(k).toLowerCase() in this._headers; }
      removeHeader(k) { delete this._headers[String(k).toLowerCase()]; }
      flushHeaders() {}
      setTimeout(ms, cb) { if (cb) this.once('timeout', cb); return this; }
      write(chunk, enc, cb) { if (typeof enc === 'function') cb = enc; if (cb) process.nextTick(cb); return true; }
      end(chunk, enc, cb) { if (typeof chunk === 'function') cb = chunk; else if (typeof enc === 'function') cb = enc; this.finished = this.writableEnded = true; if (cb) process.nextTick(cb); return this; }
      destroy(e) { this.destroyed = true; if (e) process.nextTick(() => this.emit('error', e)); process.nextTick(() => this.emit('close')); return this; }
      cork() {} uncork() {}
    }
    class ClientRequest extends OutgoingMessage {
      constructor(o, cb) {
        super();
        if (typeof o === 'string' || o instanceof URL) o = builtin('url').urlToHttpOptions(new URL(String(o)));
        this.method = (o.method || 'GET').toUpperCase();
        this.path = o.path || '/';
        this.host = o.hostname || o.host || 'localhost';
        this.protocol = o.protocol || (https ? 'https:' : 'http:');
        this.agent = o.agent === undefined ? globalAgent : o.agent;
        this.aborted = false;
        this.reusedSocket = false;
        if (o.headers) for (const [k, v] of Object.entries(o.headers)) this.setHeader(k, v);
        if (cb) this.once('response', cb);
        process.nextTick(() => this.emit('error', unsupportedRequest(`${https ? 'https' : 'http'} (${this.method} ${this.protocol}//${this.host}${this.path})`)));
      }
      abort() { this.aborted = true; this.destroy(); }
      setNoDelay() {} setSocketKeepAlive() {}
    }
    class IncomingMessage extends EventEmitter {
      constructor(socket) { super(); this.socket = socket; this.headers = {}; this.rawHeaders = []; this.statusCode = null; this.statusMessage = null; this.httpVersion = '1.1'; this.complete = false; }
      setTimeout() { return this; }
      destroy() { return this; }
    }
    class ServerResponse extends OutgoingMessage {
      constructor(req) { super(); this.req = req; this.statusCode = 200; this.statusMessage = undefined; }
      writeHead(code, msg, headers) { this.statusCode = code; if (typeof msg === 'object') headers = msg; if (headers) for (const [k, v] of Object.entries(headers)) this.setHeader(k, v); return this; }
    }
    class Server extends net.Server {
      constructor(o, listener) {
        if (typeof o === 'function') { listener = o; o = {}; }
        super(o);
        if (listener) this.on('request', listener);
        this.on('connection', (s) => s.destroy(unsupportedRequest('an http server')));
        this.timeout = 0; this.keepAliveTimeout = 5000; this.headersTimeout = 60000; this.requestTimeout = 300000;
      }
      setTimeout(ms, cb) { if (cb) this.on('timeout', cb); return this; }
      closeAllConnections() {} closeIdleConnections() {}
    }
    const globalAgent = new Agent({ keepAlive: true });
    const request = (url, o, cb) => {
      if (typeof o === 'function') { cb = o; o = undefined; }
      if (typeof url === 'string' || url instanceof URL) o = { ...builtin('url').urlToHttpOptions(new URL(String(url))), ...o };
      else { cb = o; o = url; }
      return new ClientRequest(o, cb);
    };
    return {
      Agent, ClientRequest, IncomingMessage, OutgoingMessage, ServerResponse, Server, STATUS_CODES,
      METHODS: ['ACL', 'BIND', 'CHECKOUT', 'CONNECT', 'COPY', 'DELETE', 'GET', 'HEAD', 'LINK', 'LOCK', 'M-SEARCH', 'MERGE', 'MKACTIVITY', 'MKCALENDAR', 'MKCOL', 'MOVE', 'NOTIFY', 'OPTIONS', 'PATCH', 'POST', 'PROPFIND', 'PROPPATCH', 'PURGE', 'PUT', 'QUERY', 'REBIND', 'REPORT', 'SEARCH', 'SOURCE', 'SUBSCRIBE', 'TRACE', 'UNBIND', 'UNLINK', 'UNLOCK', 'UNSUBSCRIBE'],
      globalAgent,
      maxHeaderSize: 16384,
      request,
      get: (url, o, cb) => { const r = request(url, o, cb); r.end(); return r; },
      createServer: (o, l) => new Server(o, l),
      validateHeaderName: (n) => { if (!/^[\^_`a-zA-Z\-0-9!#$%&'*+.|~]+$/.test(n)) throw nodeError(TypeError, 'ERR_INVALID_HTTP_TOKEN', `Header name must be a valid HTTP token ["${n}"]`); },
      validateHeaderValue: (n, v) => { if (v === undefined) throw nodeError(TypeError, 'ERR_HTTP_INVALID_HEADER_VALUE', `Invalid value "${v}" for header "${n}"`); },
      setMaxIdleHTTPParsers: () => {},
    };
  }
  defineBuiltin('http', () => httpModule(false));
  defineBuiltin('https', () => httpModule(true));
  defineBuiltin('http2', () => ({ connect: () => { throw unsupportedRequest('http2'); }, createServer: () => { throw unsupportedRequest('http2'); }, constants: {} }));
