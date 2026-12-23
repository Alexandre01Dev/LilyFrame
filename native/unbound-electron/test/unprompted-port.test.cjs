'use strict';
// A utility process posting to a window's page on a MessagePort on a timer of its own (VS Code's pty host posting a
// shell's output), with nothing on the page's side to wake it: no input, no message of its own, the window hidden (no
// heartbeat frames). Each message must reach the page's listener promptly, on the port the preload keeps and on the
// one it hands the page's world, as objects and as bytes (VS Code's IPC posts a VSBuffer's bytes); then the utility
// exits when asked, with its code. All of it as a process and as a thread (UNBOUND_ELECTRON_UTILITY_THREADS). The app is
// test/fixtures/unprompted-port. Skipped when FrogLight, the engine or the JS bridge has not been built.
const test = require('node:test');
const assert = require('node:assert/strict');
const path = require('node:path');
const { spawn } = require('node:child_process');
const { froglightPath, enginePath, bridgePath } = require('../lib/froglight.cjs');

const ROOT = path.join(__dirname, '..');
const missing = [!froglightPath() && 'FrogLight', process.platform === 'darwin' && !enginePath() && 'the engine', !bridgePath() && 'the JS bridge'].filter(Boolean);
// (Generous: this machine's load runs other builds; a message held until something else wakes the page never comes.)
const PROMPT_MS = 1000;
// (Two processes' clocks: on Windows each reads its own between two of the system's, a millisecond or so apart.)

async function run(binary, thread) {
  const env = { ...process.env, UNBOUND_ELECTRON_QUIET: '1', UNPROMPTED_BINARY: binary ? '1' : '', UNBOUND_ELECTRON_FROGLIGHT_ARGS: '--hidden' };
  if (thread) env.UNBOUND_ELECTRON_UTILITY_THREADS = 'ticker';
  else delete env.UNBOUND_ELECTRON_UTILITY_THREADS;
  const child = spawn(process.execPath, [path.join(ROOT, 'bin', 'unbound-electron.js'), path.join(ROOT, 'test', 'fixtures', 'unprompted-port')], {
    env,
    stdio: ['ignore', 'pipe', 'pipe'],
  });
  let stdout = '';
  let stderr = '';
  child.stdout.on('data', (c) => (stdout += c));
  child.stderr.on('data', (c) => (stderr += c));
  const code = await new Promise((resolve) => child.on('exit', resolve));
  const line = stdout.split('\n').find((l) => l.startsWith('UNPROMPTED '));
  assert.ok(line, `no report; stdout:\n${stdout}\nstderr:\n${stderr}`);
  return { seen: JSON.parse(line.slice('UNPROMPTED '.length)), code, stderr };
}

for (const thread of [false, true]) {
  for (const binary of [false, true]) {
    test(`a utility's messages reach the page unprompted (${binary ? 'bytes' : 'objects'}${thread ? ', as a thread' : ''})`, { skip: missing.length ? `${missing.join(', ')} not built` : false, timeout: 90000 }, async () => {
      const { seen, code, stderr } = await run(binary, thread);
      assert.equal(seen.timedOut, undefined, `not every message arrived\n${stderr}`);
      for (const where of ['preload', 'page']) {
        assert.equal(seen[where].length, 4, where);
        for (const lag of seen[where]) assert.ok(lag >= -2 && lag < PROMPT_MS, `${where}: a message ${lag} ms late (${seen[where]})`);
      }
      assert.deepEqual(seen.utility, { pid: thread ? 'undefined' : 'number', exit: 4 }, stderr);
      assert.equal(code, 0, stderr);
    });
  }
}
