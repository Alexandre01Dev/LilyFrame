'use strict';
// An app whose output nobody reads any more (its terminal closed, the program that started it gone) goes on as before:
// the error of writing there was an uncaught exception, said on the closed output, and so on for ever, with a core of the
// processor and the memory taken.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { spawn } = require('node:child_process');

const ROOT = path.join(__dirname, '..');

test('an error said on a closed output is not another error', { skip: process.platform === 'win32' && 'POSIX pipes' }, async () => {
  const folder = fs.mkdtempSync(path.join(os.tmpdir(), 'unbound-electron-closed-output-'));
  const result = path.join(folder, 'errors');
  const child = spawn(process.execPath, [path.join(ROOT, 'bin', 'unbound-electron.js'), path.join(ROOT, 'test', 'fixtures', 'closed-output')], {
    env: { ...process.env, UNBOUND_ELECTRON_QUIET: '1', CLOSED_OUTPUT_RESULT: result },
    stdio: ['ignore', 'pipe', 'pipe'],
  });
  const timer = setTimeout(() => child.kill('SIGKILL'), 20000);
  child.stdout.once('data', () => {
    child.stdout.destroy();
    child.stderr.destroy();
  });
  const code = await new Promise((resolve) => child.on('exit', resolve));
  clearTimeout(timer);
  try {
    assert.equal(code, 0);
    // The app's own, and the one of its first write to the closed output.
    const errors = Number(fs.readFileSync(result, 'utf8'));
    assert.ok(errors >= 1 && errors <= 2, `${errors} errors`);
  } finally {
    fs.rmSync(folder, { recursive: true, force: true });
  }
});
