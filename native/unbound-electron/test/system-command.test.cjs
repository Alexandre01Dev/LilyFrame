'use strict';
// lib/system-command.cjs: the system's commands by absolute path, from a fixed list of folders, never through PATH; and
// dialog.cjs's and system.cjs's commands run that way (a command of the same name earlier in PATH is not run).
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { spawnSync } = require('node:child_process');
const { findCommand, commandDirs, isBareName } = require('../lib/system-command.cjs');

const LIB = path.join(__dirname, '..', 'lib');

function scratch(t) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'unbound-system-command-'));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  return dir;
}

function executable(dir, name, body = 'exit 0') {
  fs.mkdirSync(dir, { recursive: true });
  const file = path.join(dir, name);
  fs.writeFileSync(file, `#!/bin/sh\n${body}\n`, { mode: 0o755 });
  return file;
}

const posix = process.platform !== 'win32';

test('a command: its absolute path in the first folder of the list holding it', { skip: !posix && 'POSIX files' }, (t) => {
  const root = scratch(t);
  const first = path.join(root, 'first');
  const second = path.join(root, 'second');
  fs.mkdirSync(first);
  const tool = executable(second, 'tool');
  assert.equal(findCommand('tool', [first, second], 'linux'), tool);
  const earlier = executable(first, 'tool');
  assert.equal(findCommand('tool', [first, second], 'linux'), earlier);
});

test('a command in none of the folders: null, even when PATH has it', { skip: !posix && 'POSIX files' }, (t) => {
  const root = scratch(t);
  const onPath = path.join(root, 'on-path');
  executable(onPath, 'unbound-test-tool');
  const empty = path.join(root, 'empty');
  fs.mkdirSync(empty);
  const before = process.env.PATH;
  process.env.PATH = `${onPath}${path.delimiter}${before}`;
  t.after(() => (process.env.PATH = before));
  assert.equal(findCommand('unbound-test-tool', [empty], 'linux'), null);
  assert.equal(findCommand('unbound-test-tool', [], 'linux'), null);
});

test('a relative folder in the list: left out', { skip: !posix && 'POSIX files' }, (t) => {
  const root = scratch(t);
  executable(path.join(root, 'rel'), 'tool');
  const before = process.cwd();
  process.chdir(root);
  t.after(() => process.chdir(before));
  assert.equal(findCommand('tool', ['rel', './rel'], 'linux'), null);
});

test('a name with a folder in it: refused, wherever that would lead', { skip: !posix && 'POSIX files' }, (t) => {
  const root = scratch(t);
  executable(path.join(root, 'sub'), 'tool');
  for (const name of ['sub/tool', 'sub\\tool', '../tool', './tool', '/bin/sh', '.', '..', '', undefined, 'C:\\x.exe']) {
    assert.throws(() => findCommand(name, [root], 'linux'), /not a bare command name/, String(name));
  }
  assert.equal(isBareName('powershell.exe'), true);
  assert.equal(isBareName('wl-paste'), true);
});

test('a file that cannot be run, a folder: not a command', { skip: !posix && 'POSIX files' }, (t) => {
  const root = scratch(t);
  fs.writeFileSync(path.join(root, 'plain'), '#!/bin/sh\n', { mode: 0o644 });
  fs.mkdirSync(path.join(root, 'folder'));
  assert.equal(findCommand('plain', [root], 'linux'), null);
  assert.equal(findCommand('folder', [root], 'linux'), null);
});

test('the folders: fixed ones, none from PATH; on Windows %SystemRoot%’s, C:\\Windows when it is not an absolute path', () => {
  assert.deepEqual([...commandDirs('linux', { PATH: '/tmp/evil' })], ['/usr/bin', '/bin', '/usr/local/bin', '/run/current-system/sw/bin']);
  assert.deepEqual([...commandDirs('darwin', { PATH: '/tmp/evil' })], ['/usr/bin', '/bin', '/usr/local/bin', '/run/current-system/sw/bin']);
  assert.deepEqual(commandDirs('win32', { SystemRoot: 'D:\\Win', PATH: 'C:\\evil' }), ['D:\\Win\\System32', 'D:\\Win\\System32\\WindowsPowerShell\\v1.0', 'D:\\Win']);
  const fallback = ['C:\\Windows\\System32', 'C:\\Windows\\System32\\WindowsPowerShell\\v1.0', 'C:\\Windows'];
  assert.deepEqual(commandDirs('win32', {}), fallback);
  assert.deepEqual(commandDirs('win32', { SystemRoot: 'Windows' }), fallback);
  assert.deepEqual(commandDirs('win32', { SystemRoot: '.\\evil' }), fallback);
});

// Each call, and the commands it would run on Linux.
const CALLS = [
  ["dialog.showOpenDialogSync({})", ['zenity']],
  ["dialog.showSaveDialogSync({})", ['zenity']],
  ["dialog.showMessageBoxSync({ message: 'm', buttons: ['a', 'b'] })", ['zenity']],
  ['clipboard.readText()', ['wl-paste', 'xclip']],
  ["clipboard.writeText('x')", ['wl-copy', 'xclip']],
  ['nativeTheme.shouldUseDarkColors', ['gsettings']],
  ['await shell.trashItem(TARGET).catch(() => {})', ['gio']],
  ['await shell.openPath(TARGET)', ['xdg-open']],
];

test("dialog's and system's commands: not those of the same name earlier in PATH", { skip: process.platform !== 'linux' && 'Linux commands' }, (t) => {
  const root = scratch(t);
  const fake = path.join(root, 'fake-bin');
  const marks = path.join(root, 'marks');
  fs.mkdirSync(marks);
  const names = [...new Set(CALLS.flatMap(([, n]) => n))];
  for (const name of names) executable(fake, name, `: > "${marks}/${name}"\necho dark`);
  // (Only the calls whose commands this system does not have: a real zenity would show its dialog.)
  const calls = CALLS.filter(([, n]) => n.every((name) => findCommand(name) === null));
  if (calls.length === 0) return t.skip('this system has every one of those commands');
  const target = path.join(root, 'target.txt');
  fs.writeFileSync(target, 'x');
  const script = `(async () => {
    const TARGET = ${JSON.stringify(target)};
    const { dialog } = require(${JSON.stringify(path.join(LIB, 'electron', 'dialog.cjs'))});
    const { clipboard, nativeTheme, shell } = require(${JSON.stringify(path.join(LIB, 'electron', 'system.cjs'))});
    ${calls.map(([call]) => `${call};`).join('\n    ')}
  })()`;
  const env = { ...process.env, PATH: `${fake}${path.delimiter}${process.env.PATH}`, DISPLAY: '', WAYLAND_DISPLAY: '' };
  for (const k of ['UNBOUND_ELECTRON_TEST_DIALOG', 'UNBOUND_ELECTRON_TEST_MESSAGEBOX', 'UNBOUND_ELECTRON_DARK', 'UNBOUND_ELECTRON_CLIPBOARD']) delete env[k];
  const r = spawnSync(process.execPath, ['-e', script], { env, encoding: 'utf8', timeout: 30000 });
  assert.equal(r.status, 0, r.stderr);
  assert.deepEqual(fs.readdirSync(marks), [], `commands run from PATH (calls: ${calls.map(([c]) => c).join(', ')})`);
  assert.ok(fs.existsSync(target), 'the file is still there: no trash command was run');
});
