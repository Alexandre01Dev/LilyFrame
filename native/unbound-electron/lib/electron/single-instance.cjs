'use strict';
// One instance of an app at a time (`app.requestSingleInstanceLock`): of the starts of an app on one profile (`userData`), one has
// the lock; every other is told no, at once, and what it was started with is given to the one that has it, which hears
// `second-instance`. Two copies on one profile each write their files whole, over the other's.
//
// The lock is a file of the profile, `unbound-instance`, that holds the number of its process and when it started: only the start
// that makes it has it, of several at once too. A process that was killed leaves it: the next start sees that nobody is behind the
// number any more, and takes it, one start at a time (`-freeing`), after reading it again. What the others say comes as files of a
// folder (`-inbox`), written before the call returns: an app that is told no quits, and would not live to send it.
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { execFileSync } = require('node:child_process');

const LOCK = 'unbound-instance';
/** Between two ways to say when one process started (ms). */
const APART = 5000;
/** How long a start may take to free the lock, one that was killed at it not waited for longer; and to write it (ms). */
const FREEING = 10000;
const WRITING = 500;
/** The longest a message may be. */
const MOST = 4 * 1024 * 1024;

function isAlive(pid) {
  try {
    process.kill(pid, 0);
    return true;
  } catch (e) {
    return e.code !== 'ESRCH';
  }
}
/** On Linux, which start of the machine a process is of and when in it, whatever the clock says; undefined elsewhere. */
function bornOf(pid) {
  try {
    const stat = fs.readFileSync(`/proc/${pid}/stat`, 'latin1');
    // (Its name, in brackets, may hold anything.)
    const ticks = stat.slice(stat.lastIndexOf(')') + 2).split(' ')[19];
    return `${fs.readFileSync('/proc/sys/kernel/random/boot_id', 'latin1').trim()} ${ticks}`;
  } catch {
    return undefined;
  }
}
/** When a process started (ms), as macOS keeps it; null where it is not known. (Asked and read in UTC: `ps` says it in its own time
 *  zone, which may not be this process's.) */
function startOf(pid) {
  if (process.platform !== 'darwin') return null;
  try {
    const said = execFileSync('/bin/ps', ['-o', 'lstart=', '-p', String(pid)], { encoding: 'utf8', env: { LC_ALL: 'C', TZ: 'UTC' }, stdio: ['ignore', 'pipe', 'ignore'], timeout: 2000 });
    return Date.parse(`${said.trim()} UTC`) || null;
  } catch {
    return null;
  }
}

/** Who has the lock: `{ pid, since, born }`, `{}` when the file does not say (it is being written, or its start was killed at it),
 *  null for nobody. */
function holderOf(file) {
  try {
    const { pid, since, born } = JSON.parse(fs.readFileSync(file, 'utf8'));
    return Number.isInteger(pid) && pid > 0 ? { pid, since, born } : {};
  } catch {
    return fs.existsSync(file) ? {} : null;
  }
}
/** Whether nobody is behind it: its process has ended, or its number is another's by now. */
function isGone({ pid, since, born }) {
  if (!pid) return false;
  if (!isAlive(pid)) return true;
  const now = born && bornOf(pid);
  if (now) return now !== born;
  if (!Number.isFinite(since)) return false;
  // (Windows: its number is its own until the machine starts again.)
  if (process.platform === 'win32') return since < Date.now() - os.uptime() * 1000 - APART;
  const start = startOf(pid);
  return start !== null && Math.abs(start - since) > APART;
}
const same = (one, other) => !!one && !!other && one.pid === other.pid && one.since === other.since;
const rest = (ms) => Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, ms);

class SingleInstance {
  /** `folder`: the profile's; `heard({ argv, cwd, data })`: what another start was started with. */
  constructor(folder, heard) {
    const file = path.join(folder, LOCK);
    Object.assign(this, { file, freeing: `${file}-freeing`, inbox: `${file}-inbox`, heard, held: false, watcher: null });
    this.mine = { pid: process.pid, since: Math.round(Date.now() - process.uptime() * 1000), born: bornOf(process.pid) };
    fs.mkdirSync(folder, { recursive: true, mode: 0o700 });
  }
  /** Whether this process has the lock from now on; if not, `said` is given to the one that has it. */
  request(said) {
    if (this.held) return true;
    let until = 0;
    let unsaid = null;
    for (;;) {
      if (this._take()) {
        this.held = true;
        this._listen();
        return true;
      }
      const holder = holderOf(this.file);
      if (!holder) continue;
      if (!holder.pid) {
        // (Being written by another start, which takes no time; past that, nobody is at it. The very file that was seen all that
        // while: another start may have made it anew, and be writing it.)
        const file = this._file();
        if (file !== unsaid) [unsaid, until] = [file, Date.now() + WRITING];
        if (Date.now() < until) rest(5);
        else this._free((now) => !now.pid && this._file() === unsaid);
      } else if (!isGone(holder)) {
        this._tell(holder, said);
        return false;
      } else if (!this._free((now) => same(now, holder))) rest(5);
    }
  }
  /** Which file the lock is: another one, made since, has another number or time. */
  _file() {
    try {
      const { ino, birthtimeNs, mtimeNs } = fs.statSync(this.file, { bigint: true });
      return `${ino} ${birthtimeNs} ${mtimeNs}`;
    } catch {
      return null;
    }
  }
  _take() {
    try {
      fs.writeFileSync(this.file, JSON.stringify(this.mine), { flag: 'wx', mode: 0o600 });
      return true;
    } catch (e) {
      if (e.code === 'EEXIST') return false;
      throw e;
    }
  }
  /** Removes the file if `may(what it says)`, this start alone at it; false when another is. */
  _free(may) {
    try {
      fs.mkdirSync(this.freeing, { mode: 0o700 });
    } catch (e) {
      if (e.code !== 'EEXIST') throw e;
      try {
        if (Date.now() - fs.statSync(this.freeing).mtimeMs > FREEING) fs.rmdirSync(this.freeing);
      } catch { /* it has ended */ }
      return false;
    }
    try {
      const now = holderOf(this.file);
      if (now && may(now)) fs.rmSync(this.file, { force: true });
      return true;
    } finally {
      try {
        fs.rmdirSync(this.freeing);
      } catch { /* taken away as too old */ }
    }
  }
  _tell(to, said) {
    fs.mkdirSync(this.inbox, { recursive: true, mode: 0o700 });
    const file = path.join(this.inbox, `${process.pid}-${Date.now()}`);
    const text = JSON.stringify({ to: { pid: to.pid, since: to.since }, ...said });
    // (Read once it is there whole.)
    fs.writeFileSync(`${file}.part`, text.length <= MOST ? text : JSON.stringify({ to: { pid: to.pid, since: to.since }, argv: [], cwd: '' }), { mode: 0o600 });
    fs.renameSync(`${file}.part`, `${file}.json`);
  }
  _listen() {
    fs.mkdirSync(this.inbox, { recursive: true, mode: 0o700 });
    this.watcher = fs.watch(this.inbox, () => this._read());
    this.watcher.on('error', () => {});
    this.watcher.unref();
    // (One said while this one began to listen.)
    setImmediate(() => this._read());
  }
  _read() {
    if (!this.held) return;
    let names = [];
    try {
      names = fs.readdirSync(this.inbox).filter((name) => name.endsWith('.json')).sort((a, b) => a.split('-')[1].localeCompare(b.split('-')[1]));
    } catch { /* the profile was removed */ }
    for (const name of names) {
      const file = path.join(this.inbox, name);
      let said = null;
      try {
        if (fs.statSync(file).size <= MOST + 1024) said = JSON.parse(fs.readFileSync(file, 'utf8'));
      } catch { /* not one of ours */ }
      fs.rmSync(file, { force: true });
      // (Said to one that has ended since: whoever said it is gone too, and its user has started this one.)
      if (said && same(said.to, this.mine) && Array.isArray(said.argv)) this.heard({ argv: said.argv.map(String), cwd: String(said.cwd || ''), data: said.data });
    }
  }
  release() {
    if (!this.held) return;
    this.held = false;
    if (this.watcher) this.watcher.close();
    this.watcher = null;
    try {
      fs.rmSync(this.inbox, { recursive: true, force: true });
      if (same(holderOf(this.file), this.mine)) fs.rmSync(this.file, { force: true });
    } catch { /* the profile was removed */ }
  }
}

module.exports = { SingleInstance, LOCK };
