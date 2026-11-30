
  // ---- fs: the host's system calls (sys.rs), synchronous on the script's thread, asynchronous on the host's pool. ----

  const C = info.fs;
  const fsConstants = Object.freeze({
    ...C,
    UV_FS_SYMLINK_DIR: 1, UV_FS_SYMLINK_JUNCTION: 2, UV_FS_COPYFILE_EXCL: 1, COPYFILE_EXCL: 1, UV_FS_COPYFILE_FICLONE: 2,
    COPYFILE_FICLONE: 2, UV_FS_COPYFILE_FICLONE_FORCE: 4, COPYFILE_FICLONE_FORCE: 4, UV_DIRENT_UNKNOWN: 0, UV_DIRENT_FILE: 1,
    UV_DIRENT_DIR: 2, UV_DIRENT_LINK: 3, UV_DIRENT_FIFO: 4, UV_DIRENT_SOCKET: 5, UV_DIRENT_CHAR: 6, UV_DIRENT_BLOCK: 7,
  });
  const FLAGS = {
    r: C.O_RDONLY, rs: C.O_RDONLY | C.O_SYNC, sr: C.O_RDONLY | C.O_SYNC, 'r+': C.O_RDWR, 'rs+': C.O_RDWR | C.O_SYNC, 'sr+': C.O_RDWR | C.O_SYNC,
    w: C.O_TRUNC | C.O_CREAT | C.O_WRONLY, wx: C.O_TRUNC | C.O_CREAT | C.O_WRONLY | C.O_EXCL, xw: C.O_TRUNC | C.O_CREAT | C.O_WRONLY | C.O_EXCL,
    'w+': C.O_TRUNC | C.O_CREAT | C.O_RDWR, 'wx+': C.O_TRUNC | C.O_CREAT | C.O_RDWR | C.O_EXCL, 'xw+': C.O_TRUNC | C.O_CREAT | C.O_RDWR | C.O_EXCL,
    a: C.O_APPEND | C.O_CREAT | C.O_WRONLY, ax: C.O_APPEND | C.O_CREAT | C.O_WRONLY | C.O_EXCL, xa: C.O_APPEND | C.O_CREAT | C.O_WRONLY | C.O_EXCL,
    as: C.O_APPEND | C.O_CREAT | C.O_WRONLY | C.O_SYNC, sa: C.O_APPEND | C.O_CREAT | C.O_WRONLY | C.O_SYNC,
    'a+': C.O_APPEND | C.O_CREAT | C.O_RDWR, 'ax+': C.O_APPEND | C.O_CREAT | C.O_RDWR | C.O_EXCL, 'xa+': C.O_APPEND | C.O_CREAT | C.O_RDWR | C.O_EXCL,
    'as+': C.O_APPEND | C.O_CREAT | C.O_RDWR | C.O_SYNC, 'sa+': C.O_APPEND | C.O_CREAT | C.O_RDWR | C.O_SYNC,
  };
  function flagsOf(flags, fallback = 'r') {
    if (flags == null) flags = fallback;
    if (typeof flags === 'number') return flags;
    const f = FLAGS[flags];
    if (f === undefined) throw nodeError(TypeError, 'ERR_INVALID_ARG_VALUE', `The argument 'flags' is invalid. Received '${flags}'`);
    return f;
  }
  const modeOf = (mode, fallback) => (mode == null ? fallback : typeof mode === 'string' ? parseInt(mode, 8) : mode >>> 0);

  // A path argument: a string, a Buffer, a file: URL; relative ones against the script's cwd.
  function toPath(p, name = 'path') {
    if (typeof p === 'string') {}
    else if (p instanceof Uint8Array) p = Buffer.from(p.buffer, p.byteOffset, p.byteLength).toString();
    else if (p instanceof URL || (p && typeof p === 'object' && typeof p.href === 'string' && p.protocol === 'file:')) p = fileURLToPath(p);
    else throw invalidArgType(name, 'of type string or an instance of Buffer or URL', p);
    if (p.includes('\0')) throw nodeError(TypeError, 'ERR_INVALID_ARG_VALUE', `The argument '${name}' must be a string, Uint8Array, or URL without null bytes. Received ${quoteString(p)}`);
    return p.charCodeAt(0) === 47 ? p : pathModule().resolve(cwd, p);
  }
  const encodingOf = (o, fallback) => (typeof o === 'string' ? o : o && o.encoding !== undefined ? o.encoding : fallback);
  const isUtf8 = (e) => e === 'utf8' || e === 'utf-8' || e === 'UTF-8' || e === 'UTF8';
  const decodeName = (name, encoding) => (encoding === 'buffer' ? Buffer.from(name) : name);

  class Stats {
    constructor(a) {
      this.dev = a[0]; this.mode = a[1]; this.nlink = a[2]; this.uid = a[3]; this.gid = a[4]; this.rdev = a[5]; this.blksize = a[6];
      this.ino = a[7]; this.size = a[8]; this.blocks = a[9];
      this.atimeMs = a[10]; this.mtimeMs = a[11]; this.ctimeMs = a[12]; this.birthtimeMs = a[13];
    }
    get atime() { return new Date(this.atimeMs); }
    get mtime() { return new Date(this.mtimeMs); }
    get ctime() { return new Date(this.ctimeMs); }
    get birthtime() { return new Date(this.birthtimeMs); }
    _is(t) { return (Number(this.mode) & C.S_IFMT) === t; }
    isFile() { return this._is(C.S_IFREG); }
    isDirectory() { return this._is(C.S_IFDIR); }
    isSymbolicLink() { return this._is(C.S_IFLNK); }
    isFIFO() { return this._is(C.S_IFIFO); }
    isSocket() { return this._is(C.S_IFSOCK); }
    isCharacterDevice() { return this._is(C.S_IFCHR); }
    isBlockDevice() { return this._is(C.S_IFBLK); }
  }
  for (const k of ['atime', 'mtime', 'ctime', 'birthtime']) Object.defineProperty(Stats.prototype, k, { enumerable: true });
  class BigIntStats extends Stats {
    constructor(a) {
      super(a);
      for (const k of ['dev', 'mode', 'nlink', 'uid', 'gid', 'rdev', 'blksize', 'ino', 'size', 'blocks']) this[k] = BigInt(this[k]);
      for (const k of ['atime', 'mtime', 'ctime', 'birthtime']) {
        const ms = this[k + 'Ms'];
        this[k + 'Ms'] = BigInt(Math.trunc(ms));
        this[k + 'Ns'] = BigInt(Math.trunc(ms * 1e6));
      }
    }
    get atime() { return new Date(Number(this.atimeMs)); }
    get mtime() { return new Date(Number(this.mtimeMs)); }
    get ctime() { return new Date(Number(this.ctimeMs)); }
    get birthtime() { return new Date(Number(this.birthtimeMs)); }
  }
  const statsOf = (a, o) => (o && o.bigint ? new BigIntStats(a) : new Stats(a));

  const kType = Symbol('type');
  class Dirent {
    constructor(name, type, parentPath) {
      this.name = name;
      this.parentPath = parentPath;
      this.path = parentPath;
      this[kType] = type;
    }
    isFile() { return this[kType] === 1; }
    isDirectory() { return this[kType] === 2; }
    isSymbolicLink() { return this[kType] === 3; }
    isFIFO() { return this[kType] === 4; }
    isSocket() { return this[kType] === 5; }
    isCharacterDevice() { return this[kType] === 6; }
    isBlockDevice() { return this[kType] === 7; }
  }
  function direntsOf(flat, dir, encoding) {
    const out = [];
    for (let i = 0; i < flat.length; i += 2) {
      let type = flat[i + 1];
      if (type === 0) {
        try { const st = lf.fs('lstat', dir + '/' + flat[i]); type = (st[1] & C.S_IFMT) === C.S_IFDIR ? 2 : (st[1] & C.S_IFMT) === C.S_IFREG ? 1 : (st[1] & C.S_IFMT) === C.S_IFLNK ? 3 : 0; } catch {}
      }
      out.push(new Dirent(decodeName(flat[i], encoding), type, dir));
    }
    return out;
  }

  function readdirRecursive(dir, withTypes, encoding) {
    const out = [];
    const walk = (d, prefix) => {
      for (const e of direntsOf(lf.fs('readdirTypes', d), d, 'utf8')) {
        const rel = prefix ? prefix + '/' + e.name : e.name;
        out.push(withTypes ? e : decodeName(rel, encoding));
        if (e.isDirectory()) walk(d + '/' + e.name, rel);
      }
    };
    walk(dir, '');
    return out;
  }

  // ---- Synchronous ----

  function readFileSync(file, o) {
    const encoding = encodingOf(o, null);
    const flag = o && typeof o === 'object' ? o.flag : undefined;
    if (typeof file === 'number') {
      const parts = [];
      for (;;) {
        const b = lf.fs('read', file, 65536, -1);
        if (b.length === 0) break;
        parts.push(toBuffer(b));
      }
      const all = Buffer.concat(parts);
      return encoding ? all.toString(encoding) : all;
    }
    const p = toPath(file);
    if (flag !== undefined && flag !== 'r') {
      const fd = lf.fs('open', p, flagsOf(flag), 0o666);
      try { return readFileSync(fd, o); } finally { lf.fs('close', fd); }
    }
    if (encoding && isUtf8(encoding)) return lf.fs('readFileUtf8', p);
    const b = toBuffer(lf.fs('readFile', p));
    return encoding ? b.toString(encoding) : b;
  }
  // What writeFile is given, as the host takes it: a string (UTF-8) or bytes.
  function dataOf(data, encoding) {
    if (typeof data === 'string') return encoding && !isUtf8(encoding) ? Buffer.from(data, encoding) : data;
    if (ArrayBuffer.isView(data)) return data;
    if (data instanceof ArrayBuffer) return new Uint8Array(data);
    throw invalidArgType('data', 'of type string or an instance of Buffer, TypedArray, or DataView', data);
  }
  function writeFileSync(file, data, o) {
    const encoding = encodingOf(o, 'utf8');
    const flag = o && typeof o === 'object' && o.flag !== undefined ? flagsOf(o.flag) : null;
    const mode = o && typeof o === 'object' ? modeOf(o.mode, 0o666) : 0o666;
    const d = dataOf(data, encoding);
    if (typeof file === 'number') {
      lf.fs('write', file, d, null);
      return;
    }
    lf.fs('writeFile', toPath(file, 'file'), d, flag, mode);
  }
  function appendFileSync(file, data, o) {
    o = typeof o === 'string' ? { encoding: o } : { ...o };
    if (o.flag === undefined) o.flag = 'a';
    writeFileSync(file, data, o);
  }
  function statSync(p, o) {
    try {
      return statsOf(lf.fs('stat', toPath(p)), o);
    } catch (e) {
      if (o && o.throwIfNoEntry === false && e.code === 'ENOENT') return undefined;
      throw e;
    }
  }
  function lstatSync(p, o) {
    try {
      return statsOf(lf.fs('lstat', toPath(p)), o);
    } catch (e) {
      if (o && o.throwIfNoEntry === false && e.code === 'ENOENT') return undefined;
      throw e;
    }
  }
  function readdirSync(p, o) {
    const dir = toPath(p);
    const encoding = encodingOf(o, 'utf8');
    const withTypes = !!(o && o.withFileTypes);
    if (o && o.recursive) return readdirRecursive(dir, withTypes, encoding);
    if (withTypes) return direntsOf(lf.fs('readdirTypes', dir), dir, encoding);
    const names = lf.fs('readdir', dir);
    return encoding === 'buffer' ? names.map((n) => Buffer.from(n)) : names;
  }
  function mkdirSync(p, o) {
    const recursive = typeof o === 'object' && o !== null && !!o.recursive;
    const mode = modeOf(typeof o === 'object' && o !== null ? o.mode : o, 0o777);
    return lf.fs('mkdir', toPath(p), recursive, mode);
  }
  function readSync(fd, buffer, offset, length, position) {
    if (typeof offset === 'object' && offset !== null) ({ offset = 0, length = buffer.byteLength - offset, position = null } = offset);
    offset = offset === undefined ? 0 : offset;
    length = length === undefined ? buffer.byteLength - offset : length;
    if (length === 0) return 0;
    const pos = position == null || position === -1 ? -1 : Number(position);
    const b = lf.fs('read', fd, length, pos);
    new Uint8Array(buffer.buffer, buffer.byteOffset + offset, b.length).set(b);
    return b.length;
  }
  function writeArgs(buffer, offset, length, position) {
    if (typeof buffer === 'string') {
      // writeSync(fd, string[, position[, encoding]])
      const encoding = typeof length === 'string' ? length : 'utf8';
      return [isUtf8(encoding) ? buffer : Buffer.from(buffer, encoding), offset == null ? null : offset];
    }
    if (typeof offset === 'object' && offset !== null) ({ offset = 0, length = buffer.byteLength - offset, position = null } = offset);
    offset = offset == null ? 0 : offset;
    length = length == null ? buffer.byteLength - offset : length;
    const view = new Uint8Array(buffer.buffer, buffer.byteOffset + offset, length);
    return [view, position == null ? null : position];
  }
  function writeSync(fd, buffer, offset, length, position) {
    const [data, pos] = writeArgs(buffer, offset, length, position);
    return lf.fs('write', fd, data, pos);
  }
  function rmSync(p, o = {}) {
    lf.fs('rm', toPath(p), !!o.recursive, !!o.force);
  }
  function rmdirSync(p, o = {}) {
    lf.fs('rmdir', toPath(p), !!o.recursive);
  }
  function copyFileSync(src, dest, mode = 0) {
    lf.fs('copyFile', toPath(src, 'src'), toPath(dest, 'dest'), mode);
  }
  function cpSync(src, dest, o = {}) {
    src = toPath(src, 'src');
    dest = toPath(dest, 'dest');
    const st = lf.fs(o.dereference ? 'stat' : 'lstat', src);
    const kind = st[1] & C.S_IFMT;
    if (o.filter && !o.filter(src, dest)) return;
    if (kind === C.S_IFDIR) {
      if (!o.recursive) throw nodeError(Error, 'ERR_FS_EISDIR', `Recursive option is required to copy a directory: ${src}`);
      lf.fs('mkdir', dest, true, 0o777);
      for (const name of lf.fs('readdir', src)) cpSync(src + '/' + name, dest + '/' + name, o);
    } else if (kind === C.S_IFLNK) {
      if (o.force !== false) try { lf.fs('unlink', dest); } catch {}
      lf.fs('symlink', lf.fs('readlink', src), dest);
    } else {
      if (o.errorOnExist && o.force === false && lf.fs('exists', dest)) throw nodeError(Error, 'ERR_FS_CP_EEXIST', `Target already exists: ${dest}`);
      if (o.force !== false || !lf.fs('exists', dest)) lf.fs('copyFile', src, dest, 0);
    }
  }
  const timeOf = (t) => (t instanceof Date ? t.getTime() / 1000 : typeof t === 'string' ? Number(t) : Number(t));
  function realpathSync(p, o) {
    const r = lf.fs('realpath', toPath(p));
    return encodingOf(o, 'utf8') === 'buffer' ? Buffer.from(r) : r;
  }
  realpathSync.native = realpathSync;
  function existsSync(p) {
    try { return lf.fs('exists', toPath(p)); } catch { return false; }
  }
  function mkdtempSync(prefix, o) {
    const r = lf.fs('mkdtemp', toPath(prefix, 'prefix'));
    return encodingOf(o, 'utf8') === 'buffer' ? Buffer.from(r) : r;
  }
  function accessSync(p, mode = C.F_OK) {
    lf.fs('access', toPath(p), mode);
  }

  // ---- Asynchronous: the same calls on the host's pool. ----

  // A Node callback's call: (err, value) on the loop, as Node's.
  function call(op, args, transform, callback) {
    if (typeof callback !== 'function') throw invalidArgType('cb', 'of type function', callback);
    lf.fsAsync(newRequest((e, v) => (e ? callback(e) : callback(null, transform ? transform(v) : v))), op, ...args);
  }
  const lastCallback = (args) => {
    const cb = args[args.length - 1];
    if (typeof cb !== 'function') throw invalidArgType('cb', 'of type function', cb);
    return cb;
  };
  function readFileAsync(file, o, callback) {
    if (typeof o === 'function') { callback = o; o = undefined; }
    const encoding = encodingOf(o, null);
    if (typeof file === 'number') {
      const parts = [];
      const next = () => call('read', [file, 65536, -1], null, (e, b) => {
        if (e) return callback(e);
        if (b.length === 0) {
          const all = Buffer.concat(parts);
          return callback(null, encoding ? all.toString(encoding) : all);
        }
        parts.push(toBuffer(b));
        next();
      });
      return next();
    }
    let p;
    try { p = toPath(file); } catch (e) { return process.nextTick(callback, e); }
    const flag = o && typeof o === 'object' ? o.flag : undefined;
    if (flag !== undefined && flag !== 'r') {
      return call('open', [p, flagsOf(flag), 0o666], null, (e, fd) => {
        if (e) return callback(e);
        readFileAsync(fd, o, (e2, v) => call('close', [fd], null, () => callback(e2, v)));
      });
    }
    if (encoding && isUtf8(encoding)) return call('readFileUtf8', [p], null, callback);
    call('readFile', [p], (b) => (encoding ? toBuffer(b).toString(encoding) : toBuffer(b)), callback);
  }
  function writeFileAsync(file, data, o, callback) {
    if (typeof o === 'function') { callback = o; o = undefined; }
    let args;
    try {
      const encoding = encodingOf(o, 'utf8');
      const flag = o && typeof o === 'object' && o.flag !== undefined ? flagsOf(o.flag) : null;
      const mode = o && typeof o === 'object' ? modeOf(o.mode, 0o666) : 0o666;
      const d = dataOf(data, encoding);
      if (typeof file === 'number') return call('write', [file, d, null], () => undefined, callback);
      args = [toPath(file, 'file'), d, flag, mode];
    } catch (e) {
      return process.nextTick(callback, e);
    }
    call('writeFile', args, () => undefined, callback);
  }
  const pathCall = (op, transform) => (p, ...rest) => {
    const cb = lastCallback(rest);
    let path;
    try { path = toPath(p); } catch (e) { return process.nextTick(cb, e); }
    call(op, [path], transform, cb);
  };
  const none = () => undefined;

  const fs = {
    constants: fsConstants,
    F_OK: C.F_OK, R_OK: C.R_OK, W_OK: C.W_OK, X_OK: C.X_OK,
    Stats, BigIntStats, Dirent,
    readFileSync, writeFileSync, appendFileSync, statSync, lstatSync, readdirSync, mkdirSync, readSync, writeSync, rmSync, rmdirSync,
    copyFileSync, cpSync, realpathSync, existsSync, mkdtempSync, accessSync,
    fstatSync: (fd, o) => statsOf(lf.fs('fstat', fd), o),
    openSync: (p, flags, mode) => lf.fs('open', toPath(p), flagsOf(flags), modeOf(mode, 0o666)),
    closeSync: (fd) => { lf.fs('close', fd); },
    unlinkSync: (p) => { lf.fs('unlink', toPath(p)); },
    renameSync: (a, b) => { lf.fs('rename', toPath(a, 'oldPath'), toPath(b, 'newPath')); },
    linkSync: (a, b) => { lf.fs('link', toPath(a, 'existingPath'), toPath(b, 'newPath')); },
    symlinkSync: (target, p) => { lf.fs('symlink', typeof target === 'string' ? target : toPath(target, 'target'), toPath(p)); },
    readlinkSync: (p, o) => { const r = lf.fs('readlink', toPath(p)); return encodingOf(o, 'utf8') === 'buffer' ? Buffer.from(r) : r; },
    chmodSync: (p, mode) => { lf.fs('chmod', toPath(p), modeOf(mode)); },
    lchmodSync: (p, mode) => { lf.fs('chmod', toPath(p), modeOf(mode)); },
    fchmodSync: (fd, mode) => { lf.fs('fchmod', fd, modeOf(mode)); },
    chownSync: (p, uid, gid) => { lf.fs('chown', toPath(p), uid, gid); },
    lchownSync: (p, uid, gid) => { lf.fs('chown', toPath(p), uid, gid); },
    fchownSync: () => {},
    utimesSync: (p, a, m) => { lf.fs('utimes', toPath(p), timeOf(a), timeOf(m)); },
    lutimesSync: (p, a, m) => { lf.fs('utimes', toPath(p), timeOf(a), timeOf(m)); },
    futimesSync: (fd, a, m) => { lf.fs('futimes', fd, timeOf(a), timeOf(m)); },
    fsyncSync: (fd) => { lf.fs('fsync', fd); },
    fdatasyncSync: (fd) => { lf.fs('fsync', fd); },
    ftruncateSync: (fd, len = 0) => { lf.fs('ftruncate', fd, len); },
    truncateSync: (p, len = 0) => { if (typeof p === 'number') lf.fs('ftruncate', p, len); else lf.fs('truncate', toPath(p), len); },
    readvSync: (fd, buffers, position) => {
      let total = 0;
      for (const b of buffers) {
        const n = readSync(fd, b, 0, b.byteLength, position == null ? null : position + total);
        total += n;
        if (n < b.byteLength) break;
      }
      return total;
    },
    writevSync: (fd, buffers, position) => {
      let total = 0;
      for (const b of buffers) total += writeSync(fd, b, 0, b.byteLength, position == null ? null : position + total);
      return total;
    },
    opendirSync: (p, o) => new Dir(toPath(p), o),
    statfsSync: () => ({ type: 0, bsize: 4096, blocks: 0, bfree: 0, bavail: 0, files: 0, ffree: 0 }),

    readFile: readFileAsync,
    writeFile: writeFileAsync,
    appendFile(file, data, o, cb) {
      if (typeof o === 'function') { cb = o; o = undefined; }
      o = typeof o === 'string' ? { encoding: o } : { ...o };
      if (o.flag === undefined) o.flag = 'a';
      writeFileAsync(file, data, o, cb);
    },
    stat(p, o, cb) {
      if (typeof o === 'function') { cb = o; o = undefined; }
      let path;
      try { path = toPath(p); } catch (e) { return process.nextTick(cb, e); }
      call('stat', [path], (a) => statsOf(a, o), cb);
    },
    lstat(p, o, cb) {
      if (typeof o === 'function') { cb = o; o = undefined; }
      let path;
      try { path = toPath(p); } catch (e) { return process.nextTick(cb, e); }
      call('lstat', [path], (a) => statsOf(a, o), cb);
    },
    fstat(fd, o, cb) {
      if (typeof o === 'function') { cb = o; o = undefined; }
      call('fstat', [fd], (a) => statsOf(a, o), cb);
    },
    readdir(p, o, cb) {
      if (typeof o === 'function') { cb = o; o = undefined; }
      let dir;
      try { dir = toPath(p); } catch (e) { return process.nextTick(cb, e); }
      const encoding = encodingOf(o, 'utf8');
      if (o && o.recursive) {
        let r;
        try { r = readdirRecursive(dir, !!o.withFileTypes, encoding); } catch (e) { return process.nextTick(cb, e); }
        return process.nextTick(cb, null, r);
      }
      if (o && o.withFileTypes) return call('readdirTypes', [dir], (flat) => direntsOf(flat, dir, encoding), cb);
      call('readdir', [dir], (names) => (encoding === 'buffer' ? names.map((n) => Buffer.from(n)) : names), cb);
    },
    mkdir(p, o, cb) {
      if (typeof o === 'function') { cb = o; o = undefined; }
      let path;
      try { path = toPath(p); } catch (e) { return process.nextTick(cb, e); }
      const recursive = typeof o === 'object' && o !== null && !!o.recursive;
      call('mkdir', [path, recursive, modeOf(typeof o === 'object' && o !== null ? o.mode : o, 0o777)], null, cb);
    },
    open(p, flags, mode, cb) {
      if (typeof flags === 'function') { cb = flags; flags = 'r'; mode = 0o666; }
      else if (typeof mode === 'function') { cb = mode; mode = 0o666; }
      let path, f;
      try { path = toPath(p); f = flagsOf(flags); } catch (e) { return process.nextTick(cb, e); }
      call('open', [path, f, modeOf(mode, 0o666)], null, cb);
    },
    close(fd, cb = () => {}) { call('close', [fd], none, cb); },
    read(fd, buffer, offset, length, position, cb) {
      if (typeof buffer === 'function') { cb = buffer; buffer = Buffer.alloc(16384); offset = 0; length = buffer.byteLength; position = null; }
      else if (typeof offset === 'function') { cb = offset; offset = 0; length = buffer.byteLength; position = null; }
      else if (typeof offset === 'object' && offset !== null && typeof length === 'function') { cb = length; ({ offset = 0, length = buffer.byteLength - offset, position = null } = offset); }
      if (length === 0) return process.nextTick(cb, null, 0, buffer);
      const pos = position == null || position === -1 ? -1 : Number(position);
      lf.fsAsync(newRequest((e, b) => {
        if (e) return cb(e);
        new Uint8Array(buffer.buffer, buffer.byteOffset + offset, b.length).set(b);
        cb(null, b.length, buffer);
      }), 'read', fd, length, pos);
    },
    write(fd, buffer, offset, length, position, cb) {
      cb = [offset, length, position, cb].find((f) => typeof f === 'function');
      if (typeof offset === 'function') offset = undefined;
      if (typeof length === 'function') length = undefined;
      if (typeof position === 'function') position = undefined;
      const [data, pos] = writeArgs(buffer, offset, length, position);
      call('write', [fd, data, pos], null, (e, n) => (e ? cb(e) : cb(null, n, buffer)));
    },
    unlink: pathCall('unlink', none),
    rmdir(p, o, cb) {
      if (typeof o === 'function') { cb = o; o = {}; }
      call('rmdir', [toPath(p), !!(o && o.recursive)], none, cb);
    },
    rm(p, o, cb) {
      if (typeof o === 'function') { cb = o; o = {}; }
      call('rm', [toPath(p), !!o.recursive, !!o.force], none, cb);
    },
    rename(a, b, cb) { call('rename', [toPath(a, 'oldPath'), toPath(b, 'newPath')], none, cb); },
    link(a, b, cb) { call('link', [toPath(a, 'existingPath'), toPath(b, 'newPath')], none, cb); },
    symlink(target, p, type, cb) {
      if (typeof type === 'function') cb = type;
      call('symlink', [typeof target === 'string' ? target : toPath(target, 'target'), toPath(p)], none, cb);
    },
    readlink(p, o, cb) {
      if (typeof o === 'function') { cb = o; o = undefined; }
      call('readlink', [toPath(p)], (r) => (encodingOf(o, 'utf8') === 'buffer' ? Buffer.from(r) : r), cb);
    },
    realpath(p, o, cb) {
      if (typeof o === 'function') { cb = o; o = undefined; }
      call('realpath', [toPath(p)], (r) => (encodingOf(o, 'utf8') === 'buffer' ? Buffer.from(r) : r), cb);
    },
    copyFile(src, dest, mode, cb) {
      if (typeof mode === 'function') { cb = mode; mode = 0; }
      call('copyFile', [toPath(src, 'src'), toPath(dest, 'dest'), mode], none, cb);
    },
    cp(src, dest, o, cb) {
      if (typeof o === 'function') { cb = o; o = {}; }
      try { cpSync(src, dest, o); } catch (e) { return process.nextTick(cb, e); }
      process.nextTick(cb, null);
    },
    access(p, mode, cb) {
      if (typeof mode === 'function') { cb = mode; mode = C.F_OK; }
      let path;
      try { path = toPath(p); } catch (e) { return process.nextTick(cb, e); }
      call('access', [path, mode], none, cb);
    },
    exists(p, cb) {
      let path;
      try { path = toPath(p); } catch { return process.nextTick(cb, false); }
      lf.fsAsync(newRequest((e, v) => cb(!e && v)), 'exists', path);
    },
    chmod(p, mode, cb) { call('chmod', [toPath(p), modeOf(mode)], none, cb); },
    lchmod(p, mode, cb) { call('chmod', [toPath(p), modeOf(mode)], none, cb); },
    fchmod(fd, mode, cb) { call('fchmod', [fd, modeOf(mode)], none, cb); },
    chown(p, uid, gid, cb) { call('chown', [toPath(p), uid, gid], none, cb); },
    lchown(p, uid, gid, cb) { call('chown', [toPath(p), uid, gid], none, cb); },
    fchown(fd, uid, gid, cb) { process.nextTick(cb, null); },
    utimes(p, a, m, cb) { call('utimes', [toPath(p), timeOf(a), timeOf(m)], none, cb); },
    lutimes(p, a, m, cb) { call('utimes', [toPath(p), timeOf(a), timeOf(m)], none, cb); },
    futimes(fd, a, m, cb) { call('futimes', [fd, timeOf(a), timeOf(m)], none, cb); },
    fsync(fd, cb) { call('fsync', [fd], none, cb); },
    fdatasync(fd, cb) { call('fsync', [fd], none, cb); },
    ftruncate(fd, len, cb) {
      if (typeof len === 'function') { cb = len; len = 0; }
      call('ftruncate', [fd, len], none, cb);
    },
    truncate(p, len, cb) {
      if (typeof len === 'function') { cb = len; len = 0; }
      if (typeof p === 'number') call('ftruncate', [p, len], none, cb);
      else call('truncate', [toPath(p), len], none, cb);
    },
    mkdtemp(prefix, o, cb) {
      if (typeof o === 'function') { cb = o; o = undefined; }
      call('mkdtemp', [toPath(prefix, 'prefix')], (r) => (encodingOf(o, 'utf8') === 'buffer' ? Buffer.from(r) : r), cb);
    },
    opendir(p, o, cb) {
      if (typeof o === 'function') { cb = o; o = undefined; }
      let d;
      try { d = new Dir(toPath(p), o); } catch (e) { return process.nextTick(cb, e); }
      process.nextTick(cb, null, d);
    },
    statfs(p, o, cb) { if (typeof o === 'function') cb = o; process.nextTick(cb, null, fs.statfsSync()); },
  };
  fs.realpath.native = fs.realpath;
  fs.exists[promisifyCustom] = (p) => new Promise((resolve) => fs.exists(p, resolve));
  fs.read[promisifyCustom] = (fd, buffer, offset, length, position) =>
    new Promise((resolve, reject) => fs.read(fd, buffer, offset, length, position, (e, bytesRead, b) => (e ? reject(e) : resolve({ bytesRead, buffer: b }))));
  fs.write[promisifyCustom] = (fd, buffer, ...rest) =>
    new Promise((resolve, reject) => fs.write(fd, buffer, ...rest, (e, bytesWritten, b) => (e ? reject(e) : resolve({ bytesWritten, buffer: b }))));

  class Dir {
    constructor(path, o) {
      this.path = path;
      this._entries = direntsOf(lf.fs('readdirTypes', path), path, encodingOf(o, 'utf8'));
      this._closed = false;
    }
    readSync() { return this._entries.shift() || null; }
    read(cb) {
      const v = this.readSync();
      if (typeof cb === 'function') return process.nextTick(cb, null, v);
      return Promise.resolve(v);
    }
    closeSync() { this._closed = true; }
    close(cb) {
      this._closed = true;
      if (typeof cb === 'function') return process.nextTick(cb, null);
      return Promise.resolve();
    }
    async *[Symbol.asyncIterator]() {
      let e;
      while ((e = this.readSync()) !== null) yield e;
      this._closed = true;
    }
  }
  fs.Dir = Dir;

  // ---- watch, watchFile: the host does not watch for the script (VS Code's own watchers run in its main side). ----

  class FSWatcher extends EventEmitter {
    close() { this.emit('close'); }
    ref() { return this; }
    unref() { return this; }
  }
  class StatWatcher extends EventEmitter {
    ref() { return this; }
    unref() { return this; }
  }
  fs.FSWatcher = FSWatcher;
  fs.StatWatcher = StatWatcher;
  fs.watch = (p, o, listener) => {
    toPath(p, 'filename');
    const w = new FSWatcher();
    if (typeof o === 'function') listener = o;
    if (typeof listener === 'function') w.on('change', listener);
    return w;
  };
  fs.watchFile = () => new StatWatcher();
  fs.unwatchFile = () => {};

  // ---- Streams ----

  function streams() {
    return builtin('stream');
  }
  let ReadStreamClass = null, WriteStreamClass = null;
  function ReadStreamOf() {
    if (ReadStreamClass !== null) return ReadStreamClass;
    const { Readable } = streams();
    ReadStreamClass = class ReadStream extends Readable {
      constructor(path, o) {
        o = typeof o === 'string' ? { encoding: o } : { ...o };
        super({ highWaterMark: o.highWaterMark || 65536, encoding: o.encoding, emitClose: o.emitClose !== false, autoDestroy: o.autoClose !== false });
        this.path = typeof path === 'string' || path instanceof URL || Buffer.isBuffer(path) ? toPath(path) : undefined;
        this.fd = o.fd === undefined ? null : typeof o.fd === 'object' ? o.fd.fd : o.fd;
        this.flags = o.flags === undefined ? 'r' : o.flags;
        this.mode = o.mode === undefined ? 0o666 : o.mode;
        this.start = o.start;
        this.end = o.end === undefined ? Infinity : o.end;
        this.pos = this.start;
        this.bytesRead = 0;
        this.pending = true;
        this.autoClose = o.autoClose !== false;
        if (this.fd === null) {
          fs.open(this.path, this.flags, this.mode, (e, fd) => {
            if (e) return this.destroy(e);
            this.fd = fd;
            this.pending = false;
            this.emit('open', fd);
            this.emit('ready');
            if (this._waiting) { this._waiting = false; this._read(this.readableHighWaterMark); }
          });
        } else {
          this.pending = false;
        }
      }
      _read(n) {
        if (this.fd === null) { this._waiting = true; return; }
        let toRead = n;
        if (this.end !== Infinity) toRead = Math.min(n, this.end - (this.pos === undefined ? this.bytesRead : this.pos) + 1);
        if (toRead <= 0) return this.push(null);
        lf.fsAsync(newRequest((e, b) => {
          if (e) return this.destroy(e);
          if (b.length === 0) return this.push(null);
          if (this.pos !== undefined) this.pos += b.length;
          this.bytesRead += b.length;
          this.push(toBuffer(b));
        }), 'read', this.fd, toRead, this.pos === undefined ? -1 : this.pos);
      }
      _destroy(err, cb) {
        if (this.fd !== null && this.autoClose) {
          const fd = this.fd;
          this.fd = null;
          fs.close(fd, () => cb(err));
        } else cb(err);
      }
      close(cb) {
        if (typeof cb === 'function') this.once('close', cb);
        this.destroy();
      }
    };
    return ReadStreamClass;
  }
  function WriteStreamOf() {
    if (WriteStreamClass !== null) return WriteStreamClass;
    const { Writable } = streams();
    WriteStreamClass = class WriteStream extends Writable {
      constructor(path, o) {
        o = typeof o === 'string' ? { encoding: o } : { ...o };
        super({ highWaterMark: o.highWaterMark, decodeStrings: true, emitClose: o.emitClose !== false, autoDestroy: o.autoClose !== false });
        this.path = typeof path === 'string' || path instanceof URL || Buffer.isBuffer(path) ? toPath(path) : undefined;
        this.fd = o.fd === undefined ? null : typeof o.fd === 'object' ? o.fd.fd : o.fd;
        this.flags = o.flags === undefined ? 'w' : o.flags;
        this.mode = o.mode === undefined ? 0o666 : o.mode;
        this.start = o.start;
        this.pos = this.start;
        this.bytesWritten = 0;
        this.pending = true;
        this.autoClose = o.autoClose !== false;
        this._queued = [];
        if (this.fd === null) {
          fs.open(this.path, this.flags, this.mode, (e, fd) => {
            if (e) return this.destroy(e);
            this.fd = fd;
            this.pending = false;
            this.emit('open', fd);
            this.emit('ready');
            for (const q of this._queued.splice(0)) q();
          });
        } else this.pending = false;
      }
      _write(chunk, encoding, cb) {
        if (this.fd === null) { this._queued.push(() => this._write(chunk, encoding, cb)); return; }
        lf.fsAsync(newRequest((e, n) => {
          if (e) return cb(e);
          this.bytesWritten += n;
          if (this.pos !== undefined) this.pos += n;
          cb();
        }), 'write', this.fd, chunk, this.pos === undefined ? null : this.pos);
      }
      _final(cb) {
        if (this.fd === null) { this._queued.push(() => this._final(cb)); return; }
        cb();
      }
      _destroy(err, cb) {
        if (this.fd !== null && this.autoClose) {
          const fd = this.fd;
          this.fd = null;
          fs.close(fd, () => cb(err));
        } else cb(err);
      }
      close(cb) {
        if (typeof cb === 'function') this.once('close', cb);
        if (!this.writableEnded) this.end();
        else this.destroy();
      }
      destroySoon() { this.end(); }
    };
    return WriteStreamClass;
  }
  Object.defineProperty(fs, 'ReadStream', { get: ReadStreamOf, enumerable: true, configurable: true });
  Object.defineProperty(fs, 'WriteStream', { get: WriteStreamOf, enumerable: true, configurable: true });
  fs.createReadStream = (p, o) => new (ReadStreamOf())(p, o);
  fs.createWriteStream = (p, o) => new (WriteStreamOf())(p, o);

  // ---- fs/promises ----

  const fsp = (op, ...args) => new Promise((resolve, reject) => {
    const cb = (e, ...v) => (e ? reject(e) : resolve(v[0]));
    fs[op](...args, cb);
  });
  class FileHandle extends EventEmitter {
    constructor(fd) { super(); this.fd = fd; }
    getAsyncId() { return this.fd; }
    read(buffer, offset, length, position) {
      if (buffer === undefined || (typeof buffer === 'object' && !ArrayBuffer.isView(buffer))) {
        const o = buffer || {};
        buffer = o.buffer || Buffer.alloc(16384);
        ({ offset = 0, length = buffer.byteLength - offset, position = null } = o);
      }
      return new Promise((resolve, reject) => fs.read(this.fd, buffer, offset ?? 0, length ?? buffer.byteLength, position ?? null, (e, bytesRead) => (e ? reject(e) : resolve({ bytesRead, buffer }))));
    }
    write(buffer, ...rest) {
      return new Promise((resolve, reject) => fs.write(this.fd, buffer, ...rest, (e, bytesWritten) => (e ? reject(e) : resolve({ bytesWritten, buffer }))));
    }
    readFile(o) { return new Promise((resolve, reject) => readFileAsync(this.fd, o, (e, v) => (e ? reject(e) : resolve(v)))); }
    writeFile(data, o) { return new Promise((resolve, reject) => writeFileAsync(this.fd, data, o, (e) => (e ? reject(e) : resolve()))); }
    appendFile(data, o) { return this.writeFile(data, o); }
    stat(o) { return new Promise((resolve, reject) => fs.fstat(this.fd, o, (e, s) => (e ? reject(e) : resolve(s)))); }
    truncate(len = 0) { return fsp('ftruncate', this.fd, len); }
    sync() { return fsp('fsync', this.fd); }
    datasync() { return fsp('fsync', this.fd); }
    chmod(mode) { return fsp('fchmod', this.fd, mode); }
    chown() { return Promise.resolve(); }
    utimes(a, m) { return fsp('futimes', this.fd, a, m); }
    async readv(buffers, position) { return { bytesRead: fs.readvSync(this.fd, buffers, position), buffers }; }
    async writev(buffers, position) { return { bytesWritten: fs.writevSync(this.fd, buffers, position), buffers }; }
    createReadStream(o) { return fs.createReadStream(null, { ...o, fd: this.fd }); }
    createWriteStream(o) { return fs.createWriteStream(null, { ...o, fd: this.fd }); }
    async *readLines(o) {
      const text = await this.readFile({ encoding: (o && o.encoding) || 'utf8' });
      const lines = text.split(/\r?\n/);
      if (lines.length && lines[lines.length - 1] === '') lines.pop();
      yield* lines;
    }
    close() {
      if (this.fd === -1) return Promise.resolve();
      const fd = this.fd;
      this.fd = -1;
      return fsp('close', fd).then(() => { this.emit('close'); });
    }
    [Symbol.asyncDispose || Symbol.for('nodejs.asyncDispose')]() { return this.close(); }
  }
  const promises = {
    constants: fsConstants,
    FileHandle,
    open: (p, flags, mode) => fsp('open', p, flags === undefined ? 'r' : flags, mode === undefined ? 0o666 : mode).then((fd) => new FileHandle(fd)),
    readFile: (file, o) => (file instanceof FileHandle ? file.readFile(o) : new Promise((resolve, reject) => readFileAsync(file, o, (e, v) => (e ? reject(e) : resolve(v))))),
    writeFile: (file, data, o) => (file instanceof FileHandle ? file.writeFile(data, o)
      : new Promise((resolve, reject) => {
        if (data && typeof data === 'object' && !ArrayBuffer.isView(data) && !(data instanceof ArrayBuffer) && (Symbol.asyncIterator in data || Symbol.iterator in data)) {
          (async () => {
            const parts = [];
            for await (const c of data) parts.push(typeof c === 'string' ? Buffer.from(c) : c);
            return Buffer.concat(parts);
          })().then((all) => writeFileAsync(file, all, o, (e) => (e ? reject(e) : resolve())), reject);
          return;
        }
        writeFileAsync(file, data, o, (e) => (e ? reject(e) : resolve()));
      })),
    appendFile: (file, data, o) => fsp('appendFile', file, data, o === undefined ? {} : o),
    stat: (p, o) => fsp('stat', p, o),
    lstat: (p, o) => fsp('lstat', p, o),
    readdir: (p, o) => fsp('readdir', p, o),
    mkdir: (p, o) => fsp('mkdir', p, o),
    rmdir: (p, o) => fsp('rmdir', p, o || {}),
    rm: (p, o) => fsp('rm', p, o || {}),
    unlink: (p) => fsp('unlink', p),
    rename: (a, b) => fsp('rename', a, b),
    link: (a, b) => fsp('link', a, b),
    symlink: (t, p, type) => fsp('symlink', t, p, type),
    readlink: (p, o) => fsp('readlink', p, o),
    realpath: (p, o) => fsp('realpath', p, o),
    copyFile: (a, b, mode) => fsp('copyFile', a, b, mode || 0),
    cp: (a, b, o) => fsp('cp', a, b, o || {}),
    access: (p, mode) => fsp('access', p, mode === undefined ? C.F_OK : mode),
    chmod: (p, mode) => fsp('chmod', p, mode),
    lchmod: (p, mode) => fsp('lchmod', p, mode),
    chown: (p, u, g) => fsp('chown', p, u, g),
    lchown: (p, u, g) => fsp('lchown', p, u, g),
    utimes: (p, a, m) => fsp('utimes', p, a, m),
    lutimes: (p, a, m) => fsp('lutimes', p, a, m),
    truncate: (p, len) => fsp('truncate', p, len || 0),
    mkdtemp: (prefix, o) => fsp('mkdtemp', prefix, o),
    opendir: (p, o) => fsp('opendir', p, o),
    statfs: (p, o) => fsp('statfs', p, o),
    watch: () => ({ [Symbol.asyncIterator]() { return { next: () => new Promise(() => {}), return: () => Promise.resolve({ done: true }) }; } }),
  };
  fs.promises = promises;
  defineBuiltin('fs', () => fs);
  defineBuiltin('fs/promises', () => promises);
