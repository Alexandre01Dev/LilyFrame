'use strict';
// macOS: a native addon finds the system's libraries loaded, as in Electron, whose framework links them
// (lib/macos-libraries.cjs). Bitwarden's desktop-napi failed without: "symbol not found in flat namespace
// '_OBJC_CLASS_$_ASCredentialIdentityStore'"; Claude's @ant/claude-native loaded, then aborted the app: objc2 found no
// class ASWebAuthenticationSession when asked for it.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { spawnSync, execFileSync } = require('node:child_process');
const { install, LIBRARIES } = require('../lib/macos-libraries.cjs');

const REGISTER = path.join(__dirname, '..', 'lib', 'register.cjs');
const { RTLD_LAZY } = os.constants.dlopen;

test('only explicitly linked addons defer the compatibility libraries', () => {
  const calls = [];
  const target = { dlopen(_module, name) { calls.push(name); } };
  const state = install({ target, platform: 'darwin', linked: 'a.node,b.node', libraries: ['lib'] });
  target.dlopen({}, '/app/a.node');
  target.dlopen({}, '/app/b.node');
  target.dlopen({}, '/package/unbound-cocoa.node'); // (The package's own.)
  assert.equal(state.loaded(), false);
  target.dlopen({}, '/app/other-a.node');
  target.dlopen({}, '/app/other.node');
  assert.equal(state.loaded(), true);
  assert.deepEqual(calls, ['/app/a.node', '/app/b.node', '/package/unbound-cocoa.node', 'lib', '/app/other-a.node', '/app/other.node']);
});

/** A process.dlopen that fails as dyld does for `missing` until `provider` is loaded, and records what it is asked. */
function fakeProcess({ missing = 'ASCredentialIdentityStore', provider = LIBRARIES[8], other } = {}) {
  const calls = [];
  let has = false;
  const target = {
    dlopen(module, filename, flags) {
      calls.push(arguments.length > 2 ? [filename, flags] : [filename]);
      if (LIBRARIES.includes(filename)) {
        if (filename === provider) has = true;
        throw new Error(`Module did not self-register: '${filename}'.`);
      }
      if (other) throw new Error(other);
      if (!has) throw new Error(`dlopen(${filename}, 0x0001): symbol not found in flat namespace '_OBJC_CLASS_$_${missing}'`);
      module.exports.ok = true;
    },
  };
  return { target, calls };
}

test('the first addon: Electron’s libraries loaded before it, once, then it as asked; later ones as asked', () => {
  const { target, calls } = fakeProcess();
  const state = install({ target, platform: 'darwin' });
  assert.equal(state.loaded(), false, 'nothing until an addon');
  const m = { exports: {} };
  target.dlopen(m, '/a/addon.node');
  assert.equal(m.exports.ok, true, 'a flat-namespace addon loads at its first try');
  assert.equal(state.loaded(), true);
  assert.deepEqual(calls.slice(0, -1).map((c) => c[0]), LIBRARIES);
  assert.deepEqual(calls.at(-1), ['/a/addon.node'], 'then as it was asked, flags left out as they were');
  calls.length = 0;
  target.dlopen({ exports: {} }, '/a/other.node', RTLD_LAZY);
  assert.deepEqual(calls, [['/a/other.node', RTLD_LAZY]]);
  assert.equal(install({ target, platform: 'darwin' }), state, 'installed once');
});

test('a failing addon’s error stands, the addon not started twice, the libraries loaded once; nothing off macOS', () => {
  {
    const { target, calls } = fakeProcess({ provider: null });
    const state = install({ target, platform: 'darwin' });
    assert.throws(() => target.dlopen({ exports: {} }, '/a/addon.node'), /flat namespace/);
    assert.equal(state.loaded(), true);
    assert.equal(calls.length, LIBRARIES.length + 1);
    assert.throws(() => target.dlopen({ exports: {} }, '/a/addon.node'), /flat namespace/);
    assert.equal(calls.length, LIBRARIES.length + 2, 'the libraries once');
  }
  {
    const { target, calls } = fakeProcess({ other: 'the addon threw as it started' });
    install({ target, platform: 'darwin' });
    assert.throws(() => target.dlopen({ exports: {} }, '/a/x.node'), /threw as it started/);
    assert.equal(calls.filter((c) => c[0] === '/a/x.node').length, 1, 'an addon is not started twice');
  }
  assert.equal(install({ target: fakeProcess().target, platform: 'linux' }), null, 'not off macOS');
});

/** Builds `source` with the SDK's clang into dir/name, or says why it cannot. */
function build(dir, name, source, flags) {
  fs.writeFileSync(path.join(dir, `${name}.c`), source);
  // (Through xcrun, which gives clang the SDK.)
  execFileSync('/usr/bin/xcrun', ['clang', '-dynamiclib', ...flags, '-o', path.join(dir, `${name}.node`), path.join(dir, `${name}.c`)]);
  return path.join(dir, `${name}.node`);
}

/** What a Node prints that requires `file`, registered as unbound-electron's main process or bare. */
function load(file, register) {
  const script = `${register ? `require(${JSON.stringify(REGISTER)}).register({ kind: 'main' });` : ''} try { require(${JSON.stringify(file)}); } catch (e) { process.stdout.write(e.message); }`;
  return execFileSync(process.execPath, ['-e', script], { encoding: 'utf8' });
}

test('macOS: every library of the list is the system’s; real addons, of the flat namespace or looking a class up, find theirs in a registered process', { skip: process.platform !== 'darwin' }, (t) => {
  // (Each is in the system's shared cache: process.dlopen finds it and says it is no addon.)
  const out = execFileSync(process.execPath, ['-e', `const odd = []; for (const l of ${JSON.stringify(LIBRARIES)}) { try { process.dlopen({ exports: {} }, l); } catch (e) { if (!/did not self-register/.test(e.message)) odd.push(e.message); } } process.stdout.write(JSON.stringify(odd));`], { encoding: 'utf8' });
  assert.deepEqual(JSON.parse(out), []);
  const clang = spawnSync('/usr/bin/xcrun', ['--find', 'clang'], { encoding: 'utf8' });
  if (clang.status !== 0) return t.skip('no clang to build the addons with');
  const dir = fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), 'unbound-flat-')));
  try {
    // An "addon" that leaves AuthenticationServices' class to the flat namespace, as desktop-napi does.
    const flat = build(dir, 'flat', 'extern char OBJC_CLASS_$_ASCredentialIdentityStore;\nvoid *unbound_probe(void) { return &OBJC_CLASS_$_ASCredentialIdentityStore; }\n', ['-undefined', 'dynamic_lookup']);
    assert.match(load(flat, false), /symbol not found in flat namespace '_OBJC_CLASS_\$_ASCredentialIdentityStore'/, 'a bare Node: as Bitwarden failed');
    // (It loads, and is no addon: Node says so, which a symbol not found would not let it get to.)
    assert.match(load(flat, true), /did not self-register/);
    // One that links only the Objective-C runtime and asks it for the class as it loads, as objc2 does when asked.
    const lookup = build(dir, 'lookup', [
      '#include <objc/runtime.h>',
      '#include <string.h>',
      '#include <unistd.h>',
      '__attribute__((constructor)) static void unbound_probe(void) {',
      '  const char *s = objc_getClass("ASWebAuthenticationSession") ? "class:found\\n" : "class:missing\\n";',
      '  write(1, s, strlen(s));',
      '}',
      '',
    ].join('\n'), ['-lobjc']);
    assert.match(load(lookup, false), /class:missing/, 'a bare Node: as Claude’s addon found nothing');
    assert.match(load(lookup, true), /class:found/);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});
