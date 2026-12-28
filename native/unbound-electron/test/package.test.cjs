'use strict';
// unbound-electron as a Frog package (unbound_electron): how the package is made (tools/make-package.cjs), how an
// installed copy finds its own FrogLight, engine and bridge (lib/froglight.cjs), and, when a `frog` is at hand
// (FROG=<path to frog>), the whole loop: publish to a folder registry, `frog add` in an Electron app, run the app.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { spawnSync, spawn } = require('node:child_process');
const { platform, filesFor, packageNatives, missing, froglightPath, enginePath, bridgePath } = require('../lib/froglight.cjs');

const ROOT = path.join(__dirname, '..');
const MAKE = path.join(ROOT, 'tools', 'make-package.cjs');
const RID = platform();
// (Another system's, whichever this one is.)
const OTHER = RID === 'win-x64' ? 'osx-arm64' : 'win-x64';
const nodeName = (rid) => (rid.startsWith('win-') ? 'node.exe' : 'node');
// Resolved, as a module's __dirname is (macOS's temporary folder is under the /var → /private/var link).
const temp = (name) => fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), `unbound-pkg-${name}-`)));
/** The environment without the variables that name FrogLight, the engine and the bridge outright. */
function plainEnv(extra = {}) {
  const env = { ...process.env, ...extra };
  for (const v of ['UNBOUND_ELECTRON_FROGLIGHT', 'FROG_ENGINE', 'FROG_JSBRIDGE']) delete env[v];
  return env;
}

test('platforms are named as Frog packages name them', () => {
  assert.equal(platform('darwin', 'arm64'), 'osx-arm64');
  assert.equal(platform('darwin', 'x64'), 'osx-x64');
  assert.equal(platform('win32', 'x64'), 'win-x64');
  assert.equal(platform('win32', 'ia32'), 'win-x86');
  assert.equal(platform('linux', 'arm64'), 'linux-arm64');
  assert.deepEqual(filesFor('win-x64'), { froglight: 'froglight.exe', engine: 'Engine.dll', bridge: 'lilyframe_jsbridge.dll' });
  assert.deepEqual(filesFor('osx-arm64'), { froglight: 'froglight', engine: 'Engine.dylib', bridge: 'liblilyframe_jsbridge.dylib' });
  assert.deepEqual(filesFor('linux-x64'), { froglight: 'froglight', engine: 'libEngine.so', bridge: 'liblilyframe_jsbridge.so' });
});

test("a package's native folder is the one its manifest names for this platform, never one outside it", () => {
  const root = temp('natives');
  try {
    assert.equal(packageNatives(root, 'osx-arm64'), null, 'no manifest: no package');
    fs.writeFileSync(
      path.join(root, 'froglet.fletproj'),
      [
        'name unbound_electron',
        'native lilyframe_jsbridge win-x64 native/win-x64/lilyframe_jsbridge.dll',
        'native lilyframe_jsbridge osx-arm64 ../outside/liblilyframe_jsbridge.dylib',
        '# native lilyframe_jsbridge osx-arm64 native/commented/x.dylib',
        'native lilyframe_jsbridge osx-arm64 native/osx-arm64/liblilyframe_jsbridge.dylib;  # here\r',
        'native Engine osx-arm64 native/elsewhere/Engine.dylib',
      ].join('\n'),
    );
    assert.equal(packageNatives(root, 'osx-arm64'), path.join(root, 'native', 'osx-arm64'));
    assert.equal(packageNatives(root, 'win-x64'), path.join(root, 'native', 'win-x64'));
    assert.equal(packageNatives(root, 'linux-x64'), null, 'no line for this platform');
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
});

/** Fake natives for this platform (and another's), to make a package without building anything. */
function fakeNatives(dir) {
  const names = filesFor(RID);
  const files = {};
  for (const [kind, name] of Object.entries({ ...names, node: nodeName(RID) })) {
    files[kind] = path.join(dir, `${kind}-${name}`);
    fs.writeFileSync(files[kind], `fake ${kind}`);
  }
  const other = path.join(dir, 'other');
  fs.mkdirSync(other);
  for (const name of [...Object.values(filesFor(OTHER)), 'WebView2Loader.dll', nodeName(OTHER)]) fs.writeFileSync(path.join(other, name), 'fake');
  return { files, other };
}

function make(args) {
  return spawnSync(process.execPath, [MAKE, ...args], { encoding: 'utf8', env: plainEnv() });
}

test('make-package: the runtime, the launchers outside bin/, a Node, a manifest naming each platform\'s files', () => {
  const dir = temp('make');
  try {
    const { files, other } = fakeNatives(dir);
    const out = path.join(dir, 'unbound_electron');
    const r = make(['--out', out, '--froglight', files.froglight, '--engine', files.engine, '--bridge', files.bridge, '--node', files.node, '--add', `${OTHER}=${other}`, '--no-bundle']);
    assert.equal(r.status, 0, r.stderr);
    const version = JSON.parse(fs.readFileSync(path.join(ROOT, 'package.json'), 'utf8')).version;
    const notice = (name) => fs.readFileSync(path.join(out, name), 'utf8');
    assert.match(notice('froglet.fletproj'), /^license +AGPL-3[.]0-only$/m);
    assert.equal(JSON.parse(notice('package.json')).license, 'AGPL-3.0-only');
    for (const prefix of ['', 'LilyFrame/']) {
      for (const file of ['LICENSE', 'LICENSES/AGPL-3.0-only.txt', 'LICENSES/Community.md',
        'LICENSES/Enterprise.md', 'LICENSES/EXCLUSIONS.md']) {
        assert.equal(notice(prefix + file), fs.readFileSync(path.join(ROOT, '../..', file), 'utf8'));
      }
      assert.match(notice(prefix + 'LICENSE'), /Unbound/);
      assert.doesNotMatch(notice(prefix + 'LICENSE'), /DRAFT|LicenseRef-Unbound-Review/i);
    }
    // The runtime, and the launcher in cli/: frog leaves every folder named bin out of a package.
    for (const f of ['cli/unbound-electron', 'cli/unbound-electron.cmd', 'cli/unbound-electron.js', 'lib/register.cjs', 'lib/electron/index.cjs', 'lib/froglight.cjs', 'README.md', 'package.json', 'unbound_electron.flet']) {
      assert.ok(fs.existsSync(path.join(out, f)), f);
    }
    assert.equal(fs.existsSync(path.join(out, 'bin')), false);
    for (const f of ['unbound-electron', 'unbound-electron.cmd']) {
      assert.equal(fs.readFileSync(path.join(out, 'cli', f), 'utf8'), fs.readFileSync(path.join(ROOT, 'bin', f), 'utf8'), f);
    }
    assert.equal(fs.existsSync(path.join(out, 'tools')), false, "VS Code's script is not part of the package");
    const pkg = JSON.parse(fs.readFileSync(path.join(out, 'package.json'), 'utf8'));
    assert.deepEqual(pkg.bin, { 'unbound-electron': 'cli/unbound-electron.js' });
    assert.equal(pkg.version, version);
    assert.match(fs.readFileSync(path.join(out, 'unbound_electron.flet'), 'utf8'), new RegExp(`return "${version.replace(/\./g, '\\.')}";`));
    // This platform's files under the names FrogLight looks for, another platform's as given, extra files kept.
    const names = filesFor(RID);
    for (const name of Object.values(names)) assert.ok(fs.existsSync(path.join(out, 'native', RID, name)), name);
    assert.ok(fs.existsSync(path.join(out, 'native', OTHER, 'WebView2Loader.dll')));
    // A Node for machines without one: the one named, as native/<platform>/node; another platform's as given.
    assert.equal(fs.readFileSync(path.join(out, 'native', RID, nodeName(RID)), 'utf8'), 'fake node');
    assert.ok(fs.existsSync(path.join(out, 'native', OTHER, nodeName(OTHER))));
    assert.match(r.stdout, new RegExp(`${RID} \\(its own Node`));
    const manifest = fs.readFileSync(path.join(out, 'froglet.fletproj'), 'utf8');
    assert.match(manifest, /^name\s+unbound_electron$/m);
    assert.match(manifest, new RegExp(`^version\\s+${version.replace(/\./g, '\\.')}$`, 'm'));
    assert.match(manifest, /^froglet\s+0\.1$/m);
    const natives = manifest.split('\n').filter((l) => l.startsWith('native ')).map((l) => l.split(/\s+/).slice(1));
    assert.deepEqual(
      natives.sort(),
      [
        ['Engine', RID, `native/${RID}/${names.engine}`],
        ['Engine', OTHER, `native/${OTHER}/${filesFor(OTHER).engine}`],
        ['lilyframe_jsbridge', RID, `native/${RID}/${names.bridge}`],
        ['lilyframe_jsbridge', OTHER, `native/${OTHER}/${filesFor(OTHER).bridge}`],
      ].sort(),
    );
    assert.equal(packageNatives(out, RID), path.join(out, 'native', RID));
    // Made again in place: the folder is a package of its own making, replaced; without a Node of its own this time.
    const again = make(['--out', out, '--froglight', files.froglight, '--bridge', files.bridge, '--no-node', '--no-bundle']);
    assert.equal(again.status, 0, again.stderr);
    assert.equal(fs.existsSync(path.join(out, 'native', OTHER)), false);
    assert.equal(fs.existsSync(path.join(out, 'native', RID, nodeName(RID))), false);
    assert.match(again.stdout, /no Node of its own/);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

test('make-package never replaces a folder that is not its package, and needs FrogLight and the bridge', () => {
  const dir = temp('refuse');
  try {
    const { files } = fakeNatives(dir);
    const mine = path.join(dir, 'mine');
    fs.mkdirSync(mine);
    fs.writeFileSync(path.join(mine, 'notes.txt'), 'keep me');
    const r = make(['--out', mine, '--froglight', files.froglight, '--bridge', files.bridge, '--no-bundle']);
    assert.notEqual(r.status, 0);
    assert.match(r.stderr, /not empty and is no unbound_electron package/);
    assert.equal(fs.readFileSync(path.join(mine, 'notes.txt'), 'utf8'), 'keep me');
    const none = make(['--out', path.join(dir, 'p'), '--no-host']);
    assert.match(none.stderr, /no platform/);
    const missing = make(['--out', path.join(dir, 'q'), '--froglight', path.join(dir, 'nothing'), '--bridge', files.bridge, '--no-bundle']);
    assert.match(missing.stderr, /does not exist/);
    const noNode = make(['--out', path.join(dir, 'r'), '--froglight', files.froglight, '--bridge', files.bridge, '--node', path.join(dir, 'nothing'), '--no-bundle']);
    assert.match(noNode.stderr, /node .*nothing does not exist/);
    assert.match(make(['--out', path.join(dir, 's'), '--icu', 'fr']).stderr, /--icu is one of en, lean, full/);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

test('a package with no build for this platform says so, naming the builds it has', () => {
  const dir = temp('missing');
  try {
    const { other } = fakeNatives(dir);
    const out = path.join(dir, 'unbound_electron');
    assert.equal(make(['--out', out, '--no-host', '--add', `${OTHER}=${other}`]).status, 0);
    assert.equal(packageNatives(out, 'linux-arm64'), null);
    assert.match(missing(out, 'linux-arm64'), new RegExp(`^this unbound_electron package has no build for linux-arm64 \\(only ${OTHER}\\)`));
    // Not installed (a checkout): the message says what to build.
    assert.match(missing(dir, 'linux-arm64'), /build native\/froglight --release/);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

test("installed in an app's .frog/packages, unbound-electron runs the package's own FrogLight, engine and bridge", () => {
  const dir = temp('installed');
  try {
    const { files } = fakeNatives(dir);
    const app = path.join(dir, 'app');
    const installed = path.join(app, '.frog', 'packages', 'unbound_electron');
    assert.equal(make(['--out', installed, '--froglight', files.froglight, '--engine', files.engine, '--bridge', files.bridge, '--node', files.node, '--no-bundle']).status, 0);
    const exe = path.join(installed, 'native', RID, filesFor(RID).froglight);
    // As frog unpacks it: a zip keeps no file modes.
    fs.chmodSync(exe, 0o644);
    const probe = `const f = require(${JSON.stringify(path.join(installed, 'lib', 'froglight.cjs'))});
      console.log(JSON.stringify({ froglight: f.froglightPath(), engine: f.enginePath(), bridge: f.bridgePath() }));`;
    const r = spawnSync(process.execPath, ['-e', probe], { encoding: 'utf8', env: plainEnv() });
    assert.equal(r.status, 0, r.stderr);
    const found = JSON.parse(r.stdout);
    const folder = path.join(installed, 'native', RID);
    assert.equal(found.froglight, path.join(folder, filesFor(RID).froglight));
    assert.equal(found.engine, path.join(folder, filesFor(RID).engine));
    assert.equal(found.bridge, path.join(folder, filesFor(RID).bridge));
    if (process.platform !== 'win32') assert.equal(fs.statSync(exe).mode & 0o111, 0o111, 'FrogLight made executable');
    // The variables still win over the package's own files.
    const named = spawnSync(process.execPath, ['-e', probe], { encoding: 'utf8', env: { ...plainEnv(), UNBOUND_ELECTRON_FROGLIGHT: files.froglight, FROG_JSBRIDGE: '/x/bridge' } });
    const over = JSON.parse(named.stdout);
    assert.equal(over.froglight, files.froglight);
    assert.equal(over.bridge, '/x/bridge');
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

const FROG = process.env.FROG;
const built = [froglightPath() && 'FrogLight', bridgePath() && 'the JS bridge', (process.platform !== 'darwin' || enginePath()) && 'the engine'];
const skipLoop = !FROG ? 'FROG=<path to frog> runs it' : built.includes(false) || built.includes(null) ? 'FrogLight, the engine or the bridge not built' : false;

test('frog publish, frog add unbound_electron in an Electron app, and the app runs from its .frog folder', { skip: skipLoop, timeout: 240000 }, async () => {
  const dir = temp('loop');
  try {
    const env = plainEnv({ FROG_HOME: path.join(dir, 'frog-home') });
    const registry = path.join(dir, 'registry');
    const out = path.join(dir, 'unbound_electron');
    const made = spawnSync(process.execPath, [MAKE, '--out', out], { encoding: 'utf8', env: process.env });
    assert.equal(made.status, 0, made.stderr);
    const published = spawnSync(FROG, ['publish', '--registry', registry, '--plain'], { cwd: out, encoding: 'utf8', env });
    assert.equal(published.status, 0, published.stdout + published.stderr);
    // An Electron app as it is written for Electron, and a manifest of one comment line for frog add.
    const app = path.join(dir, 'app');
    fs.cpSync(path.join(ROOT, 'examples', 'hello'), app, { recursive: true });
    fs.writeFileSync(path.join(app, 'froglet.fletproj'), '# The Frog packages of this Electron app.\n');
    const added = spawnSync(FROG, ['add', 'unbound_electron', '--registry', registry, '--plain'], { cwd: app, encoding: 'utf8', env });
    assert.equal(added.status, 0, added.stdout + added.stderr);
    assert.match(fs.readFileSync(path.join(app, 'froglet.fletproj'), 'utf8'), /^dependency unbound_electron \^0\.1\.\d+$/m);
    assert.ok(fs.existsSync(path.join(app, 'frog.lock')));
    const chosen = path.join(dir, 'chosen.txt');
    fs.writeFileSync(chosen, 'a file');
    // Started as on a Mac without Node: the launcher, with sh (frog keeps no file modes), on a PATH with no node, runs
    // the package's own.
    const child = spawn('/bin/sh', [path.join('.frog', 'packages', 'unbound_electron', 'cli', 'unbound-electron'), '.'], {
      cwd: app,
      env: {
        ...env,
        PATH: '/usr/bin:/bin',
        UNBOUND_ELECTRON_TRACE_NODE: '1',
        UNBOUND_HELLO_TEST: '1',
        UNBOUND_ELECTRON_QUIET: '1',
        UNBOUND_ELECTRON_TEST_DIALOG: chosen,
        UNBOUND_ELECTRON_FROGLIGHT_ARGS: '--hidden --steps-after 2500 --menu File>Greet',
      },
      stdio: ['ignore', 'pipe', 'pipe'],
    });
    let stdout = '';
    let stderr = '';
    child.stdout.on('data', (c) => (stdout += c));
    child.stderr.on('data', (c) => (stderr += c));
    const code = await new Promise((resolve) => child.on('exit', resolve));
    const line = stdout.split('\n').find((l) => l.startsWith('UNBOUND-HELLO '));
    assert.ok(line, `no report; stderr:\n${stderr}`);
    const seen = JSON.parse(line.slice('UNBOUND-HELLO '.length));
    assert.equal(seen.ok, true, stderr);
    assert.deepEqual((seen.checks || []).filter(([, ok]) => !ok), []);
    assert.equal(code, 0, stderr);
    // The bridge the window ran, and the Node, are the package's.
    const natives = path.join('.frog', 'packages', 'unbound_electron', 'native', RID).replace(/[.\\/]/g, '\\$&');
    assert.match(stderr, new RegExp(`JS bridge from .*${natives}`));
    assert.match(stderr, new RegExp(`unbound-electron: Node v[\\d.]+ from .*${natives}${path.sep === '/' ? '\\/' : '\\\\'}node`));
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});
