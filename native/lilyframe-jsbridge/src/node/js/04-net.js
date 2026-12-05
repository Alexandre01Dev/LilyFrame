
  // ---- net: sockets (unix and TCP) and servers, on the host's threads (io.rs); dns. ----

  const IPV4 = /^(25[0-5]|2[0-4]\d|1\d\d|[1-9]?\d)(\.(25[0-5]|2[0-4]\d|1\d\d|[1-9]?\d)){3}$/;
  const isIPv4 = (s) => IPV4.test(String(s));
  const isIPv6 = (s) => {
    s = String(s);
    if (!s.includes(':')) return false;
    // A zone index (`%eth0`) is none of the URL's host: cut. (With a line break after it, no address: the % stays and
    // fails the host, as the regex /%.*$/ cut it.)
    const zone = s.indexOf('%');
    if (zone >= 0) {
      if (/[\n\r\u2028\u2029]/.test(s.slice(zone))) return false;
      s = s.slice(0, zone);
    }
    try { return new URL(`http://[${s}]/`).hostname.length > 0; } catch { return false; }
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

    // A connect that failed, as Node words it: "connect ECONNREFUSED 127.0.0.1:1" with its address and port (the
    // host's error is fs-shaped), "getaddrinfo ENOTFOUND host" for a name that does not resolve.
    function connectError(e, target) {
      if (!e || typeof e !== 'object' || !target) return e;
      if (/^getaddrinfo ENOTFOUND /.test(e.message)) {
        const err = new Error(`getaddrinfo ENOTFOUND ${target.host}`);
        Object.assign(err, { errno: -3008, code: 'ENOTFOUND', syscall: 'getaddrinfo', hostname: target.host });
        return err;
      }
      if (e.syscall !== 'connect') return e;
      let address = target.path;
      let port;
      if (address === undefined) {
        const m = /^(.*):(\d+)$/.exec(e.path || '');
        address = m ? m[1] : target.host;
        port = m ? Number(m[2]) : target.port;
      }
      const err = new Error(`connect ${e.code} ${address}${port === undefined ? '' : `:${port}`}`);
      Object.assign(err, { errno: e.errno, code: e.code, syscall: 'connect', address });
      if (port !== undefined) err.port = port;
      return err;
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
            if (this._noDelay !== undefined) lf.setNoDelay(this._id, this._noDelay);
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
            this.destroy(this.connecting ? connectError(e, this._target) : e);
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
        // A path that is there (http's Agent passes path: null for TCP).
        if (o.path) {
          this._unix = true;
          this._target = { path: String(o.path) };
          lf.connect(id, String(o.path), '', 0);
        } else {
          const port = Number(o.port);
          if (!(port >= 0 && port < 65536)) throw nodeError(RangeError, 'ERR_SOCKET_BAD_PORT', `Port should be >= 0 and < 65536. Received ${o.port}.`);
          this._target = { host: o.host || 'localhost', port };
          lf.connect(id, null, o.host || 'localhost', port);
        }
        if (o.timeout) this.setTimeout(o.timeout);
        if (o.noDelay) this.setNoDelay(true);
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
        // The destroy's error first: a write's that failed before it would be the one emitted (readable-stream marks
        // it emitted), and the destroy's lost.
        cb(err);
        for (const w of this._written.splice(0)) w(err || uvError(info.errno.EPIPE, 'write'));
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
      // Before the connection is there, it is applied once it is (the host has no socket to set it on yet).
      setNoDelay(on = true) {
        if (this._unix) return this;
        if (this.connecting || this._id === 0) this._noDelay = !!on;
        else lf.setNoDelay(this._id, !!on);
        return this;
      }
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
      // Node's: ends, and is destroyed once what was written is.
      destroySoon() {
        if (this.writable) this.end();
        if (this.writableFinished) this.destroy();
        else this.once('finish', () => this.destroy());
      }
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
            if (this._o.noDelay) s.setNoDelay(true);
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
      const e = nodeError(Error, 'ENOTIMP', `dns.${name} is not supported by LilyFrame's node runtime`);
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
    for (const n of names) p[n] = () => Promise.reject(nodeError(Error, 'ENOTIMP', `dns.${n} is not supported by LilyFrame's node runtime`));
    p.Resolver = class extends Resolver {};
    dns.promises = p;
    return dns;
  });
  defineBuiltin('dns/promises', () => builtin('dns').promises);
