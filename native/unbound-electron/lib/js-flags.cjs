'use strict';
// V8 flags for the processes unbound-electron starts.
//
// Electron's `--js-flags` switch holds V8 flags in one value (`--js-flags="--expose-gc --max-old-space-size=4096"`).
// They reach the main process when they are given at its start, and every window's page and utility process. An app
// that appends the switch itself (`app.commandLine.appendSwitch('js-flags', …)`, as VS Code does from its argv.json) passes
// it on to its utility processes as `--js-flags=…` in their execArgv. A Node does not know that switch ("bad option"): it
// takes V8 flags as its own arguments, so each `--js-flags` is split into the flags it holds.
//
// unbound-electron also gives the Node processes it starts V8 flags of its own: UNBOUND_ELECTRON_JS_FLAGS, else
// RUNTIME_DEFAULT. They come first, so an app's flags (its execArgv, its --js-flags) win over them. The app's forks of
// this Node (child_process.fork: a language server) get those it is not given already (forkOptions).

/**
 * unbound-electron's own flags when UNBOUND_ELECTRON_JS_FLAGS is not set: a young generation of at most 1 MB a semi-space
 * (V8's default is 8 MB with pointer compression, 16 MB without; a busy process grows it to that). See
 * docs/electron-compat.md's Memory section for what it saves and costs.
 */
const RUNTIME_DEFAULT = '--max-semi-space-size=1';

/** The V8 flags in a `--js-flags` value: separated by whitespace, as V8's SetFlagsFromString reads them. */
function splitFlags(value) {
  return String(value == null ? '' : value)
    .split(/\s+/)
    .filter(Boolean);
}

/**
 * Arguments for a Node: each `--js-flags=<flags>` (or `--js-flags <flags>`) replaced by the flags it holds, everything
 * else kept in its place.
 */
function nodeArgs(args) {
  const out = [];
  const list = (args || []).map(String);
  for (let i = 0; i < list.length; i++) {
    const a = list[i];
    if (a.startsWith('--js-flags=')) out.push(...splitFlags(a.slice('--js-flags='.length)));
    else if (a === '--js-flags' && i + 1 < list.length) out.push(...splitFlags(list[++i]));
    else out.push(a);
  }
  return out;
}

/** unbound-electron's own V8 flags: UNBOUND_ELECTRON_JS_FLAGS (empty for none), else RUNTIME_DEFAULT. */
function runtimeFlags(env = process.env, v8 = process.versions.v8) {
  const value = env.UNBOUND_ELECTRON_JS_FLAGS;
  // Only the tested V8 line. Unknown command-line flags can stop Node before
  // the app starts. An explicit list (including an empty string) always wins.
  if (value === undefined && env.UNBOUND_ELECTRON_COMPACT_HEAP === '1' && v8.startsWith('14.6.')) {
    // Let infrequently used startup code age out sooner and return freed
    // pages instead of pooling them across collections in each Node process.
    return [RUNTIME_DEFAULT, '--memory-saver-mode', '--memory-reducer-delay-ms=2000', '--gc-memory-reducer-start-delay-ms=3000',
      '--flush-baseline-code', '--bytecode-old-age=3', '--no-memory-pool'];
  }
  return splitFlags(value === undefined ? RUNTIME_DEFAULT : value);
}

/** A utility process's execArgv: unbound-electron's flags, then the app's execArgv, each --js-flags split. */
function utilityExecArgv(execArgv, env = process.env) {
  return [...runtimeFlags(env), ...nodeArgs(execArgv)];
}

/**
 * The main process's flags take effect only when its Node starts (a heap's sizes are set then: v8.setFlagsFromString
 * after does nothing to them). They are unbound-electron's, then those of each `--js-flags=…` among the app's arguments
 * (Electron's main process takes the ones it is started with). The arguments to start this Node again with the ones it
 * lacks (for process.execve: [execPath, …flags, …its own execArgv, script, …args]), or null when it has them all.
 */
function mainRestartArgs({ execPath, execArgv, script, args, env = process.env }) {
  const given = args.filter((a) => a.startsWith('--js-flags=')).flatMap((a) => splitFlags(a.slice('--js-flags='.length)));
  const missing = [...runtimeFlags(env), ...given].filter((flag, i, all) => !execArgv.includes(flag) && all.indexOf(flag) === i);
  return missing.length ? [execPath, ...missing, ...execArgv, script, ...args] : null;
}

/** A V8 flag's name, `_` read as `-` as V8 does: `--max_semi_space_size=1` → `--max-semi-space-size`. */
function flagName(flag) {
  return String(flag).split('=')[0].replace(/_/g, '-');
}

/**
 * The options of a fork of this Node by the app (`child_process.fork`), with unbound-electron's flags that the child is
 * not given already, before its execArgv; null to fork as asked.
 *
 * Electron runs such a fork on its own Node (`process.execPath`, as Node). Here that Node is unbound-electron's, and
 * the child takes its flags as the utility processes do: a language server an extension forks is one (it passes an
 * execArgv of its own, so it would get none of the main process's). A flag the child is given already, in its execArgv
 * (the parent's when the fork names none) or in its NODE_OPTIONS, is left to it. A fork of another executable
 * (`options.execPath`) is left as it is, and so is every process the app spawns: a Node run from the terminal or
 * debugged is the user's own.
 *
 * On macOS, a process started from an app bundle (`bundle`: lib/app-bundle.cjs's startedFrom) forks from it as well,
 * as Electron's Node, the app's executable, does: the child has the same main bundle.
 */
function forkOptions(options, { execPath = process.execPath, execArgv = process.execArgv, env = process.env, bundle = require('./app-bundle.cjs').startedFrom() } = {}) {
  const o = options || {};
  if (o.execPath !== undefined && o.execPath !== execPath) return null;
  const childArgv = o.execArgv === undefined ? execArgv : o.execArgv;
  const childEnv = o.env || env;
  const given = new Set([...nodeArgs(childArgv), ...splitFlags(childEnv.NODE_OPTIONS)].map(flagName));
  const missing = runtimeFlags(env).filter((flag) => !given.has(flagName(flag)));
  if (!missing.length && !bundle) return null;
  return { ...o, ...(missing.length ? { execArgv: [...missing, ...childArgv] } : {}), ...(bundle ? { execPath: bundle } : {}) };
}

const WRAPPED = Symbol('unbound-electron fork');

/**
 * `child_process.fork` in this isolate, from now on with forkOptions (once; CommonJS and ES modules alike). Its
 * arguments are Node's: (modulePath[, args][, options]); anything else is passed on, for Node to refuse as it would.
 */
function installForkFlags(env = process.env) {
  const childProcess = require('node:child_process');
  if (childProcess.fork[WRAPPED]) return;
  const original = childProcess.fork;
  const fork = function fork(modulePath, args, options) {
    let list = args;
    let opts = options;
    if (list != null && typeof list === 'object' && !Array.isArray(list)) {
      opts = list;
      list = undefined;
    } else if (list != null && !Array.isArray(list)) {
      return original.apply(this, arguments);
    }
    if (opts != null && typeof opts !== 'object') return original.apply(this, arguments);
    const changed = forkOptions(opts, { env });
    return changed ? original.call(this, modulePath, list || [], changed) : original.apply(this, arguments);
  };
  fork[WRAPPED] = true;
  childProcess.fork = fork;
  require('node:module').syncBuiltinESMExports();
}

module.exports = { RUNTIME_DEFAULT, splitFlags, nodeArgs, runtimeFlags, utilityExecArgv, mainRestartArgs, forkOptions, installForkFlags };
