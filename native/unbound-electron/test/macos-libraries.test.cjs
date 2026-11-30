'use strict';
// macOS: a native addon that leaves a system symbol to the flat namespace loads, as in Electron, whose framework
// links the system libraries (lib/macos-libraries.cjs). Bitwarden's desktop-napi failed so: "symbol not found in flat
// namespace '_OBJC_CLASS_$_ASCredentialIdentityStore'".
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { spawnSync, execFileSync } = require('node:child_process');
const { install, LIBRARIES } = require('../lib/macos-libraries.cjs');

const REGISTER = path.join(__dirname, '..', 'lib', 'register.cjs');
const { RTLD_LAZY, RTLD_NOW } = os.constants.dlopen;

/** A process.dlopen that fails as dyld does for `missing` until `provider` is loaded, and records what it is asked. */
function fakeProcess({ missing = 'ASCredentialIdentityStore', provider = LIBRARIES[8], other } = {}) {
  const calls = [];
  let has = false;
  const target = {
    dlopen(module, filename, flags) {
      calls.push([filename, flags]);
      if (LIBRARIES.includes(filename)) {
        if (filename === provider) has = true;
        throw new Error(`Module did not self-register: '${filename}'.`);
      }
      if (other) throw new Error(other);
      if (!has) throw new Error(`dlopen(${filename}, 0x0002): symbol not found in flat namespace '_OBJC_CLASS_$_${missing}'`);
      module.exports.ok = true;
    },
  };
  return { target, calls };
}

test('an addon failing for a flat-namespace symbol: Electron’s libraries loaded once, the addon loaded again as asked', () => {
  const { target, calls } = fakeProcess();
  const state = install({ target, platform: 'darwin' });
  const m = { exports: {} };
  target.dlopen(m, '/a/addon.node');
  assert.equal(m.exports.ok, true);
  assert.equal(state.loaded(), true);
  assert.deepEqual(calls[0], ['/a/addon.node', RTLD_NOW], 'the first try binds every symbol at once');
  assert.deepEqual(calls.slice(1, -1).map((c) => c[0]), LIBRARIES);
  assert.deepEqual(calls.at(-1), ['/a/addon.node', undefined], 'then as it was asked');
  // Once loaded, each addon is loaded as asked, nothing more.
  calls.length = 0;
  target.dlopen({ exports: {} }, '/a/other.node', RTLD_LAZY);
  assert.deepEqual(calls, [['/a/other.node', RTLD_LAZY]]);
  assert.equal(install({ target, platform: 'darwin' }), state, 'installed once');
});

test('an addon that loads, or fails otherwise, loads no library; an error from its own start stands', () => {
  {
    const { target, calls } = fakeProcess({ provider: null });
    const state = install({ target, platform: 'darwin' });
    // (has stays false: every load fails for its symbol — the libraries are loaded once, the error is dyld's.)
    assert.throws(() => target.dlopen({ exports: {} }, '/a/addon.node'), /flat namespace/);
    assert.equal(state.loaded(), true);
    const n = calls.length;
    assert.throws(() => target.dlopen({ exports: {} }, '/a/addon.node'), /flat namespace/);
    assert.equal(calls.length, n + 1, 'not twice');
  }
  {
    const { target, calls } = fakeProcess({ other: "dlopen(/a/x.node, 0x0002): symbol not found in '_foo'" });
    const state = install({ target, platform: 'darwin' });
    assert.throws(() => target.dlopen({ exports: {} }, '/a/x.node', RTLD_LAZY), /_foo/);
    assert.equal(state.loaded(), false);
    assert.deepEqual(calls, [['/a/x.node', RTLD_NOW], ['/a/x.node', RTLD_LAZY]], 'dyld’s other refusal: tried again as asked');
  }
  {
    const { target, calls } = fakeProcess({ other: 'the addon threw as it started' });
    install({ target, platform: 'darwin' });
    assert.throws(() => target.dlopen({ exports: {} }, '/a/x.node'), /threw as it started/);
    assert.equal(calls.length, 1, 'an addon is not started twice');
  }
  assert.equal(install({ target: fakeProcess().target, platform: 'linux' }), null, 'not off macOS');
});

test('macOS: every library of the list is the system’s, and a real flat-namespace addon loads in a registered process', { skip: process.platform !== 'darwin' }, (t) => {
  // (Each is in the system's shared cache: process.dlopen finds it and says it is no addon.)
  const out = execFileSync(process.execPath, ['-e', `const odd = []; for (const l of ${JSON.stringify(LIBRARIES)}) { try { process.dlopen({ exports: {} }, l); } catch (e) { if (!/did not self-register/.test(e.message)) odd.push(e.message); } } process.stdout.write(JSON.stringify(odd));`], { encoding: 'utf8' });
  assert.deepEqual(JSON.parse(out), []);
  const clang = spawnSync('/usr/bin/xcrun', ['--find', 'clang'], { encoding: 'utf8' });
  if (clang.status !== 0) return t.skip('no clang to build the addon with');
  const dir = fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), 'unbound-flat-')));
  try {
    // An "addon" that leaves AuthenticationServices' class to the flat namespace, as desktop-napi does.
    fs.writeFileSync(path.join(dir, 'flat.c'), 'extern char OBJC_CLASS_$_ASCredentialIdentityStore;\nvoid *unbound_probe(void) { return &OBJC_CLASS_$_ASCredentialIdentityStore; }\n');
    // (Through xcrun, which gives clang the SDK.)
    execFileSync('/usr/bin/xcrun', ['clang', '-dynamiclib', '-undefined', 'dynamic_lookup', '-o', path.join(dir, 'flat.node'), path.join(dir, 'flat.c')]);
    const load = (register) => {
      const script = `${register ? `require(${JSON.stringify(REGISTER)}).register({ kind: 'main' });` : ''} try { require(${JSON.stringify(path.join(dir, 'flat.node'))}); } catch (e) { process.stdout.write(e.message); }`;
      return execFileSync(process.execPath, ['-e', script], { encoding: 'utf8' });
    };
    assert.match(load(false), /symbol not found in flat namespace '_OBJC_CLASS_\$_ASCredentialIdentityStore'/, 'a bare Node: as Bitwarden failed');
    // (It loads, and is no addon: Node says so, which a symbol not found would not let it get to.)
    assert.match(load(true), /did not self-register/);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});
