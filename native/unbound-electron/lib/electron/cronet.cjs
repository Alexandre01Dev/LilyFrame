'use strict';
// Chromium's network for the main process's requests (docs/cronet.md): the lilyframe_cronet package's
// lilyframe-cronet-service, a process of its own beside the main process, as Chromium's network service is a process
// beside the browser. They speak over its standard input and output: one line of JSON per message, then the message's
// `n` bytes (native/lilyframe-cronet/src/service.rs has the protocol).
//
// The process chooses its network once, on its first request, and keeps it (docs/cronet.md, "Choosing the network at
// start-up"):
// 1. LILYFRAME_NETWORK=system: Node's (network.cjs's nodeSend). LILYFRAME_NETWORK=cronet: Chromium's, required: without it every request
//    fails, never through another stack. Any other value is an error.
// 2. The app's froglet.fletproj (beside its package.json) lists `dependency lilyframe_cronet`, installed in
//    `.frog/packages/lilyframe_cronet`: its manifest's `native cronet <rid> <path>` and
//    `native lilyframe_cronet_service <rid> <path>` lines name the library and the service, inside the package only.
// 3. LILYFRAME_CRONET=<library> and UNBOUND_ELECTRON_CRONET=<service> replace the package's (the service is otherwise
//    this checkout's build).
// 4. Otherwise Node's.
// A library named (2 or 3) requires Chromium's network: when it, or a service for it, cannot be used, that is an error
// and every request fails with it, never through Node's. A package listed but missing, or without a library and
// service for this platform, names none: one warning, and Node's.
// LILYFRAME_TRACE_NET=1 prints the choice.
//
// What is not here yet: the service is not restarted when it exits (its requests, and those after, fail with
// net::ERR_FAILED; the process does not change stacks), and the app's FrogLight windows are not given it.

const fs = require('node:fs');
const path = require('node:path');
const { spawn } = require('node:child_process');
const { lilyframe } = require('../lilyframe.cjs');

const PACKAGE = 'lilyframe_cronet';
const MANIFEST = 'froglet.fletproj';
const EXE = process.platform === 'win32' ? '.exe' : '';
/** The LilyFrame checkout whose build is used, when there is one. */
const REPO = lilyframe();

/** This process's platform as Frog packages name it: `osx-arm64`, `win-x64`, `linux-x64`. */
function platform(system = process.platform, arch = process.arch) {
  const os = system === 'darwin' ? 'osx' : system === 'win32' ? 'win' : system;
  return `${os}-${arch === 'ia32' ? 'x86' : arch}`;
}

/** A manifest's directives: each line's words, without its comment or a trailing `;` (lilyframe-host's project.rs). */
function directives(text) {
  return text
    .split(/\r?\n/)
    .map((raw) => raw.split('#')[0].trim().replace(/;$/, '').trim().split(/\s+/).filter(Boolean))
    .filter((words) => words.length > 0);
}

const outside = (root, file) => {
  const relative = path.relative(root, file);
  return !relative || relative.startsWith('..') || path.isAbsolute(relative);
};

/**
 * The file the package at `root` names for `library` on `rid` (its first `native <library> <rid> <path>` line), or
 * null: no such line, the file is not there, or the path leaves the package (absolute, a drive, `..`, or a link out
 * of it: lilyframe-host's rule C4).
 */
function packageNative(root, library, rid) {
  let text;
  try {
    text = fs.readFileSync(path.join(root, MANIFEST), 'utf8');
  } catch {
    return null;
  }
  const line = directives(text).find((w) => w[0] === 'native' && w.length >= 4 && w[1] === library && w[2] === rid);
  if (!line) return null;
  const relative = line.slice(3).join(' ');
  if (path.isAbsolute(relative) || /^[a-zA-Z]:/.test(relative) || relative.startsWith('\\')) return null;
  const file = path.resolve(root, relative);
  if (outside(path.resolve(root), file)) return null;
  try {
    const real = fs.realpathSync(file);
    return outside(fs.realpathSync(root), real) ? null : real;
  } catch {
    return null;
  }
}

/**
 * What the app's project gives: null when its froglet.fletproj does not list lilyframe_cronet; otherwise the
 * installed package's { library, service } for this platform, or { problem } when it is not installed or has no build
 * for this platform.
 */
function projectPackage(appPath, rid = platform()) {
  if (!appPath) return null;
  let text;
  try {
    text = fs.readFileSync(path.join(appPath, MANIFEST), 'utf8');
  } catch {
    return null;
  }
  if (!directives(text).some((w) => w[0] === 'dependency' && w[1] === PACKAGE)) return null;
  const root = path.join(appPath, '.frog', 'packages', PACKAGE);
  if (!fs.existsSync(path.join(root, MANIFEST))) return { problem: `the app lists ${PACKAGE}, which is not installed (frog install)` };
  const library = packageNative(root, 'cronet', rid);
  const service = packageNative(root, 'lilyframe_cronet_service', rid);
  if (!library || !service) return { problem: `the ${PACKAGE} package has no library and service for ${rid}` };
  return { library, service };
}

/** This checkout's build of the service, when there is one. */
function checkoutService() {
  const target = path.join(REPO, 'native', 'lilyframe-cronet', 'target');
  return [path.join(target, 'release', `lilyframe-cronet-service${EXE}`), path.join(target, 'debug', `lilyframe-cronet-service${EXE}`)].find((p) => fs.existsSync(p)) || null;
}

const warning = (message) => process.stderr.write(`unbound-electron: ${message}\n`);

/**
 * The network asked for, from the environment and the app's project: { kind: 'system' }, { kind: 'cronet', library,
 * service }, or { kind: 'error', why } (every request then fails with it).
 */
function wanted({ env = process.env, appPath = null, rid = platform(), service: defaultService = checkoutService, warn = warning } = {}) {
  const network = String(env.LILYFRAME_NETWORK || '').trim();
  if (network === 'system') return { kind: 'system' };
  if (network !== '' && network !== 'cronet') return { kind: 'error', why: `LILYFRAME_NETWORK must be 'system' or 'cronet', not '${network}'` };
  const project = projectPackage(appPath, rid);
  const library = env.LILYFRAME_CRONET || (project && project.library) || null;
  if (!library) {
    if (network === 'cronet') return { kind: 'error', why: 'LILYFRAME_NETWORK=cronet, but no Chromium library: install the lilyframe_cronet package or set LILYFRAME_CRONET' };
    if (project && project.problem) warn(`${project.problem}: Node's network serves instead`);
    return { kind: 'system' };
  }
  const service = env.UNBOUND_ELECTRON_CRONET || (project && project.service) || defaultService();
  if (!service) return { kind: 'error', why: `no lilyframe-cronet-service for Chromium's library ${library}: set UNBOUND_ELECTRON_CRONET, or build native/lilyframe-cronet` };
  return { kind: 'cronet', library, service };
}

/** Reads messages from a stream of bytes: each a line of JSON with `n`, then `n` bytes. Throws on what is not one. */
function messageReader(onMessage) {
  let buffer = Buffer.alloc(0);
  let waiting = null;
  return (chunk) => {
    buffer = buffer.length ? Buffer.concat([buffer, chunk]) : chunk;
    for (;;) {
      if (!waiting) {
        const end = buffer.indexOf(10);
        if (end < 0) return;
        const line = buffer.subarray(0, end).toString('utf8');
        buffer = buffer.subarray(end + 1);
        let message;
        try {
          message = JSON.parse(line);
        } catch {
          throw new Error(`the network service wrote what is not a message: ${JSON.stringify(line.slice(0, 80))}`);
        }
        if (!message || typeof message !== 'object' || !Number.isSafeInteger(message.n) || message.n < 0) {
          throw new Error(`the network service wrote a message without a length: ${JSON.stringify(line.slice(0, 80))}`);
        }
        waiting = message;
      }
      if (buffer.length < waiting.n) return;
      const payload = buffer.subarray(0, waiting.n);
      buffer = buffer.subarray(waiting.n);
      const message = waiting;
      waiting = null;
      onMessage(message, payload);
    }
  };
}

/** The error of a request its signal aborted (network.cjs's netError: ABORTED, -3), as Node's own. */
const aborted = () => Object.assign(new Error('The operation was aborted.'), { name: 'AbortError', code: 'ABORT_ERR' });
/** A failure as Chromium names it, as network.cjs's netError gives it: { errno, code }. */
const failed = (message, errno = -2, code = 'ERR_FAILED') => Object.assign(new Error(message), { netError: { errno, code } });

/** The service, started: requests over it, as many at once as asked. */
class Service {
  constructor(child, version) {
    this.child = child;
    this.version = version;
    this.lastId = 0;
    this.requests = new Map();
    this.dead = null;
  }

  /**
   * Starts the service at `file` with Chromium's `library`: resolves once it is ready, rejects with why it is not
   * (it could not start, said `fatal`, or exited first).
   */
  static start(file, library, { spawnService = spawn } = {}) {
    return new Promise((resolve, reject) => {
      let child;
      try {
        child = spawnService(file, [library], { stdio: ['pipe', 'pipe', 'inherit'], windowsHide: true });
      } catch (e) {
        reject(new Error(`${file}: ${e.message}`));
        return;
      }
      let service = null;
      const read = messageReader((message, payload) => {
        if (!service) {
          if (message.op === 'ready') {
            service = new Service(child, String(message.version || ''));
            service._idle();
            resolve(service);
          } else {
            reject(new Error(message.op === 'fatal' ? String(message.message) : `the network service began with ${JSON.stringify(message.op)}, not ready`));
            child.kill();
          }
          return;
        }
        service._message(message, payload);
      });
      child.stdout.on('data', (chunk) => {
        try {
          read(chunk);
        } catch (e) {
          if (service) service._die(e.message);
          else reject(e);
          child.kill();
        }
      });
      child.on('error', (e) => {
        if (service) service._die(e.message);
        else reject(new Error(`${file}: ${e.message}`));
      });
      // ('close', not 'exit': what it wrote before exiting, a `fatal` line, is read first.)
      child.on('close', (code, signal) => {
        const why = `the network service exited (${signal || `code ${code}`})`;
        if (service) service._die(why);
        else reject(new Error(why));
      });
      // A write to a service that has gone is reported by its exit.
      child.stdin.on('error', () => {});
    });
  }

  /**
   * One request: resolves with { head, bytes } (head: the service's `head` message: status, statusText, headers as
   * [name, value] pairs, location…), rejects with an Error carrying `netError` { errno, code }, after `timeoutMs` with
   * one whose code is ETIMEDOUT (as network.cjs's send), or, when `signal` aborts, with an AbortError (netError:
   * ABORTED). Either cancels the request in the service. Headers are [name, value] pairs.
   */
  request(url, { method = 'GET', headers = [], body = null, timeoutMs = 0, signal = null } = {}) {
    if (this.dead) return Promise.reject(failed(this.dead));
    if (signal && signal.aborted) return Promise.reject(aborted());
    const id = ++this.lastId;
    return new Promise((resolve, reject) => {
      const request = { head: null, chunks: [], resolve, reject, timer: null, unlisten: null };
      this.requests.set(id, request);
      if (this.requests.size === 1) this._busy();
      if (timeoutMs > 0) {
        request.timer = setTimeout(() => {
          this._write({ id, op: 'cancel' });
          this._settle(id, Object.assign(new Error('timed out'), { code: 'ETIMEDOUT' }));
        }, timeoutMs);
      }
      if (signal) {
        const abort = () => {
          this._write({ id, op: 'cancel' });
          this._settle(id, aborted());
        };
        signal.addEventListener('abort', abort, { once: true });
        request.unlisten = () => signal.removeEventListener('abort', abort);
      }
      this._write({ id, op: 'send', url, method, headers }, body);
    });
  }

  /** Ends the service: what is in flight fails. */
  close() {
    this._die('the network service was closed');
    this.child.stdin.end();
  }

  _write(message, payload = null) {
    const bytes = payload && payload.length ? payload : null;
    this.child.stdin.write(`${JSON.stringify({ ...message, n: bytes ? bytes.length : 0 })}\n`);
    if (bytes) this.child.stdin.write(bytes);
  }

  _message(message, payload) {
    const request = this.requests.get(message.id);
    // A request settled already (timed out, cancelled): what the service still says of it is dropped.
    if (!request) return;
    switch (message.op) {
      case 'head':
        request.head = message;
        break;
      case 'data':
        request.chunks.push(payload);
        break;
      case 'end':
        if (!request.head) this._settle(message.id, failed('the network service ended a request without its head'));
        else this._settle(message.id, null, { head: request.head, bytes: Buffer.concat(request.chunks) });
        break;
      case 'error':
        this._settle(message.id, Object.assign(failed(String(message.message), Number(message.net) || -2, String(message.name || 'ERR_FAILED')), request.head ? { unboundCut: true } : {}));
        break;
      default:
        this._settle(message.id, failed(`the network service said ${JSON.stringify(message.op)}`));
    }
  }

  _settle(id, error, value) {
    const request = this.requests.get(id);
    if (!request) return;
    this.requests.delete(id);
    if (request.timer) clearTimeout(request.timer);
    if (request.unlisten) request.unlisten();
    if (this.requests.size === 0) this._idle();
    if (error) request.reject(error);
    else request.resolve(value);
  }

  _die(why) {
    if (this.dead) return;
    this.dead = why;
    for (const id of [...this.requests.keys()]) this._settle(id, failed(why));
  }

  // The service keeps the main process alive only while it has requests to answer, as a socket does.
  _busy() {
    if (typeof this.child.ref === 'function') this.child.ref();
    if (this.child.stdout && typeof this.child.stdout.ref === 'function') this.child.stdout.ref();
  }

  _idle() {
    if (typeof this.child.unref === 'function') this.child.unref();
    if (this.child.stdout && typeof this.child.stdout.unref === 'function') this.child.stdout.unref();
    if (this.child.stdin && typeof this.child.stdin.unref === 'function') this.child.stdin.unref();
  }
}

/**
 * The network chosen from what is wanted: { kind: 'system' }, { kind: 'cronet', service }, or
 * { kind: 'unavailable', why } (every request fails with it).
 */
async function choose(w, { start = Service.start, warn = warning, trace = process.env.LILYFRAME_TRACE_NET === '1' } = {}) {
  let chosen;
  if (w.kind === 'error') {
    warn(w.why);
    chosen = { kind: 'unavailable', why: w.why };
  } else if (w.kind === 'system') {
    chosen = { kind: 'system' };
  } else {
    try {
      chosen = { kind: 'cronet', service: await start(w.service, w.library) };
    } catch (e) {
      warn(`Chromium's network is required and cannot be used: ${e.message}`);
      chosen = { kind: 'unavailable', why: e.message };
    }
  }
  if (trace) {
    if (chosen.kind === 'cronet') process.stderr.write(`net: cronet ${chosen.service.version} (${w.library})\n`);
    else if (chosen.kind === 'system') process.stderr.write('net: system\n');
    else process.stderr.write(`net: unavailable: ${chosen.why}\n`);
  }
  return chosen;
}

let processNetwork = null;

/** The process's network: chosen on the first call (the app's folder from `appPath()`), then kept. */
function network(appPath = () => null) {
  if (!processNetwork) {
    let folder = null;
    try {
      folder = appPath();
    } catch {}
    processNetwork = choose(wanted({ appPath: folder }));
  }
  return processNetwork;
}

/** A request body as bytes: a Buffer, a typed array or ArrayBuffer, or a string (UTF-8, as nodeSend sends it). */
function bodyBytes(body) {
  if (Buffer.isBuffer(body)) return body;
  if (typeof body === 'string') return Buffer.from(body, 'utf8');
  if (ArrayBuffer.isView(body)) return Buffer.from(body.buffer, body.byteOffset, body.byteLength);
  if (body instanceof ArrayBuffer) return Buffer.from(body);
  throw new TypeError(`a request body of type ${Object.prototype.toString.call(body)} cannot go to Chromium's network`);
}

/**
 * One request through the service, as network.cjs's send answers: { status, statusText, headers, setCookies, bytes },
 * redirects not followed. The body is decoded by Chromium: its Content-Encoding and Content-Length go, as nodeSend
 * drops them; a header sent more than once is joined with ', ', Set-Cookie's lines apart. A header whose value is null
 * or undefined is not sent (as nodeSend). `signal` cancels it (Service.request).
 */
async function send(service, url, { method = 'GET', headers = {}, body = null, timeoutMs = 0, signal = null } = {}) {
  const upper = String(method || 'GET').toUpperCase();
  const hasBody = body != null && upper !== 'GET' && upper !== 'HEAD';
  const pairs = Object.entries(headers || {}).filter(([, v]) => v != null).map(([k, v]) => [k, Array.isArray(v) ? v.join(', ') : String(v)]);
  const { head, bytes } = await service.request(url, { method: upper, headers: pairs, body: hasBody ? bodyBytes(body) : null, timeoutMs, signal });
  const out = {};
  const setCookies = [];
  for (const [name, value] of head.headers || []) {
    const k = String(name).toLowerCase();
    if (k === 'set-cookie') setCookies.push(value);
    else if (k !== 'content-encoding' && k !== 'content-length') out[k] = k in out ? `${out[k]}, ${value}` : value;
  }
  return { status: head.status, statusText: head.statusText || '', headers: out, setCookies, bytes: upper === 'HEAD' ? Buffer.alloc(0) : bytes };
}

module.exports = { platform, directives, packageNative, projectPackage, wanted, messageReader, Service, choose, network, send };
