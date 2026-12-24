'use strict';
// scalpel's experimental unbound option: an Electron app that is running, started a second time on unbound-electron,
// so that both trees can be sampled side by side. Only the interface changes (FrogLight's windows instead of
// Chromium's): the app's JavaScript backend still runs, in Node. It is a quick look, not a way to optimize an app; for
// the best performance the backend is written in Froglet.
//
// The run never touches the app or its data:
//   - its code is read from the bundle: Contents/Resources/app.asar, unpacked here in plain JS (Node's fs cannot read
//     inside an archive), into <scratch>/resources/app.asar, a folder named as the archive, so that the paths an app
//     builds from process.resourcesPath still hold; the bundle's other resources are linked beside it, app.asar.unpacked
//     too. An app shipped as a Contents/Resources/app folder runs from there, as it is;
//   - it gets a scratch home folder (HOME: unbound-electron's app.getPath follows os.homedir(), and takes no
//     --user-data-dir), so it starts signed out, with a profile of its own, and the app's own stays as it was. On macOS
//     and Linux that folder is under /tmp, not the system's temporary folder (macOS's /var/folders/…/T/ is 49 bytes
//     long): a Unix socket an app makes in its caches must fit in 104 bytes (sun_path), as Bitwarden's
//     <home>/Library/Caches/com.bitwarden.desktop/s.af does from a real home. <scratch>/home is a link to it;
//   - it runs as a packaged app runs (UNBOUND_ELECTRON_PACKAGED=1: app.isPackaged, no dev server looked for), its V8
//     heaps written to <scratch>/heaps for scalpel;
//   - it is a process group of its own: stopping it ends the main process, its FrogLight windows and anything they
//     started, then the scratch folder is deleted. Whatever is still running when this process exits is killed then;
//   - what it said, and its windows' reports, are kept once it stops, outside the scratch folder (keepLines,
//     keepReports: <logs>/<app>-<date>-<time>-XXXXXX, the newest ten runs);
//   - VS Code is isolated further (vscodeIsolation): its home alone would not keep it off the user's VS Code, which it
//     finds by its data folders and shared storage. It runs as a portable VS Code, its user data, extensions and shared
//     data (Recently Opened) in folders of its own in the scratch folder, with settings that keep it from updating
//     itself, sending telemetry or updating extensions.
//
// Its settings, chosen before it starts (tools/scalpel-run-settings.cjs), pass FrogLight's options to every window
// (UNBOUND_ELECTRON_FROGLIGHT_ARGS) and unbound-electron's variables to its main process; its log says them first.
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { spawn } = require('node:child_process');
const runSettings = require('./scalpel-run-settings.cjs');
const { makeExecutable } = require('../lib/file-mode.cjs');

const MIB = 1048576;
const LAUNCHER = path.join(__dirname, '..', 'bin', 'unbound-electron.js');
// (What the space left must keep after the unpacking: the app and its new profile have to fit, and the machine too.)
const SPARE = 512 * MIB;

const shortPath = (p) => String(p || '').split(path.sep).filter(Boolean).slice(-2).join('/');
const mb = (bytes) => (bytes / MIB).toFixed(1);

// ---- asar archives ----

/**
 * An asar archive's header: its tree of entries and where the files' bytes start. The archive opens with two Chromium
 * pickles: one holding the header's size, then the header, a pickle holding the JSON string of the tree.
 */
function readAsar(file) {
  const fd = fs.openSync(file, 'r');
  try {
    const head = Buffer.alloc(16);
    if (fs.readSync(fd, head, 0, 16, 0) < 16) throw new Error(`${shortPath(file)} is not an asar archive (too short)`);
    const headerSize = head.readUInt32LE(4);
    const jsonSize = head.readUInt32LE(12);
    if (head.readUInt32LE(0) !== 4 || jsonSize + 8 > headerSize || jsonSize > 256 * MIB) throw new Error(`${shortPath(file)} is not an asar archive`);
    const json = Buffer.alloc(jsonSize);
    if (fs.readSync(fd, json, 0, jsonSize, 16) < jsonSize) throw new Error(`${shortPath(file)}: its header is cut short`);
    return { header: JSON.parse(json.toString('utf8')), base: 8 + headerSize };
  } finally {
    fs.closeSync(fd);
  }
}

/**
 * The entries of an archive's tree, parents first: { path, dir } | { path, link } | { path, size, offset, unpacked,
 * executable }. A name that could step out of the folder it is unpacked to ('..', a slash, empty) is refused.
 */
function* asarEntries(node, under = '') {
  for (const [name, entry] of Object.entries((node && node.files) || {})) {
    const at = under ? `${under}/${name}` : name;
    if (!name || name === '.' || name === '..' || /[/\\\0]/.test(name)) throw new Error(`the archive names an entry ${JSON.stringify(at)}: refused`);
    if (entry.files) {
      yield { path: at, dir: true };
      yield* asarEntries(entry, at);
    } else if (typeof entry.link === 'string') yield { path: at, link: entry.link };
    else yield { path: at, size: Number(entry.size) || 0, offset: Number(entry.offset) || 0, unpacked: Boolean(entry.unpacked), executable: Boolean(entry.executable) };
  }
}

/** How many files an archive holds and their bytes, unpacked ones included. */
function asarSize(header) {
  let files = 0;
  let bytes = 0;
  for (const e of asarEntries(header)) {
    if (e.dir || e.link !== undefined) continue;
    files++;
    bytes += e.size;
  }
  return { files, bytes };
}

/**
 * An archive unpacked into `dest` (made if missing): its folders, its files (an unpacked one copied from the
 * `<archive>.unpacked` folder beside it, a clone where the disk can), its links (only to a place inside `dest`), the
 * executable ones made executable. Returns { files, bytes }.
 */
function extractAsar(file, dest) {
  const { header, base } = readAsar(file);
  const root = path.resolve(dest);
  fs.mkdirSync(root, { recursive: true });
  const inside = (p) => {
    const at = path.resolve(root, p);
    if (at !== root && !at.startsWith(`${root}${path.sep}`)) throw new Error(`the archive points ${JSON.stringify(p)} out of its folder: refused`);
    return at;
  };
  const fd = fs.openSync(file, 'r');
  const buffer = Buffer.alloc(MIB);
  let files = 0;
  let bytes = 0;
  try {
    for (const e of asarEntries(header)) {
      const to = inside(e.path);
      if (e.dir) {
        fs.mkdirSync(to, { recursive: true });
        continue;
      }
      if (e.link !== undefined) {
        fs.symlinkSync(path.relative(path.dirname(to), inside(e.link)) || '.', to);
        continue;
      }
      if (e.unpacked) {
        fs.copyFileSync(path.join(`${file}.unpacked`, e.path), to, fs.constants.COPYFILE_FICLONE);
      } else {
        const out = fs.openSync(to, 'w');
        try {
          for (let done = 0; done < e.size; ) {
            const n = fs.readSync(fd, buffer, 0, Math.min(buffer.length, e.size - done), base + e.offset + done);
            if (n <= 0) throw new Error(`${e.path}: the archive is cut short`);
            fs.writeSync(out, buffer, 0, n);
            done += n;
          }
        } finally {
          fs.closeSync(out);
        }
      }
      if (e.executable) makeExecutable(to);
      files++;
      bytes += e.size;
    }
  } finally {
    fs.closeSync(fd);
  }
  return { files, bytes };
}

// ---- an app's code ----

/** The bytes free where the scratch folders go. */
function freeBytes(dir = os.tmpdir()) {
  try {
    const s = fs.statfsSync(dir);
    return s.bavail * s.bsize;
  } catch {
    return Infinity;
  }
}

/**
 * Where a bundle's app is and what starting it would take: { kind: 'asar' | 'folder', path, resources, files, bytes,
 * free, problem }. `problem` says why it cannot start (no package.json, not enough space); a bundle without an app
 * throws.
 */
function probe(bundle, { free = freeBytes() } = {}) {
  const resources = path.join(bundle, 'Contents', 'Resources');
  const asar = path.join(resources, 'app.asar');
  const folder = path.join(resources, 'app');
  if (fs.existsSync(asar) && fs.statSync(asar).isFile()) {
    const { header } = readAsar(asar);
    const { files, bytes } = asarSize(header);
    let problem = null;
    if (!header.files || !header.files['package.json']) problem = 'its archive has no package.json at its top: not an app unbound-electron can start';
    else if (bytes + SPARE > free) problem = `unpacking it needs ${mb(bytes)} MB, and ${mb(Math.max(0, free))} MB are free`;
    return { kind: 'asar', path: asar, resources, files, bytes, free, problem };
  }
  if (fs.existsSync(path.join(folder, 'package.json'))) return { kind: 'folder', path: folder, resources, files: null, bytes: 0, free, problem: null };
  throw new Error(`no app.asar and no app folder in ${shortPath(resources)}: not an Electron app this can start`);
}

// ---- VS Code's isolation ----

// (What a run of VS Code is given in its fresh user data: it neither updates itself nor its extensions, nor sends
// telemetry, nor fetches experiments; the user's VS Code is not asked about anything.)
const VSCODE_SETTINGS = {
  'update.mode': 'none',
  'update.showReleaseNotes': false,
  'telemetry.telemetryLevel': 'off',
  'extensions.autoUpdate': false,
  'extensions.autoCheckUpdates': false,
  'workbench.enableExperiments': false,
  'workbench.settings.enableNaturalLanguageSearch': false,
};

/**
 * A run of VS Code kept apart from the user's: under `dir`, a portable folder (VSCODE_PORTABLE: VS Code's portable
 * mode, where it looks for its data and argv.json), its user data with VSCODE_SETTINGS, its extensions and its shared
 * data (shared storage, Recently Opened among it: otherwise ~/.vscode-shared, which the scratch home would also keep
 * out). Returns { env, args, folders }: the variable and the command line's options that point VS Code there.
 */
function vscodeIsolation(dir) {
  const root = path.join(dir, 'vscode');
  const folders = {
    portable: path.join(root, 'portable'),
    userData: path.join(root, 'user-data'),
    extensions: path.join(root, 'extensions'),
    shared: path.join(root, 'shared'),
  };
  for (const folder of Object.values(folders)) fs.mkdirSync(folder, { recursive: true });
  fs.mkdirSync(path.join(folders.userData, 'User'), { recursive: true });
  fs.writeFileSync(path.join(folders.userData, 'User', 'settings.json'), `${JSON.stringify(VSCODE_SETTINGS, null, 2)}\n`);
  return {
    env: { VSCODE_PORTABLE: folders.portable },
    args: ['--user-data-dir', folders.userData, '--extensions-dir', folders.extensions, '--shared-data-dir', folders.shared],
    folders,
  };
}

// ---- a run ----

const runs = new Map();
let exitHooked = false;

function killGroup(pid, signal) {
  // (Never -0 nor -NaN: -0 is this process's own group.)
  if (!(Number.isInteger(pid) && pid > 1)) return false;
  try {
    process.kill(-pid, signal);
    return true;
  } catch {
    return false;
  }
}

// ---- a run's log, kept once it stops ----
//
// A run's scratch folder goes when it stops, and its window's log box with scalpel. What it said (scalpel's lines and
// the app's output, its pages' console among them) is written as it comes to <logs>/<app>-<date>-<time>-XXXXXX/run.log,
// and its windows' and isolates' reports (<scratch>/heaps: how each window drew its frames, the V8 heaps) are copied to
// its reports/ folder as it stops, so that a run is read after it, a crash or a stall included. <logs> is SCALPEL_LOGS,
// or scalpel-logs in the system's temporary folder; the newest KEPT_LOGS runs are kept there.

const KEPT_LOGS = 10;
const KEPT_REPORT_BYTES = 16 * MIB;
const LOG_FOLDER = /-\d{8}-\d{6}-[A-Za-z0-9]{6}$/;

/** Where runs' logs are kept: SCALPEL_LOGS, or scalpel-logs in the system's temporary folder. */
function logsBase(env = process.env) {
  return env.SCALPEL_LOGS || path.join(os.tmpdir(), 'scalpel-logs');
}

/**
 * A new folder for a run's log under `base`, named after the app (`name`) and `now`; of the folders named so already
 * there, the oldest beyond KEPT_LOGS - 1 deleted (nothing else in `base` is touched).
 */
function makeLogFolder(base, name, now = new Date()) {
  fs.mkdirSync(base, { recursive: true });
  const two = (n) => String(n).padStart(2, '0');
  const stamp = `${now.getFullYear()}${two(now.getMonth() + 1)}${two(now.getDate())}-${two(now.getHours())}${two(now.getMinutes())}${two(now.getSeconds())}`;
  const safe = String(name || '').replace(/[^A-Za-z0-9._-]+/g, '-').replace(/^[-.]+/, '').slice(0, 60) || 'app';
  const dir = fs.mkdtempSync(path.join(base, `${safe}-${stamp}-`));
  const older = [];
  for (const entry of fs.readdirSync(base)) {
    const full = path.join(base, entry);
    if (full === dir || !LOG_FOLDER.test(entry)) continue;
    try {
      const st = fs.lstatSync(full);
      if (st.isDirectory()) older.push({ full, at: st.mtimeMs });
    } catch {}
  }
  older.sort((a, b) => a.at - b.at);
  for (const { full } of older.slice(0, Math.max(0, older.length - (KEPT_LOGS - 1)))) {
    try {
      fs.rmSync(full, { recursive: true, force: true });
    } catch {}
  }
  return dir;
}

/** Lines appended to a run's kept log, each after the time it was heard (HH:MM:SS.mmm); nothing when it has none. */
function keepLines(run, list, now = new Date()) {
  if (!run.log || !list.length) return;
  const two = (n) => String(n).padStart(2, '0');
  const at = `${two(now.getHours())}:${two(now.getMinutes())}:${two(now.getSeconds())}.${String(now.getMilliseconds()).padStart(3, '0')}`;
  try {
    fs.appendFileSync(path.join(run.log, 'run.log'), list.map((l) => `${at} ${l}\n`).join(''));
  } catch {}
}

/** A run's reports (<scratch>/heaps: its windows' and isolates' JSON files) copied to its kept log's reports/ folder. */
function keepReports(run) {
  if (!run.log || !run.dir) return;
  const heaps = path.join(run.dir, 'heaps');
  let names = [];
  try {
    names = fs.readdirSync(heaps).filter((n) => n.endsWith('.json'));
  } catch {
    return;
  }
  if (!names.length) return;
  const out = path.join(run.log, 'reports');
  try {
    fs.mkdirSync(out, { recursive: true });
  } catch {
    return;
  }
  for (const name of names) {
    try {
      const from = path.join(heaps, name);
      const st = fs.lstatSync(from);
      if (st.isFile() && st.size <= KEPT_REPORT_BYTES) fs.copyFileSync(from, path.join(out, name));
    } catch {}
  }
}

function cleanup(run) {
  clearTimeout(run.timer);
  runs.delete(run.id);
  keepReports(run);
  // (The home first when it is a folder of its own: <scratch>/home is only a link to it.)
  for (const dir of [run.home, run.dir]) {
    if (!dir) continue;
    try {
      fs.rmSync(dir, { recursive: true, force: true });
    } catch {}
  }
}

/** Where a run's home folders go: /tmp on macOS and Linux (short: see the top), the run's own folder on Windows. */
function homeBase(platform = process.platform) {
  return platform === 'win32' ? null : '/tmp';
}

/**
 * A run's home folder: a new one under `base` (0700, as mkdtemp makes it) with `<dir>/home` a link to it, or
 * `<dir>/home` itself when there is no base or it cannot be written. Its path, and whether it is a folder of its own.
 */
function makeHome(dir, base = homeBase()) {
  const link = path.join(dir, 'home');
  if (base) {
    let home = null;
    try {
      home = fs.mkdtempSync(path.join(base, 'scalpel-home-'));
      fs.symlinkSync(home, link);
      return { home, own: true };
    } catch {
      if (home) fs.rmSync(home, { recursive: true, force: true });
    }
  }
  fs.mkdirSync(link);
  return { home: link, own: false };
}

/**
 * What makes `home` a run's home folder: HOME; on Windows, where a process reads its own from USERPROFILE and an app keeps
 * its data by APPDATA and LOCALAPPDATA, those too (each run was in the user's own folders there).
 */
function homeEnv(home, platform = process.platform) {
  if (platform !== 'win32') return { HOME: home };
  const { root } = path.win32.parse(home);
  const [roaming, local] = ['Roaming', 'Local'].map((name) => path.win32.join(home, 'AppData', name));
  return { HOME: home, USERPROFILE: home, HOMEDRIVE: root.replace(/\\$/, ''), HOMEPATH: `\\${home.slice(root.length)}`, APPDATA: roaming, LOCALAPPDATA: local };
}

/**
 * The environment of a run: this one's, less what belongs to the process starting it, with the run's own, and what its
 * settings pass (tools/scalpel-run-settings.cjs's runOf: { args, env }): their variables, set even when empty, and
 * their FrogLight arguments after any UNBOUND_ELECTRON_FROGLIGHT_ARGS already has, as a JSON array. The user agent is
 * the settings' alone (the app's "User agent", or scalpel's --user-agent): one this process has is not passed on, so
 * that an empty setting is LilyFrame's own user agent, as it says. That is UNBOUND_ELECTRON_USER_AGENT and LilyFrame's
 * own LILYFRAME_USER_AGENT, which unbound-electron (lib/electron/versions.cjs) and the JS bridge read after it.
 */
function runEnv(base, own, settings = null) {
  const env = { ...base };
  for (const name of ['UNBOUND_ELECTRON_QUIET', 'UNBOUND_ELECTRON_MAIN', 'UNBOUND_ELECTRON_SITE', 'UNBOUND_ELECTRON_JS_FLAGS_SET', 'UNBOUND_ELECTRON_HEAP_STATS', 'FROGLIGHT_STATS', 'SCALPEL_WINDOW_TEST', 'ELECTRON_RUN_AS_NODE', 'UNBOUND_ELECTRON_USER_AGENT', 'LILYFRAME_USER_AGENT']) delete env[name];
  // (The bridge check scalpel's own window turned off by default is on again: the app may need all of the bridge.)
  if (env.SCALPEL_BRIDGE_CHECK_DEFAULTED === '1') delete env.UNBOUND_ELECTRON_BRIDGE_CHECK;
  delete env.SCALPEL_BRIDGE_CHECK_DEFAULTED;
  for (const [name, value] of Object.entries(own)) if (value) env[name] = value;
  if (settings) {
    for (const [name, value] of Object.entries(settings.env || {})) env[name] = String(value);
    if (settings.args && settings.args.length) {
      const before = env.UNBOUND_ELECTRON_FROGLIGHT_ARGS ? runSettings.extraArgs(env.UNBOUND_ELECTRON_FROGLIGHT_ARGS).args : [];
      env.UNBOUND_ELECTRON_FROGLIGHT_ARGS = JSON.stringify([...before, ...settings.args]);
    }
  }
  return env;
}

/** A stream's lines, given as they come, the last unfinished one at its end. */
function lines(stream, give) {
  let rest = '';
  stream.setEncoding('utf8');
  stream.on('data', (chunk) => {
    const all = (rest + chunk).split(/\r?\n/);
    rest = all.pop();
    const full = all.filter((l) => l.trim());
    if (full.length) give(full);
  });
  stream.on('end', () => rest.trim() && give([rest]));
}

/**
 * The app of `bundle` started on unbound-electron, as said at the top. `dispatch` hears { type: 'unbound-log', id,
 * lines }, { type: 'unbound-started', id, pid, dir }, { type: 'unbound-exit', id, code, signal } and
 * { type: 'unbound-failed', id, message }. `settings` is what the run's settings pass ({ args, env }, none by default);
 * `vscode`, that the app is VS Code, isolated as vscodeIsolation says; `env` the environment to start from (this
 * process's by default).
 */
async function start({ id, bundle, settings = null, vscode = false }, dispatch, { env = process.env } = {}) {
  const run = { id, dir: null, home: null, log: null, child: null, pid: null, stopped: false, timer: null };
  // (What the run says, and what the app's output says, kept in its log as it is told: keepLines.)
  const tell = (event) => {
    if (event.type === 'unbound-log') keepLines(run, event.lines);
    else if (event.type === 'unbound-failed') keepLines(run, [`failed: ${event.message}`]);
    else if (event.type === 'unbound-exit') keepLines(run, [`exited: code ${event.code}, signal ${event.signal}${event.stopped ? ', stopped' : ''}`]);
    dispatch(event);
  };
  const say = (...text) => tell({ type: 'unbound-log', id, lines: text });
  runs.set(id, run);
  if (!exitHooked) {
    exitHooked = true;
    process.on('exit', stopAll);
  }
  try {
    const source = probe(bundle);
    if (source.problem) throw new Error(source.problem);
    try {
      run.log = makeLogFolder(logsBase(env), path.basename(String(bundle), '.app'));
      say(`its log, kept once it stops: ${run.log}`);
    } catch (error) {
      say(`its log is not kept: ${error && error.message ? error.message : error}`);
    }
    // (FrogLight, the engine and the JS bridge are found before HOME moves: lib/froglight.cjs looks in the home folder.)
    const { froglightPath, enginePath, bridgePath } = require('../lib/froglight.cjs');
    const binaries = { UNBOUND_ELECTRON_FROGLIGHT: froglightPath(), FROG_ENGINE: enginePath(), FROG_JSBRIDGE: bridgePath() };
    run.dir = fs.mkdtempSync(path.join(os.tmpdir(), 'scalpel-unbound-'));
    let app = source.path;
    let resources = source.resources;
    if (source.kind === 'asar') {
      say(`unpacking ${shortPath(source.path)}: ${source.files} files, ${mb(source.bytes)} MB, to ${run.dir}`);
      // (A turn of the loop first, so that the view saying so is sent before the unpacking holds it.)
      await new Promise((resolve) => setImmediate(resolve));
      if (run.stopped) return cleanup(run);
      resources = path.join(run.dir, 'resources');
      app = path.join(resources, 'app.asar');
      const done = extractAsar(source.path, app);
      for (const entry of fs.readdirSync(source.resources)) {
        if (entry !== 'app.asar') fs.symlinkSync(path.join(source.resources, entry), path.join(resources, entry));
      }
      say(`unpacked: ${done.files} files, ${mb(done.bytes)} MB`);
    } else {
      say(`its code is the folder ${shortPath(source.path)}: it runs from there, as it is`);
    }
    if (run.stopped) return cleanup(run);
    const made = makeHome(run.dir);
    const home = made.home;
    if (made.own) run.home = home;
    for (const name of ['APPDATA', 'LOCALAPPDATA']) if (homeEnv(home)[name]) fs.mkdirSync(homeEnv(home)[name], { recursive: true });
    const heaps = path.join(run.dir, 'heaps');
    fs.mkdirSync(heaps);
    const isolated = vscode ? vscodeIsolation(run.dir) : { env: {}, args: [] };
    const childEnv = runEnv(env, { ...binaries, ...homeEnv(home), UNBOUND_ELECTRON_HEAP_STATS: heaps, FROGLIGHT_STATS: heaps, UNBOUND_ELECTRON_RESOURCES: resources, UNBOUND_ELECTRON_PACKAGED: '1', ...isolated.env }, settings);
    if (settings && (settings.args.length || Object.keys(settings.env).length)) say(`its settings: ${runSettings.describe(settings)}`);
    if (vscode) say(`VS Code isolated: portable, its own user data, extensions and shared data, in ${shortPath(path.join(run.dir, 'vscode'))}; no updates, no telemetry`);
    const child = spawn(process.execPath, [LAUNCHER, app, ...isolated.args], { cwd: home, env: childEnv, detached: true, stdio: ['ignore', 'pipe', 'pipe'] });
    run.child = child;
    run.pid = child.pid;
    lines(child.stdout, (l) => tell({ type: 'unbound-log', id, lines: l }));
    lines(child.stderr, (l) => tell({ type: 'unbound-log', id, lines: l }));
    child.on('error', (error) => {
      tell({ type: 'unbound-failed', id, message: `unbound-electron did not start: ${error.message}` });
      cleanup(run);
    });
    child.on('exit', (code, signal) => {
      // (What the main process started and left behind, its windows among them, goes with it.)
      killGroup(run.pid, 'SIGKILL');
      tell({ type: 'unbound-exit', id, code, signal, stopped: run.stopped });
      cleanup(run);
    });
    if (child.pid) {
      say(`started on unbound-electron: pid ${child.pid}, home ${shortPath(home)}`);
      tell({ type: 'unbound-started', id, pid: child.pid, dir: run.dir, home, log: run.log });
    }
  } catch (error) {
    cleanup(run);
    tell({ type: 'unbound-failed', id, message: error && error.message ? error.message : String(error) });
  }
}

/** A run stopped: its group asked to end, killed 3 s later if it has not; its scratch folder deleted once it has. */
function stop(id) {
  const run = runs.get(id);
  if (!run) return false;
  run.stopped = true;
  if (!run.child || run.child.exitCode !== null || run.child.signalCode !== null) {
    if (!run.child) return true; // (still unpacking: start sees `stopped` and cleans up)
    cleanup(run);
    return true;
  }
  killGroup(run.pid, 'SIGTERM');
  run.timer = setTimeout(() => killGroup(run.pid, 'SIGKILL'), 3000);
  if (run.timer.unref) run.timer.unref();
  return true;
}

/** Every run killed and its folder deleted, now (this process is exiting). */
function stopAll() {
  for (const run of [...runs.values()]) {
    run.stopped = true;
    if (run.pid) killGroup(run.pid, 'SIGKILL');
    cleanup(run);
  }
}

/** The runs going (their ids, pids and folders), for the tests. */
function running() {
  return [...runs.values()].map(({ id, pid, dir }) => ({ id, pid, dir }));
}

module.exports = { readAsar, asarEntries, asarSize, extractAsar, probe, freeBytes, runEnv, vscodeIsolation, VSCODE_SETTINGS, homeBase, homeEnv, makeHome, logsBase, makeLogFolder, keepLines, KEPT_LOGS, start, stop, stopAll, running };
