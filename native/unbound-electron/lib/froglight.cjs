'use strict';
// Where FrogLight, the engine and the JS bridge are, and a window's FrogLight process started.
//
// UNBOUND_ELECTRON_FROGLIGHT, FROG_ENGINE and FROG_JSBRIDGE name them outright. Otherwise, installed as a Frog package
// (`frog add unbound_electron`), they are the package's own: the folder its froglet.fletproj's `native` lines name for
// this platform (`native/osx-arm64/`), FrogLight, the engine and the bridge side by side. Otherwise, from a LilyFrame
// checkout (lilyframe.cjs), FrogLight is that repository's release build, the engine FrogEngine-CPP's release build (FrogLight's own
// search after it), and the bridge V8's when it was built (QuickJS's otherwise), that repository's first, then the main
// LilyFrame checkout's.

const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { spawn } = require('node:child_process');
const { makeExecutable } = require('./file-mode.cjs');
const { lilyframe } = require('./lilyframe.cjs');

const REPO = lilyframe();
/** unbound-electron's own folder: the package's root once installed (`.frog/packages/unbound_electron`). */
const PACKAGE = path.resolve(__dirname, '..');
const MANIFEST = 'froglet.fletproj';
const EXE = process.platform === 'win32' ? '.exe' : '';
const LIB = process.platform === 'win32' ? ['', '.dll'] : process.platform === 'darwin' ? ['lib', '.dylib'] : ['lib', '.so'];
const first = (list) => list.find((p) => p && fs.existsSync(p)) || null;

/** This process's platform as Frog packages name it (.NET's runtime identifiers): `osx-arm64`, `win-x64`, `linux-x64`. */
function platform(system = process.platform, arch = process.arch) {
  const os_ = system === 'darwin' ? 'osx' : system === 'win32' ? 'win' : system;
  const cpu = arch === 'ia32' ? 'x86' : arch;
  return `${os_}-${cpu}`;
}

/** The files of a platform's native folder (`osx-arm64`, `win-x64`…), by the names FrogLight looks for beside itself. */
function filesFor(rid) {
  if (rid.startsWith('win-')) return { froglight: 'froglight.exe', engine: 'Engine.dll', bridge: 'lilyframe_jsbridge.dll' };
  if (rid.startsWith('osx-')) return { froglight: 'froglight', engine: 'Engine.dylib', bridge: 'liblilyframe_jsbridge.dylib' };
  return { froglight: 'froglight', engine: 'libEngine.so', bridge: 'liblilyframe_jsbridge.so' };
}

const FILES = filesFor(platform());

/**
 * The folder of `rid`'s native files in the package at `root`: the folder of the first of its manifest's
 * `native <library> <rid> <path>` lines, as lilyframe-host's project.rs reads a package. None for a folder that is no
 * package, has no line for this platform, or whose line leaves the package.
 */
function packageNatives(root = PACKAGE, rid = platform()) {
  let text;
  try {
    text = fs.readFileSync(path.join(root, MANIFEST), 'utf8');
  } catch {
    return null;
  }
  for (const raw of text.split(/\r?\n/)) {
    const words = raw.split('#')[0].trim().replace(/;$/, '').trim().split(/\s+/);
    if (words[0] !== 'native' || words.length < 4 || words[2] !== rid) continue;
    const file = path.resolve(root, words.slice(3).join(' '));
    const relative = path.relative(path.resolve(root), file);
    if (!relative || relative.startsWith('..') || path.isAbsolute(relative)) continue;
    return path.dirname(file);
  }
  return null;
}

const NATIVES = packageNatives();
const packaged = (name) => (NATIVES ? path.join(NATIVES, FILES[name]) : null);

/**
 * A file a Frog package carried, made executable: a package is a zip archive, which keeps no file modes, so FrogLight
 * comes out of `frog install` as a plain file. Only a file in the package's own native folder is changed.
 */
function executable(file) {
  if (process.platform === 'win32' || !file || !NATIVES || path.dirname(file) !== NATIVES) return file;
  try {
    fs.accessSync(file, fs.constants.X_OK);
  } catch {
    makeExecutable(file);
  }
  return file;
}

/** A build in a developer's home folder, looked for when LILYFRAME_DEVELOPER=1 says so: found by itself, it hid what a package lacked. */
const developers = (...where) => (process.env.LILYFRAME_DEVELOPER === '1' ? path.join(os.homedir(), ...where) : null);

function froglightPath() {
  const found = first([
    process.env.UNBOUND_ELECTRON_FROGLIGHT,
    packaged('froglight'),
    path.join(REPO, 'native', 'froglight', 'target', 'release', `froglight${EXE}`),
    developers('RiderProjects', 'LilyFrame', 'native', 'froglight', 'target', 'release', `froglight${EXE}`),
  ]);
  return executable(found);
}

function enginePath() {
  if (process.env.FROG_ENGINE) return process.env.FROG_ENGINE;
  const own = first([packaged('engine')]);
  if (own) return own;
  if (process.platform === 'darwin') {
    return first([developers('CLionProjects', 'FrogEngine-CPP', 'cmake-build-release', 'Engine.dylib')]);
  }
  return null;
}

function bridgePath() {
  if (process.env.FROG_JSBRIDGE) return process.env.FROG_JSBRIDGE;
  const own = first([packaged('bridge')]);
  if (own) return own;
  const v8 = `${LIB[0]}lilyframe_jsbridge_v8${LIB[1]}`;
  const plain = `${LIB[0]}lilyframe_jsbridge${LIB[1]}`;
  const here = path.join(REPO, 'native', 'lilyframe-jsbridge', 'target');
  const main = developers('RiderProjects', 'LilyFrame', 'native', 'lilyframe-jsbridge', 'target', 'release');
  return first([
    // V8's first: this repository's (built with `--features v8 --target-dir target/v8`, or copied as `…_v8`), then the
    // main checkout's; QuickJS's after them.
    path.join(here, 'v8', 'release', plain),
    path.join(here, 'release', v8),
    main && path.join(main, v8),
    path.join(here, 'release', plain),
    main && path.join(main, plain),
  ]);
}

/** Why there is no FrogLight: an installed package without a build for this platform, or a checkout not built yet. */
function missing(root = PACKAGE, rid = platform()) {
  let text = '';
  try {
    text = fs.readFileSync(path.join(root, MANIFEST), 'utf8');
  } catch {}
  if (!/^\s*name\s+unbound_electron\b/m.test(text)) {
    return 'FrogLight was not found (UNBOUND_ELECTRON_FROGLIGHT, or build native/froglight --release)';
  }
  const builds = [...new Set([...text.matchAll(/^\s*native\s+\S+\s+(\S+)/gm)].map((m) => m[1]))];
  return `this unbound_electron package has no build for ${rid} (${builds.length ? `only ${builds.join(', ')}` : 'none'}); UNBOUND_ELECTRON_FROGLIGHT, FROG_ENGINE and FROG_JSBRIDGE can name one`;
}

/**
 * Extra FrogLight arguments for every window (UNBOUND_ELECTRON_FROGLIGHT_ARGS): split on spaces (`--hidden --stats`), or a
 * JSON array of strings when it starts with `[`, for an argument with a space in it (`["--type-text", "echo hi"]`).
 */
function extraArgs(value = process.env.UNBOUND_ELECTRON_FROGLIGHT_ARGS || '') {
  if (value.trimStart().startsWith('[')) {
    let list;
    try {
      list = JSON.parse(value);
    } catch (e) {
      throw new Error(`UNBOUND_ELECTRON_FROGLIGHT_ARGS: not a JSON array of strings (${e.message})`);
    }
    if (!Array.isArray(list) || !list.every((a) => typeof a === 'string')) throw new Error('UNBOUND_ELECTRON_FROGLIGHT_ARGS: not a JSON array of strings');
    return list;
  }
  return value.split(' ').filter(Boolean);
}

/**
 * The environment of a window's FrogLight, from the main process's (`base`): the main process's link (`token`), the
 * engine and the bridge, the page's V8 flags, and where the window's stats go.
 */
function windowEnv(base, { token, engine, bridge, jsFlags = '' }, host = process.platform) {
  const env = { ...base, UNBOUND_ELECTRON_TOKEN: token };
  // Match FrogLight's space_efficient_malloc before launch, saving its macOS exec.
  // Its opt-out is checked by presence (even an empty value).
  if (host === 'darwin' && env.MallocSpaceEfficient === undefined && env.FROGLIGHT_MALLOC_DEFAULT === undefined) {
    if (env.UNBOUND_ELECTRON_MALLOC_DEFAULT === '1') env.FROGLIGHT_MALLOC_DEFAULT = '1';
    else env.MallocSpaceEfficient = '1';
  }
  if (engine) env.FROG_ENGINE = engine;
  if (bridge) env.FROG_JSBRIDGE = bridge;
  // The page's scripts run unbounded (no memory budget, no slice limit), as an Electron renderer's.
  if (env.LFJS_MEMORY_MB === undefined) env.LFJS_MEMORY_MB = '0';
  // (Whatever limit the environment says: it is of the window that starts this one, a packaged application's for its own page,
  // and would cut the longer scripts of every site shown from it. UNBOUND_ELECTRON_BUDGET_MS is for this one.)
  env.LFJS_BUDGET_MS = env.UNBOUND_ELECTRON_BUDGET_MS || '0';
  // The app's V8 flags (Electron's --js-flags) for the page's V8, after any the environment already gives the bridge.
  const flags = [env.LFJS_V8_FLAGS, jsFlags].filter(Boolean).join(' ').trim();
  if (flags) env.LFJS_V8_FLAGS = flags;
  // UNBOUND_ELECTRON_HEAP_STATS: the window writes its own beside the isolates' heaps (FrogLight's FROGLIGHT_STATS,
  // `<pid>-window.json` every two seconds: frames and drops, GPU, the page's and its workers' JS heaps), for scalpel.
  if (env.UNBOUND_ELECTRON_HEAP_STATS && env.FROGLIGHT_STATS === undefined) env.FROGLIGHT_STATS = env.UNBOUND_ELECTRON_HEAP_STATS;
  return env;
}

/** Whether a site's folder is one protocol.cjs wrote for a page of an address (https:, an app's own scheme). */
const spooled = (site) => String(site).split(/[\\/]/).some((part) => part.startsWith('unbound-electron-schemes-'));

/**
 * A window's FrogLight: `site` its folder, `page` the page in it, `endpoint` and `token` the main process's link, `id`
 * the window's, `jsFlags` the app's V8 flags for its page (the bridge's LFJS_V8_FLAGS), `args` more of FrogLight's
 * arguments, `extra` false to leave out UNBOUND_ELECTRON_FROGLIGHT_ARGS (a WebContentsView's page host), `prepare` for one
 * started before its page is known (prepare.cjs), `web` when that page will be an address's. Its output goes to the main
 * process's stderr, each line marked with the window (UNBOUND_ELECTRON_QUIET=1: only its errors).
 */
function spawnWindow({ site, page, endpoint, token, id, width, height, args = [], extra = true, jsFlags = '', prepare = false, web = false }) {
  const exe = froglightPath();
  if (!exe) throw new Error(`unbound-electron: ${missing()}`);
  const env = windowEnv(process.env, { token, engine: enginePath(), bridge: bridgePath(), jsFlags });
  // A page an address brought (protocol.cjs's folder, a new one at each run): its start-up snapshot would never be read
  // again, would cost its compilation while the page is shown, and would leave a site's page in the user's cache.
  if (env.FROGLIGHT_STARTUP_SNAPSHOT === undefined && (web || spooled(site))) env.FROGLIGHT_STARTUP_SNAPSHOT = '0';
  const argv = [
    '--site', site,
    '--page', page,
    '--electron', endpoint,
    '--electron-window', String(id),
    ...(prepare ? ['--prepare-window'] : []),
    ...(width > 0 && height > 0 ? ['--size', `${Math.round(width)}x${Math.round(height)}`] : []),
    ...args,
    // (UNBOUND_ELECTRON_FROGLIGHT_ARGS, for the app's windows: not a WebContentsView's page host, `extra` false.)
    ...(extra ? extraArgs() : []),
  ];
  const child = spawn(exe, argv, { env, stdio: [prepare ? 'pipe' : 'ignore', 'pipe', 'pipe'], windowsHide: false });
  const quiet = process.env.UNBOUND_ELECTRON_QUIET === '1';
  const forward = (stream, isErr) => {
    let rest = '';
    stream.setEncoding('utf8');
    stream.on('data', (text) => {
      const lines = (rest + text).split('\n');
      rest = lines.pop();
      for (const line of lines) {
        if (quiet && !isErr && !/error|uncaught/i.test(line)) continue;
        process.stderr.write(`[window ${id}] ${line}\n`);
      }
    });
    stream.on('end', () => rest && process.stderr.write(`[window ${id}] ${rest}\n`));
  };
  forward(child.stdout, false);
  forward(child.stderr, true);
  return child;
}

module.exports = { froglightPath, enginePath, bridgePath, spawnWindow, windowEnv, extraArgs, platform, filesFor, packageNatives, missing, FILES, REPO, PACKAGE };
