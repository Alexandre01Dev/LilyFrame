#!/usr/bin/env node
'use strict';
// unbound <app folder | executable | .app> [arguments…]: run an app built for another shell on LilyFrame.
//
// It asks unbound-detect first and says what it found: the app's web engine, whether it can be unbound, the backend,
// or why not. Then it runs the app on that backend when this checkout has it (--detect-only: it stops there):
//
// - unbound-electron: the app's folder (or its resources/app) as `unbound-electron <app>` runs it;
// - unbound-chromium: the app started with CHROME_PATH (and the folder of unbound-chromium first on PATH), so that the
//   browser it starts is unbound-chromium;
// - unbound-tauri: a Tauri binary cannot change its runtime: it is said how to rebuild it.
// Nothing is attempted for a backend still to be built, or an app that cannot be unbound.

const path = require('node:path');
const { spawn } = require('node:child_process');
const { detect, describe } = require('../lib/detect.cjs');

const ROOT = path.resolve(__dirname, '..', '..');

function main(argv) {
  const detectOnly = argv.includes('--detect-only');
  const rest = argv.filter((a) => a !== '--detect-only');
  const target = rest[0];
  if (!target) {
    process.stderr.write('usage: unbound <app folder | executable | .app> [--detect-only] [arguments…]\n');
    return 1;
  }
  const v = detect(target);
  process.stderr.write(describe(v) + '\n');
  if (detectOnly) return v.can ? (v.ready ? 0 : 2) : 1;
  if (!v.can) {
    process.stderr.write('unbound: not attempted.\n');
    return 1;
  }
  if (!v.ready) {
    process.stderr.write(`unbound: ${v.backend} cannot start this target yet: not attempted.\n`);
    return 2;
  }
  const args = rest.slice(1);
  switch (v.backend) {
    case 'unbound-electron': {
      const app = v.appDir;
      return run(process.execPath, [path.join(ROOT, 'unbound-electron', 'bin', 'unbound-electron.js'), app, ...args]);
    }
    case 'unbound-chromium': {
      const bin = path.join(__dirname);
      const shim = path.join(bin, process.platform === 'win32' ? 'unbound-chromium.cmd' : 'unbound-chromium');
      const env = { ...process.env, CHROME_PATH: shim, PUPPETEER_EXECUTABLE_PATH: shim, PATH: `${bin}${path.delimiter}${process.env.PATH || ''}` };
      return run(v.main, args, env);
    }
    case 'unbound-tauri':
      process.stderr.write('unbound: a Tauri binary keeps the runtime it was built with. Rebuild it with tauri-runtime-froglight\n' +
        '  (tauri = { default-features = false }, tauri::Builder::<tauri_runtime_froglight::FrogRuntime<tauri::EventLoopMessage>>::new()),\n' +
        '  see native/unbound-tauri. Not attempted.\n');
      return 2;
    default:
      process.stderr.write(`unbound: no launcher for ${v.backend} yet.\n`);
      return 2;
  }
}

function run(exe, args, env = process.env) {
  const failed = (err) => {
    process.stderr.write(`unbound: cannot start ${exe}: ${err.code || err.message}\n`);
    process.exitCode = 2;
  };
  let child;
  try { child = spawn(exe, args, { stdio: 'inherit', env }); }
  catch (err) { failed(err); return 2; }
  child.once('error', failed);
  child.on('exit', (code, signal) => process.exit(code == null ? (signal ? 1 : 0) : code));
  return null;
}

if (require.main === module) {
  const code = main(process.argv.slice(2));
  if (code != null) process.exitCode = code;
}

module.exports = { main };
