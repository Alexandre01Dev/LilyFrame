'use strict';
// The launcher, bin/unbound-electron (a package's cli/unbound-electron): which Node it starts unbound-electron.js in.
// The machine's when it is 22.15 or later (23.0 to 23.4 lack module.registerHooks), else the package's own
// (native/<platform>/node), else a clear error; UNBOUND_ELECTRON_NODE chooses outright. Fake Nodes (shell scripts that
// answer --version and print what they were given) stand for the real ones, on a PATH that has no other Node.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { spawnSync } = require('node:child_process');
const { platform } = require('../lib/froglight.cjs');

const ROOT = path.join(__dirname, '..');
const LAUNCHER = path.join(ROOT, 'bin', 'unbound-electron');
const RID = platform();
const SYSTEM_PATH = '/usr/bin:/bin';
const skip = process.platform === 'win32' ? 'the POSIX launcher' : ['/usr/bin/node', '/bin/node'].some((p) => fs.existsSync(p)) ? `a node in ${SYSTEM_PATH}` : false;

/** A Node that says it is `version` and prints who it is and its arguments, one per line. */
function fakeNode(file, version, who) {
  fs.mkdirSync(path.dirname(file), { recursive: true });
  fs.writeFileSync(file, `#!/bin/sh\nif [ "$1" = --version ]; then echo '${version}'; exit 0; fi\nprintf '%s\\n' 'who=${who}' "$@"\n`);
  fs.chmodSync(file, 0o755);
  return file;
}

/** A package as frog unpacks it: the launcher and its entry point in cli/, and maybe a Node of its own. */
function fakePackage({ bundled = true } = {}) {
  const dir = fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), 'unbound-launcher-')));
  const pkg = path.join(dir, 'pkg');
  fs.mkdirSync(path.join(pkg, 'cli'), { recursive: true });
  fs.copyFileSync(LAUNCHER, path.join(pkg, 'cli', 'unbound-electron'));
  fs.writeFileSync(path.join(pkg, 'cli', 'unbound-electron.js'), '// the entry point\n');
  if (bundled) fakeNode(path.join(pkg, 'native', RID, 'node'), 'v26.5.0', 'bundled');
  return { dir, pkg, launcher: path.join(pkg, 'cli', 'unbound-electron'), entry: path.join(pkg, 'cli', 'unbound-electron.js') };
}

/** Runs the launcher with `sh`, as from a package without file modes, on PATH `bin` (if any) and the system's. */
function launch(launcher, args, { bin, env = {} } = {}) {
  const base = { HOME: process.env.HOME, TMPDIR: process.env.TMPDIR || '/tmp', PATH: bin ? `${bin}:${SYSTEM_PATH}` : SYSTEM_PATH };
  const r = spawnSync('/bin/sh', [launcher, ...args], { encoding: 'utf8', env: { ...base, ...env } });
  const lines = r.stdout.split('\n');
  if (lines.at(-1) === '') lines.pop();
  return { status: r.status, stderr: r.stderr, who: (lines[0] || '').replace(/^who=/, ''), script: lines[1], args: lines.slice(2) };
}

test("the machine's Node when it is recent enough, with the entry point and every argument as given", { skip }, () => {
  const p = fakePackage();
  try {
    const bin = path.join(p.dir, 'bin');
    fakeNode(path.join(bin, 'node'), 'v26.5.0', 'system');
    const r = launch(p.launcher, ['app', '--flag', 'with space', '', '*'], { bin });
    assert.equal(r.status, 0, r.stderr);
    assert.equal(r.who, 'system');
    assert.equal(r.script, p.entry);
    assert.deepEqual(r.args, ['app', '--flag', 'with space', '', '*']);
  } finally {
    fs.rmSync(p.dir, { recursive: true, force: true });
  }
});

test("Node 22.15 or later on PATH, else the package's own", { skip }, () => {
  const p = fakePackage();
  try {
    const bin = path.join(p.dir, 'bin');
    const cases = {
      'v22.15.0': 'system',
      'v22.20.1': 'system',
      'v23.5.0': 'system',
      'v24.0.0': 'system',
      'v100.1.0': 'system',
      'v22.14.9': 'bundled',
      'v23.4.0': 'bundled', // no module.registerHooks before 23.5
      'v20.19.0': 'bundled',
      'v18.20.4': 'bundled',
      'not a version': 'bundled',
    };
    for (const [version, who] of Object.entries(cases)) {
      fakeNode(path.join(bin, 'node'), version, 'system');
      const r = launch(p.launcher, ['app'], { bin });
      assert.equal(r.status, 0, `${version}: ${r.stderr}`);
      assert.equal(r.who, who, version);
      assert.equal(r.script, p.entry, version);
    }
    // No node on PATH at all.
    const none = launch(p.launcher, ['app']);
    assert.equal(none.who, 'bundled');
  } finally {
    fs.rmSync(p.dir, { recursive: true, force: true });
  }
});

test('UNBOUND_ELECTRON_NODE chooses outright: bundled, or a Node of its own that must be recent enough', { skip }, () => {
  const p = fakePackage();
  try {
    const bin = path.join(p.dir, 'bin');
    fakeNode(path.join(bin, 'node'), 'v26.5.0', 'system');
    assert.equal(launch(p.launcher, ['app'], { bin, env: { UNBOUND_ELECTRON_NODE: 'bundled' } }).who, 'bundled');
    const other = fakeNode(path.join(p.dir, 'other', 'node24'), 'v24.11.0', 'other');
    assert.equal(launch(p.launcher, ['app'], { bin, env: { UNBOUND_ELECTRON_NODE: other } }).who, 'other');
    const old = fakeNode(path.join(p.dir, 'other', 'node20'), 'v20.1.0', 'old');
    const refused = launch(p.launcher, ['app'], { bin, env: { UNBOUND_ELECTRON_NODE: old } });
    assert.equal(refused.status, 1);
    assert.match(refused.stderr, /UNBOUND_ELECTRON_NODE=.*node20 is no Node 22\.15 or later/);
    const nothing = launch(p.launcher, ['app'], { bin, env: { UNBOUND_ELECTRON_NODE: path.join(p.dir, 'nothing') } });
    assert.equal(nothing.status, 1);
    // Says which it chose, when asked.
    const traced = launch(p.launcher, ['app'], { bin, env: { UNBOUND_ELECTRON_TRACE_NODE: '1' } });
    assert.match(traced.stderr, new RegExp(`^unbound-electron: Node v26\\.5\\.0 from ${path.join(bin, 'node').replace(/[.\\/]/g, '\\$&')}$`, 'm'));
  } finally {
    fs.rmSync(p.dir, { recursive: true, force: true });
  }
});

test('no Node to run on: an error that says what is missing', { skip }, () => {
  const p = fakePackage({ bundled: false });
  try {
    const none = launch(p.launcher, ['app']);
    assert.equal(none.status, 1);
    assert.equal(none.who, '');
    assert.match(none.stderr, new RegExp(`needs Node 22\\.15 or later: there is none on PATH, and this package has no Node of its own for ${RID}`));
    const bin = path.join(p.dir, 'bin');
    fakeNode(path.join(bin, 'node'), 'v20.11.1', 'system');
    const old = launch(p.launcher, ['app'], { bin });
    assert.equal(old.status, 1);
    assert.match(old.stderr, /the node on PATH is v20\.11\.1, and this package has no Node of its own/);
    const asked = launch(p.launcher, ['app'], { bin, env: { UNBOUND_ELECTRON_NODE: 'bundled' } });
    assert.equal(asked.status, 1);
    assert.match(asked.stderr, /UNBOUND_ELECTRON_NODE=bundled, but this package has no Node of its own/);
  } finally {
    fs.rmSync(p.dir, { recursive: true, force: true });
  }
});

test("the package's Node made executable (a zip keeps no file modes), and the launcher found through a link", { skip }, () => {
  const p = fakePackage();
  try {
    const own = path.join(p.pkg, 'native', RID, 'node');
    fs.chmodSync(own, 0o644);
    const r = launch(p.launcher, ['app']);
    assert.equal(r.status, 0, r.stderr);
    assert.equal(r.who, 'bundled');
    assert.equal(fs.statSync(own).mode & 0o111, 0o111);
    // npm links bin scripts: the package is found through the link, relative or absolute.
    const links = path.join(p.dir, 'links');
    fs.mkdirSync(links);
    fs.symlinkSync(path.relative(links, p.launcher), path.join(links, 'unbound-electron'));
    fs.symlinkSync(path.join(links, 'unbound-electron'), path.join(links, 'again'));
    for (const link of ['unbound-electron', 'again']) {
      const through = launch(path.join(links, link), ['app']);
      assert.equal(through.who, 'bundled', link);
      assert.equal(through.script, p.entry, link);
    }
  } finally {
    fs.rmSync(p.dir, { recursive: true, force: true });
  }
});

test('the real entry point on this Node, through the launcher', { skip }, () => {
  const bin = path.dirname(process.execPath);
  const r = spawnSync('/bin/sh', [LAUNCHER, '--help'], { encoding: 'utf8', env: { ...process.env, PATH: `${bin}:${SYSTEM_PATH}`, UNBOUND_ELECTRON_TRACE_NODE: '1' } });
  assert.equal(r.status, 0, r.stderr);
  assert.match(r.stderr, /^usage: unbound-electron <app folder \| main script>/m);
  assert.match(r.stderr, new RegExp(`Node ${process.version.replace(/\./g, '\\.')} from `));
});

test("Windows's launcher: the same choice, in cmd, with Windows line endings", () => {
  const text = fs.readFileSync(path.join(ROOT, 'bin', 'unbound-electron.cmd'), 'utf8');
  assert.ok(text.split('\n').slice(0, -1).every((line) => line.endsWith('\r')), 'CRLF line endings (cmd finds labels reliably only then)');
  assert.match(text, /UNBOUND_ELECTRON_NODE/);
  assert.match(text, /native\\win-%ARCH%\\node\.exe/);
  assert.match(text, /registerHooks/);
  assert.match(text, /"%NODE%" "%HERE%unbound-electron\.js" %\*/);
});

test('UNBOUND_ELECTRON_FROGLIGHT_ARGS: split on spaces, or a JSON array for arguments with spaces in them', () => {
  const { extraArgs } = require('../lib/froglight.cjs');
  assert.deepEqual(extraArgs(''), []);
  assert.deepEqual(extraArgs('--hidden  --stats'), ['--hidden', '--stats']);
  assert.deepEqual(extraArgs(' ["--type-text", "echo hi", "--key", "enter"]'), ['--type-text', 'echo hi', '--key', 'enter']);
  assert.throws(() => extraArgs('[--hidden'), /not a JSON array of strings/);
  assert.throws(() => extraArgs('["--wait", 5]'), /not a JSON array of strings/);
});

test("a window's FrogLight: the main process's link, the engine and bridge, unbounded scripts, V8 flags, and its stats beside the heaps", () => {
  const { windowEnv } = require('../lib/froglight.cjs');
  const env = windowEnv({ PATH: '/bin', LFJS_V8_FLAGS: '--a' }, { token: 't', engine: '/e.dylib', bridge: '/b.dylib', jsFlags: '--b' });
  assert.equal(env.UNBOUND_ELECTRON_TOKEN, 't');
  assert.equal(env.FROG_ENGINE, '/e.dylib');
  assert.equal(env.FROG_JSBRIDGE, '/b.dylib');
  assert.equal(env.PATH, '/bin');
  assert.equal(env.LFJS_MEMORY_MB, '0');
  assert.equal(env.LFJS_BUDGET_MS, '0');
  assert.equal(env.LFJS_V8_FLAGS, '--a --b');
  assert.equal(env.FROGLIGHT_STATS, undefined, 'no stats unless asked');
  // UNBOUND_ELECTRON_HEAP_STATS (scalpel sets it): the window's stats go to the same folder; one given outright stays.
  assert.equal(windowEnv({ UNBOUND_ELECTRON_HEAP_STATS: '/stats' }, { token: 't' }).FROGLIGHT_STATS, '/stats');
  assert.equal(windowEnv({ UNBOUND_ELECTRON_HEAP_STATS: '/stats', FROGLIGHT_STATS: '/mine' }, { token: 't' }).FROGLIGHT_STATS, '/mine');
  const given = windowEnv({ LFJS_MEMORY_MB: '512', LFJS_BUDGET_MS: '50' }, { token: 't' });
  assert.equal(given.LFJS_MEMORY_MB, '512');
  // (The limit of the window it was started from is not its own.)
  assert.equal(given.LFJS_BUDGET_MS, '0');
  assert.equal(windowEnv({ LFJS_BUDGET_MS: '2000', UNBOUND_ELECTRON_BUDGET_MS: '50' }, { token: 't' }).LFJS_BUDGET_MS, '50');
  assert.equal(given.FROG_ENGINE, undefined);
  assert.equal(given.LFJS_V8_FLAGS, undefined);
});
