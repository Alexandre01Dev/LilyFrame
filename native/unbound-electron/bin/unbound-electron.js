#!/usr/bin/env node
'use strict';
// unbound-electron <app folder | main script> [arguments…]
//
// Runs an Electron app's main process in this Node, its windows in FrogLight: as `electron <app> [arguments…]` does.
// The app folder's package.json names its main script (`main`, index.js by default); a script given directly is the
// main script, its folder the app's. The app's `process.argv` is Electron's: [executable, the app as given, …arguments].
// UNBOUND_ELECTRON_PACKAGED=1 runs it as a packaged app runs instead (a built VS Code: the app is the executable's own):
// `process.argv` [executable, …arguments], app.isPackaged true, process.defaultApp undefined.
//
// Environment (docs/electron-compat.md): UNBOUND_ELECTRON_FROGLIGHT, FROG_ENGINE, FROG_JSBRIDGE (where FrogLight, the engine and
// the JS bridge are), UNBOUND_ELECTRON_FROGLIGHT_ARGS (more FrogLight arguments for every window), UNBOUND_ELECTRON_QUIET=1
// (only the windows' errors in the output), UNBOUND_ELECTRON_SITE (the folder the windows serve), UNBOUND_ELECTRON_MAIN (the
// main script of an app folder, instead of its package.json's), UNBOUND_ELECTRON_JS_FLAGS (the V8 flags given to the main
// process and the utility processes before the app's own; lib/js-flags.cjs's default when not set, none when empty),
// UNBOUND_ELECTRON_MALLOC_DEFAULT=1 (macOS: keep the system allocator defaults in Node and FrogLight),
// UNBOUND_ELECTRON_APP_BUNDLE=0 (macOS: the main process runs from its Node, not from an app bundle: lib/app-bundle.cjs),
// UNBOUND_ELECTRON_BUNDLE_ID (that bundle's identifier, instead of unbound-electron.<name>), UNBOUND_ELECTRON_BRIDGE_CHECK=0
// (no check of the JS bridge's features and build stamp: lib/bridge-check.cjs).

const fs = require('node:fs');
const path = require('node:path');
const { pathToFileURL } = require('node:url');

function usage(code) {
  process.stderr.write('usage: unbound-electron <app folder | main script> [arguments...]\n');
  process.exit(code);
}

const argv = process.argv.slice(2);
if (argv.length === 0 || argv[0] === '--help' || argv[0] === '-h') usage(argv.length === 0 ? 2 : 0);

// (UNBOUND_ELECTRON_JS_FLAGS_SET marks the main process's second start, below.)
const restarted = process.env.UNBOUND_ELECTRON_JS_FLAGS_SET === '1';
if (restarted) {
  delete process.env.UNBOUND_ELECTRON_JS_FLAGS_SET;
  require('../lib/malloc.cjs').restoreNodeEnv();
}
let given = argv[0];
const target = path.resolve(given);
if (!fs.existsSync(target)) {
  process.stderr.write(`unbound-electron: ${given} does not exist\n`);
  process.exit(2);
}

let appPath;
let main;
if (fs.statSync(target).isDirectory()) {
  appPath = process.env.UNBOUND_ELECTRON_ASAR_SCRATCH
    ? require('../lib/secondary-asar.cjs').prepare(target) : target;
  // Pass the private root through the optional single restart, without mounting it again.
  if (appPath !== target) given = argv[0] = appPath;
  let pkg = {};
  try {
    pkg = JSON.parse(fs.readFileSync(path.join(appPath, 'package.json'), 'utf8'));
  } catch {}
  // (UNBOUND_ELECTRON_MAIN: another main script for this app folder, as an app built into another folder needs.)
  main = process.env.UNBOUND_ELECTRON_MAIN ? path.resolve(process.env.UNBOUND_ELECTRON_MAIN) : path.resolve(appPath, pkg.main || 'index.js');
  if (!fs.existsSync(main) && fs.existsSync(`${main}.js`)) main = `${main}.js`;
} else {
  main = target;
  appPath = path.dirname(target);
}
if (!fs.existsSync(main)) {
  process.stderr.write(`unbound-electron: the app's main script ${main} does not exist\n`);
  process.exit(2);
}

// What Electron's main process has from its start, this Node is started again for, once and in place (process.execve,
// where there is one: not on Windows, where Node 22 has the function but it throws ERR_FEATURE_UNAVAILABLE_ON_PLATFORM,
// so the platform is asked as well as the function): the V8 flags it lacks (lib/js-flags.cjs), read when a Node starts,
// and on macOS an app bundle to run from (lib/app-bundle.cjs), which the system frameworks take from the path a process
// was started by. UNBOUND_ELECTRON_JS_FLAGS_SET marks the second start, so that a flag this Node does not show in its
// execArgv cannot start it over and over.
// An Electron executable lent as Node already has its own bundle, flags and loader.
const borrowedElectron = process.platform === 'darwin' && process.versions.electron && process.env.ELECTRON_RUN_AS_NODE === '1';
if (!borrowedElectron && !restarted && process.platform !== 'win32' && typeof process.execve === 'function') {
  const again = require('../lib/js-flags.cjs').mainRestartArgs({ execPath: process.execPath, execArgv: process.execArgv, script: __filename, args: argv });
  const bundled = require('../lib/app-bundle.cjs').mainExecutable({ appPath });
  // Use the same exec for libmalloc, the bundle and the V8 flags.
  const env = { ...process.env, UNBOUND_ELECTRON_JS_FLAGS_SET: '1' };
  const malloc = require('../lib/malloc.cjs').configureNodeMalloc(env);
  if (again || bundled || malloc) {
    const executable = bundled || process.execPath;
    const args = again || [process.execPath, ...process.execArgv, __filename, ...argv];
    process.execve(executable, [executable, ...args.slice(1)], env);
  }
}

// A JS bridge older than this unbound-electron is said now, rather than as an error deep in the app's first window.
// Lacking a feature the windows need refuses it; lacking commits of this checkout (its build stamp) is a warning.
if (process.env.UNBOUND_ELECTRON_BRIDGE_CHECK !== '0') {
  const { bridgeProblem, bridgeStampCheck, rememberIn, rememberedFile } = require('../lib/bridge-check.cjs');
  const bridge = require('../lib/froglight.cjs').bridgePath();
  // (What the last launches found is taken from the user's cache folder: neither the bridge read again nor git asked.)
  const keep = rememberIn(rememberedFile());
  const problem = bridgeProblem(bridge);
  if (problem) {
    process.stderr.write(`unbound-electron: ${problem}\n`);
    process.exit(1);
  }
  const age = bridgeStampCheck(bridge);
  if (age && (age.level === 'warn' || process.env.UNBOUND_ELECTRON_QUIET !== '1')) {
    process.stderr.write(`unbound-electron: ${age.level === 'warn' ? 'warning' : 'note'}: ${age.text}\n`);
  }
  keep();
}

// (Packaged: the app is not an argument. An app that takes its first argument for a file to open, as a built VS Code
// does, would open its own folder.)
process.argv = require('../lib/register.cjs').packaged() ? [process.execPath, ...argv.slice(1)] : [process.execPath, given, ...argv.slice(1)];

require('../lib/register.cjs').register({ kind: 'main' });
// (UNBOUND_ELECTRON_HEAP_STATS: the main process's heap, space by space, for tools/scalpel.cjs.)
require('../lib/heap-stats.cjs').start('main');
// (The app's forks of this Node, a language server, with unbound-electron's V8 flags: lib/js-flags.cjs's forkOptions.)
require('../lib/js-flags.cjs').installForkFlags();
const { app } = require('../lib/electron/app.cjs');
app._setAppPath(appPath);
// (What starts it again, `app.relaunch`: this script, and the app when it is not among its arguments.)
app._launcher = [__filename, ...(require('../lib/register.cjs').packaged() ? [target] : [])];
if (process.platform === 'darwin' && process.env.UNBOUND_ELECTRON_PREPARE_WINDOW === '1' &&
    require('../lib/register.cjs').packaged()) {
  require('../lib/electron/windows.cjs').prepareWindow(appPath).catch((err) => {
    if (process.env.FROGLIGHT_TRACE_START) process.stderr.write(String(err) + '\n');
  });
}

// An error nobody catches is said, and the app goes on (Electron shows it in a dialog); an app with its own listener
// handles it itself.
let heard = false;
process.on('uncaughtException', (e) => {
  if (process.listenerCount('uncaughtException') > 1) return;
  // (Nobody may read it any more, a terminal closed: writing there is then no error of the app's to say there again.)
  if (!heard) process.stderr.on('error', () => {});
  heard = true;
  process.stderr.write(`Uncaught Exception:\n${e && e.stack ? e.stack : e}\n`);
});

// A CommonJS main script is required, as Electron requires it; an ES module one imported. (Imported, a CommonJS script
// is run by Node's ES module loader, whose require does not ask module.registerHooks's resolve hooks on Node 22 once a
// load hook is registered too, as lib/register.cjs's is: `require('electron')` failed there, on Windows' Node 22.19.)
function commonJs(file) {
  if (file.endsWith('.cjs')) return true;
  if (file.endsWith('.mjs')) return false;
  for (let dir = path.dirname(file); ; dir = path.dirname(dir)) {
    let pkg;
    try {
      pkg = JSON.parse(fs.readFileSync(path.join(dir, 'package.json'), 'utf8'));
    } catch (e) {
      if (e.code !== 'ENOENT') return false;
    }
    if (pkg) return pkg.type !== 'module';
    if (path.dirname(dir) === dir) return true;
  }
}

app._mainStarted();
(commonJs(main) ? new Promise((resolve) => resolve(require(main))) : import(pathToFileURL(main).href)).then(
  () => app._mainLoaded(),
  (e) => {
    process.stderr.write(`App threw an error during load\n${e && e.stack ? e.stack : e}\n`);
    process.exit(1);
  },
);
