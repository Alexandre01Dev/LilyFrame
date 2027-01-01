'use strict';
// A packaged VS Code reads node_modules.asar as a folder, sometimes by direct file access. Its resolved
// dependencies must stay inside its own app root. Keep that layout in Scalpel's private run folder, which
// the host removes when the run ends. Neither hooks on imports nor a shared archive cache can do both.

const fs = require('node:fs');
const path = require('node:path');
const crypto = require('node:crypto');

const ARCHIVE = 'node_modules.asar';
const MIB = 1024 * 1024;
const CLONE = fs.constants.COPYFILE_EXCL | fs.constants.COPYFILE_FICLONE;
// macOS: the system's own clone of files and folders, which takes no time and no room for what is in them: `to` is what `from` is there, or the folder
// that several go in. False where there is none. (Node's `COPYFILE_FICLONE` writes them anew there, whatever its name: 2 GB at each start of VS Code.)
function cloned(from, to) {
  if (process.platform !== 'darwin' || fs.lstatSync(from[0]).dev !== fs.lstatSync(path.dirname(to)).dev) return false;
  return require('node:child_process').spawnSync('/bin/cp', ['-c', '-R', '-P', ...from, to], { stdio: 'ignore', shell: false, env: { PATH: '/usr/bin:/bin' } }).status === 0;
}
const record = (v) => v && typeof v === 'object' && !Array.isArray(v);

function check(ok, reason) {
  if (!ok) throw new Error('Scalpel: node_modules.asar: ' + reason);
}

function child(dir, name) {
  check(name && name !== '.' && name !== '..' && !/[/\\:\0]/.test(name), 'unsafe entry name');
  if (process.platform === 'win32') {
    check(!/[ .]$|^(con|prn|aux|nul|com[1-9]|lpt[1-9])(\.|$)/i.test(name), 'unsafe Windows entry');
  }
  return path.join(dir, name);
}

function read(fd, bytes, at) {
  let n = 0;
  while (n < bytes.length) {
    const got = fs.readSync(fd, bytes, n, bytes.length - n, at + n);
    check(got, 'truncated archive');
    n += got;
  }
}

function digest(file, buffer) {
  const hash = crypto.createHash('sha256');
  const fd = fs.openSync(file, fs.constants.O_RDONLY | (fs.constants.O_NOFOLLOW || 0));
  try {
    for (let n; (n = fs.readSync(fd, buffer)) > 0;) hash.update(buffer.subarray(0, n));
    return hash.digest('hex');
  } finally {
    fs.closeSync(fd);
  }
}

// Only a Mach-O executable, library or bundle with an embedded signature in every slice can have
// gained bytes when signed. The signature itself is checked by macOS, never by this format check.
function signedMachO(file, size) {
  const fd = fs.openSync(file, 'r');
  const bytes = (at, length) => {
    const b = Buffer.alloc(length);
    read(fd, b, at);
    return b;
  };
  function slice(at, length) {
    if (length < 32 || at + length > size) return false;
    const head = bytes(at, 32);
    const magic = head.readUInt32LE(0);
    if (magic !== 0xfeedfacf || ![2, 6, 8].includes(head.readUInt32LE(12))) return false;
    const commands = head.readUInt32LE(16);
    const span = head.readUInt32LE(20);
    if (span > MIB || span + 32 > length || commands > span / 8) return false;
    const table = bytes(at + 32, span);
    let p = 0;
    for (let i = 0; i < commands && p + 8 <= span; i++) {
      const step = table.readUInt32LE(p + 4);
      if (step < 8 || p + step > span) return false;
      if (table.readUInt32LE(p) === 0x1d && step === 16) { // LC_CODE_SIGNATURE
        const offset = table.readUInt32LE(p + 8);
        const count = table.readUInt32LE(p + 12);
        return offset >= 32 + span && count >= 12 && offset + count <= length &&
          bytes(at + offset, 4).readUInt32BE() === 0xfade0cc0;
      }
      p += step;
    }
    return false;
  }
  try {
    const head = bytes(0, 8);
    if (head.readUInt32BE() !== 0xcafebabe) return slice(0, size);
    const count = head.readUInt32BE(4);
    if (!count || count > 16) return false;
    const table = bytes(8, 20 * count);
    for (let i = 0; i < count; i++) {
      if (!slice(table.readUInt32BE(i * 20 + 8), table.readUInt32BE(i * 20 + 12))) return false;
    }
    return true;
  } finally {
    fs.closeSync(fd);
  }
}

function unchanged(file, before) {
  const after = fs.lstatSync(file, { bigint: true });
  check(fs.realpathSync.native(file) === file && after.isFile() && before.dev === after.dev &&
    before.ino === after.ino && before.ctimeNs === after.ctimeNs && before.size === after.size, 'source changed');
}

// Signing a macOS application after packaging can resize the external Mach-O files. Verify the complete
// installed bundle once and bind each such private copy to the exact file that the system checked.
// (It begins with the copy, a second and a half for VS Code's, and its word is waited for at the end: what each file was before it began is kept.)
function verifying(bundle, scratch) {
  const before = new Map();
  const look = (dir) => {
    for (const name of fs.readdirSync(dir)) {
      const file = child(dir, name);
      const st = fs.lstatSync(file, { bigint: true });
      if (st.isDirectory()) look(file);
      else before.set(file, st);
    }
  };
  look(path.join(bundle, 'Contents', 'Resources', 'app', ARCHIVE + '.unpacked'));
  const said = path.join(scratch, 'verified');
  const run = require('node:child_process').spawn('/bin/sh', ['-c', "trap 'kill $!' TERM; /usr/bin/codesign --verify --strict --deep \"$1\" & wait $!; echo $? > \"$2.part\"; /bin/mv \"$2.part\" \"$2\"", 'sh', bundle, said], {
    stdio: 'ignore', shell: false,
    env: { HOME: scratch, CFFIXED_USER_HOME: scratch, TMPDIR: scratch, PATH: '/usr/bin:/bin' },
  });
  run.on('error', () => {});
  run.unref();
  const until = Date.now() + 30000;
  return {
    before,
    passed() {
      const wait = new Int32Array(new SharedArrayBuffer(4));
      while (run.pid && Date.now() < until && !fs.existsSync(said)) Atomics.wait(wait, 0, 0, 5);
      try {
        const word = fs.readFileSync(said, 'utf8');
        fs.unlinkSync(said);
        return word === '0\n';
      } catch {
        run.kill();
        return false;
      }
    },
  };
}

function verifySigned(verified, signed, buffer) {
  check(verified.passed(), 'application signature verification failed');
  for (const { original, before, loose, copied } of signed) {
    unchanged(original, before);
    const expected = digest(original, buffer);
    check(expected === digest(loose, buffer) && expected === digest(copied, buffer), 'signed copy mismatch');
    unchanged(original, before);
  }
}

// Keep the header and payload on the same descriptor. Reject links and stream the files in bounded pieces.
function unpack(file, dest, charge, verified) {
  const fd = fs.openSync(file, fs.constants.O_RDONLY | (fs.constants.O_NOFOLLOW || 0));
  try {
    const before = fs.fstatSync(fd, { bigint: true });
    const stat = fs.fstatSync(fd);
    const signed = [];
    check(stat.isFile(), 'expected an archive file');
    const head = Buffer.alloc(16);
    read(fd, head, 0);
    const header = head.readUInt32LE(4);
    const length = head.readUInt32LE(12);
    const base = 8 + header;
    check(head.readUInt32LE(0) === 4 && header === 8 + Math.ceil(length / 4) * 4 &&
      head.readUInt32LE(8) === header - 4 && base <= stat.size && length <= 64 * MIB, 'invalid header');
    const json = Buffer.alloc(length);
    read(fd, json, 16);
    const buffer = Buffer.alloc(MIB);
    // (The loose files are already private copies, made by the link-free walk below: all of them at once, then what is packed beside them.)
    const beside = fs.existsSync(dest + '.unpacked') && cloned([dest + '.unpacked'], dest);
    const walk = (entries, dir, loose, depth) => {
      check(depth <= 64 && record(entries), 'invalid directory');
      charge(0);
      if (!beside || !fs.existsSync(dir)) fs.mkdirSync(dir, { mode: 0o700 });
      // (A loose file that the archive does not name is not of it, nor one it says is packed.)
      else {
        for (const name of fs.readdirSync(dir)) {
          const entry = Object.hasOwn(entries, name) ? entries[name] : null;
          const at = path.join(dir, name);
          const there = fs.lstatSync(at).isDirectory();
          if (!record(entry) || there !== Object.hasOwn(entry, 'files') || (!there && entry.unpacked !== true)) fs.rmSync(at, { recursive: true });
        }
      }
      for (const [name, entry] of Object.entries(entries)) {
        const to = child(dir, name);
        const from = child(loose, name);
        check(record(entry) && !Object.hasOwn(entry, 'link'), 'invalid entry or link');
        if (Object.hasOwn(entry, 'files')) {
          walk(entry.files, to, from, depth + 1);
          continue;
        }
        const { size, offset, integrity } = entry;
        check(Number.isSafeInteger(size) && size >= 0, 'invalid file size');
        if (entry.unpacked === true) {
          const st = fs.lstatSync(from);
          check(st.isFile(), 'invalid unpacked file');
          charge(beside ? 0 : st.size);
          if (!beside) fs.copyFileSync(from, to, CLONE);
          if (st.size !== size) {
            check(verified && integrity?.algorithm === 'SHA256' && typeof integrity.hash === 'string' &&
              /^[a-f0-9]{64}$/.test(integrity.hash) && signedMachO(to, st.size), 'invalid unpacked file size');
            const original = path.join(file + '.unpacked', path.relative(dest, to));
            check(fs.realpathSync.native(original) === original, 'unexpected source link');
            check(verified.before.has(original), 'source changed');
            signed.push({ original, before: verified.before.get(original), loose: from, copied: to });
            continue;
          }
        } else {
          charge(size);
          check((typeof offset === 'string' && /^\d+$/.test(offset)) || Number.isSafeInteger(offset), 'invalid file offset');
          const start = Number(offset);
          check(Number.isSafeInteger(start) && start >= 0 && start <= stat.size - base - size, 'invalid file range');
          const out = fs.openSync(to, 'wx', entry.executable ? 0o700 : 0o600);
          try {
            for (let at = 0; at < size; at += buffer.length) {
              const part = buffer.subarray(0, Math.min(buffer.length, size - at));
              read(fd, part, base + start + at);
              fs.writeFileSync(out, part);
            }
          } finally {
            fs.closeSync(out);
          }
        }
        if (integrity !== undefined) {
          check(integrity?.algorithm === 'SHA256' && typeof integrity.hash === 'string', 'unsupported file integrity');
          check(digest(to, buffer) === integrity.hash, 'file integrity mismatch');
        }
      }
    };
    walk(JSON.parse(json.toString('utf8'))?.files, dest, dest + '.unpacked', 0);
    if (signed.length) {
      verifySigned(verified, signed, buffer);
      unchanged(file, before);
    }
  } finally {
    fs.closeSync(fd);
  }
}

function prepare(target) {
  const scratch = process.env.UNBOUND_ELECTRON_ASAR_SCRATCH;
  if (!scratch) return target;
  delete process.env.UNBOUND_ELECTRON_ASAR_SCRATCH;
  check(path.isAbsolute(target) && path.isAbsolute(scratch), 'expected absolute paths');
  check(fs.lstatSync(target).isDirectory(), 'invalid app directory or link');
  const source = fs.realpathSync.native(target);
  const archive = path.join(source, ARCHIVE);
  const stat = fs.lstatSync(archive, { throwIfNoEntry: false });
  if (!stat || stat.isDirectory()) return target;
  check(stat.isFile(), 'invalid archive or link');
  const parent = fs.lstatSync(scratch);
  check(parent.isDirectory() && (!process.getuid || (parent.uid === process.getuid() && !(parent.mode & 0o077))), 'expected a private run folder');
  const run = fs.realpathSync.native(scratch);
  check(run !== source && !run.startsWith(source + path.sep) && !source.startsWith(run + path.sep) &&
    !run.split(path.sep).some((part) => /\.app$/i.test(part)), 'run folder overlaps the app');

  const disk = fs.statfsSync(run);
  let left = Math.min(4 * 1024 * MIB, disk.bavail * disk.bsize - 512 * MIB);
  let count = 0;
  function charge(size) {
    left -= Math.max(size, 4096);
    check(left >= 0 && ++count <= 200000, 'not enough space or too many files');
  }
  function copy(from, to, depth) {
    check(depth <= 64, 'app folders nested too deep');
    const st = fs.lstatSync(from);
    check(st.isFile() || st.isDirectory(), 'unexpected file type or link');
    charge(st.size);
    if (st.isFile()) {
      fs.copyFileSync(from, to, CLONE);
      return;
    }
    fs.mkdirSync(to, { mode: 0o700 });
    for (const name of fs.readdirSync(from)) {
      if (from === source && name === ARCHIVE) continue;
      copy(child(from, name), child(to, name), depth + 1);
    }
  }
  // The same by the system's clone: what the copy holds is checked in it, where nobody changes it any more.
  function clone(from, to) {
    if (!cloned([from], to)) {
      fs.rmSync(to, { recursive: true, force: true });
      return false;
    }
    const look = (file, depth) => {
      check(depth <= 64, 'app folders nested too deep');
      const st = fs.lstatSync(file);
      check(st.isFile() || st.isDirectory(), 'unexpected file type or link');
      charge(0);
      if (st.isFile()) return;
      if ((st.mode & 0o700) !== 0o700) fs.chmodSync(file, 0o700);
      for (const name of fs.readdirSync(file)) look(child(file, name), depth + 1);
    };
    look(to, 0);
    fs.unlinkSync(path.join(to, ARCHIVE));
    return true;
  }

  const resources = fs.mkdtempSync(path.join(run, 'resources-'));
  const app = path.join(resources, 'app');
  try {
    const bundle = path.resolve(source, '../../..');
    const canonical = process.platform === 'darwin' && source === target && bundle.endsWith('.app') &&
      path.join(bundle, 'Contents', 'Resources', 'app') === source && fs.existsSync(archive + '.unpacked');
    const verified = canonical ? verifying(bundle, resources) : null;
    if (!clone(source, app)) copy(source, app, 0);
    const packed = path.join(app, ARCHIVE);
    unpack(archive, packed, charge, verified);
    // Node's native CJS and ESM resolvers both honour package exports. Existing loose packages take precedence.
    function packages(from, to, scoped) {
      if (!fs.existsSync(to)) fs.mkdirSync(to, { mode: 0o700 });
      const missing = [];
      for (const name of fs.readdirSync(from)) {
        const dest = child(to, name);
        if (!fs.existsSync(dest)) missing.push(name);
        else if (!scoped && name.startsWith('@')) packages(child(from, name), dest, true);
      }
      if (!missing.length || cloned(missing.map((name) => child(from, name)), to + path.sep)) return;
      for (const name of missing) {
        fs.rmSync(child(to, name), { recursive: true, force: true });
        copy(child(from, name), child(to, name), 0);
      }
    }
    packages(packed, path.join(app, 'node_modules'), false);
    process.env.UNBOUND_ELECTRON_RESOURCES = resources;
    return app;
  } catch (error) {
    fs.rmSync(resources, { recursive: true, force: true });
    throw error;
  }
}

module.exports = { prepare };
