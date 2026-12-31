'use strict';
// lib/windows-shell.cjs, and system.cjs and dialog.cjs through it: a value from outside (an address, a file's name, a
// message) is never part of a script or of a command line on Windows, so nothing in it can run.
const test = require('node:test');
const assert = require('node:assert/strict');
const path = require('node:path');
const { spawnSync } = require('node:child_process');
const { invocation, runWindows, SCRIPTS } = require('../lib/windows-shell.cjs');

const LIB = path.join(__dirname, '..', 'lib');

// Characters that cmd.exe or PowerShell reads as code, and text that must come through unchanged.
const HOSTILE = [
  'https://example.com/?a=1&echo.unbound&b=2',
  'https://example.com/|echo unbound|%PATH%^&',
  '$(echo unbound)',
  '`$x; "quoted"; \'single\'',
  '"); echo unbound; ("',
  "'@\necho unbound\n@'",
  'Un été à la mare 🐸 \u2028 \u201cguillemets\u201d',
  '-EncodedCommand x',
];

const decode = (args) => Buffer.from(args[args.indexOf('-EncodedCommand') + 1], 'base64').toString('utf16le');

test('the command line and the script are the same whatever the value', () => {
  for (const name of Object.keys(SCRIPTS)) {
    const plain = invocation(name, { target: 'x', file: 'x', text: 'x', title: 'x', buttons: 'OK' });
    for (const value of HOSTILE) {
      const asked = invocation(name, { target: value, file: value, text: value, title: value, buttons: 'OK' });
      assert.deepEqual(asked.args, plain.args, `${name}: ${value}`);
      assert.match(asked.input, /^[A-Za-z0-9+/]+=*\n$/, 'the input is one line of Base64');
      assert.equal(JSON.parse(Buffer.from(asked.input, 'base64').toString('utf8')).text, value);
    }
    assert.equal(decode(plain.args), SCRIPTS[name]);
  }
});

test('a script that does not exist: refused', () => {
  assert.throws(() => invocation('other', {}), /no Windows script/);
  assert.throws(() => invocation('constructor', {}), /no Windows script/);
});

/** What system.cjs and dialog.cjs start with `calls`, on a system that says it is Windows (nothing is run). */
function started(calls) {
  const script = `Object.defineProperty(process, 'platform', { value: 'win32' });
  const cp = require('node:child_process');
  const { EventEmitter } = require('node:events');
  const seen = [];
  cp.spawnSync = (file, args, options = {}) => (seen.push({ file, args, input: options.input }), { status: 0, stdout: 'OK', stderr: '' });
  cp.spawn = (file, args) => {
    const one = { file, args, input: '' };
    seen.push(one);
    const child = Object.assign(new EventEmitter(), { unref() {}, stdin: Object.assign(new EventEmitter(), { end: (text) => (one.input = text) }) });
    setImmediate(() => child.emit('exit', 0));
    return child;
  };
  const command = require(${JSON.stringify(path.join(LIB, 'system-command.cjs'))});
  command.systemCommand = (name) => 'C:\\\\Windows\\\\System32\\\\' + name;
  const { shell } = require(${JSON.stringify(path.join(LIB, 'electron', 'system.cjs'))});
  const { dialog } = require(${JSON.stringify(path.join(LIB, 'electron', 'dialog.cjs'))});
  (async () => { ${calls} })().then(() => process.stdout.write(JSON.stringify(seen)), (e) => { console.error(e); process.exit(1); });`;
  const env = { ...process.env };
  delete env.UNBOUND_ELECTRON_TEST_MESSAGEBOX;
  const r = spawnSync(process.execPath, ['-e', script], { env, encoding: 'utf8', timeout: 30000 });
  assert.equal(r.status, 0, r.stderr);
  return JSON.parse(r.stdout);
}

test('openExternal, openPath, trashItem and a message box on Windows: PowerShell with a fixed script, never cmd.exe', () => {
  const url = 'https://example.com/?a=1&echo.unbound&b=$(echo unbound)';
  const name = 'a $(echo unbound) & b.txt';
  const seen = started(`
    await shell.openExternal(${JSON.stringify(url)});
    await shell.openPath(${JSON.stringify(name)});
    await shell.trashItem(${JSON.stringify(name)});
    dialog.showMessageBoxSync({ message: ${JSON.stringify(HOSTILE[2])}, detail: ${JSON.stringify(HOSTILE[4])}, buttons: ['a', 'b'] });`);
  assert.equal(seen.length, 4);
  const values = seen.map((one) => JSON.parse(Buffer.from(one.input, 'base64').toString('utf8')));
  assert.equal(values[0].target, url);
  assert.ok(values[1].target.endsWith(name));
  assert.ok(values[2].file.endsWith(name));
  assert.deepEqual(values[3], { text: HOSTILE[4], title: HOSTILE[2], buttons: 'OKCancel' });
  seen.forEach((one, i) => {
    assert.match(one.file, /powershell\.exe$/);
    assert.equal(decode(one.args), SCRIPTS[['open', 'open', 'trash', 'messageBox'][i]]);
    assert.ok(!one.args.join(' ').includes('echo unbound'));
  });
});

test('openExternal: what is no address is refused, and nothing is started', () => {
  const seen = started(`
    for (const bad of ['calc.exe', 'C:\\\\Windows\\\\System32\\\\calc.exe', '-a Calculator', '', ' https://example.com', 'https://example.com/\\nx']) {
      await shell.openExternal(bad).then(() => { throw new Error('opened: ' + bad); }, (e) => { if (e.message !== 'Invalid URL') throw e; });
    }`);
  assert.deepEqual(seen, []);
});

test('PowerShell itself receives each value unchanged', { skip: process.platform !== 'win32' && 'Windows' }, () => {
  for (const text of HOSTILE) {
    const r = runWindows('echo', { text }, { timeout: 30000 });
    assert.equal(r.status, 0, r.stderr);
    assert.equal(Buffer.from(r.stdout.trim(), 'base64').toString('utf8'), text);
  }
});
