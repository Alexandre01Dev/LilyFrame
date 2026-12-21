'use strict';
const test = require('node:test');
const assert = require('node:assert/strict');
const { execFileSync } = require('node:child_process');

test('local session setup does not start the network, and the first handled request still works', async (t) => {
  const file = require.resolve('../lib/electron/network.cjs');
  const Module = require('node:module');
  const load = Module._load;
  const transports = [];
  t.mock.method(Module, '_load', function (name, ...args) {
    if (['node:http', 'node:https', 'node:http2'].includes(name)) transports.push(name);
    return load.call(this, name, ...args);
  });
  const api = require('../lib/electron/protocol.cjs');
  const session = api.session.fromPartition('startup');
  session.protocol.registerStringProtocol('sample', (_, reply) => reply('hello'));
  assert.equal(await api.respond('file:///index.html'), null);
  assert.equal(require.cache[file], undefined);
  assert.deepEqual(transports, []);
  const answer = await api.respond('sample://host/hello', { context: { session } });
  assert.equal(answer.bytes.toString(), 'hello');
  assert.equal(api.originOf('https://example.org/page'), 'https://example.org');
  assert.ok(!transports.includes('node:http2'));
});

// Each process gets a fresh OS preference cache. Stub commands before loading
// the modules so this also exercises the macOS paths on other platforms.
function preferences(body) {
  const script = `
    const assert = require('node:assert/strict');
    const cp = require('node:child_process');
    Object.defineProperty(process, 'platform', { value: 'darwin' });
    delete process.env.UNBOUND_ELECTRON_DARK;
    delete process.env.SYSTEM_VERSION_COMPAT;
    const commands = [];
    cp.spawnSync = file => { commands.push(file); return { status: 0, stdout: 'Dark\\n' }; };
    cp.execFileSync = file => { commands.push(file); return '26.2\\n'; };
    const cocoa = require('../lib/cocoa.cjs');
    const { nativeTheme, systemPreferences } = require('../lib/electron/system.cjs');
    const { systemVersion } = require('../lib/electron/versions.cjs');
    assert.deepEqual(commands, []);
    ${body}
    assert.equal(cocoa.running(), false);`;
  execFileSync(process.execPath, ['--input-type=commonjs', '-e', script], { cwd: __dirname, timeout: 10000 });
}

test('only reading the system theme queries the OS, and the command fallbacks are cached', () => {
  preferences(`
    const updates = [];
    nativeTheme.on('updated', () => updates.push(nativeTheme.themeSource));
    nativeTheme.themeSource = 'dark';
    assert.equal(nativeTheme.shouldUseDarkColors, true);
    nativeTheme.themeSource = 'light';
    nativeTheme.themeSource = 'light';
    assert.equal(systemPreferences.getEffectiveAppearance(), 'light');
    nativeTheme.themeSource = 'system';
    assert.deepEqual(updates, ['dark', 'light', 'system']);
    assert.deepEqual(commands, []);
    assert.equal(nativeTheme.shouldUseDarkColors, true);
    assert.equal(systemPreferences.getEffectiveAppearance(), 'dark');
    assert.equal(systemVersion(), '26.2');
    assert.equal(systemVersion(), '26.2');
    assert.deepEqual(commands, ['/usr/bin/defaults', '/usr/bin/sw_vers']);`);
});

test('an available Cocoa answer, including a light theme, avoids both commands', () => {
  preferences(`
    cocoa.systemDark = () => false;
    cocoa.systemVersion = () => '27.0.1';
    assert.equal(nativeTheme.shouldUseDarkColors, false);
    assert.equal(systemVersion(), '27.0.1');
    assert.deepEqual(commands, []);`);
});

test('explicit theme and system version compatibility settings still win', () => {
  preferences(`
    process.env.UNBOUND_ELECTRON_DARK = '1';
    process.env.SYSTEM_VERSION_COMPAT = '1';
    cocoa.systemDark = () => false;
    cocoa.systemVersion = () => '27.0';
    assert.equal(nativeTheme.shouldUseDarkColors, true);
    assert.equal(systemVersion(), '26.2');
    assert.deepEqual(commands, ['/usr/bin/sw_vers']);`);
});
