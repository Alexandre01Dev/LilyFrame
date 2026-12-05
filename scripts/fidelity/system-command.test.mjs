// system-command.mjs: the system's commands by absolute path, from a fixed list of folders, never through PATH.
// Run: node --test scripts/fidelity/*.test.mjs. Windows' folders are checked on any system: a child Node whose
// process.platform reads win32, with %SystemRoot% and %ProgramFiles% made folders of the test's.
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { spawnSync } from 'node:child_process';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { systemCommand, commandDirs } from './system-command.mjs';

const MODULE = pathToFileURL(path.join(path.dirname(fileURLToPath(import.meta.url)), 'system-command.mjs')).href;
const posix = process.platform !== 'win32';

function scratch(t) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'fidelity-system-command-'));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  return dir;
}

function file(p, mode = 0o755) {
  fs.mkdirSync(path.dirname(p), { recursive: true });
  fs.writeFileSync(p, '#!/bin/sh\nexit 0\n', { mode });
  return p;
}

/** In a child Node whose process.platform reads win32, with `env` and `cwd`: each name's systemCommand, or its error. */
function onWindows(names, env, cwd) {
  const script = `Object.defineProperty(process, 'platform', { value: 'win32' });
  const { systemCommand, commandDirs } = await import(${JSON.stringify(MODULE)});
  const found = {};
  for (const name of ${JSON.stringify(names)}) { try { found[name] = systemCommand(name); } catch (e) { found[name] = 'error: ' + e.message; } }
  console.log(JSON.stringify({ dirs: commandDirs(), found }));`;
  const r = spawnSync(process.execPath, ['--input-type=module', '-e', script], { env: { ...process.env, ...env }, cwd, encoding: 'utf8' });
  assert.equal(r.status, 0, r.stderr);
  return JSON.parse(r.stdout);
}

test('the folders: fixed ones, none from PATH', { skip: !posix && 'POSIX folders' }, () => {
  assert.deepEqual(commandDirs(), ['/usr/bin', '/bin', '/usr/local/bin']);
});

test("a command: its absolute path in the first folder holding it; one in none of them, even in PATH, an error", { skip: !posix && 'POSIX folders' }, (t) => {
  const first = commandDirs().map((d) => path.join(d, 'sh')).find((p) => fs.existsSync(p));
  assert.equal(systemCommand('sh'), first);
  const onPath = path.join(scratch(t), 'on-path');
  file(path.join(onPath, 'fidelity-test-tool'));
  const before = process.env.PATH;
  process.env.PATH = `${onPath}${path.delimiter}${before}`;
  t.after(() => (process.env.PATH = before));
  assert.throws(() => systemCommand('fidelity-test-tool'), /fidelity-test-tool: not found in \/usr\/bin, \/bin, \/usr\/local\/bin/);
});

test('a name with a folder in it: refused', () => {
  for (const name of ['sub/tool', 'sub\\tool', '../sh', './sh', '/bin/sh', '.', '..', '', 'C:\\x.exe', '-sh']) {
    assert.throws(() => systemCommand(name), /is not a bare command name/, name);
  }
});

test("on Windows: %SystemRoot%'s System32, its PowerShell folder, itself, then Git's; .exe added to a bare name", { skip: !posix && 'a POSIX %SystemRoot%' }, (t) => {
  const root = path.join(scratch(t), 'Windows');
  const programFiles = path.join(path.dirname(root), 'Program Files');
  const system32 = path.join(root, 'System32');
  const powershell = file(path.join(system32, 'WindowsPowerShell', 'v1.0', 'powershell.exe'));
  const where = file(path.join(system32, 'where.exe'));
  file(path.join(root, 'where.exe'));
  const explorer = file(path.join(root, 'explorer.exe'));
  const git = file(path.join(programFiles, 'Git', 'cmd', 'git.exe'));
  fs.mkdirSync(path.join(system32, 'folder.exe'), { recursive: true });
  const { dirs, found } = onWindows(['powershell', 'powershell.exe', 'where', 'explorer', 'git', 'folder', 'missing'], { SystemRoot: root, ProgramFiles: programFiles });
  assert.deepEqual(dirs, [system32, path.join(system32, 'WindowsPowerShell', 'v1.0'), root, path.join(programFiles, 'Git', 'cmd')]);
  assert.equal(found.powershell, powershell, '.exe added');
  assert.equal(found['powershell.exe'], powershell);
  assert.equal(found.where, where, 'System32 before %SystemRoot%');
  assert.equal(found.explorer, explorer);
  assert.equal(found.git, git);
  assert.match(found.folder, /^error: folder: not found/, 'a folder is not a command');
  assert.match(found.missing, /^error: missing: not found/);
});

test('on Windows, a %SystemRoot% or %ProgramFiles% that is not an absolute path: C:\\Windows and C:\\Program Files instead', { skip: !posix && 'a POSIX %SystemRoot%' }, (t) => {
  const cwd = scratch(t);
  file(path.join(cwd, 'rel', 'System32', 'powershell.exe'));
  file(path.join(cwd, 'rel', 'Git', 'cmd', 'git.exe'));
  const { dirs, found } = onWindows(['powershell', 'git'], { SystemRoot: 'rel', ProgramFiles: 'rel' }, cwd);
  assert.deepEqual(dirs, ['C:\\Windows/System32', 'C:\\Windows/System32/WindowsPowerShell/v1.0', 'C:\\Windows', 'C:\\Program Files/Git/cmd']);
  assert.match(found.powershell, /^error: powershell: not found/);
  assert.match(found.git, /^error: git: not found/);
});
