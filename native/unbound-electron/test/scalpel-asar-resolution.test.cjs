'use strict';

const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { spawnSync } = require('node:child_process');
const { prepare } = require('../lib/secondary-asar.cjs');

function archive(files) {
  const root = { files: {} };
  const chunks = [];
  let offset = 0;
  for (const [name, content] of Object.entries(files)) {
    const parts = name.split('/');
    let dir = root;
    for (const part of parts.slice(0, -1)) dir = dir.files[part] ??= { files: {} };
    if (typeof content !== 'string') {
      dir.files[parts.at(-1)] = content;
      continue;
    }
    const bytes = Buffer.from(content);
    dir.files[parts.at(-1)] = { size: bytes.length, offset: String(offset) };
    chunks.push(bytes);
    offset += bytes.length;
  }
  const json = Buffer.from(JSON.stringify(root));
  const size = 8 + Math.ceil(json.length / 4) * 4;
  const header = Buffer.alloc(8 + size);
  header.writeUInt32LE(4);
  header.writeUInt32LE(size, 4);
  header.writeUInt32LE(size - 4, 8);
  header.writeUInt32LE(json.length, 12);
  json.copy(header, 16);
  return Buffer.concat([header, ...chunks]);
}

function fixture(t) {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'scalpel-asar-'));
  const app = path.join(root, 'Fixture.app', 'Contents', 'Resources', 'app');
  const scratch = path.join(root, 'private');
  fs.mkdirSync(scratch, { mode: 0o700 });
  fs.mkdirSync(app, { recursive: true });
  const original = { ...process.env };
  t.after(() => {
    for (const key of ['UNBOUND_ELECTRON_ASAR_SCRATCH', 'UNBOUND_ELECTRON_RESOURCES']) {
      if (original[key] === undefined) delete process.env[key];
      else process.env[key] = original[key];
    }
    fs.rmSync(root, { recursive: true, force: true });
  });
  const write = (file, content) => {
    const dest = path.join(app, file);
    fs.mkdirSync(path.dirname(dest), { recursive: true });
    fs.writeFileSync(dest, content);
  };
  write('package.json', JSON.stringify({ main: './out/main.js', type: 'module' }));
  process.env.UNBOUND_ELECTRON_ASAR_SCRATCH = scratch;
  return { app, scratch, write };
}

test('private ASAR tree resolves ESM, CJS, exports, loose and unpacked files inside the application', (t) => {
  const { app, scratch, write } = fixture(t);
  const pkg = JSON.stringify({ exports: { import: './esm.mjs', require: './cjs.cjs' } });
  const bytes = archive({
    '@vendor/sample/package.json': pkg,
    '@vendor/sample/esm.mjs': 'export default "ESM";',
    '@vendor/sample/cjs.cjs': 'module.exports = require("./native.cjs");',
    '@vendor/sample/native.cjs': { unpacked: true, size: 23 },
    '@vendor/loose/index.js': 'module.exports = "packed";',
  });
  write('node_modules.asar', bytes);
  write('node_modules.asar.unpacked/@vendor/sample/native.cjs', 'module.exports = "CJS";');
  write('node_modules/@vendor/loose/index.js', 'module.exports = "loose";');
  write('out/main.js', `
    import sample from '@vendor/sample';
    import {createRequire} from 'node:module';
    import explicit from '../node_modules.asar/@vendor/sample/esm.mjs';
    import assert from 'node:assert/strict';
    const require = createRequire(import.meta.url);
    assert.equal(sample, 'ESM');
    assert.equal(explicit, 'ESM');
    assert.equal(require('@vendor/sample'), 'CJS');
    assert.equal(require('../node_modules.asar/@vendor/sample/native.cjs'), 'CJS');
    assert.equal(require('../node_modules.asar.unpacked/@vendor/sample/native.cjs'), 'CJS');
    assert.equal(require('@vendor/loose'), 'loose');
    assert.throws(() => require('@vendor/sample/native.cjs'), {code:'ERR_PACKAGE_PATH_NOT_EXPORTED'});
    process.stdout.write('ok');
  `);
  const result = prepare(app);
  assert.equal(path.dirname(result), process.env.UNBOUND_ELECTRON_RESOURCES);
  assert.equal(path.dirname(path.dirname(result)), fs.realpathSync.native(scratch));
  assert.equal(process.env.UNBOUND_ELECTRON_ASAR_SCRATCH, undefined);
  const run = spawnSync(process.execPath, [path.join(result, 'out/main.js')], {
    encoding: 'utf8', timeout: 5000, cwd: result, env: { HOME: scratch, TMPDIR: scratch },
  });
  assert.equal(run.status, 0, run.stderr);
  assert.equal(run.stdout, 'ok');
  fs.writeFileSync(path.join(result, 'node_modules/@vendor/loose/index.js'), 'changed');
  assert.equal(fs.readFileSync(path.join(app, 'node_modules/@vendor/loose/index.js'), 'utf8'), 'module.exports = "loose";');
  assert.deepEqual(fs.readFileSync(path.join(app, 'node_modules.asar')), bytes);
  assert.equal(fs.existsSync(path.join(app, 'node_modules/@vendor/sample')), false);
});

test('no intervention without both the private run folder and an archive', (t) => {
  const { app, scratch, write } = fixture(t);
  assert.equal(prepare(app), app);
  write('node_modules.asar', archive({}));
  delete process.env.UNBOUND_ELECTRON_ASAR_SCRATCH;
  assert.equal(prepare(app), app);
  assert.deepEqual(fs.readdirSync(scratch), []);
});

test('bad entries, links, truncated data, integrity failures and missing loose files fail closed', (t) => {
  const { app, scratch, write } = fixture(t);
  for (const bytes of [
    archive({ '../escape': 'x' }), archive({ 'back\\slash': 'x' }),
    archive({ pkg: { link: '../elsewhere' } }),
    archive({ pkg: { size: 1, offset: '-1' } }),
    archive({ pkg: { size: 1, offset: '0' } }),
    archive({ pkg: { size: 0, offset: '0', integrity: { algorithm: 'SHA256', hash: 'bad' } } }),
    archive({ pkg: { size: 8, unpacked: true } }),
    archive({ pkg: 'x' }).subarray(0, 15),
  ]) {
    write('node_modules.asar', bytes);
    process.env.UNBOUND_ELECTRON_ASAR_SCRATCH = scratch;
    assert.throws(() => prepare(app));
    assert.deepEqual(fs.readdirSync(scratch), []);
  }
});

test('refuses symlinks in the loose tree and non-private or overlapping destinations', { skip: process.platform === 'win32' }, (t) => {
  const { app, scratch, write } = fixture(t);
  write('node_modules.asar', archive({ pkg: { size: 1, unpacked: true } }));
  fs.symlinkSync(scratch, path.join(app, 'node_modules.asar.unpacked'));
  assert.throws(() => prepare(app), /link/);
  assert.deepEqual(fs.readdirSync(scratch), []);
  fs.chmodSync(scratch, 0o755);
  process.env.UNBOUND_ELECTRON_ASAR_SCRATCH = scratch;
  assert.throws(() => prepare(app), /private/);
  fs.mkdirSync(path.join(app, 'scratch'), { mode: 0o700 });
  process.env.UNBOUND_ELECTRON_ASAR_SCRATCH = path.join(app, 'scratch');
  assert.throws(() => prepare(app), /overlaps/);
});

test('Scalpel launcher keeps the private app root through restart, ESM and CJS, without a window', (t) => {
  const { app, scratch, write } = fixture(t);
  write('node_modules.asar', archive({
    'numbers/package.json': JSON.stringify({ exports: { import: './numbers.mjs', require: './numbers.cjs' } }),
    'numbers/numbers.mjs': 'export default 41;',
    'numbers/numbers.cjs': { unpacked: true, size: 19 },
  }));
  write('node_modules.asar.unpacked/numbers/numbers.cjs', 'module.exports = 1;');
  write('out/main.js', `
    import { app } from 'electron';
    import assert from 'node:assert/strict';
    import path from 'node:path';
    import { createRequire } from 'node:module';
    import number from 'numbers';
    import direct from '../node_modules.asar/numbers/numbers.mjs';
    const require = createRequire(import.meta.url);
    assert.equal(direct, number);
    assert.equal(number + require('numbers'), 42);
    assert.equal(require('../node_modules.asar.unpacked/numbers/numbers.cjs'), 1);
    assert.equal(app.getAppPath(), path.join(process.resourcesPath, 'app'));
    assert.equal(process.env.UNBOUND_ELECTRON_ASAR_SCRATCH, undefined);
    assert.equal(app.isPackaged, true);
    process.stdout.write(app.getAppPath());
    process.exit(0);
  `);
  const launcher = path.join(__dirname, '../bin/unbound-electron.js');
  const run = spawnSync(process.execPath, ['--no-addons', launcher, app], {
    encoding: 'utf8', timeout: 5000, cwd: scratch,
    env: {
      HOME: scratch, CFFIXED_USER_HOME: scratch, TMPDIR: scratch, TMP: scratch, TEMP: scratch,
      UNBOUND_ELECTRON_PACKAGED: '1', UNBOUND_ELECTRON_BRIDGE_CHECK: '0',
      UNBOUND_ELECTRON_ASAR_SCRATCH: scratch, UNBOUND_ELECTRON_APP_BUNDLE: '0',
    },
  });
  assert.equal(run.status, 0, run.stderr);
  const copies = fs.readdirSync(scratch).filter(name => name.startsWith('resources-'));
  assert.equal(copies.length, 1);
  assert.equal(run.stdout, path.join(fs.realpathSync.native(scratch), copies[0], 'app'));
  assert.equal(fs.statSync(path.join(app, 'node_modules.asar')).isFile(), true);
});

// Only test data. These bytes contain a load-command table and a signature marker, no executable code.
function signatureHeader() {
  const b = Buffer.alloc(60);
  b.writeUInt32LE(0xfeedfacf);
  b.writeUInt32LE(8, 12);
  b.writeUInt32LE(1, 16);
  b.writeUInt32LE(16, 20);
  b.writeUInt32LE(0x1d, 32);
  b.writeUInt32LE(16, 36);
  b.writeUInt32LE(48, 40);
  b.writeUInt32LE(12, 44);
  b.writeUInt32BE(0xfade0cc0, 48);
  return b;
}

test('size changes of ordinary loose files and same-size digest failures cannot use package verification', (t) => {
  const { app, scratch, write } = fixture(t);
  // (Whatever the verification of the package says: here, that it is right.)
  t.mock.method(require('node:child_process'), 'spawn', (command, args) => {
    fs.writeFileSync(args[4], '0\n');
    return { pid: 1, on() {}, unref() {}, kill() {} };
  });
  const integrity = { algorithm: 'SHA256', hash: '0'.repeat(64) };
  for (const [size, body, problem] of [[4, 'text file', /size/], [60, signatureHeader(), /integrity/]]) {
    write('node_modules.asar', archive({ pkg: { unpacked: true, size, integrity } }));
    write('node_modules.asar.unpacked/pkg', body);
    process.env.UNBOUND_ELECTRON_ASAR_SCRATCH = scratch;
    assert.throws(() => prepare(fs.realpathSync.native(app)), problem);
    assert.deepEqual(fs.readdirSync(scratch), []);
  }
});

test('macOS refuses an invalid bundle or a modified copy, with one offline verification per run', { skip: process.platform !== 'darwin' }, (t) => {
  const { app, scratch, write } = fixture(t);
  const source = fs.realpathSync.native(app);
  const integrity = { algorithm: 'SHA256', hash: '0'.repeat(64) };
  const entry = { unpacked: true, size: 48, integrity };
  const thin = signatureHeader();
  const fat = Buffer.alloc(48);
  fat.writeUInt32BE(0xcafebabe);
  fat.writeUInt32BE(2, 4);
  for (const i of [0, 1]) {
    fat.writeUInt32BE(48 + thin.length * i, 16 + i * 20);
    fat.writeUInt32BE(thin.length, 20 + i * 20);
  }
  write('node_modules.asar', archive({ a: entry, b: entry }));
  write('node_modules.asar.unpacked/a', thin);
  write('node_modules.asar.unpacked/b', Buffer.concat([fat, thin, thin]));
  const there = fs.existsSync;
  let word = '1\n';
  let meanwhile = () => {};
  // (Its word comes once it is waited for: the copies are made by then.)
  t.mock.method(fs, 'existsSync', (file) => {
    if (path.basename(file) === 'verified' && !there(file)) {
      meanwhile(path.dirname(file));
      fs.writeFileSync(file, word);
    }
    return there(file);
  });
  const verify = t.mock.method(require('node:child_process'), 'spawn', () => ({ pid: 1, on() {}, unref() {}, kill() {} }));
  assert.throws(() => prepare(source), /signature verification failed/);
  assert.deepEqual(fs.readdirSync(scratch), []);
  assert.equal(verify.mock.callCount(), 1);
  const [command, args, options] = verify.mock.calls[0].arguments;
  assert.equal(command, '/bin/sh');
  assert.match(args[1], /\/usr\/bin\/codesign --verify --strict --deep "\$1" /);
  assert.equal(args[3], path.resolve(source, '../../..'));
  assert.equal(options.shell, false);

  process.env.UNBOUND_ELECTRON_ASAR_SCRATCH = scratch;
  word = '0\n';
  meanwhile = (privateRoot) => fs.writeFileSync(path.join(privateRoot, 'app/node_modules.asar/a'), 'changed');
  assert.throws(() => prepare(source), /signed copy mismatch/);
  assert.equal(verify.mock.callCount(), 2);
  assert.deepEqual(fs.readdirSync(scratch), []);
});
