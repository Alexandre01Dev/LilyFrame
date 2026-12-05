
  // ---- http, https: HTTP/1.1 in JavaScript, over net and tls. A parser of its own (what llhttp is to Node), and Node's
  // classes over it, written after Node's lib/_http_*.js: what they do, in the order they do it, so that a program
  // sees the same events and the same bytes on the wire (docs/node-isolate.md). ----

  let httpShared = null;
  function httpInternals() {
    if (httpShared !== null) return httpShared;
    const net = builtin('net');
    const { Stream, Readable } = builtin('stream');

    const kOutHeaders = Symbol('kOutHeaders');
    const kNeedDrain = Symbol('kNeedDrain');
    const kCorked = Symbol('corked');
    const kHeaders = Symbol('kHeaders');
    const kHeadersDistinct = Symbol('kHeadersDistinct');
    const kHeadersCount = Symbol('kHeadersCount');
    const kTrailers = Symbol('kTrailers');
    const kTrailersDistinct = Symbol('kTrailersDistinct');
    const kTrailersCount = Symbol('kTrailersCount');
    const kError = Symbol('kError');
    const kConnections = Symbol('http.server.connections');
    const kIncomingMessage = Symbol('IncomingMessage');
    const kServerResponse = Symbol('ServerResponse');
    const kRequestOptions = Symbol('requestOptions');
    const kUniqueHeaders = Symbol('kUniqueHeaders');
    const kHighWaterMark = Symbol('kHighWaterMark');
    const nop = () => {};

    const STATUS_CODES = {
      100: 'Continue', 101: 'Switching Protocols', 102: 'Processing', 103: 'Early Hints',
      200: 'OK', 201: 'Created', 202: 'Accepted', 203: 'Non-Authoritative Information', 204: 'No Content', 205: 'Reset Content',
      206: 'Partial Content', 207: 'Multi-Status', 208: 'Already Reported', 226: 'IM Used',
      300: 'Multiple Choices', 301: 'Moved Permanently', 302: 'Found', 303: 'See Other', 304: 'Not Modified', 305: 'Use Proxy',
      307: 'Temporary Redirect', 308: 'Permanent Redirect',
      400: 'Bad Request', 401: 'Unauthorized', 402: 'Payment Required', 403: 'Forbidden', 404: 'Not Found', 405: 'Method Not Allowed',
      406: 'Not Acceptable', 407: 'Proxy Authentication Required', 408: 'Request Timeout', 409: 'Conflict', 410: 'Gone',
      411: 'Length Required', 412: 'Precondition Failed', 413: 'Payload Too Large', 414: 'URI Too Long', 415: 'Unsupported Media Type',
      416: 'Range Not Satisfiable', 417: 'Expectation Failed', 418: "I'm a Teapot", 421: 'Misdirected Request', 422: 'Unprocessable Entity',
      423: 'Locked', 424: 'Failed Dependency', 425: 'Too Early', 426: 'Upgrade Required', 428: 'Precondition Required',
      429: 'Too Many Requests', 431: 'Request Header Fields Too Large', 451: 'Unavailable For Legal Reasons',
      500: 'Internal Server Error', 501: 'Not Implemented', 502: 'Bad Gateway', 503: 'Service Unavailable', 504: 'Gateway Timeout',
      505: 'HTTP Version Not Supported', 506: 'Variant Also Negotiates', 507: 'Insufficient Storage', 508: 'Loop Detected',
      509: 'Bandwidth Limit Exceeded', 510: 'Not Extended', 511: 'Network Authentication Required',
    };
    const METHODS = ['ACL', 'BIND', 'CHECKOUT', 'CONNECT', 'COPY', 'DELETE', 'GET', 'HEAD', 'LINK', 'LOCK', 'M-SEARCH', 'MERGE',
      'MKACTIVITY', 'MKCALENDAR', 'MKCOL', 'MOVE', 'NOTIFY', 'OPTIONS', 'PATCH', 'POST', 'PROPFIND', 'PROPPATCH', 'PURGE', 'PUT',
      'QUERY', 'REBIND', 'REPORT', 'SEARCH', 'SOURCE', 'SUBSCRIBE', 'TRACE', 'UNBIND', 'UNLINK', 'UNLOCK', 'UNSUBSCRIBE'];
    const KNOWN_METHODS = new Set([...METHODS, 'PRI']);
    const METHOD_PREFIXES = [...KNOWN_METHODS];

    const TOKEN = /^[\^_`a-zA-Z\-0-9!#$%&'*+.|~]+$/;
    const INVALID_HEADER_CHAR = /[^\t\x20-\x7e\x80-\xff]/;
    const INVALID_PATH = /[\u0000- ]/;
    const RE_CONN_CLOSE = /(?:^|\W)close(?:$|\W)/i;
    const RE_TE_CHUNKED = /(?:^|\W)chunked(?:$|\W)/i;
    const CONTINUE = /(?:^|\W)100-continue(?:$|\W)/i;
    const checkIsHttpToken = (s) => TOKEN.test(s);
    const checkInvalidHeaderChar = (v) => INVALID_HEADER_CHAR.test(v);

    function validateHeaderName(name, label) {
      if (typeof name !== 'string' || !name || !checkIsHttpToken(name)) {
        throw nodeError(TypeError, 'ERR_INVALID_HTTP_TOKEN', `${label || 'Header name'} must be a valid HTTP token ["${name}"]`);
      }
    }
    function validateHeaderValue(name, value) {
      if (value === undefined) throw nodeError(TypeError, 'ERR_HTTP_INVALID_HEADER_VALUE', `Invalid value "${value}" for header "${name}"`);
      if (checkInvalidHeaderChar(value)) throw nodeError(TypeError, 'ERR_INVALID_CHAR', `Invalid character in header content ["${name}"]`);
    }
    const headersSent = (what) => nodeError(Error, 'ERR_HTTP_HEADERS_SENT', `Cannot ${what} headers after they are sent to the client`);
    const connReset = (message) => { const e = new Error(message); e.code = 'ECONNRESET'; return e; };
    const isCookieField = (s) => s.length === 6 && s.toLowerCase() === 'cookie';

    let dateCache;
    function utcDate() {
      if (!dateCache) {
        const d = new Date();
        dateCache = d.toUTCString();
        setTimeout(() => { dateCache = undefined; }, 1000 - d.getMilliseconds()).unref();
      }
      return dateCache;
    }

    // ---- The parser: one message after another on a connection, as llhttp's callbacks (onHeadersComplete answering
    // 0 for a body, 1 for none, 2 for an upgrade), its errors with llhttp's codes. ----

    const REQUEST = 1, RESPONSE = 2;
    const S_START = 0, S_HEAD = 1, S_BODY = 2, S_CHUNK_SIZE = 3, S_CHUNK_DATA = 4, S_CHUNK_END = 5, S_TRAILERS = 6, S_EOF_BODY = 7;
    const S_UPGRADED = 8, S_CLOSED = 9, S_DEAD = 10;
    const MAX_LINE = 16384;
    const parseError = (code, reason) => {
      const e = new Error(`Parse Error: ${reason}`);
      e.code = code;
      e.reason = reason;
      return e;
    };

    class HTTPParser {
      constructor(type, maxHeaderSize) {
        this.type = type;
        this.maxHeaderSize = maxHeaderSize || 16384;
        this.maxHeaderPairs = 4000;
        this.socket = null;
        this.incoming = null;
        this.outgoing = null;
        this.onIncoming = null;
        this.joinDuplicateHeaders = undefined;
        this.state = S_START;
        this.head = null;
        this.line = '';
        this.remaining = 0;
        this.crlf = 0;
        this.keepAlive = false;
        this.trailers = [];
        this.headerBytes = 0;
        this.statusCode = 0;
      }
      // Between two messages (Node's ConnectionsList idle()).
      get idle() { return this.state === S_START || this.state === S_CLOSED; }
      execute(d) {
        let i = 0;
        const n = d.length;
        try {
          while (i < n) {
            switch (this.state) {
              case S_START:
                // The empty lines before a message are skipped (RFC 9112 2.2).
                while (i < n && (d[i] === 13 || d[i] === 10)) i++;
                if (i === n) break;
                this.state = S_HEAD;
                this.head = null;
                break;
              case S_HEAD: {
                const before = this.head === null ? 0 : this.head.length;
                const all = before === 0 ? (i === 0 ? d : d.subarray(i)) : Buffer.concat([this.head, d.subarray(i)]);
                const at = all.indexOf('\r\n\r\n', Math.max(0, before - 3), 'latin1');
                if (at === -1) {
                  if (all.length > this.maxHeaderSize) throw parseError('HPE_HEADER_OVERFLOW', 'Header overflow');
                  this._checkStart(all);
                  this.head = Buffer.from(all);
                  i = n;
                  break;
                }
                if (at + 4 > this.maxHeaderSize) throw parseError('HPE_HEADER_OVERFLOW', 'Header overflow');
                i += at + 4 - before;
                this.head = null;
                const r = this._headers(all.latin1Slice ? all.latin1Slice(0, at) : all.toString('latin1', 0, at));
                if (r === 2) {
                  this.state = S_UPGRADED;
                  return i;
                }
                break;
              }
              case S_BODY: {
                const k = Math.min(this.remaining, n - i);
                if (k > 0) this._body(d.subarray(i, i + k));
                i += k;
                this.remaining -= k;
                if (this.remaining === 0) this._complete();
                break;
              }
              case S_EOF_BODY:
                this._body(i === 0 ? d : d.subarray(i));
                i = n;
                break;
              case S_CHUNK_SIZE:
              case S_TRAILERS: {
                const lf = d.indexOf(10, i);
                if (lf === -1) {
                  this.line += d.toString('latin1', i, n);
                  if (this.line.length > MAX_LINE) throw parseError(this.state === S_CHUNK_SIZE ? 'HPE_CHUNK_EXTENSIONS_OVERFLOW' : 'HPE_HEADER_OVERFLOW', this.state === S_CHUNK_SIZE ? 'Chunk extensions overflow' : 'Header overflow');
                  i = n;
                  break;
                }
                let line = this.line + d.toString('latin1', i, lf);
                this.line = '';
                i = lf + 1;
                if (!line.endsWith('\r')) throw parseError('HPE_STRICT', 'Expected CRLF');
                line = line.slice(0, -1);
                if (this.state === S_CHUNK_SIZE) {
                  const semi = line.indexOf(';');
                  const hex = semi === -1 ? line : line.slice(0, semi);
                  if (!/^[0-9a-fA-F]{1,15}$/.test(hex)) throw parseError('HPE_INVALID_CHUNK_SIZE', 'Invalid character in chunk size');
                  const size = Number.parseInt(hex, 16);
                  if (size === 0) { this.state = S_TRAILERS; this.trailers = []; this.headerBytes = 0; } else { this.remaining = size; this.state = S_CHUNK_DATA; }
                } else if (line === '') {
                  this._complete();
                } else {
                  this.headerBytes += line.length + 2;
                  if (this.headerBytes > this.maxHeaderSize) throw parseError('HPE_HEADER_OVERFLOW', 'Header overflow');
                  const c = line.indexOf(':');
                  if (c <= 0 || !TOKEN.test(line.slice(0, c))) throw parseError('HPE_INVALID_HEADER_TOKEN', 'Invalid header token');
                  this.trailers.push(line.slice(0, c), line.slice(c + 1).replace(/^[ \t]+|[ \t]+$/g, ''));
                }
                break;
              }
              case S_CHUNK_DATA: {
                const k = Math.min(this.remaining, n - i);
                this._body(d.subarray(i, i + k));
                i += k;
                this.remaining -= k;
                if (this.remaining === 0) { this.state = S_CHUNK_END; this.crlf = 0; }
                break;
              }
              case S_CHUNK_END:
                if (d[i] !== (this.crlf === 0 ? 13 : 10)) throw parseError('HPE_STRICT', 'Expected LF after chunk data');
                i++;
                if (++this.crlf === 2) this.state = S_CHUNK_SIZE;
                break;
              case S_UPGRADED:
                return i;
              case S_CLOSED:
                // Data after a message that closes the connection: dropped.
                i = n;
                break;
              default:
                return parseError('HPE_CLOSED_CONNECTION', 'Data after `Connection: close`');
            }
          }
        } catch (e) {
          if (e && typeof e.code === 'string' && e.code.startsWith('HPE_')) {
            this.state = S_DEAD;
            e.bytesParsed = i;
            return e;
          }
          throw e;
        }
        return n;
      }
      // What llhttp rejects at its first bytes, before a line is whole: a start no method begins (a TLS hello sent to
      // a plain server), a response not begun by 'HTTP/'. Waiting for the line would wait for ever.
      _checkStart(all) {
        const s = all.toString('latin1', 0, Math.min(all.length, 24));
        if (this.type === REQUEST) {
          const word = /^[^ \r\n]*/.exec(s)[0];
          const whole = word.length < s.length;
          if (whole ? !KNOWN_METHODS.has(word) : !METHOD_PREFIXES.some((m) => m.startsWith(word))) {
            throw parseError('HPE_INVALID_METHOD', 'Invalid method encountered');
          }
        } else if (!'HTTP/'.startsWith(s.slice(0, 5))) {
          throw parseError('HPE_INVALID_CONSTANT', 'Expected HTTP/');
        }
      }
      _headers(text) {
        const lines = text.split('\r\n');
        const first = lines[0];
        let method, url, statusCode = 0, statusMessage = '', major, minor;
        if (this.type === REQUEST) {
          const m = /^([^ ]+) ([^ ]+) HTTP\/(\d)\.(\d)$/.exec(first);
          if (!m) {
            const method = first.split(' ', 1)[0];
            if (!KNOWN_METHODS.has(method)) throw parseError('HPE_INVALID_METHOD', 'Invalid method encountered');
            if (!/ HTTP\/\d\.\d$/.test(first)) throw parseError('HPE_INVALID_CONSTANT', 'Expected HTTP/');
            throw parseError('HPE_INVALID_URL', 'Invalid URL');
          }
          if (!KNOWN_METHODS.has(m[1])) throw parseError('HPE_INVALID_METHOD', 'Invalid method encountered');
          method = m[1];
          url = m[2];
          major = +m[3];
          minor = +m[4];
        } else {
          const m = /^HTTP\/(\d)\.(\d) (\d{3})(?: (.*))?$/.exec(first);
          if (!m) {
            if (!first.startsWith('HTTP/')) throw parseError('HPE_INVALID_CONSTANT', 'Expected HTTP/');
            if (!/^HTTP\/\d\.\d /.test(first)) throw parseError('HPE_INVALID_VERSION', 'Invalid HTTP version');
            throw parseError('HPE_INVALID_STATUS', 'Invalid status code');
          }
          major = +m[1];
          minor = +m[2];
          statusCode = +m[3];
          statusMessage = m[4] || '';
        }
        const raw = [];
        let length = -1, chunked = false, te = false, close = false, keepAlive = false, connUpgrade = false, hasUpgrade = false;
        for (let k = 1; k < lines.length; k++) {
          const line = lines[k];
          const c = line.indexOf(':');
          if (c <= 0) throw parseError('HPE_INVALID_HEADER_TOKEN', 'Invalid header token');
          const name = line.slice(0, c);
          if (!TOKEN.test(name)) throw parseError('HPE_INVALID_HEADER_TOKEN', 'Invalid header token');
          const value = line.slice(c + 1).replace(/^[ \t]+|[ \t]+$/g, '');
          if (/[\x00-\x08\x0a-\x1f\x7f]/.test(value)) throw parseError('HPE_INVALID_HEADER_TOKEN', 'Invalid header value char');
          raw.push(name, value);
          switch (name.length) {
            case 14:
              if (name.toLowerCase() === 'content-length') {
                if (!/^\d+$/.test(value)) throw parseError('HPE_INVALID_CONTENT_LENGTH', 'Invalid character in Content-Length');
                if (length !== -1 && length !== +value) throw parseError('HPE_UNEXPECTED_CONTENT_LENGTH', 'Duplicate Content-Length');
                length = +value;
              }
              break;
            case 17:
              if (name.toLowerCase() === 'transfer-encoding') {
                te = true;
                chunked = /(?:^|,)[ \t]*chunked[ \t]*$/i.test(value);
              }
              break;
            case 10:
              if (name.toLowerCase() === 'connection') {
                for (const t of value.split(',')) {
                  const v = t.trim().toLowerCase();
                  if (v === 'close') close = true;
                  else if (v === 'keep-alive') keepAlive = true;
                  else if (v === 'upgrade') connUpgrade = true;
                }
              }
              break;
            case 7:
              if (name.toLowerCase() === 'upgrade') hasUpgrade = true;
              break;
          }
        }
        if (te && length !== -1) throw parseError('HPE_UNEXPECTED_CONTENT_LENGTH', "Content-Length can't be present with Transfer-Encoding");
        if (te && !chunked && this.type === REQUEST) throw parseError('HPE_INVALID_TRANSFER_ENCODING', 'Request has invalid `Transfer-Encoding`');
        let shouldKeepAlive = major > 1 || (major === 1 && minor >= 1) ? !close : keepAlive;
        const upgrade = this.type === REQUEST ? (hasUpgrade && connUpgrade) || method === 'CONNECT' : statusCode === 101;
        // How the body is delimited; a response without a length runs until the connection ends.
        let body;
        if (this.type === RESPONSE && ((statusCode >= 100 && statusCode < 200) || statusCode === 204 || statusCode === 304)) body = 'none';
        else if (chunked) body = 'chunked';
        else if (length !== -1) body = length === 0 ? 'none' : 'length';
        else if (te || this.type === RESPONSE) body = 'eof';
        else body = 'none';
        if (body === 'eof') shouldKeepAlive = false;
        this.statusCode = statusCode;
        this.keepAlive = shouldKeepAlive;
        const r = this._onHeadersComplete(major, minor, raw, method, url, statusCode, statusMessage, upgrade, shouldKeepAlive);
        if (this.state === S_DEAD) return 0;
        if (r === 2) {
          this._complete(true);
          return 2;
        }
        if (r === 1 || body === 'none') this._complete();
        else if (body === 'length') { this.remaining = length; this.state = S_BODY; }
        else if (body === 'chunked') { this.state = S_CHUNK_SIZE; this.line = ''; }
        else this.state = S_EOF_BODY;
        return r;
      }
      _onHeadersComplete(major, minor, raw, method, url, statusCode, statusMessage, upgrade, shouldKeepAlive) {
        const socket = this.socket;
        const Incoming = (socket && socket.server && socket.server[kIncomingMessage]) || IncomingMessage;
        const incoming = this.incoming = new Incoming(socket);
        incoming.httpVersionMajor = major;
        incoming.httpVersionMinor = minor;
        incoming.httpVersion = `${major}.${minor}`;
        incoming.joinDuplicateHeaders = (socket && socket.server && socket.server.joinDuplicateHeaders) || this.joinDuplicateHeaders;
        incoming.url = url === undefined ? '' : url;
        incoming.upgrade = upgrade;
        let n = raw.length;
        if (this.maxHeaderPairs > 0) n = Math.min(n, this.maxHeaderPairs);
        incoming._addHeaderLines(raw, n);
        if (this.type === REQUEST) incoming.method = method;
        else { incoming.statusCode = statusCode; incoming.statusMessage = statusMessage; }
        return this.onIncoming ? this.onIncoming(incoming, shouldKeepAlive) : 0;
      }
      _body(b) {
        const stream = this.incoming;
        if (stream === null || stream === undefined) return;
        if (!stream._dumped) {
          if (!stream.push(b)) readStop(this.socket);
        }
      }
      _complete(upgraded) {
        const stream = this.incoming;
        if (stream !== null && stream !== undefined) {
          stream.complete = true;
          if (this.trailers.length) { stream._addHeaderLines(this.trailers, this.trailers.length); this.trailers = []; }
          stream.push(null);
        }
        if (upgraded) return;
        // The next message: after an informational response, or on a connection kept alive.
        const informational = this.type === RESPONSE && this.statusCode >= 100 && this.statusCode < 200 && this.statusCode !== 101;
        if (this.state !== S_DEAD) this.state = informational || this.keepAlive ? S_START : S_CLOSED;
        readStart(this.socket);
      }
      // The connection's end: a body that ran until it is complete; a message cut short is an error.
      finish() {
        if (this.state === S_EOF_BODY) { this._complete(); this.state = S_CLOSED; return undefined; }
        if (this.state === S_START || this.state === S_CLOSED || this.state === S_UPGRADED || this.state === S_DEAD) return undefined;
        this.state = S_DEAD;
        return parseError('HPE_INVALID_EOF_STATE', 'Invalid EOF state');
      }
      free() {
        this.state = S_DEAD;
        this.socket = null;
        this.incoming = null;
        this.outgoing = null;
        this.onIncoming = null;
        this.head = null;
      }
    }
    function freeParser(parser, req, socket) {
      if (parser) parser.free();
      if (req) req.parser = null;
      if (socket) socket.parser = null;
    }
    function readStart(socket) {
      if (socket && !socket._paused && socket.readable) socket.resume();
    }
    function readStop(socket) {
      if (socket) socket.pause();
    }

    // ---- IncomingMessage (_http_incoming.js) ----

    // Node's matchKnownFields: the headers whose repeats are dropped, set-cookie as an array, cookie joined by '; ',
    // the others by ', '.
    const DROP_DUPLICATES = new Set(['content-type', 'content-length', 'user-agent', 'referer', 'host', 'authorization',
      'proxy-authorization', 'if-modified-since', 'if-unmodified-since', 'from', 'location', 'max-forwards', 'retry-after',
      'etag', 'last-modified', 'server', 'age', 'expires']);

    class IncomingMessage extends Readable {
      constructor(socket) {
        super({ autoDestroy: true, emitClose: true, highWaterMark: socket && socket.readableHighWaterMark });
        this._readableState.readingMore = true;
        this.socket = socket;
        this.httpVersionMajor = null;
        this.httpVersionMinor = null;
        this.httpVersion = null;
        this.complete = false;
        this[kHeaders] = null;
        this[kHeadersCount] = 0;
        this.rawHeaders = [];
        this[kTrailers] = null;
        this[kTrailersCount] = 0;
        this.rawTrailers = [];
        this.joinDuplicateHeaders = false;
        this.aborted = false;
        this.upgrade = null;
        this.url = '';
        this.method = null;
        this.statusCode = null;
        this.statusMessage = null;
        this.client = socket;
        this._consuming = false;
        this._dumped = false;
      }
      get connection() { return this.socket; }
      set connection(v) { this.socket = v; }
      get headers() {
        if (!this[kHeaders]) {
          this[kHeaders] = {};
          const src = this.rawHeaders;
          for (let n = 0; n < this[kHeadersCount]; n += 2) this._addHeaderLine(src[n], src[n + 1], this[kHeaders]);
        }
        return this[kHeaders];
      }
      set headers(v) { this[kHeaders] = v; }
      get headersDistinct() {
        if (!this[kHeadersDistinct]) {
          this[kHeadersDistinct] = {};
          const src = this.rawHeaders;
          for (let n = 0; n < this[kHeadersCount]; n += 2) this._addHeaderLineDistinct(src[n], src[n + 1], this[kHeadersDistinct]);
        }
        return this[kHeadersDistinct];
      }
      set headersDistinct(v) { this[kHeadersDistinct] = v; }
      get trailers() {
        if (!this[kTrailers]) {
          this[kTrailers] = {};
          const src = this.rawTrailers;
          for (let n = 0; n < this[kTrailersCount]; n += 2) this._addHeaderLine(src[n], src[n + 1], this[kTrailers]);
        }
        return this[kTrailers];
      }
      set trailers(v) { this[kTrailers] = v; }
      get trailersDistinct() {
        if (!this[kTrailersDistinct]) {
          this[kTrailersDistinct] = {};
          const src = this.rawTrailers;
          for (let n = 0; n < this[kTrailersCount]; n += 2) this._addHeaderLineDistinct(src[n], src[n + 1], this[kTrailersDistinct]);
        }
        return this[kTrailersDistinct];
      }
      set trailersDistinct(v) { this[kTrailersDistinct] = v; }
      setTimeout(ms, cb) {
        if (cb) this.on('timeout', cb);
        if (this.socket) this.socket.setTimeout(ms);
        return this;
      }
      // The parser fills the buffer itself (push); reading only lets the socket flow again.
      _read() {
        if (!this._consuming) {
          this._readableState.readingMore = false;
          this._consuming = true;
        }
        if (this.socket && this.socket.readable) readStart(this.socket);
      }
      _destroy(err, cb) {
        if (!this.readableEnded || !this.complete) {
          this.aborted = true;
          this.emit('aborted');
        }
        const onError = (e) => {
          // As Node's: an error is only emitted when something listens for it.
          if (this.listenerCount('error') === 0) cb();
          else cb(e);
        };
        if (this.socket && !this.socket.destroyed && this.aborted) {
          this.socket.destroy(err);
          const socket = this.socket;
          const done = (e) => {
            socket.removeListener('close', onClose);
            process.nextTick(onError, e || err);
          };
          const onClose = () => done(null);
          socket.once('close', onClose);
        } else {
          process.nextTick(onError, err);
        }
      }
      _addHeaderLines(headers, n) {
        if (headers && headers.length) {
          let dest;
          if (this.complete) {
            this.rawTrailers = headers;
            this[kTrailersCount] = n;
            dest = this[kTrailers];
          } else {
            this.rawHeaders = headers;
            this[kHeadersCount] = n;
            dest = this[kHeaders];
          }
          if (dest) for (let i = 0; i < n; i += 2) this._addHeaderLine(headers[i], headers[i + 1], dest);
        }
      }
      _addHeaderLine(field, value, dest) {
        field = field.toLowerCase();
        if (field === 'set-cookie') {
          if (dest['set-cookie'] !== undefined) dest['set-cookie'].push(value);
          else dest['set-cookie'] = [value];
        } else if (field === 'cookie') {
          if (typeof dest[field] === 'string') dest[field] += '; ' + value;
          else dest[field] = value;
        } else if (DROP_DUPLICATES.has(field)) {
          if (this.joinDuplicateHeaders) {
            if (dest[field] === undefined) dest[field] = value;
            else dest[field] += ', ' + value;
          } else if (dest[field] === undefined) {
            dest[field] = value;
          }
        } else if (typeof dest[field] === 'string') {
          dest[field] += ', ' + value;
        } else {
          dest[field] = value;
        }
      }
      _addHeaderLineDistinct(field, value, dest) {
        field = field.toLowerCase();
        if (!dest[field]) dest[field] = [value];
        else dest[field].push(value);
      }
      // What nobody reads is read into nothing, so that the connection goes on.
      _dump() {
        if (!this._dumped) {
          this._dumped = true;
          this.removeAllListeners('data');
          this.resume();
        }
      }
    }

    // ---- OutgoingMessage (_http_outgoing.js): a legacy Stream, writing to its socket once it has one ----

    const HIGH_WATER_MARK = 16384;
    class OutgoingMessage extends Stream {
      constructor(options) {
        super();
        this.outputData = [];
        this.outputSize = 0;
        this.writable = true;
        this.destroyed = false;
        this._last = false;
        this.chunkedEncoding = false;
        this.shouldKeepAlive = true;
        this.maxRequestsOnConnectionReached = false;
        this._defaultKeepAlive = true;
        this.useChunkedEncodingByDefault = true;
        this.sendDate = false;
        this._removedConnection = false;
        this._removedContLen = false;
        this._removedTE = false;
        this.strictContentLength = false;
        this._contentLength = null;
        this._hasBody = true;
        this._trailer = '';
        this[kNeedDrain] = false;
        this.finished = false;
        this._headerSent = false;
        this[kCorked] = 0;
        this._closed = false;
        this.socket = null;
        this._header = null;
        this[kOutHeaders] = null;
        this._keepAliveTimeout = 0;
        this._onPendingData = nop;
        this[kHighWaterMark] = (options && options.highWaterMark) || HIGH_WATER_MARK;
        this.errored = null;
      }
      get writableFinished() { return this.finished && this.outputSize === 0 && (!this.socket || this.socket.writableLength === 0); }
      get writableObjectMode() { return false; }
      get writableLength() { return this.outputSize + (this.socket ? this.socket.writableLength : 0); }
      get writableHighWaterMark() { return this.socket ? this.socket.writableHighWaterMark : this[kHighWaterMark]; }
      get writableCorked() { return this.socket ? this.socket.writableCorked : this[kCorked]; }
      get writableEnded() { return this.finished; }
      get writableNeedDrain() { return !this.destroyed && !this.finished && this[kNeedDrain]; }
      get connection() { return this.socket; }
      set connection(v) { this.socket = v; }
      get headersSent() { return !!this._header; }
      get closed() { return this._closed; }
      get _headers() { return this.getHeaders(); }
      set _headers(v) {
        if (v == null) { this[kOutHeaders] = null; return; }
        const headers = this[kOutHeaders] = Object.create(null);
        for (const k of Object.keys(v)) headers[k.toLowerCase()] = [k, v[k]];
      }
      cork() {
        if (this.socket) this.socket.cork();
        else this[kCorked]++;
      }
      uncork() {
        if (this.socket) this.socket.uncork();
        else if (this[kCorked]) this[kCorked]--;
      }
      setTimeout(ms, cb) {
        if (cb) this.on('timeout', cb);
        if (!this.socket) this.once('socket', (socket) => socket.setTimeout(ms));
        else this.socket.setTimeout(ms);
        return this;
      }
      destroy(error) {
        if (this.destroyed) return this;
        this.destroyed = true;
        this.errored = error;
        if (this.socket) this.socket.destroy(error);
        else this.once('socket', (socket) => socket.destroy(error));
        return this;
      }
      // The header and the first chunk in one write.
      _send(data, encoding, callback, byteLength) {
        if (!this._headerSent && this._header !== null) {
          if (typeof data === 'string' && (encoding === 'utf8' || encoding === 'latin1' || !encoding)) {
            data = this._header + data;
          } else {
            const header = this._header;
            this.outputData.unshift({ data: header, encoding: 'latin1', callback: null });
            this.outputSize += header.length;
            this._onPendingData(header.length);
          }
          this._headerSent = true;
        }
        return this._writeRaw(data, encoding, callback, byteLength);
      }
      _writeRaw(data, encoding, callback) {
        const conn = this.socket;
        if (conn && conn.destroyed) return false;
        if (typeof encoding === 'function') { callback = encoding; encoding = null; }
        if (conn && conn._httpMessage === this && conn.writable) {
          if (this.outputData.length) this._flushOutput(conn);
          return conn.write(data, encoding, callback);
        }
        this.outputData.push({ data, encoding, callback });
        this.outputSize += data.length;
        this._onPendingData(data.length);
        return this.outputSize < this[kHighWaterMark];
      }
      _storeHeader(firstLine, headers) {
        const state = { connection: false, contLen: false, te: false, date: false, expect: false, trailer: false, header: firstLine };
        if (headers) {
          if (headers === this[kOutHeaders]) {
            for (const key in headers) {
              const entry = headers[key];
              processHeader(this, state, entry[0], entry[1], false);
            }
          } else if (Array.isArray(headers)) {
            if (headers.length && Array.isArray(headers[0])) {
              for (const entry of headers) processHeader(this, state, entry[0], entry[1], true);
            } else {
              if (headers.length % 2 !== 0) throw nodeError(TypeError, 'ERR_INVALID_ARG_VALUE', `The argument 'headers' is invalid. Received ${headers}`);
              for (let n = 0; n < headers.length; n += 2) processHeader(this, state, headers[n], headers[n + 1], true);
            }
          } else {
            for (const key in headers) {
              if (Object.prototype.hasOwnProperty.call(headers, key)) processHeader(this, state, key, headers[key], true);
            }
          }
        }
        let { header } = state;
        if (this.sendDate && !state.date) header += 'Date: ' + utcDate() + '\r\n';
        if (this.chunkedEncoding && (this.statusCode === 204 || this.statusCode === 304)) {
          this.chunkedEncoding = false;
          this.shouldKeepAlive = false;
        }
        if (this._removedConnection) {
          this._last = !this.shouldKeepAlive;
        } else if (!state.connection) {
          const shouldSendKeepAlive = this.shouldKeepAlive && (state.contLen || this.useChunkedEncodingByDefault || this.agent);
          if (shouldSendKeepAlive && this.maxRequestsOnConnectionReached) {
            header += 'Connection: close\r\n';
          } else if (shouldSendKeepAlive) {
            header += 'Connection: keep-alive\r\n';
            if (this._keepAliveTimeout && this._defaultKeepAlive) {
              const timeoutSeconds = Math.floor(this._keepAliveTimeout / 1000);
              let max = '';
              if (~~this._maxRequestsPerSocket > 0) max = `, max=${this._maxRequestsPerSocket}`;
              header += `Keep-Alive: timeout=${timeoutSeconds}${max}\r\n`;
            }
          } else {
            this._last = true;
            header += 'Connection: close\r\n';
          }
        }
        if (!state.contLen && !state.te) {
          if (!this._hasBody) {
            this.chunkedEncoding = false;
          } else if (!this.useChunkedEncodingByDefault) {
            this._last = true;
          } else if (!state.trailer && !this._removedContLen && typeof this._contentLength === 'number') {
            header += 'Content-Length: ' + this._contentLength + '\r\n';
          } else if (!this._removedTE) {
            header += 'Transfer-Encoding: chunked\r\n';
            this.chunkedEncoding = true;
          } else {
            this._last = true;
          }
        }
        if (this.chunkedEncoding !== true && state.trailer) {
          throw nodeError(TypeError, 'ERR_HTTP_TRAILER_INVALID', 'Trailers are invalid with this transfer encoding');
        }
        this._header = header + '\r\n';
        this._headerSent = false;
        if (state.expect) this._send('');
      }
      setHeader(name, value) {
        if (this._header) throw headersSent('set');
        validateHeaderName(name);
        validateHeaderValue(name, value);
        let headers = this[kOutHeaders];
        if (headers === null) this[kOutHeaders] = headers = Object.create(null);
        headers[name.toLowerCase()] = [name, value];
        return this;
      }
      setHeaders(headers) {
        if (this._header) throw headersSent('set');
        if (!headers || Array.isArray(headers) || typeof headers.keys !== 'function' || typeof headers.get !== 'function') {
          throw invalidArgType('headers', 'an instance of Headers or Map', headers);
        }
        const cookies = [];
        for (const [key, value] of headers) {
          if (key === 'set-cookie') {
            if (Array.isArray(value)) cookies.push(...value);
            else cookies.push(value);
            continue;
          }
          this.setHeader(key, value);
        }
        if (cookies.length) this.setHeader('set-cookie', cookies);
        return this;
      }
      appendHeader(name, value) {
        if (this._header) throw headersSent('append');
        validateHeaderName(name);
        validateHeaderValue(name, value);
        const field = name.toLowerCase();
        const headers = this[kOutHeaders];
        if (headers === null || !headers[field]) return this.setHeader(name, value);
        if (!Array.isArray(headers[field][1])) headers[field][1] = [headers[field][1]];
        const existing = headers[field][1];
        if (Array.isArray(value)) for (const v of value) existing.push(v);
        else existing.push(value);
        return this;
      }
      getHeader(name) {
        if (typeof name !== 'string') throw invalidArgType('name', 'of type string', name);
        const headers = this[kOutHeaders];
        if (headers === null) return undefined;
        const entry = headers[name.toLowerCase()];
        return entry && entry[1];
      }
      getHeaderNames() { return this[kOutHeaders] !== null ? Object.keys(this[kOutHeaders]) : []; }
      getRawHeaderNames() {
        const headers = this[kOutHeaders];
        if (headers === null) return [];
        return Object.values(headers).map((e) => e[0]);
      }
      getHeaders() {
        const headers = this[kOutHeaders];
        const ret = Object.create(null);
        if (headers) for (const key of Object.keys(headers)) ret[key] = headers[key][1];
        return ret;
      }
      hasHeader(name) {
        if (typeof name !== 'string') throw invalidArgType('name', 'of type string', name);
        return this[kOutHeaders] !== null && !!this[kOutHeaders][name.toLowerCase()];
      }
      removeHeader(name) {
        if (typeof name !== 'string') throw invalidArgType('name', 'of type string', name);
        if (this._header) throw headersSent('remove');
        const key = name.toLowerCase();
        switch (key) {
          case 'connection': this._removedConnection = true; break;
          case 'content-length': this._removedContLen = true; break;
          case 'transfer-encoding': this._removedTE = true; break;
          case 'date': this.sendDate = false; break;
        }
        if (this[kOutHeaders] !== null) delete this[kOutHeaders][key];
      }
      _implicitHeader() {
        throw nodeError(Error, 'ERR_METHOD_NOT_IMPLEMENTED', 'The _implicitHeader() method is not implemented');
      }
      write(chunk, encoding, callback) {
        if (typeof encoding === 'function') { callback = encoding; encoding = null; }
        const ret = writeChunk(this, chunk, encoding, callback, false);
        if (!ret) this[kNeedDrain] = true;
        return ret;
      }
      addTrailers(headers) {
        this._trailer = '';
        const keys = Object.keys(headers);
        const isArray = Array.isArray(headers);
        for (let i = 0; i < keys.length; i++) {
          let field, value;
          const key = keys[i];
          if (isArray) { field = headers[key][0]; value = headers[key][1]; } else { field = key; value = headers[key]; }
          validateHeaderName(field, 'Trailer name');
          if (Array.isArray(value) && value.length > 1 && (!this[kUniqueHeaders] || !this[kUniqueHeaders].has(field.toLowerCase()))) {
            for (const v of value) {
              if (checkInvalidHeaderChar(v)) throw nodeError(TypeError, 'ERR_INVALID_CHAR', `Invalid character in trailer content ["${field}"]`);
              this._trailer += field + ': ' + v + '\r\n';
            }
          } else {
            if (Array.isArray(value)) value = value.join('; ');
            if (checkInvalidHeaderChar(value)) throw nodeError(TypeError, 'ERR_INVALID_CHAR', `Invalid character in trailer content ["${field}"]`);
            this._trailer += field + ': ' + value + '\r\n';
          }
        }
      }
      end(chunk, encoding, callback) {
        if (typeof chunk === 'function') { callback = chunk; chunk = null; encoding = null; }
        else if (typeof encoding === 'function') { callback = encoding; encoding = null; }
        if (chunk) {
          if (this.finished) {
            onWriteError(this, nodeError(Error, 'ERR_STREAM_WRITE_AFTER_END', 'write after end'), typeof callback !== 'function' ? nop : callback);
            return this;
          }
          if (this.socket) this.socket.cork();
          writeChunk(this, chunk, encoding, null, true);
        } else if (this.finished) {
          if (typeof callback === 'function') {
            if (!this.writableFinished) this.on('finish', callback);
            else callback(nodeError(Error, 'ERR_STREAM_ALREADY_FINISHED', 'Cannot call end after a stream was finished'));
          }
          return this;
        } else if (!this._header) {
          if (this.socket) this.socket.cork();
          this._contentLength = 0;
          this._implicitHeader();
        }
        if (typeof callback === 'function') this.once('finish', callback);
        const finish = () => {
          if (this.socket && this.socket._hadError) return;
          this.emit('finish');
        };
        if (this._hasBody && this.chunkedEncoding) {
          this._send('0\r\n' + this._trailer + '\r\n', 'latin1', finish);
        } else if (!this._headerSent || this.writableLength || chunk) {
          this._send('', 'latin1', finish);
        } else {
          process.nextTick(finish);
        }
        if (this.socket) {
          this.socket._writableState.corked = 1;
          this.socket.uncork();
        }
        this[kCorked] = 1;
        this.uncork();
        this.finished = true;
        if (this.outputData.length === 0 && this.socket && this.socket._httpMessage === this) this._finish();
        return this;
      }
      _finish() { this.emit('prefinish'); }
      // Once a socket is assigned: what was written before goes to it.
      _flush() {
        const socket = this.socket;
        if (socket && socket.writable) {
          const ret = this._flushOutput(socket);
          if (this.finished) this._finish();
          else if (ret && this[kNeedDrain]) { this[kNeedDrain] = false; this.emit('drain'); }
        }
      }
      _flushOutput(socket) {
        while (this[kCorked]) { this[kCorked]--; socket.cork(); }
        const outputLength = this.outputData.length;
        if (outputLength <= 0) return undefined;
        const outputData = this.outputData;
        socket.cork();
        let ret;
        for (let i = 0; i < outputLength; i++) {
          const { data, encoding, callback } = outputData[i];
          outputData[i].data = null;
          ret = socket.write(data, encoding, callback);
        }
        socket.uncork();
        this.outputData = [];
        this._onPendingData(-this.outputSize);
        this.outputSize = 0;
        return ret;
      }
      flushHeaders() {
        if (!this._header) this._implicitHeader();
        this._send('');
      }
      pipe() { this.emit('error', nodeError(Error, 'ERR_STREAM_CANNOT_PIPE', 'Cannot pipe, not readable')); }
    }
    function processHeader(self, state, key, value, validate) {
      if (validate) validateHeaderName(key);
      if (Array.isArray(value)) {
        if ((value.length < 2 || !isCookieField(key)) && (!self[kUniqueHeaders] || !self[kUniqueHeaders].has(key.toLowerCase()))) {
          for (let i = 0; i < value.length; i++) storeHeader(self, state, key, value[i], validate);
          return;
        }
        value = value.join('; ');
      }
      storeHeader(self, state, key, value, validate);
    }
    function storeHeader(self, state, key, value, validate) {
      if (validate) validateHeaderValue(key, value);
      state.header += key + ': ' + value + '\r\n';
      matchHeader(self, state, key, value);
    }
    function matchHeader(self, state, field, value) {
      if (field.length < 4 || field.length > 17) return;
      field = field.toLowerCase();
      switch (field) {
        case 'connection':
          state.connection = true;
          self._removedConnection = false;
          if (RE_CONN_CLOSE.test(value)) self._last = true;
          else self.shouldKeepAlive = true;
          break;
        case 'transfer-encoding':
          state.te = true;
          self._removedTE = false;
          if (RE_TE_CHUNKED.test(value)) self.chunkedEncoding = true;
          break;
        case 'content-length':
          state.contLen = true;
          self._contentLength = +value;
          self._removedContLen = false;
          break;
        case 'date':
        case 'expect':
        case 'trailer':
          state[field] = true;
          break;
        case 'keep-alive':
          self._defaultKeepAlive = false;
          break;
      }
    }
    function onWriteError(msg, err, callback) {
      if (msg.destroyed) return;
      process.nextTick(() => {
        callback(err);
        if (msg.listenerCount('error') > 0) msg.emit('error', err);
        else process.nextTick(() => { throw err; });
      });
    }
    function writeChunk(msg, chunk, encoding, callback, fromEnd) {
      if (typeof callback !== 'function') callback = nop;
      if (chunk === null) throw nodeError(TypeError, 'ERR_STREAM_NULL_VALUES', 'May not write null values to stream');
      if (typeof chunk !== 'string' && !(chunk instanceof Uint8Array)) {
        throw invalidArgType('chunk', 'of type string or an instance of Buffer or Uint8Array', chunk);
      }
      let err;
      if (msg.finished) err = nodeError(Error, 'ERR_STREAM_WRITE_AFTER_END', 'write after end');
      else if (msg.destroyed) err = nodeError(Error, 'ERR_STREAM_DESTROYED', 'Cannot call write after a stream was destroyed');
      if (err) {
        if (!msg.destroyed) onWriteError(msg, err, callback);
        else process.nextTick(callback, err);
        return false;
      }
      let len;
      if (!msg._header) {
        if (fromEnd) {
          len = typeof chunk === 'string' ? Buffer.byteLength(chunk, encoding) : chunk.byteLength;
          msg._contentLength = len;
        }
        msg._implicitHeader();
      }
      if (!msg._hasBody) {
        process.nextTick(callback);
        return true;
      }
      if (!fromEnd && msg.socket && !msg.socket.writableCorked) {
        msg.socket.cork();
        const socket = msg.socket;
        process.nextTick(() => socket.uncork());
      }
      let ret;
      if (msg.chunkedEncoding && chunk.length !== 0) {
        if (len === undefined) len = typeof chunk === 'string' ? Buffer.byteLength(chunk, encoding) : chunk.byteLength;
        msg._send(len.toString(16), 'latin1', null);
        msg._send('\r\n', null, null);
        msg._send(chunk, encoding, null, len);
        ret = msg._send('\r\n', null, callback);
      } else {
        ret = msg._send(chunk, encoding, callback, len);
      }
      return ret;
    }

    // ---- ServerResponse and the server (_http_server.js) ----

    class ServerResponse extends OutgoingMessage {
      constructor(req, options) {
        super(options);
        if (req.method === 'HEAD') this._hasBody = false;
        this.req = req;
        this.sendDate = true;
        this._sent100 = false;
        this._expect_continue = false;
        this.statusCode = 200;
        this.statusMessage = undefined;
        if (req.httpVersionMajor < 1 || req.httpVersionMinor < 1) {
          this.useChunkedEncodingByDefault = RE_TE_CHUNKED.test(req.headers.te);
          this.shouldKeepAlive = false;
        }
      }
      _finish() { super._finish(); }
      assignSocket(socket) {
        if (socket._httpMessage) throw nodeError(Error, 'ERR_HTTP_SOCKET_ASSIGNED', 'ServerResponse has an already assigned socket');
        socket._httpMessage = this;
        socket.on('close', onServerResponseClose);
        this.socket = socket;
        this.emit('socket', socket);
        this._flush();
      }
      detachSocket(socket) {
        socket.removeListener('close', onServerResponseClose);
        socket._httpMessage = null;
        this.socket = null;
      }
      writeContinue(cb) {
        this._writeRaw('HTTP/1.1 100 Continue\r\n\r\n', 'ascii', cb);
        this._sent100 = true;
      }
      writeProcessing(cb) { this._writeRaw('HTTP/1.1 102 Processing\r\n\r\n', 'ascii', cb); }
      writeEarlyHints(hints, cb) {
        let head = 'HTTP/1.1 103 Early Hints\r\n';
        if (hints.link === null || hints.link === undefined) return;
        const link = Array.isArray(hints.link) ? hints.link.join(', ') : hints.link;
        head += 'Link: ' + link + '\r\n';
        for (const key of Object.keys(hints)) if (key !== 'link') head += key + ': ' + hints[key] + '\r\n';
        head += '\r\n';
        this._writeRaw(head, 'ascii', cb);
      }
      _implicitHeader() { this.writeHead(this.statusCode); }
      writeHead(statusCode, reason, obj) {
        if (this._header) throw headersSent('write');
        const original = statusCode;
        statusCode |= 0;
        if (statusCode < 100 || statusCode > 999) throw nodeError(RangeError, 'ERR_HTTP_INVALID_STATUS_CODE', `Invalid status code: ${original}`);
        if (typeof reason === 'string') {
          this.statusMessage = reason;
        } else {
          this.statusMessage ||= STATUS_CODES[statusCode] || 'unknown';
          obj ??= reason;
        }
        this.statusCode = statusCode;
        let headers;
        if (this[kOutHeaders]) {
          if (Array.isArray(obj)) {
            if (obj.length % 2 !== 0) throw nodeError(TypeError, 'ERR_INVALID_ARG_VALUE', `The argument 'headers' is invalid. Received ${obj}`);
            for (let n = 0; n < obj.length; n += 2) this.removeHeader(obj[n]);
            for (let n = 0; n < obj.length; n += 2) if (obj[n]) this.appendHeader(obj[n], obj[n + 1]);
          } else if (obj) {
            for (const k of Object.keys(obj)) if (k) this.setHeader(k, obj[k]);
          }
          headers = this[kOutHeaders];
        } else {
          headers = obj;
        }
        if (checkInvalidHeaderChar(this.statusMessage)) throw nodeError(TypeError, 'ERR_INVALID_CHAR', 'Invalid character in statusMessage');
        const statusLine = `HTTP/1.1 ${statusCode} ${this.statusMessage}\r\n`;
        if (statusCode === 204 || statusCode === 304 || (statusCode >= 100 && statusCode <= 199)) this._hasBody = false;
        if (this._expect_continue && !this._sent100) this.shouldKeepAlive = false;
        this._storeHeader(statusLine, headers);
        return this;
      }
      get writeHeader() { return this.writeHead; }
    }
    function onServerResponseClose() {
      const res = this._httpMessage;
      if (res) emitCloseNT(res);
    }
    function emitCloseNT(self) {
      if (!self._closed) {
        self.destroyed = true;
        self._closed = true;
        self.emit('close');
      }
    }

    const badRequestResponse = 'HTTP/1.1 400 Bad Request\r\nConnection: close\r\n\r\n';
    const requestTimeoutResponse = 'HTTP/1.1 408 Request Timeout\r\nConnection: close\r\n\r\n';
    const requestHeaderFieldsTooLargeResponse = 'HTTP/1.1 431 Request Header Fields Too Large\r\nConnection: close\r\n\r\n';
    const requestChunkExtensionsTooLargeResponse = 'HTTP/1.1 413 Payload Too Large\r\nConnection: close\r\n\r\n';

    function storeHTTPOptions(options) {
      this[kIncomingMessage] = options.IncomingMessage || IncomingMessage;
      this[kServerResponse] = options.ServerResponse || ServerResponse;
      this.maxHeaderSize = options.maxHeaderSize;
      this.insecureHTTPParser = options.insecureHTTPParser;
      this.requestTimeout = options.requestTimeout !== undefined ? options.requestTimeout : 300000;
      this.headersTimeout = options.headersTimeout !== undefined ? options.headersTimeout : 60000;
      this.keepAliveTimeout = options.keepAliveTimeout !== undefined ? options.keepAliveTimeout : 5000;
      this.connectionsCheckingInterval = options.connectionsCheckingInterval !== undefined ? options.connectionsCheckingInterval : 30000;
      this.requireHostHeader = options.requireHostHeader !== undefined ? !!options.requireHostHeader : true;
      this.joinDuplicateHeaders = options.joinDuplicateHeaders;
      this.rejectNonStandardBodyWrites = !!options.rejectNonStandardBodyWrites;
      this.noDelay = options.noDelay ?? true;
      this[kUniqueHeaders] = Array.isArray(options.uniqueHeaders) ? new Set(options.uniqueHeaders.map((h) => String(h).toLowerCase())) : null;
    }

    // A connection (plain or TLS) to a server: its parser, its requests and their responses, in order.
    function connectionListener(socket) {
      const server = this;
      socket.server = server;
      if (server.timeout && typeof socket.setTimeout === 'function') socket.setTimeout(server.timeout);
      socket.on('timeout', socketOnTimeout);
      if (server.noDelay && typeof socket.setNoDelay === 'function') socket.setNoDelay(true);
      const parser = new HTTPParser(REQUEST, server.maxHeaderSize || 0);
      parser.socket = socket;
      socket.parser = parser;
      if (typeof server.maxHeadersCount === 'number') parser.maxHeaderPairs = server.maxHeadersCount << 1;
      const state = { onData: null, onEnd: null, onClose: null, onDrain: null, outgoing: [], incoming: [], outgoingData: 0, requestsCount: 0, keepAliveTimeoutSet: false };
      state.onData = (d) => socketOnData(server, socket, parser, state, d);
      state.onEnd = () => socketOnEnd(server, socket, parser, state);
      state.onClose = () => socketOnClose(server, socket, state);
      state.onDrain = () => socketOnDrain(socket, state);
      socket.on('data', state.onData);
      socket.on('error', socketOnError);
      socket.on('end', state.onEnd);
      socket.on('close', state.onClose);
      socket.on('drain', state.onDrain);
      parser.onIncoming = (req, keepAlive) => parserOnIncoming(server, socket, state, req, keepAlive);
      socket._paused = false;
      const connection = { socket, parser, state };
      socket._lfConnection = connection;
      server[kConnections].add(connection);
    }
    function socketOnData(server, socket, parser, state, d) {
      const ret = parser.execute(d);
      onParserExecuteCommon(server, socket, parser, state, ret, d);
    }
    function onParserExecuteCommon(server, socket, parser, state, ret, d) {
      resetSocketTimeout(server, socket, state);
      if (ret instanceof Error) {
        ret.rawPacket = d;
        socketOnError.call(socket, ret);
      } else if (parser.incoming && parser.incoming.upgrade) {
        // An upgrade, or CONNECT: the socket is the listener's from here, with what came after the head.
        const req = parser.incoming;
        socket.removeListener('data', state.onData);
        socket.removeListener('end', state.onEnd);
        socket.removeListener('close', state.onClose);
        socket.removeListener('drain', state.onDrain);
        socket.removeListener('error', socketOnError);
        socket.removeListener('timeout', socketOnTimeout);
        server[kConnections].delete(socket._lfConnection);
        freeParser(parser, req, socket);
        const eventName = req.method === 'CONNECT' ? 'connect' : 'upgrade';
        if (eventName === 'upgrade' || server.listenerCount(eventName) > 0) {
          const bodyHead = d.slice(ret, d.length);
          socket._readableState.flowing = null;
          server.emit(eventName, req, socket, bodyHead);
        } else {
          socket.destroy();
        }
      } else if (parser.incoming && parser.incoming.method === 'PRI') {
        socket.destroy();
      }
    }
    function socketOnEnd(server, socket, parser, state) {
      const ret = parser.finish();
      if (ret instanceof Error) {
        socketOnError.call(socket, ret);
      } else if (!server.httpAllowHalfOpen) {
        socket.end();
      } else if (state.outgoing.length) {
        state.outgoing[state.outgoing.length - 1]._last = true;
      } else if (socket._httpMessage) {
        socket._httpMessage._last = true;
      } else {
        socket.end();
      }
    }
    function socketOnClose(server, socket, state) {
      freeParser(socket.parser, null, socket);
      server[kConnections].delete(socket._lfConnection);
      while (state.incoming.length) state.incoming.shift().destroy(connReset('aborted'));
    }
    function socketOnDrain(socket, state) {
      const msg = socket._httpMessage;
      if (msg && !msg.finished && msg[kNeedDrain]) {
        msg[kNeedDrain] = false;
        msg.emit('drain');
      }
    }
    function socketOnTimeout() {
      const req = this.parser && this.parser.incoming;
      const reqTimeout = req && !req.complete && req.emit('timeout', this);
      const res = this._httpMessage;
      const resTimeout = res && res.emit('timeout', this);
      const serverTimeout = this.server.emit('timeout', this);
      if (!reqTimeout && !resTimeout && !serverTimeout) this.destroy();
    }
    function socketOnError(e) {
      this.removeListener('error', socketOnError);
      if (this.listenerCount('error') === 0) this.on('error', nop);
      if (!this.server.emit('clientError', e, this)) {
        // The error's answer, unless a response already started on the wire; then the socket closes (once that
        // answer is written: the host's writer thread has it).
        if (this.writable && (!this._httpMessage || !this._httpMessage._headerSent)) {
          let response;
          switch (e.code) {
            case 'HPE_HEADER_OVERFLOW': response = requestHeaderFieldsTooLargeResponse; break;
            case 'HPE_CHUNK_EXTENSIONS_OVERFLOW': response = requestChunkExtensionsTooLargeResponse; break;
            case 'ERR_HTTP_REQUEST_TIMEOUT': response = requestTimeoutResponse; break;
            default: response = badRequestResponse; break;
          }
          this.end(response, () => this.destroy(e));
          return;
        }
        this.destroy(e);
      }
    }
    function resetSocketTimeout(server, socket, state) {
      if (!state.keepAliveTimeoutSet) return;
      socket.setTimeout(server.timeout || 0);
      state.keepAliveTimeoutSet = false;
    }
    function parserOnIncoming(server, socket, state, req, keepAlive) {
      resetSocketTimeout(server, socket, state);
      if (req.upgrade) {
        req.upgrade = req.method === 'CONNECT' || server.listenerCount('upgrade') > 0;
        if (req.upgrade) return 2;
      }
      state.incoming.push(req);
      const res = new server[kServerResponse](req, { highWaterMark: socket.writableHighWaterMark });
      res._keepAliveTimeout = server.keepAliveTimeout;
      res._maxRequestsPerSocket = server.maxRequestsPerSocket;
      res.shouldKeepAlive = keepAlive;
      res[kUniqueHeaders] = server[kUniqueHeaders];
      if (socket._httpMessage) state.outgoing.push(res);
      else res.assignSocket(socket);
      res.on('finish', () => resOnFinish(req, res, socket, state, server));
      let handled = false;
      if (req.httpVersionMajor === 1 && req.httpVersionMinor === 1) {
        if (server.requireHostHeader && req.headers.host === undefined) {
          res.writeHead(400, ['Connection', 'close']);
          res.end();
          return 0;
        }
        const limited = typeof server.maxRequestsPerSocket === 'number' && server.maxRequestsPerSocket > 0;
        if (limited) {
          state.requestsCount++;
          res.maxRequestsOnConnectionReached = server.maxRequestsPerSocket <= state.requestsCount;
        }
        if (limited && server.maxRequestsPerSocket < state.requestsCount) {
          handled = true;
          server.emit('dropRequest', req, socket);
          res.writeHead(503);
          res.end();
        } else if (req.headers.expect !== undefined) {
          handled = true;
          if (CONTINUE.test(req.headers.expect)) {
            res._expect_continue = true;
            if (server.listenerCount('checkContinue') > 0) {
              server.emit('checkContinue', req, res);
            } else {
              res.writeContinue();
              server.emit('request', req, res);
            }
          } else if (server.listenerCount('checkExpectation') > 0) {
            server.emit('checkExpectation', req, res);
          } else {
            res.writeHead(417);
            res.end();
          }
        }
      }
      if (!handled) server.emit('request', req, res);
      return 0;
    }
    function resOnFinish(req, res, socket, state, server) {
      if (state.incoming[0] === req) state.incoming.shift();
      if (!req._consuming && !req._readableState.resumeScheduled) req._dump();
      res.detachSocket(socket);
      process.nextTick(emitCloseNT, res);
      // A connection of a server that is closing ends after its response (Node's would stay up to keepAliveTimeout:
      // its writes are done when end() returns, ours on the host's writer thread, so close() may come first).
      if (res._last || (!server.listening && state.outgoing.length === 0)) {
        if (typeof socket.destroySoon === 'function') socket.destroySoon();
        else socket.end();
      } else if (state.outgoing.length === 0) {
        if (server.keepAliveTimeout && typeof socket.setTimeout === 'function') {
          socket.setTimeout(server.keepAliveTimeout);
          state.keepAliveTimeoutSet = true;
        }
      } else {
        const m = state.outgoing.shift();
        if (m) m.assignSocket(socket);
      }
    }

    class Server extends net.Server {
      constructor(options, requestListener) {
        if (typeof options === 'function') { requestListener = options; options = {}; }
        else if (options == null) options = {};
        super({ allowHalfOpen: true, noDelay: options.noDelay ?? true, keepAlive: options.keepAlive, highWaterMark: options.highWaterMark });
        storeHTTPOptions.call(this, options);
        if (requestListener) this.on('request', requestListener);
        this.httpAllowHalfOpen = false;
        this.on('connection', connectionListener);
        this.timeout = 0;
        this.maxHeadersCount = null;
        this.maxRequestsPerSocket = 0;
        this[kConnections] = new Set();
      }
      close(cb) {
        this.closeIdleConnections();
        return super.close(cb);
      }
      closeAllConnections() {
        for (const c of [...this[kConnections]]) c.socket.destroy();
      }
      closeIdleConnections() {
        for (const c of [...this[kConnections]]) {
          if (!c.parser.idle || c.state.incoming.length) continue;
          if (c.socket._httpMessage && !c.socket._httpMessage.finished) continue;
          c.socket.destroy();
        }
      }
      setTimeout(ms, cb) {
        this.timeout = ms;
        if (cb) this.on('timeout', cb);
        return this;
      }
      [Symbol.asyncDispose || Symbol.for('nodejs.asyncDispose')]() { return new Promise((resolve) => this.close(() => resolve())); }
    }

    // ---- The client: Agent (_http_agent.js) and ClientRequest (_http_client.js) ----

    class Agent extends EventEmitter {
      constructor(options) {
        super();
        this.defaultPort = 80;
        this.protocol = 'http:';
        this.options = { __proto__: null, ...options };
        if (this.options.noDelay === undefined) this.options.noDelay = true;
        this.options.path = null;
        this.requests = Object.create(null);
        this.sockets = Object.create(null);
        this.freeSockets = Object.create(null);
        this.keepAliveMsecs = this.options.keepAliveMsecs || 1000;
        this.keepAlive = this.options.keepAlive || false;
        this.maxSockets = this.options.maxSockets || Agent.defaultMaxSockets;
        this.maxFreeSockets = this.options.maxFreeSockets || 256;
        this.scheduling = this.options.scheduling || 'lifo';
        this.maxTotalSockets = this.options.maxTotalSockets;
        this.totalSocketCount = 0;
        if (this.scheduling !== 'fifo' && this.scheduling !== 'lifo') {
          throw nodeError(TypeError, 'ERR_INVALID_ARG_VALUE', `The argument 'scheduling' must be one of: 'fifo', 'lifo'. Received '${this.scheduling}'`);
        }
        if (this.maxTotalSockets === undefined) this.maxTotalSockets = Infinity;
        this.on('free', (socket, options) => {
          const name = this.getName(options);
          if (!socket.writable) { socket.destroy(); return; }
          const requests = this.requests[name];
          if (requests && requests.length) {
            const req = requests.shift();
            setRequestSocket(this, req, socket);
            if (requests.length === 0) delete this.requests[name];
            return;
          }
          const req = socket._httpMessage;
          if (!req || !req.shouldKeepAlive || !this.keepAlive) { socket.destroy(); return; }
          const freeSockets = this.freeSockets[name] || [];
          const freeLen = freeSockets.length;
          let count = freeLen;
          if (this.sockets[name]) count += this.sockets[name].length;
          if (this.totalSocketCount > this.maxTotalSockets || count > this.maxSockets || freeLen >= this.maxFreeSockets || !this.keepSocketAlive(socket)) {
            socket.destroy();
            return;
          }
          this.freeSockets[name] = freeSockets;
          socket._httpMessage = null;
          this.removeSocket(socket, options);
          socket.once('error', freeSocketErrorListener);
          freeSockets.push(socket);
        });
      }
      createConnection(...args) { return net.createConnection(...args); }
      getName(options = {}) {
        let name = options.host || 'localhost';
        name += ':';
        if (options.port) name += options.port;
        name += ':';
        if (options.localAddress) name += options.localAddress;
        if (options.family === 4 || options.family === 6) name += `:${options.family}`;
        if (options.socketPath) name += `:${options.socketPath}`;
        return name;
      }
      addRequest(req, options, port, localAddress) {
        if (typeof options === 'string') options = { __proto__: null, host: options, port, localAddress };
        options = { __proto__: null, ...options, ...this.options };
        if (options.socketPath) options.path = options.socketPath;
        normalizeServerName(options, req);
        const name = this.getName(options);
        this.sockets[name] ||= [];
        const freeSockets = this.freeSockets[name];
        let socket;
        if (freeSockets) {
          while (freeSockets.length && freeSockets[0].destroyed) freeSockets.shift();
          socket = this.scheduling === 'fifo' ? freeSockets.shift() : freeSockets.pop();
          if (!freeSockets.length) delete this.freeSockets[name];
        }
        const freeLen = freeSockets ? freeSockets.length : 0;
        const sockLen = freeLen + this.sockets[name].length;
        if (socket) {
          this.reuseSocket(socket, req);
          setRequestSocket(this, req, socket);
          this.sockets[name].push(socket);
        } else if (sockLen < this.maxSockets && this.totalSocketCount < this.maxTotalSockets) {
          this.createSocket(req, options, (err, s) => {
            if (err) req.onSocket(s, err);
            else setRequestSocket(this, req, s);
          });
        } else {
          this.requests[name] ||= [];
          req[kRequestOptions] = options;
          this.requests[name].push(req);
        }
      }
      createSocket(req, options, cb) {
        options = { __proto__: null, ...options, ...this.options };
        if (options.socketPath) options.path = options.socketPath;
        normalizeServerName(options, req);
        const name = this.getName(options);
        options._agentKey = name;
        options.encoding = null;
        let called = false;
        const oncreate = (err, s) => {
          if (called) return;
          called = true;
          if (err) return cb(err);
          this.sockets[name] ||= [];
          this.sockets[name].push(s);
          this.totalSocketCount++;
          installListeners(this, s, options);
          cb(null, s);
        };
        if (this.keepAlive) {
          options.keepAlive = this.keepAlive;
          options.keepAliveInitialDelay = this.keepAliveMsecs;
        }
        const newSocket = this.createConnection(options, oncreate);
        if (newSocket) oncreate(null, newSocket);
      }
      removeSocket(s, options) {
        const name = this.getName(options);
        const sets = [this.sockets];
        if (!s.writable) sets.push(this.freeSockets);
        for (const sockets of sets) {
          if (sockets[name]) {
            const index = sockets[name].indexOf(s);
            if (index !== -1) {
              sockets[name].splice(index, 1);
              if (sockets[name].length === 0) delete sockets[name];
            }
          }
        }
        let req;
        if (this.requests[name] && this.requests[name].length) {
          req = this.requests[name][0];
        } else {
          // (The first origin waiting only, as Node's agent looks: unless it is at its sockets already.)
          const prop = Object.keys(this.requests)[0];
          if (prop !== undefined && !(this.sockets[prop] && this.sockets[prop].length)) {
            req = this.requests[prop][0];
            options = req[kRequestOptions];
          }
        }
        if (req && options) {
          req[kRequestOptions] = undefined;
          this.createSocket(req, options, (err, socket) => {
            if (err) req.onSocket(socket, err);
            else socket.emit('free');
          });
        }
      }
      keepSocketAlive(socket) {
        socket.setKeepAlive(true, this.keepAliveMsecs);
        socket.unref();
        let agentTimeout = this.options.timeout || 0;
        let canKeepSocketAlive = true;
        const res = socket._httpMessage && socket._httpMessage.res;
        if (res) {
          const hint = res.headers['keep-alive'];
          const m = hint && /^timeout=(\d+)/.exec(hint);
          if (m) {
            let serverHintTimeout = Number.parseInt(m[1], 10) * 1000 - 1000;
            serverHintTimeout = serverHintTimeout > 0 ? serverHintTimeout : 0;
            if (serverHintTimeout === 0) canKeepSocketAlive = false;
            else if (serverHintTimeout < agentTimeout) agentTimeout = serverHintTimeout;
          }
        }
        if (socket.timeout !== agentTimeout) socket.setTimeout(agentTimeout);
        return canKeepSocketAlive;
      }
      reuseSocket(socket, req) {
        socket.removeListener('error', freeSocketErrorListener);
        req.reusedSocket = true;
        socket.ref();
      }
      destroy() {
        for (const set of [this.freeSockets, this.sockets]) {
          for (const key of Object.keys(set)) for (const s of [...set[key]]) s.destroy();
        }
      }
    }
    Agent.defaultMaxSockets = Infinity;
    function freeSocketErrorListener() {
      this.destroy();
      this.emit('agentRemove');
    }
    function normalizeServerName(options, req) {
      if (!options.servername && options.servername !== '') options.servername = calculateServerName(options, req);
    }
    function calculateServerName(options, req) {
      let servername = options.host;
      const hostHeader = req.getHeader('host');
      if (hostHeader) {
        if (typeof hostHeader !== 'string') throw invalidArgType('options.headers.host', 'of type string', hostHeader);
        if (hostHeader.startsWith('[')) {
          const index = hostHeader.indexOf(']');
          servername = index === -1 ? hostHeader : hostHeader.substring(1, index);
        } else {
          servername = hostHeader.split(':', 1)[0];
        }
      }
      if (net.isIP(servername)) servername = '';
      return servername;
    }
    function installListeners(agent, s, options) {
      const onFree = () => agent.emit('free', s, options);
      s.on('free', onFree);
      const onClose = () => {
        agent.totalSocketCount--;
        agent.removeSocket(s, options);
      };
      s.on('close', onClose);
      const onTimeout = () => {
        const sockets = agent.freeSockets;
        if (Object.keys(sockets).some((name) => sockets[name].includes(s))) s.destroy();
      };
      s.on('timeout', onTimeout);
      const onRemove = () => {
        agent.totalSocketCount--;
        agent.removeSocket(s, options);
        s.removeListener('close', onClose);
        s.removeListener('free', onFree);
        s.removeListener('timeout', onTimeout);
        s.removeListener('agentRemove', onRemove);
      };
      s.on('agentRemove', onRemove);
    }
    function setRequestSocket(agent, req, socket) {
      req.onSocket(socket);
      const agentTimeout = agent.options.timeout || 0;
      if (req.timeout === undefined || req.timeout === agentTimeout) return;
      socket.setTimeout(req.timeout);
    }

    let httpGlobalAgent = null;
    const abortError = (cause) => {
      const e = new Error('The operation was aborted', cause !== undefined ? { cause } : undefined);
      e.name = 'AbortError';
      e.code = 'ABORT_ERR';
      return e;
    };
    const isURL = (v) => v instanceof URL || (v !== null && typeof v === 'object' && typeof v.href === 'string' && typeof v.protocol === 'string' && v.auth === undefined && v.path === undefined);
    const urlToHttpOptions = (u) => builtin('url').urlToHttpOptions(u);

    class ClientRequest extends OutgoingMessage {
      constructor(input, options, cb) {
        super();
        if (typeof input === 'string') {
          input = urlToHttpOptions(new URL(input));
        } else if (isURL(input)) {
          input = urlToHttpOptions(input);
        } else {
          cb = options;
          options = input;
          input = null;
        }
        if (typeof options === 'function') {
          cb = options;
          options = input || {};
        } else {
          options = Object.assign(input || {}, options);
        }
        let agent = options.agent;
        const defaultAgent = options._defaultAgent || httpGlobalAgent;
        if (agent === false) {
          agent = new defaultAgent.constructor();
        } else if (agent === null || agent === undefined) {
          if (typeof options.createConnection !== 'function') agent = defaultAgent;
          options.agent = agent;
        } else if (typeof agent.addRequest !== 'function') {
          throw invalidArgType('options.agent', 'of type Agent-like Object, undefined, or false', agent);
        }
        this.agent = agent;
        const protocol = options.protocol || defaultAgent.protocol;
        let expectedProtocol = defaultAgent.protocol;
        if (this.agent && this.agent.protocol) expectedProtocol = this.agent.protocol;
        if (options.path) {
          const path = String(options.path);
          if (INVALID_PATH.test(path)) throw nodeError(TypeError, 'ERR_UNESCAPED_CHARACTERS', 'Request path contains unescaped characters');
        }
        if (protocol !== expectedProtocol) {
          throw nodeError(TypeError, 'ERR_INVALID_PROTOCOL', `Protocol "${protocol}" not supported. Expected "${expectedProtocol}"`);
        }
        const defaultPort = options.defaultPort || (this.agent && this.agent.defaultPort);
        const opts = { __proto__: null, ...options };
        const port = opts.port = options.port || defaultPort || 80;
        const host = opts.host = options.hostname || options.host || 'localhost';
        const setHost = options.setHost === undefined || Boolean(options.setHost);
        this.socketPath = options.socketPath;
        if (options.timeout !== undefined) this.timeout = options.timeout;
        const signal = options.signal;
        if (signal) {
          delete opts.signal;
          const onAbort = () => this.destroy(abortError(signal.reason));
          if (signal.aborted) process.nextTick(onAbort);
          else {
            signal.addEventListener('abort', onAbort, { once: true });
            this.once('close', () => signal.removeEventListener('abort', onAbort));
          }
        }
        let method = options.method;
        if (method !== null && method !== undefined && typeof method !== 'string') throw invalidArgType('options.method', 'of type string', method);
        if (method) {
          if (!checkIsHttpToken(method)) throw nodeError(TypeError, 'ERR_INVALID_HTTP_TOKEN', `Method must be a valid HTTP token ["${method}"]`);
          method = this.method = method.toUpperCase();
        } else {
          method = this.method = 'GET';
        }
        this.maxHeaderSize = options.maxHeaderSize;
        this.insecureHTTPParser = options.insecureHTTPParser;
        this.joinDuplicateHeaders = options.joinDuplicateHeaders;
        this.path = options.path || '/';
        if (cb) this.once('response', cb);
        this.useChunkedEncodingByDefault = !(method === 'GET' || method === 'HEAD' || method === 'DELETE' || method === 'OPTIONS' || method === 'TRACE' || method === 'CONNECT');
        this._ended = false;
        this.res = null;
        this.aborted = false;
        this.timeoutCb = null;
        this.upgradeOrConnect = false;
        this.parser = null;
        this.maxHeadersCount = null;
        this.reusedSocket = false;
        this.host = host;
        this.protocol = protocol;
        if (this.agent) {
          if (!this.agent.keepAlive && !Number.isFinite(this.agent.maxSockets)) {
            this._last = true;
            this.shouldKeepAlive = false;
          } else {
            this._last = false;
            this.shouldKeepAlive = true;
          }
        }
        if (!Array.isArray(options.headers)) {
          if (options.headers) for (const key of Object.keys(options.headers)) this.setHeader(key, options.headers[key]);
          if (host && !this.getHeader('host') && setHost) {
            let hostHeader = host;
            const colon = hostHeader.indexOf(':');
            if (colon !== -1 && hostHeader.includes(':', colon + 1) && hostHeader.charCodeAt(0) !== 91) hostHeader = `[${hostHeader}]`;
            if (port && +port !== defaultPort) hostHeader += ':' + port;
            this.setHeader('Host', hostHeader);
          }
          if (options.auth && !this.getHeader('Authorization')) this.setHeader('Authorization', 'Basic ' + Buffer.from(options.auth).toString('base64'));
          if (this.getHeader('expect')) {
            if (this._header) throw headersSent('render');
            this._storeHeader(this.method + ' ' + this.path + ' HTTP/1.1\r\n', this[kOutHeaders]);
          }
        } else {
          this._storeHeader(this.method + ' ' + this.path + ' HTTP/1.1\r\n', options.headers);
        }
        if (this.agent) {
          this.agent.addRequest(this, opts);
        } else {
          this._last = true;
          this.shouldKeepAlive = false;
          let o = opts;
          if (o.path || o.socketPath) {
            o = { ...opts };
            if (o.socketPath) o.path = o.socketPath;
            else if (o.path) o.path = undefined;
          }
          if (typeof o.createConnection === 'function') {
            let called = false;
            const oncreate = (err, socket) => {
              if (called) return;
              called = true;
              if (err) process.nextTick(() => this.emit('error', err));
              else this.onSocket(socket);
            };
            try {
              const s = o.createConnection(o, oncreate);
              if (s) oncreate(null, s);
            } catch (err) {
              oncreate(err);
            }
          } else {
            this.onSocket(net.createConnection(o));
          }
        }
      }
      _finish() { super._finish(); }
      _implicitHeader() {
        if (this._header) throw headersSent('render');
        this._storeHeader(this.method + ' ' + this.path + ' HTTP/1.1\r\n', this[kOutHeaders]);
      }
      abort() {
        if (this.aborted) return;
        this.aborted = true;
        process.nextTick(() => this.emit('abort'));
        this.destroy();
      }
      destroy(err) {
        if (this.destroyed) return this;
        this.destroyed = true;
        if (this.res) this.res._dump();
        this[kError] = err;
        if (this.socket) this.socket.destroy(err);
        return this;
      }
      onSocket(socket, err) {
        process.nextTick(() => onSocketNT(this, socket, err));
      }
      _deferToConnect(method, args) {
        const call = () => { if (method) this.socket[method](...args); };
        const onSocket = () => {
          if (this.socket.writable) call();
          else this.socket.once('connect', call);
        };
        if (!this.socket) this.once('socket', onSocket);
        else onSocket();
      }
      setTimeout(ms, callback) {
        if (this._ended) return this;
        listenSocketTimeout(this);
        if (callback) this.once('timeout', callback);
        const set = (sock) => {
          if (sock.connecting) sock.once('connect', () => sock.setTimeout(ms));
          else sock.setTimeout(ms);
        };
        if (this.socket) set(this.socket);
        else this.once('socket', set);
        return this;
      }
      setNoDelay(noDelay) { this._deferToConnect('setNoDelay', [noDelay]); }
      setSocketKeepAlive(enable, delay) { this._deferToConnect('setKeepAlive', [enable, delay]); }
      clearTimeout(cb) { this.setTimeout(0, cb); }
      get path() { return this._path; }
      set path(v) { this._path = v; }
    }
    function onSocketNT(req, socket, err) {
      if (req.destroyed || err) {
        req.destroyed = true;
        const destroyReq = (e) => {
          if (!req.aborted && !e) e = connReset('socket hang up');
          if (e) req.emit('error', e);
          req._closed = true;
          req.emit('close');
        };
        if (socket) {
          if (!err && req.agent && !socket.destroyed) {
            socket.emit('free');
          } else {
            socket.once('close', () => destroyReq(err || req[kError]));
            socket.destroy(err || req[kError]);
            return;
          }
        }
        destroyReq(err || req[kError]);
      } else {
        tickOnSocket(req, socket);
        req._flush();
      }
    }
    function tickOnSocket(req, socket) {
      const parser = new HTTPParser(RESPONSE, req.maxHeaderSize || 0);
      req.socket = socket;
      parser.socket = socket;
      parser.outgoing = req;
      req.parser = parser;
      socket.parser = parser;
      socket._httpMessage = req;
      if (typeof req.maxHeadersCount === 'number') parser.maxHeaderPairs = req.maxHeadersCount << 1;
      parser.joinDuplicateHeaders = req.joinDuplicateHeaders;
      parser.onIncoming = parserOnIncomingClient;
      socket.on('error', socketErrorListener);
      socket.on('data', clientSocketOnData);
      socket.on('end', clientSocketOnEnd);
      socket.on('close', socketCloseListener);
      socket.on('drain', ondrain);
      if (req.timeout !== undefined || (req.agent && req.agent.options && req.agent.options.timeout)) listenSocketTimeout(req);
      req.emit('socket', socket);
    }
    function emitRequestTimeout() {
      const req = this._httpMessage;
      if (req) req.emit('timeout');
    }
    function listenSocketTimeout(req) {
      if (req.timeoutCb) return;
      req.timeoutCb = emitRequestTimeout;
      if (req.socket) req.socket.once('timeout', emitRequestTimeout);
      else req.on('socket', (socket) => socket.once('timeout', emitRequestTimeout));
    }
    function ondrain() {
      const msg = this._httpMessage;
      if (msg && !msg.finished && msg[kNeedDrain]) {
        msg[kNeedDrain] = false;
        msg.emit('drain');
      }
    }
    function socketCloseListener() {
      const socket = this;
      const req = socket._httpMessage;
      const parser = socket.parser;
      const res = req.res;
      req.destroyed = true;
      if (res) {
        if (!res.complete) res.destroy(connReset('aborted'));
        req._closed = true;
        req.emit('close');
        if (!res.aborted && res.readable) res.push(null);
      } else {
        if (!req.socket._hadError) {
          req.socket._hadError = true;
          req.emit('error', connReset('socket hang up'));
        }
        req._closed = true;
        req.emit('close');
      }
      if (req.outputData) req.outputData.length = 0;
      if (parser) {
        parser.finish();
        freeParser(parser, req, socket);
      }
    }
    function socketErrorListener(err) {
      const socket = this;
      const req = socket._httpMessage;
      if (req) {
        req.socket._hadError = true;
        req.emit('error', err);
      }
      const parser = socket.parser;
      if (parser) {
        parser.finish();
        freeParser(parser, req, socket);
      }
      socket.removeListener('data', clientSocketOnData);
      socket.removeListener('end', clientSocketOnEnd);
      socket.destroy();
    }
    function clientSocketOnEnd() {
      const socket = this;
      const req = this._httpMessage;
      const parser = this.parser;
      if (!req.res && !req.socket._hadError) {
        req.socket._hadError = true;
        req.emit('error', connReset('socket hang up'));
      }
      if (parser) {
        parser.finish();
        freeParser(parser, req, socket);
      }
      socket.destroy();
    }
    function clientSocketOnData(d) {
      const socket = this;
      const req = this._httpMessage;
      const parser = this.parser;
      const ret = parser.execute(d);
      if (ret instanceof Error) {
        ret.rawPacket = d;
        freeParser(parser, req, socket);
        socket.removeListener('data', clientSocketOnData);
        socket.removeListener('end', clientSocketOnEnd);
        socket.destroy();
        req.socket._hadError = true;
        req.emit('error', ret);
      } else if (parser.incoming && parser.incoming.upgrade) {
        const bytesParsed = ret;
        const res = parser.incoming;
        req.res = res;
        socket.removeListener('data', clientSocketOnData);
        socket.removeListener('end', clientSocketOnEnd);
        socket.removeListener('drain', ondrain);
        if (req.timeoutCb) socket.removeListener('timeout', req.timeoutCb);
        socket.removeListener('timeout', responseOnTimeout);
        freeParser(parser, req, socket);
        const bodyHead = d.slice(bytesParsed, d.length);
        const eventName = req.method === 'CONNECT' ? 'connect' : 'upgrade';
        if (req.listenerCount(eventName) > 0) {
          req.upgradeOrConnect = true;
          socket.emit('agentRemove');
          socket.removeListener('close', socketCloseListener);
          socket.removeListener('error', socketErrorListener);
          socket._httpMessage = null;
          socket._readableState.flowing = null;
          req.emit(eventName, res, socket, bodyHead);
          req.destroyed = true;
          req._closed = true;
          req.emit('close');
        } else {
          socket.destroy();
        }
      } else if (parser.incoming && parser.incoming.complete && !statusIsInformational(parser.incoming.statusCode)) {
        socket.removeListener('data', clientSocketOnData);
        socket.removeListener('end', clientSocketOnEnd);
        socket.removeListener('drain', ondrain);
        freeParser(parser, req, socket);
      }
    }
    const statusIsInformational = (status) => status < 200 && status >= 100 && status !== 101;
    function parserOnIncomingClient(res, shouldKeepAlive) {
      const socket = this.socket;
      const req = socket._httpMessage;
      if (req.res) {
        socket.destroy();
        return 0;
      }
      req.res = res;
      if (res.upgrade) return 2;
      const method = req.method;
      if (method === 'CONNECT') {
        res.upgrade = true;
        return 2;
      }
      if (statusIsInformational(res.statusCode)) {
        req.res = null;
        if (res.statusCode === 100) req.emit('continue');
        req.emit('information', {
          statusCode: res.statusCode, statusMessage: res.statusMessage, httpVersion: res.httpVersion,
          httpVersionMajor: res.httpVersionMajor, httpVersionMinor: res.httpVersionMinor, headers: res.headers, rawHeaders: res.rawHeaders,
        });
        return 1;
      }
      if (req.shouldKeepAlive && !shouldKeepAlive && !req.upgradeOrConnect) req.shouldKeepAlive = false;
      req.res = res;
      res.req = req;
      res.on('end', responseOnEnd);
      req.on('finish', requestOnFinish);
      socket.on('timeout', responseOnTimeout);
      if (req.aborted || !req.emit('response', res)) res._dump();
      if (method === 'HEAD') return 1;
      if (res.statusCode === 304) {
        res.complete = true;
        return 1;
      }
      return 0;
    }
    function responseOnTimeout() {
      const req = this._httpMessage;
      if (!req) return;
      const res = req.res;
      if (!res) return;
      res.emit('timeout');
    }
    function responseKeepAlive(req) {
      const socket = req.socket;
      if (req.timeoutCb) {
        socket.setTimeout(0, req.timeoutCb);
        socket.removeListener('timeout', req.timeoutCb);
        req.timeoutCb = null;
      }
      socket.removeListener('close', socketCloseListener);
      socket.removeListener('error', socketErrorListener);
      socket.removeListener('data', clientSocketOnData);
      socket.removeListener('end', clientSocketOnEnd);
      process.nextTick(emitFreeNT, req);
      req.destroyed = true;
      if (req.res) req.res.socket = null;
    }
    function responseOnEnd() {
      const req = this.req;
      const socket = req.socket;
      if (socket) {
        if (req.timeoutCb) socket.removeListener('timeout', emitRequestTimeout);
        socket.removeListener('timeout', responseOnTimeout);
      }
      req._ended = true;
      if (!req.shouldKeepAlive) {
        if (socket.writable) {
          if (typeof socket.destroySoon === 'function') socket.destroySoon();
          else socket.end();
        }
      } else if (req.writableFinished && !this.aborted) {
        responseKeepAlive(req);
      }
    }
    function requestOnFinish() {
      if (this.shouldKeepAlive && this._ended) responseKeepAlive(this);
    }
    function emitFreeNT(req) {
      req._closed = true;
      req.emit('close');
      if (req.socket) req.socket.emit('free');
    }

    httpGlobalAgent = new Agent({ keepAlive: true, scheduling: 'lifo', timeout: 5000 });

    const http = {
      _connectionListener: connectionListener,
      METHODS: [...METHODS].sort((a, b) => (a < b ? -1 : a > b ? 1 : 0)),
      STATUS_CODES,
      Agent,
      ClientRequest,
      IncomingMessage,
      OutgoingMessage,
      Server,
      ServerResponse,
      createServer: (options, listener) => new Server(options, listener),
      validateHeaderName,
      validateHeaderValue,
      get globalAgent() { return httpGlobalAgent; },
      set globalAgent(v) { httpGlobalAgent = v; },
      maxHeaderSize: 16384,
      request: (url, options, cb) => new ClientRequest(url, options, cb),
      get: (url, options, cb) => {
        const req = new ClientRequest(url, options, cb);
        req.end();
        return req;
      },
      setMaxIdleHTTPParsers: (max) => {
        if (typeof max !== 'number' || !Number.isInteger(max) || max < 1) throw nodeError(RangeError, 'ERR_OUT_OF_RANGE', `The value of "max" is out of range. It must be >= 1. Received ${max}`);
      },
    };

    // ---- https: the same over tls ----

    class HttpsAgent extends Agent {
      constructor(options) {
        super(options);
        this.defaultPort = 443;
        this.protocol = 'https:';
        this.maxCachedSessions = this.options.maxCachedSessions;
        if (this.maxCachedSessions === undefined) this.maxCachedSessions = 100;
        this._sessionCache = { map: {}, list: [] };
      }
      createConnection(port, host, options) {
        if (port !== null && typeof port === 'object') options = port;
        else if (host !== null && typeof host === 'object') options = { ...host };
        else if (options === null || typeof options !== 'object') options = {};
        else options = { ...options };
        if (typeof port === 'number') options.port = port;
        if (typeof host === 'string') options.host = host;
        return builtin('tls').connect(options);
      }
      getName(options = {}) {
        let name = super.getName(options);
        for (const k of ['ca', 'cert', 'clientCertEngine', 'ciphers', 'key', 'pfx']) {
          name += ':';
          if (options[k]) name += options[k];
        }
        name += ':';
        if (options.rejectUnauthorized !== undefined) name += options.rejectUnauthorized;
        name += ':';
        if (options.servername && options.servername !== options.host) name += options.servername;
        for (const k of ['minVersion', 'maxVersion', 'secureProtocol', 'crl']) {
          name += ':';
          if (options[k]) name += options[k];
        }
        name += ':';
        if (options.honorCipherOrder !== undefined) name += options.honorCipherOrder;
        for (const k of ['ecdhCurve', 'dhparam']) {
          name += ':';
          if (options[k]) name += options[k];
        }
        name += ':';
        if (options.secureOptions !== undefined) name += options.secureOptions;
        name += ':';
        if (options.sessionIdContext) name += options.sessionIdContext;
        name += ':';
        if (options.sigalgs) name += JSON.stringify(options.sigalgs);
        for (const k of ['privateKeyIdentifier', 'privateKeyEngine']) {
          name += ':';
          if (options[k]) name += options[k];
        }
        return name;
      }
      _getSession() { return undefined; }
      _cacheSession() {}
      _evictSession() {}
    }
    let httpsGlobalAgent = new HttpsAgent({ keepAlive: true, scheduling: 'lifo', timeout: 5000 });
    let HttpsServer = null;
    const httpsServerClass = () => {
      if (HttpsServer !== null) return HttpsServer;
      const tls = builtin('tls');
      HttpsServer = class Server extends tls.Server {
        constructor(opts, requestListener) {
          if (typeof opts === 'function') { requestListener = opts; opts = {}; }
          else if (opts == null) opts = {};
          opts = { ...opts };
          if (!opts.ALPNProtocols && !opts.ALPNCallback) opts.ALPNProtocols = ['http/1.1'];
          super(opts, connectionListener);
          storeHTTPOptions.call(this, opts);
          this.httpAllowHalfOpen = false;
          if (requestListener) this.addListener('request', requestListener);
          this.addListener('tlsClientError', function (err, conn) {
            if (!this.emit('clientError', err, conn)) conn.destroy(err);
          });
          this.timeout = 0;
          this.maxHeadersCount = null;
          this.maxRequestsPerSocket = 0;
          this[kConnections] = new Set();
        }
        close(cb) {
          this.closeIdleConnections();
          return super.close(cb);
        }
      };
      for (const k of ['closeAllConnections', 'closeIdleConnections', 'setTimeout']) HttpsServer.prototype[k] = Server.prototype[k];
      return HttpsServer;
    };
    const httpsRequest = (...args) => {
      let options = {};
      if (typeof args[0] === 'string') options = urlToHttpOptions(new URL(args.shift()));
      else if (isURL(args[0])) options = urlToHttpOptions(args.shift());
      if (args[0] && typeof args[0] !== 'function') Object.assign(options, args.shift());
      options._defaultAgent = httpsGlobalAgent;
      args.unshift(options);
      return new ClientRequest(...args);
    };
    const https = {
      Agent: HttpsAgent,
      get Server() { return httpsServerClass(); },
      get globalAgent() { return httpsGlobalAgent; },
      set globalAgent(v) { httpsGlobalAgent = v; },
      createServer: (opts, listener) => new (httpsServerClass())(opts, listener),
      request: httpsRequest,
      get: (...args) => {
        const req = httpsRequest(...args);
        req.end();
        return req;
      },
    };

    httpShared = { http, https, HTTPParser, REQUEST, RESPONSE };
    return httpShared;
  }
  defineBuiltin('http', () => httpInternals().http);
  defineBuiltin('https', () => httpInternals().https);
  defineBuiltin('_http_common', () => {
    const { HTTPParser } = httpInternals();
    return { HTTPParser, methods: httpInternals().http.METHODS };
  });
  defineBuiltin('http2', () => ({
    connect: () => { throw notSupported('http2'); },
    createServer: () => { throw notSupported('http2'); },
    createSecureServer: () => { throw notSupported('http2'); },
    constants: {},
  }));
