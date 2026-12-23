'use strict';
// What several tests share (not a test itself: the runner takes test/*.test.cjs): whether FrogLight is built, a fixture
// app's report, a main process probed without a window, and a capture's pixels.
const assert = require('node:assert/strict');
const path = require('node:path');
const { execFileSync, spawn } = require('node:child_process');
const fs = require('node:fs');
const os = require('node:os');
const { froglightPath, enginePath, bridgePath } = require('../lib/froglight.cjs');

const ROOT = path.join(__dirname, '..');
const REGISTER = path.join(ROOT, 'lib', 'register.cjs');

/** Whether FrogLight, the engine and the JS bridge are built (the tests that run an app are skipped otherwise). */
const built = (() => {
  try {
    return !!(froglightPath() && enginePath() && bridgePath());
  } catch {
    return false;
  }
})();

/** False where this user may make symbolic links; else why not (Windows asks for a privilege, or its developer mode). */
const noLinks = (() => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'unbound-links-'));
  try {
    fs.symlinkSync('there', path.join(dir, 'link'));
    return false;
  } catch (e) {
    return `this user may not make symbolic links here (${e.code})`;
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
})();

/** False where a view's page runs in a page host of its own (lib/electron/windows.cjs's `remoteViews`); else why not. */
const noPageHosts = process.platform !== 'darwin' && 'a view has a page host of its own on macOS alone';

/**
 * The report `fixture` (an app of test/fixtures) prints on a line starting with `tag` and a space, parsed; the app run
 * by unbound-electron in a hidden FrogLight window, `env` added to its environment, killed after `most` ms.
 */
async function appReport(fixture, tag, env, most = 80000) {
  const app = path.join(__dirname, 'fixtures', fixture);
  const child = spawn(process.execPath, [path.join(ROOT, 'bin', 'unbound-electron.js'), app], {
    env: { ...process.env, UNBOUND_ELECTRON_QUIET: '1', UNBOUND_ELECTRON_FROGLIGHT_ARGS: '["--hidden"]', ...env },
    stdio: ['ignore', 'pipe', 'pipe'],
  });
  let out = '';
  let err = '';
  child.stdout.on('data', (d) => (out += d));
  child.stderr.on('data', (d) => (err += d));
  const code = await new Promise((resolve) => {
    const timer = setTimeout(() => {
      child.kill('SIGKILL');
      resolve('timeout');
    }, most);
    child.on('exit', (c) => {
      clearTimeout(timer);
      resolve(c);
    });
  });
  const line = out.split('\n').find((l) => l.startsWith(`${tag} `));
  assert.ok(line, `no report (exit ${code})\n${out}\n${err.slice(-4000)}`);
  return JSON.parse(line.slice(`${tag} `.length));
}

/** `body` run in a main process of its own (no window is loaded, so no FrogLight starts). */
function probe(body) {
  const script = `require(${JSON.stringify(REGISTER)}).register({ kind: 'main' });
process.emitWarning = () => {};
(async () => { ${body} })().then((out) => { process.stdout.write(JSON.stringify(out)); process.exit(0); }, (e) => { process.stdout.write(JSON.stringify({ error: String(e && e.stack || e) })); process.exit(0); });`;
  return JSON.parse(execFileSync(process.execPath, ['--input-type=commonjs', '-e', script], { encoding: 'utf8', timeout: 20000 }));
}

/** A BMP's pixel at (x, y) from its top-left corner, as [r, g, b] (24 or 32 bits a pixel, either row order). */
function bmpPixel(bytes, x, y) {
  const start = bytes.readUInt32LE(10);
  const width = bytes.readInt32LE(18);
  const height = bytes.readInt32LE(22);
  const bpp = bytes.readUInt16LE(28);
  const stride = Math.ceil((width * bpp) / 32) * 4;
  const row = height > 0 ? height - 1 - y : y;
  const at = start + row * stride + x * (bpp / 8);
  return [bytes[at + 2], bytes[at + 1], bytes[at]];
}

/** A colour `#rrggbb` as [r, g, b]. */
const hex = (h) => [1, 3, 5].map((i) => Number.parseInt(h.slice(i, i + 2), 16));

module.exports = { built, noLinks, noPageHosts, appReport, probe, bmpPixel, hex };
