'use strict';
// A window's page fetching from its main process's HTTP server on this machine (test/fixtures/page-fetch), as VS Code's
// workbench fetches its extension gallery from its renderer: an Electron renderer has the network, the local network
// included, its request's own header sent, unless FrogLight's `--net` says otherwise. (No CORS preflight: the JS
// bridge's allow list stands in for CORS, net/mod.rs.) Skipped when FrogLight, the engine or the JS bridge has not been
// built.
const test = require('node:test');
const assert = require('node:assert/strict');
const path = require('node:path');
const { spawn } = require('node:child_process');
const { froglightPath, enginePath, bridgePath } = require('../lib/froglight.cjs');

const ROOT = path.join(__dirname, '..');
const missing = [!froglightPath() && 'FrogLight', process.platform === 'darwin' && !enginePath() && 'the engine', !bridgePath() && 'the JS bridge'].filter(Boolean);
const skip = missing.length ? `${missing.join(', ')} not built` : false;

async function run(froglightArgs) {
  const child = spawn(process.execPath, [path.join(ROOT, 'bin', 'unbound-electron.js'), path.join(ROOT, 'test', 'fixtures', 'page-fetch')], {
    env: { ...process.env, UNBOUND_ELECTRON_QUIET: '1', UNBOUND_ELECTRON_FROGLIGHT_ARGS: JSON.stringify(froglightArgs) },
    stdio: ['ignore', 'pipe', 'pipe'],
  });
  let stdout = '';
  let stderr = '';
  child.stdout.on('data', (c) => (stdout += c));
  child.stderr.on('data', (c) => (stderr += c));
  const code = await new Promise((resolve) => child.on('exit', resolve));
  const line = stdout.split('\n').find((l) => l.startsWith('FETCHED '));
  assert.ok(line, `no report; stdout:\n${stdout}\nstderr:\n${stderr}`);
  return { seen: JSON.parse(line.slice('FETCHED '.length)), code, stderr };
}

test("a window's page fetches from this machine as a renderer does, with its own header", { skip, timeout: 90000 }, async () => {
  const { seen, code, stderr } = await run(['--hidden']);
  assert.equal(seen.error, undefined, stderr);
  assert.equal(seen.status, 200);
  assert.deepEqual(seen.body, { hello: 'from main' });
  assert.deepEqual(seen.asked, ['GET /gallery?q=yaml search']);
  assert.equal(code, 0, stderr);
});

test("FrogLight's --net off: the page has no network, the server never asked", { skip, timeout: 90000 }, async () => {
  const { seen, code, stderr } = await run(['--hidden', '--net', 'off']);
  assert.match(seen.error || '', /net/, JSON.stringify(seen));
  assert.deepEqual(seen.asked, []);
  assert.equal(code, 0, stderr);
});
