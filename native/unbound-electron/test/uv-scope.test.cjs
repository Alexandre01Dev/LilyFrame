'use strict';
// lib/uv-scope.cjs: on Windows, an addon that makes a JavaScript value in a libuv callback of Node's loop without a
// HandleScope (as Electron's loop has one open) runs, where plain Node aborts. The addon is
// test/fixtures/uv-scope/scopeless.c, built with LLVM (clang, llvm-dlltool) for the Node running the tests; the test is
// skipped without them.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { spawnSync } = require('node:child_process');
const uvScope = require('../lib/uv-scope.cjs');

const FIXTURE = path.join(__dirname, 'fixtures', 'uv-scope');
const has = (tool) => !spawnSync(tool, ['--version'], { stdio: 'ignore', windowsHide: true }).error;
const skip = process.platform !== 'win32' || process.arch !== 'x64' ? 'Windows x64 only' : !has('clang') || !has('llvm-dlltool') ? 'no LLVM (clang, llvm-dlltool)' : false;

/** The fixture addon built in `dir`, importing Node's functions from node.exe. */
function buildFixture(dir) {
  const lib = path.join(dir, 'node.lib');
  const run = (tool, args) => {
    const r = spawnSync(tool, args, { encoding: 'utf8', windowsHide: true });
    assert.equal(r.status, 0, `${tool}: ${r.stderr}`);
  };
  run('llvm-dlltool', ['-m', 'i386:x86-64', '-d', path.join(FIXTURE, 'node.def'), '-l', lib]);
  const out = path.join(dir, 'scopeless.node');
  run('clang', ['--target=x86_64-pc-windows-msvc', '-shared', '-O2', '-nostdlib', '-ffreestanding', '-mno-stack-arg-probe', '-fuse-ld=lld', '-Wl,-noentry', '-o', out, path.join(FIXTURE, 'scopeless.c'), lib]);
  return out;
}

const script = (addon, watch) =>
  [
    watch ? `if (!require(${JSON.stringify(path.join(__dirname, '..', 'lib', 'uv-scope.cjs'))}).watchAddons()) throw new Error('not watched');` : '',
    `const m = require(${JSON.stringify(addon)});`,
    'm.fire();',
    "setTimeout(() => console.log('fired ' + m.fired()), 100);",
  ].join('\n');

test('a libuv callback that makes a value without a HandleScope runs once the addon is prepared', { skip, timeout: 120000 }, () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'unbound-uv-scope-'));
  const addon = buildFixture(dir);
  // (The scope addon built into this test's folder, not the user's.)
  const scopeAddon = path.join(dir, uvScope.NAME);
  const built = spawnSync('clang', uvScope.compileArguments({ out: scopeAddon }), { encoding: 'utf8', windowsHide: true });
  assert.equal(built.status, 0, built.stderr);
  const env = { ...process.env, UNBOUND_ELECTRON_UV_SCOPE: scopeAddon };

  const plain = spawnSync(process.execPath, ['-e', script(addon, false)], { encoding: 'utf8', env, windowsHide: true });
  assert.notEqual(plain.status, 0, 'plain Node is expected to abort');
  assert.match(plain.stderr, /HandleScope/);

  const scoped = spawnSync(process.execPath, ['-e', script(addon, true)], { encoding: 'utf8', env, windowsHide: true });
  assert.equal(scoped.status, 0, scoped.stderr);
  assert.equal(scoped.stdout.trim(), 'fired 1');
});

test('the watch is Windows x64 only, and off with UNBOUND_ELECTRON_UV_SCOPE=0', () => {
  const target = { dlopen() {} };
  assert.equal(uvScope.watchAddons({ target, platform: 'linux', arch: 'x64', env: {} }), false);
  assert.equal(uvScope.watchAddons({ target, platform: 'win32', arch: 'x64', env: { UNBOUND_ELECTRON_UV_SCOPE: '0' } }), false);
  assert.equal(uvScope.watchAddons({ target, platform: 'win32', arch: 'x64', env: {} }), true);
  assert.equal(uvScope.watchAddons({ target, platform: 'win32', arch: 'x64', env: {} }), false, 'watched once');
});
