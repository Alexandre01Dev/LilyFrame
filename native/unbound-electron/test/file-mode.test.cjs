'use strict';
// lib/file-mode.cjs: a file made executable as `chmod +x` makes it, for each class of users that may read it only.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { executableMode, makeExecutable } = require('../lib/file-mode.cjs');

test('the execute bits follow the read bits, the other bits kept', () => {
  assert.equal(executableMode(0o100644), 0o755);
  assert.equal(executableMode(0o600), 0o700);
  assert.equal(executableMode(0o640), 0o750);
  assert.equal(executableMode(0o604), 0o705);
  assert.equal(executableMode(0o200), 0o200);
  assert.equal(executableMode(0o755), 0o755);
  assert.equal(executableMode(0o4644), 0o4755);
});

test('a file made executable: its readers may run it, nobody else gains anything', { skip: process.platform === 'win32' }, () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'file-mode-'));
  try {
    for (const [before, after] of [[0o644, 0o755], [0o600, 0o700], [0o640, 0o750]]) {
      const file = path.join(dir, `f${before.toString(8)}`);
      fs.writeFileSync(file, '#!/bin/sh\n');
      fs.chmodSync(file, before);
      makeExecutable(file);
      assert.equal(fs.statSync(file).mode & 0o7777, after, `${before.toString(8)} became ${(fs.statSync(file).mode & 0o7777).toString(8)}`);
    }
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});
