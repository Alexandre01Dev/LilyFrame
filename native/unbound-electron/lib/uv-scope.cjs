'use strict';
// Windows: libuv's callbacks of the main loop run inside a V8 HandleScope for the app's native addons, as Electron runs
// them (lib/uv-scope/unbound-uv-scope.c does the native part, and says why).
//
// Electron opens a HandleScope around Node's loop; Node does not. An addon that makes a JavaScript value straight from a
// libuv callback works in Electron and aborts unbound-electron's main process ("Cannot create a handle without a
// HandleScope": Discord's discord_utils.node, a moment after its window opened). Each addon the app loads is prepared
// before Node loads it: its library loaded, its imports of libuv's functions that take a callback pointed at the scope
// addon's, which call the addon's callbacks inside a HandleScope when they are on Node's loop.
//
// The scope addon is built from lib/uv-scope/ with LLVM's clang (no C runtime, no Windows SDK: it imports nothing) the
// first time an addon is loaded, into a folder beside the bundles (…/unbound-electron/uv-scope/<hash of its source>/);
// a package carries it built (native/<platform>/unbound-uv-scope.node). UNBOUND_ELECTRON_UV_SCOPE names a build to load
// instead, or turns it off ("0"). Without clang it is said once on stderr, and addons load as they are.

const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const crypto = require('node:crypto');
const { execFileSync } = require('node:child_process');

const NAME = 'unbound-uv-scope.node';
const SOURCE = path.join(__dirname, 'uv-scope', 'unbound-uv-scope.c');
const WATCHED = Symbol.for('unbound-electron.uv-scope-watch');

/** UNBOUND_ELECTRON_UV_SCOPE: '' (the default), '0' (off) or a build's path. */
function setting(env = process.env) {
  const value = env.UNBOUND_ELECTRON_UV_SCOPE;
  return value == null ? '' : String(value).trim();
}

/** clang's arguments building `source` as the scope addon at `out`: freestanding, linked by lld with no entry point. */
function compileArguments({ source = SOURCE, out }) {
  return [
    '--target=x86_64-pc-windows-msvc',
    '-shared',
    '-Oz',
    '-nostdlib',
    '-ffreestanding',
    '-fno-builtin',
    '-mno-stack-arg-probe',
    '-fuse-ld=lld',
    '-Wl,-noentry',
    '-Wl,-noimplib',
    '-o',
    out,
    source,
  ];
}

/** Where a build of this source is kept (`folder` the builds' folder), named by a hash of the source. */
function buildPath(folder = path.join(os.tmpdir(), 'unbound-electron', 'uv-scope'), source = SOURCE) {
  const flags = JSON.stringify(compileArguments({ source: '', out: '' }));
  const hash = crypto.createHash('sha256').update(fs.readFileSync(source)).update(flags).digest('hex').slice(0, 16);
  return path.join(folder, hash, NAME);
}

/** The build a package carries beside unbound-electron (native/win-x64/), if any. */
function packaged() {
  const file = path.join(__dirname, '..', 'native', `win-${process.arch}`, NAME);
  return fs.existsSync(file) ? file : null;
}

/** The scope addon's path, built now when it is not yet (null when it cannot be: no clang, or not 64-bit Windows). */
function ensureBuilt({ env = process.env, compiler = 'clang' } = {}) {
  const named = setting(env);
  if (named && named !== '0') return fs.existsSync(named) ? named : null;
  const carried = packaged();
  if (carried) return carried;
  const out = buildPath();
  if (fs.existsSync(out)) return out;
  fs.mkdirSync(path.dirname(out), { recursive: true });
  const partial = `${out}.${process.pid}.tmp`;
  execFileSync(compiler, compileArguments({ out: partial }), { stdio: ['ignore', 'ignore', 'pipe'], timeout: 60000, windowsHide: true });
  fs.renameSync(partial, out);
  return out;
}

let scope = null;
let failed = false;

/** The scope addon, loaded (null when it is off or could not be had: said once). */
function load({ env = process.env, dlopen } = {}) {
  if (scope || failed) return scope;
  try {
    const file = ensureBuilt({ env });
    if (!file) throw new Error('no build');
    const module = { exports: {} };
    dlopen(module, file);
    if (typeof module.exports.prepare !== 'function') throw new Error(`${file} has no prepare()`);
    scope = module.exports;
  } catch (e) {
    failed = true;
    process.stderr.write(
      `unbound-electron: native addons run without the HandleScope Electron gives libuv's callbacks (${String((e && e.message) || e).split('\n')[0]}); one that counts on it can abort the app. Install LLVM (clang) or set UNBOUND_ELECTRON_UV_SCOPE to a build.\n`,
    );
  }
  return scope;
}

/**
 * Has `target.dlopen` (process's) prepare each addon the app loads before Node loads it (Windows, 64-bit). Returns
 * whether it does.
 */
function watchAddons({ target = process, platform = process.platform, arch = process.arch, env = process.env } = {}) {
  if (platform !== 'win32' || arch !== 'x64' || setting(env) === '0' || typeof target.dlopen !== 'function' || target.dlopen[WATCHED]) return false;
  const original = target.dlopen;
  const dlopen = function dlopen(module, filename) {
    const file = String(filename);
    if (file.endsWith('.node') && path.basename(file) !== NAME) {
      const s = load({ env, dlopen: (m, f) => original.call(target, m, f) });
      if (s) {
        try {
          s.prepare(path.resolve(file));
        } catch {}
      }
    }
    return original.apply(this, arguments);
  };
  for (const key of Object.getOwnPropertySymbols(original)) dlopen[key] = original[key];
  dlopen[WATCHED] = true;
  target.dlopen = dlopen;
  return true;
}

module.exports = { watchAddons, ensureBuilt, compileArguments, buildPath, setting, NAME, SOURCE };
