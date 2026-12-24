'use strict';
// The example app (examples/hello) run as a person would run it, in a FrogLight window (hidden): the page checks each
// feature and reports; the menu bar's File › Greet is chosen by FrogLight's scripted steps; the main process prints what
// it saw. Skipped when FrogLight, the engine or the JS bridge has not been built.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { spawn } = require('node:child_process');
const { froglightPath, enginePath, bridgePath } = require('../lib/froglight.cjs');

const ROOT = path.join(__dirname, '..');
const missing = [!froglightPath() && 'FrogLight', process.platform === 'darwin' && !enginePath() && 'the engine', !bridgePath() && 'the JS bridge'].filter(Boolean);

test('examples/hello: preload, contextBridge, invoke, send, sendSync, a MessagePort, a dialog, the menu bar', { skip: missing.length ? `${missing.join(', ')} not built` : false, timeout: 90000 }, async () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'unbound-hello-'));
  const chosen = path.join(dir, 'chosen.txt');
  fs.writeFileSync(chosen, 'a file');
  try {
    const child = spawn(process.execPath, [path.join(ROOT, 'bin', 'unbound-electron.js'), path.join(ROOT, 'examples', 'hello')], {
      env: {
        ...process.env,
        UNBOUND_HELLO_TEST: '1',
        UNBOUND_ELECTRON_QUIET: '1',
        UNBOUND_ELECTRON_TEST_DIALOG: chosen,
        UNBOUND_ELECTRON_FROGLIGHT_ARGS: '--hidden --steps-after 2500 --menu File>Greet',
      },
      stdio: ['ignore', 'pipe', 'pipe'],
    });
    let stdout = '';
    let stderr = '';
    child.stdout.on('data', (c) => (stdout += c));
    child.stderr.on('data', (c) => (stderr += c));
    const code = await new Promise((resolve) => child.on('exit', resolve));
    const line = stdout.split('\n').find((l) => l.startsWith('UNBOUND-HELLO '));
    assert.ok(line, `no report; stdout:\n${stdout}\nstderr:\n${stderr}`);
    const seen = JSON.parse(line.slice('UNBOUND-HELLO '.length));
    const failed = (seen.checks || []).filter(([, ok]) => !ok).map(([name]) => name);
    assert.deepEqual(failed, [], `checks failed: ${failed.join(', ')}\n${stderr}`);
    assert.ok(seen.checks.length >= 12, `${seen.checks.length} checks`);
    assert.equal(seen.error, undefined);
    assert.equal(seen.sum, 5);
    assert.equal(seen.pong, 'pong: test');
    assert.deepEqual(seen.sync, { answer: 42, question: 'question' });
    assert.equal(seen.port, 42);
    assert.equal(seen.file, chosen);
    assert.equal(seen.echoType, '[object Object]');
    assert.equal(seen.senderIsWindow, true);
    assert.equal(seen.executeJavaScript, 'Unbound Hello');
    // (FrogLight has a menu bar on macOS alone: desktop.rs's `menu_available`.)
    if (process.platform === 'darwin') assert.deepEqual(seen.menu, { label: 'Greet', window: true });
    for (const e of ['did-finish-load', 'ready-to-show']) assert.ok(seen.events.includes(e), `event ${e}: ${seen.events}`);
    assert.equal(seen.ok, true);
    assert.equal(code, 0, stderr);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});
