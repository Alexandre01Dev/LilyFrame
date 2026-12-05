'use strict';
// The system's commands (zenity, gio, PowerShell…) by absolute path: a bare command name looked up in a fixed list of
// folders the system owns, never through PATH, where a writable folder ahead of the system's would choose what runs.
// A command found in none of them is not run (null).
//
// Folders: on Windows %SystemRoot% (C:\Windows when it is unset or not absolute), its System32 and System32's
// WindowsPowerShell\v1.0; elsewhere /usr/bin, /bin, /usr/local/bin and NixOS's /run/current-system/sw/bin.

const fs = require('node:fs');
const path = require('node:path');

const POSIX_DIRS = Object.freeze(['/usr/bin', '/bin', '/usr/local/bin', '/run/current-system/sw/bin']);

/** The folders a command is looked for in, for `platform` (its environment for %SystemRoot%). */
function commandDirs(platform = process.platform, env = process.env) {
  if (platform !== 'win32') return POSIX_DIRS;
  const root = env.SystemRoot && path.win32.isAbsolute(env.SystemRoot) ? env.SystemRoot : 'C:\\Windows';
  const system32 = path.win32.join(root, 'System32');
  return [system32, path.win32.join(system32, 'WindowsPowerShell', 'v1.0'), root];
}

/** A command's name alone: no folder in it (no slash, no backslash), not `.` or `..`. */
function isBareName(name) {
  return typeof name === 'string' && /^[A-Za-z0-9_][A-Za-z0-9._+-]*$/.test(name);
}

/**
 * `name`'s absolute path in the first of `dirs` (absolute ones only) holding it as a file (an executable one outside
 * Windows), else null. A name with a folder in it is a mistake of the caller's: it throws.
 */
function findCommand(name, dirs = commandDirs(), platform = process.platform) {
  if (!isBareName(name)) throw new Error(`unbound-electron: ${JSON.stringify(name)} is not a bare command name`);
  const paths = platform === 'win32' ? path.win32 : path.posix;
  for (const dir of dirs) {
    if (typeof dir !== 'string' || !paths.isAbsolute(dir)) continue;
    const file = paths.join(dir, name);
    try {
      if (!fs.statSync(file).isFile()) continue;
      if (platform !== 'win32') fs.accessSync(file, fs.constants.X_OK);
      return file;
    } catch {
      // (Not there, or not executable: the next folder.)
    }
  }
  return null;
}

const found = new Map();

/** `name`'s absolute path among this system's command folders (looked up once), else null. */
function systemCommand(name) {
  if (!found.has(name)) found.set(name, findCommand(name));
  return found.get(name);
}

module.exports = { systemCommand, findCommand, commandDirs, isBareName };
