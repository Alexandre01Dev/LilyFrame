'use strict';
// A required asar archive resolves to its contents as a folder, as in Electron: register.cjs with lib/asar.cjs.
const test = require('node:test');
const assert = require('node:assert');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { spawnSync } = require('node:child_process');

/** An asar archive of `files` (name -> text; a name with '/' goes in a folder). */
function archive(files) {
  const root = { files: {} };
  const chunks = [];
  let offset = 0;
  for (const [name, text] of Object.entries(files)) {
    const bytes = Buffer.from(text);
    let node = root;
    const parts = name.split('/');
    for (const part of parts.slice(0, -1)) node = node.files[part] ??= { files: {} };
    node.files[parts.at(-1)] = { size: bytes.length, offset: String(offset) };
    chunks.push(bytes);
    offset += bytes.length;
  }
  const json = Buffer.from(JSON.stringify(root));
  const padded = (json.length + 3) & ~3;
  const header = Buffer.alloc(8 + padded);
  header.writeUInt32LE(4 + padded, 0);
  header.writeUInt32LE(json.length, 4);
  json.copy(header, 8);
  const prefix = Buffer.alloc(8);
  prefix.writeUInt32LE(4, 0);
  prefix.writeUInt32LE(header.length, 4);
  return Buffer.concat([prefix, header, ...chunks]);
}

test('require of an asar archive runs its package main, which reads its own files', (t) => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'asar-require-'));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  fs.writeFileSync(path.join(dir, 'core.asar'), archive({
    'package.json': JSON.stringify({ main: 'lib/main.js' }),
    'lib/main.js': "module.exports = require('fs').readFileSync(require('path').join(__dirname, '..', 'data', 'x.txt'), 'utf8');",
    'data/x.txt': 'inside',
  }));
  fs.writeFileSync(path.join(dir, 'index.js'), "module.exports = require('./core.asar');");
  const script = `require(${JSON.stringify(path.join(__dirname, '..', 'lib', 'register.cjs'))}).register({ kind: 'main' });`
    + `process.stdout.write(require(${JSON.stringify(dir)}));`;
  const run = spawnSync(process.execPath, ['-e', script], { encoding: 'utf8', env: { ...process.env, TMP: dir, TEMP: dir, TMPDIR: dir } });
  assert.strictEqual(run.stderr, '');
  assert.strictEqual(run.stdout, 'inside');
});
