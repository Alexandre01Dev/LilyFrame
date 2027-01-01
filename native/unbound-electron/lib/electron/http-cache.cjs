'use strict';
/**
 * A session's HTTP cache (`session.setHttpCache`; Electron's sessions have Chromium's): what servers let a browser keep
 * of their answers, kept on disk and used again without the network, or after asking the server whether it changed
 * (RFC 9111, as a private cache). On for a session that keeps its data, as Electron's, in its folder; never for one in memory. Chromium's switches are read:
 * `--disable-http-cache`, `--disk-cache-size`.
 *
 *   session.setHttpCache({ folder, maxBytes })   in `folder`, 200 MB at most
 *   session.setHttpCache(null)                   off: nothing read, nothing written
 *   await session.clearCache()                   what is kept removed, whether it is on or not
 *   await session.getCacheSize()                 the bytes kept
 *
 * Kept by the site of the window's page as well as by address, and by the iframe's when it is of another site (Chromium's
 * network isolation key): a site cannot tell, by how fast an answer comes, what another one loaded. A file that a page and
 * such an iframe both use is asked of the server by each. Nothing is kept of a session in memory, of an answer marked
 * `no-store`, of a part of a file (Range), of a request with an Authorization or a condition of its own.
 *
 * One file an answer, of this user alone (0600 in a folder 0700), written aside and renamed: a header (JSON, with some
 * room after it, so that an answer the server says is still good has only its header written again), then the body as
 * the page reads it (its Content-Encoding undone). A file that is not whole, or not the answer its name says, is no
 * answer: it is removed.
 */
const path = require('node:path');
const fs = require('node:fs');
const crypto = require('node:crypto');
const zlib = require('node:zlib');

const MAX_BYTES = 200 * 1024 * 1024;
/** What is kept when the disk is nearly full (less than LOW_DISK bytes free as the session starts). */
const LOW_BYTES = 64 * 1024 * 1024;
const LOW_DISK = 2 * 1024 * 1024 * 1024;
/** Its own folder in the one it is given. */
const ANSWERS = 'answers';
const FILE = /^[0-9a-f]{40}\.ubc(\.\d+\.\d+\.tmp)?$/;
const MAGIC = Buffer.from('UBHC0001');
/** MAGIC, then three 32-bit numbers: the header's room, its length, the body's CRC. */
const HEAD = MAGIC.length + 12;
/** The room left after a header, for what a 304 adds to it. */
const ROOM = 512;
const YEAR = 365 * 24 * 3600 * 1000;
/** How often a file's date says that it was used, at most. */
const TOUCH = 3600 * 1000;
const SAFE = new Set(['GET', 'HEAD', 'OPTIONS', 'TRACE']);
/** The statuses kept: Chromium's, but for errors (another load asks again). */
const KEPT = new Set([200, 203, 301, 308]);
const CONDITIONS = ['if-match', 'if-none-match', 'if-modified-since', 'if-unmodified-since', 'if-range'];

const crc32 = zlib.crc32 || (() => 0);
/** A request header an answer depends on, as it is kept: not its value (a Cookie's is a secret). */
const mark = (v) => (v === undefined ? null : crypto.createHash('sha256').update(v).digest('hex').slice(0, 32));

/** An object of headers by their names in small letters. */
function small(headers) {
  const out = Object.create(null);
  for (const [k, v] of Object.entries(headers || {})) if (v != null) out[k.toLowerCase()] = Array.isArray(v) ? v.join(', ') : String(v);
  return out;
}

/** A Cache-Control's directives: `{ name: value }`, '' for one without. */
function directives(value) {
  const out = Object.create(null);
  for (const m of String(value || '').matchAll(/([a-z0-9-]+)(?:\s*=\s*(?:"([^"]*)"|([^\s,]+)))?/gi)) out[m[1].toLowerCase()] ??= m[2] ?? m[3] ?? '';
  return out;
}

const seconds = (v) => (/^\d+$/.test(String(v || '').trim()) ? Math.min(Number(v), 2 ** 31) * 1000 : null);

/**
 * What an answer's headers say of keeping it, asked at `asked` and come at `came` (ms): null when it is not kept, else
 * `{ fresh (ms it is used without asking), stale (ms more it is used while the server is asked), age (its age as it
 * came) }`: RFC 9111's 4.2, a year for a permanent redirect, a tenth of its age for a file with no date to end.
 */
function lifetime(status, headers, asked, came) {
  if (!KEPT.has(status)) return null;
  const h = small(headers);
  const cc = directives(h['cache-control']);
  if (cc['no-store'] !== undefined || h['content-range'] !== undefined || String(h.vary || '').split(',').some((v) => v.trim() === '*')) return null;
  const date = Date.parse(h.date);
  const made = Number.isNaN(date) ? came : date;
  const age = Math.max(0, came - made, (seconds(h.age) || 0) + Math.max(0, came - asked));
  const asks = cc['no-cache'] !== undefined || (h['cache-control'] === undefined && /(^|[\s,])no-cache([\s,]|$)/i.test(h.pragma || ''));
  let fresh = 0;
  if (!asks) {
    const max = seconds(cc['max-age']);
    if (cc['max-age'] !== undefined) fresh = max || 0;
    else if (h.expires !== undefined) fresh = Math.max(0, (Date.parse(h.expires) || 0) - made);
    else if (cc['must-revalidate'] === undefined) {
      const changed = Date.parse(h['last-modified']);
      if (status === 301 || status === 308) fresh = YEAR;
      else if (!Number.isNaN(changed)) fresh = Math.max(0, (made - changed) / 10);
    }
  }
  const stale = asks || cc['must-revalidate'] !== undefined ? 0 : seconds(cc['stale-while-revalidate']) || 0;
  if (fresh + stale === 0 && !h.etag && !h['last-modified']) return null;
  return { fresh, stale, age };
}

class HttpCache {
  /** `defaultFolder()`: where the session keeps its answers when it is not told, null for one that keeps nothing. `usual()`: how it is before `set`, asked
   *  once something is to be sent (an application names its folder and its switches before); null for off. */
  constructor(defaultFolder, usual = () => null) {
    this._default = defaultFolder;
    this._usual = usual;
    this._on = null;
    this._folder = null;
    this._kept = new Map(); // name -> { size, used, touched }, the least recently used first
    this._total = 0;
    this._ready = null;
    this._asking = new Set(); // the names asked of the server while their stale answer is used
    this._begun = false; // whether `usual` was asked
    this._writes = new Set();
    this._writing = new Map(); // name -> the write of it under way: who asks for it again waits for that
    this._count = 0;
  }

  /** Whether it was told what to keep, and did not say nothing. */
  get asked() {
    return this._usual === null && !!this._on;
  }

  /** As it is before anybody says anything. */
  _begin() {
    if (this._usual === null) return;
    const options = this._usual();
    if (options) this._turn(options);
    this._begun = true;
  }

  set(options) {
    this._usual = null;
    this._turn(options);
  }
  _turn(options) {
    this._on = null;
    this._ready = null;
    this._kept.clear();
    this._total = 0;
    if (!options) return;
    const usual = this._default();
    if (!usual) return;
    const folder = options.folder === undefined ? usual : options.folder;
    if (typeof folder !== 'string' || !path.isAbsolute(folder)) throw new TypeError('setHttpCache: folder is the full path of a folder');
    const max = options.maxBytes === undefined ? MAX_BYTES : options.maxBytes;
    if (!Number.isFinite(max) || max < 0) throw new TypeError('setHttpCache: maxBytes is a number of bytes');
    this._folder = path.join(folder, ANSWERS);
    this._on = { max: Math.floor(max) };
  }

  /** The folder, made or looked at once: what it holds, the last used last. False when it cannot be trusted. */
  _open() {
    const on = this._on;
    this._ready ??= (async () => {
      try {
        await fs.promises.mkdir(this._folder, { recursive: true, mode: 0o700 });
        const st = await fs.promises.lstat(this._folder);
        if (!st.isDirectory() || (process.getuid && (st.uid !== process.getuid() || (st.mode & 0o022) !== 0))) throw new Error('not a folder of this user alone');
        const disk = await fs.promises.statfs(this._folder).catch(() => null);
        if (disk && disk.bavail * disk.bsize < LOW_DISK) on.max = Math.min(on.max, LOW_BYTES);
        const names = (await fs.promises.readdir(this._folder)).filter((n) => FILE.test(n));
        const files = await Promise.all(names.map(async (n) => ({ n, st: await fs.promises.stat(path.join(this._folder, n)).catch(() => null) })));
        const found = files.filter((f) => f.st).sort((a, b) => a.st.mtimeMs - b.st.mtimeMs);
        for (const { n, st: s } of found) {
          // (One a browser that ended did not finish.)
          if (n.endsWith('.tmp')) fs.promises.rm(path.join(this._folder, n), { force: true }).catch(() => {});
          else {
            this._kept.set(n, { size: s.size, touched: s.mtimeMs });
            this._total += s.size;
          }
        }
        this._trim();
        return true;
      } catch (e) {
        process.stderr.write(`unbound-electron: no HTTP cache in ${this._folder}: ${e.message}\n`);
        if (this._on === on) this._on = null;
        return false;
      }
    })();
    return this._ready;
  }

  /**
   * `send(url, init)`, or what is kept of its answer. `site`: the window's page's, its iframe's beside it. `init.cache`: 'validate' (a reload:
   * the server is asked), 'bypass' (nothing kept is used), or a fetch's own mode ('no-store', 'reload', 'no-cache',
   * 'force-cache', 'only-if-cached'). An answer that was kept says so (`fromCache`).
   */
  async send(site, url, init, send) {
    const method = String(init.method || 'GET').toUpperCase();
    const { cache, ...rest } = init;
    const plain = { ...rest, cache: cache === 'validate' || cache === 'no-cache' ? 'validate' : ['bypass', 'reload', 'no-store'].includes(cache) ? 'bypass' : null };
    if (!this._begun) this._begin();
    // (`stream`: the main process's own request, never kept; a page's says so, `stream` 'page', and is.)
    if (!this._on || (init.stream && init.stream !== 'page')) return send(url, plain);
    if (method !== 'GET') {
      const answer = await send(url, plain);
      // (What it may have changed is no longer known: RFC 9111's 4.4.)
      // (Once it is kept, if that is under way: forgotten before, it was kept after, and given in place of what had changed.)
      if (!SAFE.has(method) && answer.status >= 200 && answer.status < 400) {
        const name = this._name(site, url);
        await this._writing.get(name);
        await this._forget(name);
      }
      return answer;
    }
    const asks = small(init.headers);
    if (asks.range !== undefined || asks.authorization !== undefined || CONDITIONS.some((k) => asks[k] !== undefined)) return send(url, plain);
    const own = directives(asks['cache-control']);
    if (cache === 'no-store' || own['no-store'] !== undefined) return send(url, plain);
    const bypass = plain.cache === 'bypass' || own['no-cache'] !== undefined || (asks['cache-control'] === undefined && /no-cache/i.test(asks.pragma || ''));
    const validate = plain.cache === 'validate' || own['max-age'] === '0';
    const name = this._name(site, url);
    if (!(await this._open())) return send(url, plain);
    const kept = bypass ? null : await this._read(name, site, url, asks);
    const condition = {};
    if (kept) {
      const { life, came, headers } = kept.meta;
      const now = Date.now();
      const age = now < came ? Infinity : life.age + now - came;
      const any = cache === 'force-cache' || cache === 'only-if-cached';
      if (any || (!validate && age < life.fresh)) return this._used(name, kept);
      const h = small(headers);
      if (h.etag) condition['If-None-Match'] = h.etag;
      if (h['last-modified']) condition['If-Modified-Since'] = h['last-modified'];
      if (!validate && age < life.fresh + life.stale) {
        if (!this._asking.has(name)) {
          this._asking.add(name);
          const { signal, stream, ...later } = plain;
          this._ask(name, site, url, later, asks, kept, condition, send)
            .catch(() => {})
            .finally(() => this._asking.delete(name));
        }
        return this._used(name, kept);
      }
    }
    if (cache === 'only-if-cached') throw Object.assign(new Error(`not in the cache: ${url}`), { code: 'ERR_CACHE_MISS' });
    return this._ask(name, site, url, plain, asks, kept, condition, send);
  }

  /** The server asked, whether what is `kept` is still good when it can be told; its answer kept if it may be. */
  async _ask(name, site, url, init, asks, kept, condition, send) {
    const asked = Date.now();
    const answer = await send(url, { ...init, headers: { ...init.headers, ...condition } });
    const came = Date.now();
    if (kept && answer.status === 304 && Object.keys(condition).length) {
      // (The headers of the 304 in place of those kept, but for those that are of its own body: RFC 9111's 3.2.)
      const headers = { ...kept.meta.headers };
      for (const [k, v] of Object.entries(answer.headers || {})) {
        const low = k.toLowerCase();
        if (['content-length', 'content-encoding', 'transfer-encoding', 'content-range', 'content-type'].includes(low)) continue;
        for (const old of Object.keys(headers)) if (old.toLowerCase() === low) delete headers[old];
        headers[k] = v;
      }
      const life = lifetime(kept.meta.status, headers, asked, came);
      const again = { meta: { ...kept.meta, headers, life: life || { fresh: 0, stale: 0, age: 0 }, came }, bytes: kept.bytes };
      if (life) this._later(name, this._write(name, again.meta, kept.bytes, true));
      else await this._forget(name);
      return { ...this._answer(again), setCookies: answer.setCookies };
    }
    const life = answer.stream || Buffer.isBuffer(answer.bytes) ? lifetime(answer.status, answer.headers, asked, came) : null;
    const most = this._on ? this._on.max / 8 : 0;
    if (life && this._on && (answer.stream ? answer.length || 0 : answer.bytes.length) <= most) {
      const vary = {};
      for (const n of String(small(answer.headers).vary || '').split(',')) if (n.trim()) vary[n.trim().toLowerCase()] = mark(asks[n.trim().toLowerCase()]);
      const meta = { site, url, status: answer.status, statusText: answer.statusText || '', headers: { ...answer.headers }, vary, life, came };
      const write = (bytes) => this._later(name, this._write(name, { ...meta, length: bytes.length }, bytes, false));
      // (A body that comes as it is read is kept once its reader has it whole, if it is not too long then: `keep`.)
      if (answer.stream) answer.keep = { most, write };
      else write(answer.bytes);
    } else if (kept) await this._forget(name);
    return answer;
  }

  _answer({ meta, bytes }) {
    return { status: meta.status, statusText: meta.statusText, headers: { ...meta.headers }, setCookies: [], bytes, fromCache: true };
  }

  _used(name, kept) {
    const of = this._kept.get(name);
    if (of) {
      this._kept.delete(name);
      this._kept.set(name, of);
      const now = Date.now();
      if (now - of.touched > TOUCH) {
        of.touched = now;
        fs.promises.utimes(path.join(this._folder, name), now / 1000, now / 1000).catch(() => {});
      }
    }
    return this._answer(kept);
  }

  _name(site, url) {
    return `${crypto.createHash('sha256').update(`${site}\n${url.replace(/#.*$/s, '')}`).digest('hex').slice(0, 40)}.ubc`;
  }

  /** What is kept under `name`, if it answers this request: whole, of this site and address, asked with the same
   *  headers where its answer depends on them. */
  async _read(name, site, url, asks) {
    // (An answer a page has whole is asked for again at once by some: from what is being kept, not from the server.)
    await this._writing.get(name);
    if (!this._kept.has(name)) return null;
    const folder = this._folder;
    let file;
    try {
      file = await fs.promises.readFile(path.join(folder, name));
    } catch {
      this._drop(name);
      return null;
    }
    let meta = null;
    try {
      const room = file.readUInt32LE(MAGIC.length);
      const length = file.readUInt32LE(MAGIC.length + 4);
      if (file.subarray(0, MAGIC.length).equals(MAGIC) && length <= room) meta = JSON.parse(file.toString('utf8', HEAD, HEAD + length));
      const bytes = file.subarray(HEAD + room);
      if (!meta || meta.site !== site || meta.url !== url.replace(/#.*$/s, '') || meta.length !== bytes.length || crc32(bytes) !== file.readUInt32LE(MAGIC.length + 8)) throw new Error('not whole');
      for (const [k, v] of Object.entries(meta.vary)) if (mark(asks[k]) !== v) return null;
      // (Kept from a request without CORS, whose answer did not say who may read it: asked again by one with it.)
      const allowed = small(meta.headers)['access-control-allow-origin'];
      if (asks.origin !== undefined && allowed !== '*' && allowed !== asks.origin) return null;
      return { meta, bytes };
    } catch {
      await this._forget(name);
      return null;
    }
  }

  /** `meta` and `bytes` kept under `name`; only the header written again when the body is the one there (`same`). */
  async _write(name, meta, bytes, same) {
    const folder = this._folder;
    const target = path.join(folder, name);
    const json = Buffer.from(JSON.stringify({ ...meta, url: meta.url.replace(/#.*$/s, '') }));
    if (same && this._kept.has(name)) {
      const f = await fs.promises.open(target, fs.constants.O_RDWR | (fs.constants.O_NOFOLLOW || 0)).catch(() => null);
      if (f) {
        try {
          const start = Buffer.alloc(HEAD);
          await f.read(start, 0, HEAD, 0);
          if (start.subarray(0, MAGIC.length).equals(MAGIC) && json.length <= start.readUInt32LE(MAGIC.length)) {
            start.writeUInt32LE(json.length, MAGIC.length + 4);
            await f.write(Buffer.concat([start, json]), 0, HEAD + json.length, 0);
            return;
          }
        } finally {
          await f.close();
        }
      }
    }
    const room = json.length + ROOM;
    const start = Buffer.alloc(HEAD + room, 0x20);
    MAGIC.copy(start);
    start.writeUInt32LE(room, MAGIC.length);
    start.writeUInt32LE(json.length, MAGIC.length + 4);
    start.writeUInt32LE(crc32(bytes), MAGIC.length + 8);
    json.copy(start, HEAD);
    const aside = `${target}.${process.pid}.${this._count++}.tmp`;
    try {
      const f = await fs.promises.open(aside, 'wx', 0o600);
      try {
        await f.writev([start, bytes]);
      } finally {
        await f.close();
      }
      await fs.promises.rename(aside, target);
    } catch (e) {
      await fs.promises.rm(aside, { force: true }).catch(() => {});
      throw e;
    }
    if (folder !== this._folder || !this._on) return;
    this._drop(name);
    this._kept.set(name, { size: start.length + bytes.length, touched: Date.now() });
    this._total += start.length + bytes.length;
    this._trim();
  }

  /** A write nobody waits for (a full disk loses the page nothing), but who asks for the same address again, `clear` and
   *  the tests (`settled`). */
  _later(name, write) {
    const done = write.catch(() => {}).finally(() => {
      this._writes.delete(done);
      if (this._writing.get(name) === done) this._writing.delete(name);
    });
    this._writes.add(done);
    this._writing.set(name, done);
  }
  async settled() {
    while (this._writes.size) await Promise.all(this._writes);
  }

  _drop(name) {
    const of = this._kept.get(name);
    if (!of) return;
    this._total -= of.size;
    this._kept.delete(name);
  }
  async _forget(name) {
    if (!this._kept.has(name)) return;
    this._drop(name);
    await fs.promises.rm(path.join(this._folder, name), { force: true }).catch(() => {});
  }
  /** The least recently used gone, down to nine tenths of what may be kept once it is passed. */
  _trim() {
    if (!this._on || this._total <= this._on.max) return;
    for (const name of [...this._kept.keys()]) {
      if (this._total <= this._on.max * 0.9) return;
      this._forget(name);
    }
  }

  async clear() {
    const usual = this._default();
    const folder = this._folder || (usual && path.join(usual, ANSWERS));
    if (!folder) return;
    await this.settled();
    this._kept.clear();
    this._total = 0;
    const names = await fs.promises.readdir(folder).catch(() => []);
    await Promise.all(names.filter((n) => FILE.test(n)).map((n) => fs.promises.rm(path.join(folder, n), { force: true })));
  }
  async size() {
    if (!this._begun) this._begin();
    if (!this._on || !(await this._open())) return 0;
    await this.settled();
    return this._total;
  }
}

/**
 * The answers to CORS's preflights a session has had, for as long as they say (Access-Control-Max-Age: 5 s when they do
 * not, two hours at most, as Chromium's): in memory, by site, origin and address.
 */
class PreflightCache {
  constructor() {
    this._kept = new Map();
  }
  get(key) {
    const of = this._kept.get(key);
    if (of && of.until > Date.now()) return of;
    this._kept.delete(key);
    return null;
  }
  set(key, status, headers) {
    const max = small(headers)['access-control-max-age'];
    const ms = max === undefined ? 5000 : Math.min(seconds(max) || 0, 7200 * 1000);
    if (!ms) return;
    if (this._kept.size >= 1000) this._kept.delete(this._kept.keys().next().value);
    this._kept.set(key, { status, headers, until: Date.now() + ms });
  }
  clear() {
    this._kept.clear();
  }
}

module.exports = { HttpCache, PreflightCache, lifetime };
