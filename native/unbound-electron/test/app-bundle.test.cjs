'use strict';
// macOS: the main process runs from an app bundle, as Electron's does (lib/app-bundle.cjs). Without one,
// UNUserNotificationCenter aborts the process ("bundleProxyForCurrentProcess is nil"): Claude's desktop app's Swift
// addon took its main process down as it loaded.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { spawnSync, execFileSync } = require('node:child_process');
const { ensureBundle, mainExecutable, bundleIdentifier, inBundle } = require('../lib/app-bundle.cjs');

const LAUNCHER = path.join(__dirname, '..', 'bin', 'unbound-electron.js');

function tempDir(prefix) {
  return fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), prefix)));
}

function app(dir, pkg) {
  const folder = path.join(dir, 'app');
  fs.mkdirSync(folder, { recursive: true });
  fs.writeFileSync(path.join(folder, 'package.json'), JSON.stringify(pkg));
  return folder;
}

test('the bundle: a link to this Node in Contents/MacOS, an Info.plist naming the app, an identifier not the app’s own', () => {
  const dir = tempDir('unbound-bundle-');
  try {
    const folder = path.join(dir, 'bundles');
    const appPath = app(dir, { name: 'claude', productName: 'Claude', version: '1.2.3' });
    const made = ensureBundle({ appPath, node: process.execPath, folder, env: {} });
    assert.equal(made.id, 'unbound-electron.claude');
    assert.equal(made.bundle, path.join(folder, 'unbound-electron.claude.app'));
    assert.equal(made.executable, path.join(made.bundle, 'Contents', 'MacOS', 'Claude'), 'the executable has the product name, as a packaged app’s');
    assert.equal(fs.readlinkSync(made.executable), process.execPath);
    const plist = fs.readFileSync(path.join(made.bundle, 'Contents', 'Info.plist'), 'utf8');
    for (const [k, v] of [['CFBundleIdentifier', 'unbound-electron.claude'], ['CFBundleExecutable', 'Claude'], ['CFBundleName', 'Claude'], ['CFBundlePackageType', 'APPL'], ['CFBundleShortVersionString', '1.2.3']]) {
      assert.match(plist, new RegExp(`<key>${k}</key>\\s*<string>${v.replace(/\./g, '\\.')}</string>`), k);
    }
    assert.match(plist, /<key>LSUIElement<\/key>\s*<true\/>/, 'an agent: no Dock icon of its own, its windows have theirs');
    if (process.platform === 'darwin') execFileSync('/usr/bin/plutil', ['-lint', path.join(made.bundle, 'Contents', 'Info.plist')]);
    // Again: the same, untouched; another Node: the link follows it.
    const before = fs.statSync(path.join(made.bundle, 'Contents', 'Info.plist')).mtimeMs;
    assert.deepEqual(ensureBundle({ appPath, node: process.execPath, folder, env: {} }), made);
    assert.equal(fs.statSync(path.join(made.bundle, 'Contents', 'Info.plist')).mtimeMs, before);
    const other = path.join(dir, 'other-node');
    fs.writeFileSync(other, '');
    ensureBundle({ appPath, node: other, folder, env: {} });
    assert.equal(fs.readlinkSync(made.executable), other);
    assert.deepEqual(fs.readdirSync(path.join(made.bundle, 'Contents', 'MacOS')), ['Claude'], 'no temporary file is left');
    // A port that is the app: its own identifier.
    assert.equal(ensureBundle({ appPath, node: process.execPath, folder, env: { UNBOUND_ELECTRON_BUNDLE_ID: 'com.example.app' } }).id, 'com.example.app');
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

test('the identifier is made of CFBundleIdentifier’s alphabet; no bundle off macOS, when turned off, or for a bundled Node', () => {
  assert.equal(bundleIdentifier('Claude Desktop!', {}), 'unbound-electron.claude-desktop');
  assert.equal(bundleIdentifier('@scope/pkg', {}), 'unbound-electron.scope-pkg');
  assert.equal(bundleIdentifier('Électron', {}), 'unbound-electron.electron');
  assert.equal(bundleIdentifier('😀', {}), 'unbound-electron.app');
  assert.equal(inBundle('/Applications/X.app/Contents/MacOS/X'), true);
  assert.equal(inBundle('/opt/homebrew/bin/node'), false);
  const dir = tempDir('unbound-bundle-');
  try {
    const appPath = app(dir, { name: 'a' });
    const folder = path.join(dir, 'bundles');
    assert.equal(mainExecutable({ appPath, platform: 'linux', env: {}, folder }), null);
    assert.equal(mainExecutable({ appPath, platform: 'darwin', env: { UNBOUND_ELECTRON_APP_BUNDLE: '0' }, folder }), null);
    assert.equal(mainExecutable({ appPath, platform: 'darwin', node: '/Applications/X.app/Contents/MacOS/X', env: {}, folder }), null);
    assert.equal(fs.existsSync(folder), false);
    assert.equal(mainExecutable({ appPath, platform: 'darwin', env: {}, folder }), path.join(folder, 'unbound-electron.a.app', 'Contents', 'MacOS', 'a'));
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

test('macOS: the main process is started again from its bundle, the app sees its arguments and Node as they were', { skip: process.platform !== 'darwin' || typeof process.execve !== 'function' }, () => {
  const dir = tempDir('unbound-bundle-run-');
  try {
    const appPath = app(dir, { name: 'probe', productName: 'Probe App', main: 'main.cjs' });
    fs.writeFileSync(path.join(appPath, 'main.cjs'), "process.stdout.write(JSON.stringify({ argv0: process.argv0, execPath: process.execPath, argv: process.argv.slice(1), marked: 'UNBOUND_ELECTRON_JS_FLAGS_SET' in process.env }));\nprocess.exit(0);\n");
    const run = (env) => {
      // (TMPDIR: the bundles are made in this test's folder.)
      const r = spawnSync(process.execPath, [LAUNCHER, appPath, 'more'], { encoding: 'utf8', env: { ...process.env, UNBOUND_ELECTRON_BRIDGE_CHECK: '0', UNBOUND_ELECTRON_JS_FLAGS: '', TMPDIR: dir, ...env } });
      assert.equal(r.status, 0, r.stderr);
      return JSON.parse(r.stdout);
    };
    const seen = run({});
    assert.equal(seen.argv0, path.join(dir, 'unbound-electron', 'bundles', 'unbound-electron.probe-app.app', 'Contents', 'MacOS', 'Probe App'), 'started by its bundle’s executable');
    assert.equal(seen.execPath, process.execPath, 'its Node is the same');
    assert.deepEqual(seen.argv, [appPath, 'more']);
    assert.equal(seen.marked, false);
    const off = run({ UNBOUND_ELECTRON_APP_BUNDLE: '0' });
    assert.equal(off.argv0, process.execPath, 'turned off, and no flag to add: not started again');
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});
