'use strict';
// bin/unbound-electron.js: an app run as `electron <app> …` runs it (the default app: the app is an argument), or, with
// UNBOUND_ELECTRON_PACKAGED=1, as a packaged app runs (a built VS Code: the app is the executable's own, so its first
// argument is the first of its own, and a built VS Code takes it for a folder to open). A tiny app's main script says
// what it sees and exits before any window.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { spawnSync } = require('node:child_process');

const ENTRY = path.join(__dirname, '..', 'bin', 'unbound-electron.js');

function run(env) {
  const dir = fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), 'unbound-packaged-')));
  try {
    const app = path.join(dir, 'app');
    fs.mkdirSync(app);
    fs.writeFileSync(path.join(app, 'package.json'), JSON.stringify({ name: 'seen', main: 'main.cjs' }));
    fs.writeFileSync(
      path.join(app, 'main.cjs'),
      "const { app } = require('electron');\n" +
        'process.stdout.write(JSON.stringify({ argv: process.argv, defaultApp: process.defaultApp, hasDefaultApp: "defaultApp" in process, isPackaged: app.isPackaged, appPath: app.getAppPath() }));\n' +
        'process.exit(0);\n',
    );
    const r = spawnSync(process.execPath, [ENTRY, app, '--user-data-dir', '/u', 'a folder'], {
      encoding: 'utf8',
      env: { ...process.env, UNBOUND_ELECTRON_BRIDGE_CHECK: '0', UNBOUND_ELECTRON_PACKAGED: '', ...env },
    });
    assert.equal(r.status, 0, r.stderr);
    return { app, seen: JSON.parse(r.stdout) };
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
}

test('as `electron <app>`: the app in process.argv, process.defaultApp true, not packaged', () => {
  const { app, seen } = run({});
  assert.deepEqual(seen.argv, [process.execPath, app, '--user-data-dir', '/u', 'a folder']);
  assert.equal(seen.defaultApp, true);
  assert.equal(seen.isPackaged, false);
  assert.equal(seen.appPath, app);
});

test('UNBOUND_ELECTRON_PACKAGED=1: the app out of process.argv, no process.defaultApp, packaged; its folder still the app path', () => {
  const { app, seen } = run({ UNBOUND_ELECTRON_PACKAGED: '1' });
  assert.deepEqual(seen.argv, [process.execPath, '--user-data-dir', '/u', 'a folder']);
  assert.equal(seen.hasDefaultApp, false);
  assert.equal(seen.isPackaged, true);
  assert.equal(seen.appPath, app);
});
