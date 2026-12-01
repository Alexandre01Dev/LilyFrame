'use strict';
const test = require('node:test');
const assert = require('node:assert/strict');
const path = require('node:path');
const { execFileSync } = require('node:child_process');

test('an app’s `electron` and `original-fs`, required and imported, and its process', () => {
  const out = JSON.parse(execFileSync(process.execPath, [path.join(__dirname, 'fixtures', 'resolve-main.cjs')], { encoding: 'utf8', env: { ...process.env, UNBOUND_ELECTRON_MARK_VERSIONS: '' } }));
  assert.ok(out.cjsNames >= 40, `${out.cjsNames} names`);
  assert.equal(out.cjsApp, 'function');
  assert.equal(out.subpath, true);
  assert.equal(out.originalFs, true);
  assert.equal(out.type, 'browser');
  assert.match(out.electronVersion, /^\d+\.\d+\.\d+$/);
  assert.equal(out.chrome, '0.0.0.0');
  assert.equal(out.defaultApp, true);
  assert.equal(out.heap, 'number');
  assert.equal(out.esmDefault, true);
  assert.equal(out.esmNamed, true);
  assert.equal(out.esmSubpath, true);
});

test('UNBOUND_ELECTRON_MARK_VERSIONS=0 leaves process.versions.electron out', () => {
  const out = JSON.parse(execFileSync(process.execPath, [path.join(__dirname, 'fixtures', 'resolve-main.cjs')], { encoding: 'utf8', env: { ...process.env, UNBOUND_ELECTRON_MARK_VERSIONS: '0' } }));
  assert.equal(out.electronVersion, undefined);
  assert.equal(out.cjsApp, 'function');
});

test('`node:original-fs`, when an app’s own hook resolves to it, is Node’s fs', () => {
  const script = `require(${JSON.stringify(path.join(__dirname, '..', 'lib', 'register.cjs'))}).register({ kind: 'main' }); import(${JSON.stringify(require('node:url').pathToFileURL(path.join(__dirname, 'fixtures', 'original-fs-hook.mjs')).href)});`;
  const out = JSON.parse(execFileSync(process.execPath, ['-e', script], { encoding: 'utf8' }));
  assert.deepEqual(out, { same: true, named: 'function' });
});

test('a CommonJS main script, through the launcher: its `electron` required as Electron’s', () => {
  const launcher = path.join(__dirname, '..', 'bin', 'unbound-electron.js');
  const out = JSON.parse(execFileSync(process.execPath, [launcher, path.join(__dirname, 'fixtures', 'commonjs-main')], { encoding: 'utf8', env: { ...process.env, UNBOUND_ELECTRON_BRIDGE_CHECK: '0' } }));
  assert.deepEqual(out, { app: 'object', BrowserWindow: 'function', name: 'commonjs-main' });
});
