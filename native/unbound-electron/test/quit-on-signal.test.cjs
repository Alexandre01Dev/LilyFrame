'use strict';
// SIGTERM, SIGINT and SIGHUP quit an app as they quit Electron's main process: the first as app.quit() (its events, then
// an exit whose cleanups run: the scheme spool is removed then), the same signal again at once. unbound-electron had no
// handler: a stopped app (scalpel's stop is a SIGTERM) ended without its quit events and left its spool behind.
const test = require('node:test');
const assert = require('node:assert/strict');
const path = require('node:path');
const { spawn } = require('node:child_process');

const ROOT = path.join(__dirname, '..');
const FIXTURE = path.join(ROOT, 'test', 'fixtures', 'quit-on-signal');

/** The fixture app started; `onLine` is called with each line it prints and the child. */
function run(env, onLine) {
  const child = spawn(process.execPath, [path.join(ROOT, 'bin', 'unbound-electron.js'), FIXTURE], {
    env: { ...process.env, UNBOUND_ELECTRON_QUIET: '1', ...env },
    stdio: ['ignore', 'pipe', 'pipe'],
  });
  const lines = [];
  let rest = '';
  let stderr = '';
  child.stderr.on('data', (c) => (stderr += c));
  child.stdout.on('data', (c) => {
    const parts = (rest + c).split('\n');
    rest = parts.pop();
    for (const line of parts) {
      lines.push(line);
      onLine(line, child);
    }
  });
  const timer = setTimeout(() => child.kill('SIGKILL'), 20000);
  return new Promise((resolve) => child.on('exit', (code, signal) => (clearTimeout(timer), resolve({ code, signal, lines, stderr }))));
}

test('SIGTERM quits the app as app.quit() does: its quit events, then its exit', { skip: process.platform === 'win32' && 'POSIX signals' }, async () => {
  const r = await run({}, (line, child) => line === 'ready' && child.kill('SIGTERM'));
  assert.deepEqual(r.lines, ['ready', 'before-quit', 'will-quit', 'quit', 'exit 0'], r.stderr);
  assert.equal(r.code, 0, r.stderr);
});

test('a quit the app prevents goes on living; the same signal again ends it at once', { skip: process.platform === 'win32' && 'POSIX signals' }, async () => {
  let sent = 0;
  const r = await run({ QUIT_FIXTURE_PREVENT: '1' }, (line, child) => {
    if (line === 'ready' || line === 'before-quit') {
      sent++;
      // (The second after the first quit was prevented: still alive, then ended by the system's handler.)
      setTimeout(() => child.kill('SIGTERM'), line === 'ready' ? 0 : 200);
    }
  });
  assert.equal(sent, 2);
  assert.deepEqual(r.lines, ['ready', 'before-quit'], r.stderr);
  assert.equal(r.signal, 'SIGTERM');
});
