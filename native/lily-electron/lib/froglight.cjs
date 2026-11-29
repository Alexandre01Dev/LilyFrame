'use strict';
// Where FrogLight, the engine and the JS bridge are, and a window's FrogLight process started.
//
// LILY_FROGLIGHT, FROG_ENGINE and FROG_JSBRIDGE name them outright; otherwise FrogLight is this repository's release
// build, the engine FrogEngine-CPP's release build (FrogLight's own search after it), and the bridge V8's when it was
// built (QuickJS's otherwise), this repository's first, then the main LillyFrame checkout's.

const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { spawn } = require('node:child_process');

const REPO = path.resolve(__dirname, '..', '..', '..');
const EXE = process.platform === 'win32' ? '.exe' : '';
const LIB = process.platform === 'win32' ? ['', '.dll'] : process.platform === 'darwin' ? ['lib', '.dylib'] : ['lib', '.so'];

const first = (list) => list.find((p) => p && fs.existsSync(p)) || null;

function froglightPath() {
  return first([
    process.env.LILY_FROGLIGHT,
    path.join(REPO, 'native', 'froglight', 'target', 'release', `froglight${EXE}`),
    path.join(os.homedir(), 'RiderProjects', 'LillyFrame', 'native', 'froglight', 'target', 'release', `froglight${EXE}`),
  ]);
}

function enginePath() {
  if (process.env.FROG_ENGINE) return process.env.FROG_ENGINE;
  if (process.platform === 'darwin') {
    return first([path.join(os.homedir(), 'CLionProjects', 'FrogEngine-CPP', 'cmake-build-release', 'Engine.dylib')]);
  }
  return null;
}

function bridgePath() {
  if (process.env.FROG_JSBRIDGE) return process.env.FROG_JSBRIDGE;
  const v8 = `${LIB[0]}lilyframe_jsbridge_v8${LIB[1]}`;
  const plain = `${LIB[0]}lilyframe_jsbridge${LIB[1]}`;
  const here = path.join(REPO, 'native', 'lilyframe-jsbridge', 'target');
  const main = path.join(os.homedir(), 'RiderProjects', 'LillyFrame', 'native', 'lilyframe-jsbridge', 'target', 'release');
  return first([
    // V8's first: this repository's (built with `--features v8 --target-dir target/v8`, or copied as `…_v8`), then the
    // main checkout's; QuickJS's after them.
    path.join(here, 'v8', 'release', plain),
    path.join(here, 'release', v8),
    path.join(main, v8),
    path.join(here, 'release', plain),
    path.join(main, plain),
  ]);
}

/** Extra FrogLight arguments for every window (LILY_ELECTRON_FROGLIGHT_ARGS, split on spaces): `--hidden`, `--stats`. */
function extraArgs() {
  return (process.env.LILY_ELECTRON_FROGLIGHT_ARGS || '').split(' ').filter(Boolean);
}

/**
 * A window's FrogLight: `site` its folder, `page` the page in it, `endpoint` and `token` the main process's link, `id`
 * the window's. Its output goes to the main process's stderr, each line marked with the window (LILY_ELECTRON_QUIET=1:
 * only its errors).
 */
function spawnWindow({ site, page, endpoint, token, id, width, height, args = [] }) {
  const exe = froglightPath();
  if (!exe) throw new Error('lily-electron: FrogLight was not found (LILY_FROGLIGHT, or build native/froglight --release)');
  const env = { ...process.env, LILY_ELECTRON_TOKEN: token };
  const engine = enginePath();
  if (engine) env.FROG_ENGINE = engine;
  const bridge = bridgePath();
  if (bridge) env.FROG_JSBRIDGE = bridge;
  // The page's scripts run unbounded (no memory budget, no slice limit), as an Electron renderer's.
  if (env.LFJS_MEMORY_MB === undefined) env.LFJS_MEMORY_MB = '0';
  if (env.LFJS_BUDGET_MS === undefined) env.LFJS_BUDGET_MS = '0';
  const argv = [
    '--site', site,
    '--page', page,
    '--electron', endpoint,
    '--electron-window', String(id),
    ...(width > 0 && height > 0 ? ['--size', `${Math.round(width)}x${Math.round(height)}`] : []),
    ...args,
    ...extraArgs(),
  ];
  const child = spawn(exe, argv, { env, stdio: ['ignore', 'pipe', 'pipe'], windowsHide: false });
  const quiet = process.env.LILY_ELECTRON_QUIET === '1';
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

module.exports = { froglightPath, enginePath, bridgePath, spawnWindow, REPO };
