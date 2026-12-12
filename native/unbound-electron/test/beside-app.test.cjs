'use strict';
// A file an app requires beside its executable resolves beside the app's executable when the main process runs on
// another one (an Electron as Node): register.cjs's besideApp.
const test = require('node:test');
const assert = require('node:assert');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { besideApp } = require('../lib/register.cjs');

test('a file beside the runner that is missing there is found beside the app executable', (t) => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'beside-app-'));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  const app = path.join(dir, 'app-1.0.0');
  fs.mkdirSync(app);
  fs.writeFileSync(path.join(app, 'updater.node'), '');
  const saved = process.env.UNBOUND_ELECTRON_EXE;
  t.after(() => {
    if (saved === undefined) delete process.env.UNBOUND_ELECTRON_EXE;
    else process.env.UNBOUND_ELECTRON_EXE = saved;
  });
  process.env.UNBOUND_ELECTRON_EXE = path.join(app, 'App.exe');
  const runner = path.dirname(process.execPath);
  assert.strictEqual(besideApp(path.join(runner, 'updater.node')), path.join(app, 'updater.node'));
  // Not there either, outside the runner's folder, or relative: left to Node.
  assert.strictEqual(besideApp(path.join(runner, 'missing.node')), null);
  assert.strictEqual(besideApp(path.join(dir, 'updater.node')), null);
  assert.strictEqual(besideApp('./updater.node'), null);
  delete process.env.UNBOUND_ELECTRON_EXE;
  assert.strictEqual(besideApp(path.join(runner, 'updater.node')), null);
});
