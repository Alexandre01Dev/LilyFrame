'use strict';
// macOS: Cocoa in the main process, as Electron has it (lib/cocoa/unbound-cocoa.m does the native part).
//
// Electron's main thread runs Cocoa's run loop, and a window's getNativeWindowHandle() is its NSView, in the main
// process. An app's native addon counts on both. Claude desktop's signs in with ASWebAuthenticationSession presented over
// `hostWindow.getNativeWindowHandle()`: on unbound-electron's eight zero bytes it threw "null native window handle", and
// Claude opened the system browser instead, whose `claude://` callback macOS gave to the installed Claude, not to the run.
//
// - The handle: an anchor, a window of this process kept over the FrogLight window, transparent and letting every click
//   through, whose content view stands for it. It is shown while that window is (macOS then presents over it what an
//   addon presents, and asks the user as it would over Electron's), follows it, and closes with it.
// - The run loop: `pump` runs what is ready on it (the main dispatch queue, run-loop sources and timers, the
//   application's events) without waiting, from a timer of Node's own loop: every 8 ms while it ran something or a
//   window of its own is on screen, then less and less often, every 100 ms at most. It starts when the app loads a native
//   addon (the code that can send work to the main queue) or asks for a window's handle.
//
// The addon is built from lib/cocoa/ with the system's compiler (`xcrun clang`: Xcode or its command line tools) the
// first time it is needed, into a folder of the bundles' (…/unbound-electron/cocoa/<hash of what it is built from>/); a
// package carries it built (native/<platform>/unbound-cocoa.node). UNBOUND_ELECTRON_COCOA names a build to load instead,
// or turns all of it off ("0"): the handle is then eight zero bytes again, and nothing runs Cocoa's loop.

const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const crypto = require('node:crypto');
const { execFile, execFileSync } = require('node:child_process');

const NAME = 'unbound-cocoa.node';
const SOURCE_DIR = path.join(__dirname, 'cocoa');
const SOURCE = path.join(SOURCE_DIR, 'unbound-cocoa.m');
const FRAMEWORKS = ['AppKit', 'CoreGraphics'];
const PUMP_FAST_MS = 8;
const PUMP_SLOW_MS = 100;
const WATCHED = Symbol.for('unbound-electron.cocoa-watch');

/** The folder builds are kept in: beside the bundles (lib/app-bundle.cjs), this user's own temporary folder. */
function buildsFolder() {
  return path.join(os.tmpdir(), 'unbound-electron', 'cocoa');
}

/** UNBOUND_ELECTRON_COCOA: '' (the default), '0' (off) or a build's path. */
function setting(env = process.env) {
  const value = env.UNBOUND_ELECTRON_COCOA;
  return value == null ? '' : String(value).trim();
}

/** Has this Mac a compiler? xcode-select says where Xcode or its tools are, and (unlike xcrun) never offers to install them. */
function hasCompiler() {
  try {
    const dir = execFileSync('/usr/bin/xcode-select', ['-p'], { encoding: 'utf8', timeout: 5000, stdio: ['ignore', 'pipe', 'ignore'] }).trim();
    return !!dir && fs.existsSync(dir);
  } catch {
    return false;
  }
}

/** xcrun's arguments building `source` (Objective-C) as a Node addon at `out`. */
function compileArguments({ source, out, include = SOURCE_DIR, frameworks = FRAMEWORKS, arch = process.arch }) {
  return [
    'clang',
    '-bundle',
    '-undefined',
    'dynamic_lookup',
    '-fobjc-arc',
    '-Oz',
    '-Wl,-dead_strip',
    '-Wl,-x',
    '-Wall',
    '-mmacosx-version-min=11.0',
    '-arch',
    arch === 'x64' ? 'x86_64' : arch,
    '-I',
    include,
    ...frameworks.flatMap((f) => ['-framework', f]),
    '-o',
    out,
    source,
  ];
}

/**
 * Where `source`'s build is (built or not): a folder named by a hash of what it is built from (the source, the headers
 * beside it, the frameworks and the architecture), made private to this user.
 */
function buildPlan({ source = SOURCE, include = SOURCE_DIR, frameworks = FRAMEWORKS, arch = process.arch, folder = buildsFolder() } = {}) {
  const hash = crypto.createHash('sha256');
  hash.update(fs.readFileSync(source));
  for (const header of fs.readdirSync(include).filter((f) => f.endsWith('.h')).sort()) {
    hash.update(header);
    hash.update(fs.readFileSync(path.join(include, header)));
  }
  hash.update(JSON.stringify(compileArguments({ source: '', include: '', frameworks, arch, out: '' })));
  const dir = path.join(folder, `${path.basename(source, '.m')}-${hash.digest('hex').slice(0, 16)}`);
  return { source, include, frameworks, arch, dir, out: path.join(dir, `${path.basename(source, '.m')}.node`) };
}

function privateFolder(dir) {
  fs.mkdirSync(dir, { recursive: true, mode: 0o700 });
  const st = fs.lstatSync(dir);
  if (!st.isDirectory() || (typeof process.getuid === 'function' && st.uid !== process.getuid()) || (st.mode & 0o022) !== 0) {
    throw new Error(`${dir} is not a private folder of this user's`);
  }
}

/**
 * `source` built as an addon, once (later calls find it built): its path, or null where there is no compiler. Throws
 * what the compiler said when it failed. With `done`, it builds in the background and calls done(error, path).
 */
function build(options = {}, done) {
  const plan = buildPlan(options);
  if (fs.existsSync(plan.out)) return done ? done(null, plan.out) : plan.out;
  if (!hasCompiler()) return done ? done(null, null) : null;
  privateFolder(plan.dir);
  // (Built under a name of its own and renamed: two processes building at once each finish with a whole file.)
  // A synchronous window handle can also be requested during a background build for screen.
  const partial = `${plan.out}.${process.pid}.${done ? 'async' : 'sync'}.partial`;
  const args = compileArguments({ ...plan, out: partial });
  const finish = () => {
    fs.renameSync(partial, plan.out);
    return plan.out;
  };
  if (!done) {
    try {
      execFileSync('/usr/bin/xcrun', args, { stdio: ['ignore', 'pipe', 'pipe'], timeout: 120000 });
    } catch (e) {
      fs.rmSync(partial, { force: true });
      throw new Error(`unbound-electron: building ${path.basename(plan.source)} failed: ${String((e.stderr || e.message || '')).trim()}`);
    }
    return finish();
  }
  execFile('/usr/bin/xcrun', args, { timeout: 120000 }, (error, _stdout, stderr) => {
    if (error) {
      fs.rmSync(partial, { force: true });
      return done(new Error(`unbound-electron: building ${path.basename(plan.source)} failed: ${String(stderr || error.message).trim()}`));
    }
    let out;
    try {
      out = finish();
    } catch (e) {
      return done(e);
    }
    done(null, out);
  });
}

/** The package's build (native/<platform>/unbound-cocoa.node), when unbound-electron is installed as one. */
function packaged() {
  const { packageNatives } = require('./froglight.cjs');
  const folder = packageNatives();
  const file = folder ? path.join(folder, NAME) : null;
  return file && fs.existsSync(file) ? file : null;
}

// ---- The addon ----

let native; // undefined: not looked for yet; null: none
let problem = null;
let building = null; // callbacks waiting for a background build

function loadFile(file) {
  try {
    native = require(file);
  } catch (e) {
    problem = `loading ${file} failed: ${e.message}`;
    native = null;
  }
  return native;
}

/** The addon (built now if it must be), or null: not macOS, turned off, no compiler, or it failed (`problem()` says). */
function load() {
  if (native !== undefined) return native;
  if (process.platform !== 'darwin') return (native = null);
  const own = setting();
  if (own === '0') return (native = null);
  if (own) return loadFile(path.resolve(own));
  let file = null;
  try {
    file = packaged() || build();
  } catch (e) {
    problem = e.message;
  }
  if (!file) {
    problem = problem || 'no compiler: install Xcode or its command line tools (xcode-select --install)';
    return (native = null);
  }
  return loadFile(file);
}

/** As load(), but a build that is not there yet is made in the background: `then(addon)` once there is one. */
function loadSoon(then) {
  if (native !== undefined || process.platform !== 'darwin' || setting() === '0') {
    if (native) then?.(native);
    return;
  }
  if (building) {
    if (then) building.add(then);
    return;
  }
  const own = setting();
  let ready = own ? path.resolve(own) : null;
  try {
    ready = ready || packaged();
    if (!ready) {
      const plan = buildPlan();
      if (fs.existsSync(plan.out)) ready = plan.out;
    }
  } catch {}
  if (ready) {
    if (loadFile(ready)) then?.(native);
    return;
  }
  // An app addon can ask for the run loop while screen's build is in flight.
  const callbacks = (building = new Set(then ? [then] : []));
  const finish = (error, file) => {
    building = null;
    if (native === undefined && (error || !file)) {
      problem = error ? error.message : 'no compiler: install Xcode or its command line tools (xcode-select --install)';
      native = null;
    }
    if (native === undefined) loadFile(file);
    if (native) for (const callback of callbacks) callback(native);
  };
  setImmediate(() => {
    if (native !== undefined) return finish();
    try {
      build({}, finish);
    } catch (error) {
      finish(error);
    }
  });
}

/** Use a packaged or cached addon immediately. On a first source run prepare it for next time, without starting Cocoa. */
function displays() {
  loadSoon();
  return native?.displays?.() || null;
}

// ---- The run loop ----

const pump = { timer: null, delay: PUMP_FAST_MS };
/** The windows of the anchors (id → BrowserWindow), for what happens on them. */
const anchoredWindows = new Map();

function schedule(ms) {
  pump.delay = ms;
  pump.timer = setTimeout(tick, ms);
  // (It never keeps the process alive: Electron's main loop runs as long as the app does, and so does this timer.)
  if (typeof pump.timer.unref === 'function') pump.timer.unref();
}

function tick() {
  pump.timer = null;
  let ran = 0;
  try {
    ran = native.pump();
    for (const e of native.takeEvents()) onEvent(e);
  } catch (e) {
    process.emitWarning(`unbound-electron: Cocoa's run loop stopped: ${e && e.message}`);
    return;
  }
  schedule(ran > 0 ? PUMP_FAST_MS : Math.min(PUMP_SLOW_MS, pump.delay * 2));
}

/** A sheet on an anchor ended: the window it stood for has the focus again, as the window a sheet was on keeps it. */
function onEvent({ id, kind }) {
  const win = anchoredWindows.get(id);
  if (kind === 'sheet-end' && win && !win.isDestroyed()) win.focus();
}

/** Starts running Cocoa's run loop (the addon loaded first, built if it must be); true when it runs. */
function startRunLoop() {
  if (!load()) return false;
  if (!pump.timer) schedule(PUMP_FAST_MS);
  return true;
}

function running() {
  return pump.timer !== null;
}

/**
 * Has `target.dlopen` (process's) start Cocoa's run loop once the app loads a native addon of its own, as Electron's runs
 * before any. The run loop's own addon is built in the background when it is not yet: the app's start does not wait.
 */
function watchAddons({ target = process, platform = process.platform } = {}) {
  if (platform !== 'darwin' || setting() === '0' || typeof target.dlopen !== 'function' || target.dlopen[WATCHED]) return;
  const original = target.dlopen;
  const dlopen = function dlopen(module, filename) {
    const result = original.apply(this, arguments);
    const file = String(filename);
    if (!pump.timer && file.endsWith('.node') && path.basename(file) !== NAME) {
      setImmediate(() => loadSoon(startRunLoop));
    }
    return result;
  };
  // (What else wrapped it marked it so: lib/macos-libraries.cjs looks for its mark.)
  for (const key of Object.getOwnPropertySymbols(original)) dlopen[key] = original[key];
  dlopen[WATCHED] = true;
  target.dlopen = dlopen;
}

// ---- Window handles ----

const anchors = new WeakMap(); // BrowserWindow → anchor id
let warned = false;

function ownerProcess(win) {
  try {
    return Number(win.webContents.getOSProcessId()) || 0;
  } catch {
    return 0;
  }
}

/**
 * `win`'s getNativeWindowHandle() on macOS: its anchor's NSView* (8 bytes), or null where there is none (not macOS, off,
 * or no build: said once).
 */
function windowHandle(win) {
  if (process.platform !== 'darwin' || !win || win.isDestroyed()) return null;
  const addon = load();
  if (!addon) {
    if (!warned && setting() !== '0') {
      warned = true;
      process.emitWarning(`unbound-electron: getNativeWindowHandle() is a null handle: ${problem || 'no Cocoa addon'}`);
    }
    return null;
  }
  let id = anchors.get(win);
  if (id === undefined) {
    id = addon.anchorCreate(ownerProcess(win));
    anchors.set(win, id);
    anchoredWindows.set(id, win);
    const place = () => {
      if (win.isDestroyed()) return;
      const b = win.getBounds();
      addon.anchorPlace(id, b.x, b.y, b.width, b.height);
    };
    win.on('move', place);
    win.on('resize', place);
    win.on('show', () => addon.anchorShow(id));
    win.on('restore', () => addon.anchorShow(id));
    win.on('hide', () => addon.anchorHide(id));
    win.on('minimize', () => addon.anchorHide(id));
    win.once('closed', () => {
      addon.anchorClose(id);
      anchoredWindows.delete(id);
    });
  }
  addon.anchorSetOwner(id, ownerProcess(win));
  const b = win.getBounds();
  addon.anchorPlace(id, b.x, b.y, b.width, b.height);
  if (win.isVisible() && !win.isMinimized()) addon.anchorShow(id);
  else addon.anchorHide(id);
  startRunLoop();
  return addon.anchorHandle(id);
}

module.exports = {
  NAME,
  SOURCE,
  SOURCE_DIR,
  FRAMEWORKS,
  PUMP_FAST_MS,
  PUMP_SLOW_MS,
  buildsFolder,
  hasCompiler,
  compileArguments,
  buildPlan,
  build,
  load,
  loadSoon,
  displays,
  // An app may ask for these in a utility process or before its first
  // addon. Never load, build or start Cocoa just to answer either query.
  systemVersion: () => native?.systemVersion?.(),
  systemDark: () => native?.systemDark?.(),
  startRunLoop,
  running,
  watchAddons,
  windowHandle,
  problem: () => problem,
};
