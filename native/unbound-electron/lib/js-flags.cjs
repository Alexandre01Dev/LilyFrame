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
// RUNTIME_DEFAULT. They come first, so an app's flags (its execArgv, its --js-flags) win over them.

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
function runtimeFlags(env = process.env) {
  const value = env.UNBOUND_ELECTRON_JS_FLAGS;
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

module.exports = { RUNTIME_DEFAULT, splitFlags, nodeArgs, runtimeFlags, utilityExecArgv, mainRestartArgs };
