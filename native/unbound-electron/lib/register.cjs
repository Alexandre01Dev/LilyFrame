'use strict';
// What makes a Node process an Electron app's main process (or one of its utility processes) without touching the app:
// a module resolution hook (`module.registerHooks`, for `require` and `import` alike) that answers `electron`,
// `electron/main`, `electron/common` and `electron/utility` with unbound-electron's module, and Electron's `original-fs`
// with Node's `fs` (Electron's fs reads asar archives; Node's has none to read); and the `process` members Electron adds.
//
// An `import` of `electron` gets the URL Electron gives it, `electron:electron`, and a module made here from the
// CommonJS one: `default` and one named export per key of `require('electron')`, as Electron's ESM loader makes it
// (Node's createCJSModuleWrap, patched by Electron: `['default', ...Object.keys(module.exports)]`). So a name the
// CommonJS module has is never missing from an `import`, and an app that imports a name the module lacks fails at
// link time as it would in Electron.
//
// UNBOUND_ELECTRON_MARK_VERSIONS=0 leaves `process.versions.electron` out (an app checks it to know it runs in Electron:
// it is there by default).

const path = require('node:path');
const Module = require('node:module');
const { pathToFileURL } = require('node:url');
const versions = require('./electron/versions.cjs');

const MAIN = { cjs: path.join(__dirname, 'electron', 'index.cjs') };
const UTILITY = { cjs: path.join(__dirname, 'electron', 'utility-index.cjs') };
/** The URL of `electron` for `import`: Electron's own (its ESM loader resolves every `electron` name to it). */
const ESM_URL = 'electron:electron';
const NAMES = new Set(['electron', 'electron/main', 'electron/common', 'electron/utility', 'electron/renderer']);
const ORIGINAL_FS = new Set(['original-fs', 'node:original-fs', 'original-fs/promises', 'node:original-fs/promises']);
const ORIGINAL_FS_URLS = new Map([
  ['node:original-fs', 'node:fs'],
  ['node:original-fs/promises', 'node:fs/promises'],
]);

let registered = null;

/**
 * The ES module of `electron`: the CommonJS module of `cjs` as its default export, and each of its keys as a named
 * export. Reading the keys loads nothing (each member is a getter that loads its module when first used).
 */
function esmSource(cjs) {
  const names = Object.keys(require(cjs)).filter((name) => /^[A-Za-z_$][\w$]*$/.test(name) && name !== 'default');
  const from = JSON.stringify(pathToFileURL(cjs).href);
  return [`import electron from ${from};`, 'export default electron;', names.length ? `export const { ${names.join(', ')} } = electron;` : ''].join('\n');
}

/** Whether the app runs as a packaged app runs (UNBOUND_ELECTRON_PACKAGED=1), not as `electron <app>` runs it. */
function packaged() {
  return process.env.UNBOUND_ELECTRON_PACKAGED === '1';
}

/**
 * A file the app requires beside its executable (`path.join(process.execPath, '..', 'updater.node')`, as Discord does)
 * when the main process runs on another one (an Electron as Node, UNBOUND_ELECTRON_EXE naming the app's): the same name
 * beside the app's executable, when it is there and not beside this one.
 */
function besideApp(specifier) {
  const exe = process.env.UNBOUND_ELECTRON_EXE;
  if (!exe || !path.isAbsolute(specifier)) return null;
  const runner = path.dirname(process.execPath);
  const app = path.dirname(exe);
  const relative = path.relative(runner, specifier);
  if (!relative || relative.startsWith('..') || path.isAbsolute(relative) || path.resolve(runner) === path.resolve(app)) return null;
  const there = path.join(app, relative);
  return require('fs').existsSync(there) ? there : null;
}

/**
 * A required asar archive (`require('./core.asar')`) resolved as Electron resolves it, to the archive as a folder: here
 * the folder it is unpacked into (lib/asar.cjs). Any other resolution is left as it is.
 */
function archiveAsFolder(resolved, context, nextResolve) {
  const url = resolved && resolved.url;
  if (typeof url !== 'string' || !url.startsWith('file:') || !url.toLowerCase().endsWith('.asar')) return resolved;
  const asar = require('./asar.cjs');
  const file = require('node:url').fileURLToPath(url);
  if (!asar.isArchive(file)) return resolved;
  return nextResolve(asar.unpacked(file), context);
}

function register({ kind = 'main' } = {}) {
  if (registered) return registered;
  const target = kind === 'utility' ? UTILITY : MAIN;
  if (typeof Module.registerHooks !== 'function') {
    throw new Error(`unbound-electron needs Node 22.15 or later (module.registerHooks); this is Node ${process.versions.node}`);
  }
  Module.registerHooks({
    resolve(specifier, context, nextResolve) {
      if (NAMES.has(specifier)) {
        const esm = !(context.conditions || []).includes('require');
        if (esm) return { url: ESM_URL, format: 'module', shortCircuit: true };
        return { url: pathToFileURL(target.cjs).href, format: 'commonjs', shortCircuit: true };
      }
      if (ORIGINAL_FS.has(specifier)) {
        return nextResolve(specifier.endsWith('/promises') ? 'node:fs/promises' : 'node:fs', context);
      }
      try {
        return archiveAsFolder(nextResolve(specifier, context), context, nextResolve);
      } catch (error) {
        const beside = besideApp(specifier);
        if (beside) return nextResolve(beside, context);
        throw error;
      }
    },
    // (An app's own hook may resolve to `node:original-fs` itself, as VS Code's bootstrap-esm does for every ESM `fs`
    // once `process.versions.electron` is set: Node has no such builtin, so it is served here as Node's fs.)
    load(url, context, nextLoad) {
      if (url === ESM_URL) return { format: 'module', source: esmSource(target.cjs), shortCircuit: true };
      const fs = ORIGINAL_FS_URLS.get(url);
      if (fs) return { format: 'module', source: `export * from '${fs}'; import fs from '${fs}'; export default fs;`, shortCircuit: true };
      return nextLoad(url, context);
    },
  });
  patchProcess(kind);
  // (macOS: a native addon counting on a system library Electron's framework links finds it: lib/macos-libraries.cjs.)
  require('./macos-libraries.cjs').install();
  // (macOS: the main process runs Cocoa's run loop once the app loads a native addon, as Electron's main thread does:
  // lib/cocoa.cjs.)
  if (kind === 'main') require('./cocoa.cjs').watchAddons();
  // (Windows: libuv's callbacks run inside a HandleScope for the app's native addons, as Electron's loop runs them:
  // lib/uv-scope.cjs.)
  if (kind === 'main') require('./uv-scope.cjs').watchAddons();
  // (A native addon a non-sandboxed preload loads again, as a renderer of its own would, is loaded once: lib/node-preload.cjs.)
  if (kind === 'main') require('./node-preload.cjs').loadAddonsOnce();
  registered = { kind };
  return registered;
}

function patchProcess(kind) {
  const define = (name, value) => {
    if (!(name in process)) Object.defineProperty(process, name, { value, writable: true, configurable: true, enumerable: false });
  };
  process.type = kind === 'utility' ? 'utility' : 'browser';
  if (kind === 'main') {
    // (Electron's default app, which `electron <app>` runs the app in, says so; a packaged app has no such property.)
    if (!packaged()) define('defaultApp', true);
    // (An Electron run as Node has a resourcesPath of its own, its own folder's: the app's, when given, wins.)
    if (process.env.UNBOUND_ELECTRON_RESOURCES) {
      Object.defineProperty(process, 'resourcesPath', { value: process.env.UNBOUND_ELECTRON_RESOURCES, writable: true, configurable: true, enumerable: false });
    } else {
      define('resourcesPath', path.dirname(process.execPath));
    }
  }
  define('noAsar', true);
  define('mas', false);
  define('windowsStore', false);
  define('getSystemVersion', () => versions.systemVersion());
  define('getCreationTime', () => Date.now() - process.uptime() * 1000);
  define('getHeapStatistics', () => {
    const v8 = require('node:v8').getHeapStatistics();
    return {
      totalHeapSize: Math.round(v8.total_heap_size / 1024),
      totalHeapSizeExecutable: Math.round(v8.total_heap_size_executable / 1024),
      totalPhysicalSize: Math.round(v8.total_physical_size / 1024),
      totalAvailableSize: Math.round(v8.total_available_size / 1024),
      usedHeapSize: Math.round(v8.used_heap_size / 1024),
      heapSizeLimit: Math.round(v8.heap_size_limit / 1024),
      mallocedMemory: Math.round(v8.malloced_memory / 1024),
      peakMallocedMemory: Math.round(v8.peak_malloced_memory / 1024),
      doesZapGarbage: !!v8.does_zap_garbage,
    };
  });
  define('getProcessMemoryInfo', () => Promise.resolve({ residentSet: Math.round(process.memoryUsage().rss / 1024), private: Math.round(process.memoryUsage().rss / 1024), shared: 0 }));
  define('getSystemMemoryInfo', () => {
    const os = require('node:os');
    return { total: Math.round(os.totalmem() / 1024), free: Math.round(os.freemem() / 1024) };
  });
  define('getBlinkMemoryInfo', () => ({ allocated: 0, total: 0 }));
  define('getCPUUsage', () => ({ percentCPUUsage: 0, cumulativeCPUUsage: process.cpuUsage().user / 1e6, idleWakeupsPerSecond: 0 }));
  define('getIOCounters', () => ({ readOperationCount: 0, writeOperationCount: 0, otherOperationCount: 0, readTransferCount: 0, writeTransferCount: 0, otherTransferCount: 0 }));
  define('setFdLimit', () => {});
  define('takeHeapSnapshot', (file) => {
    try {
      require('node:v8').writeHeapSnapshot(file);
      return true;
    } catch {
      return false;
    }
  });
  define('crash', () => process.abort());
  // (The main thread stops for good, as Electron's does (sleeping, not spinning): it waits on a value nothing changes.)
  define('hang', () => {
    Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0);
  });
  if (process.env.UNBOUND_ELECTRON_MARK_VERSIONS !== '0') {
    try {
      Object.defineProperty(process.versions, 'electron', { value: versions.electron, enumerable: true, configurable: true });
      Object.defineProperty(process.versions, 'chrome', { value: versions.chrome, enumerable: true, configurable: true });
      Object.defineProperty(process.versions, 'lilyframe', { value: versions.lilyframe, enumerable: true, configurable: true });
    } catch (e) {
      process.emitWarning(`unbound-electron: process.versions could not be marked (${e.message})`);
    }
  }
}

module.exports = { register, packaged, esmSource, besideApp, MAIN, UTILITY, ESM_URL };
