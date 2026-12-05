// The system's commands (PowerShell, git) by absolute path, for these scripts: a bare command name looked up in a fixed
// list of folders, never through PATH. Windows: %SystemRoot%'s System32 and its WindowsPowerShell\v1.0, %SystemRoot%,
// %ProgramFiles%\Git\cmd (`.exe` added to a name without an extension); elsewhere /usr/bin, /bin, /usr/local/bin.
import fs from 'node:fs';
import path from 'node:path';

const WIN = process.platform === 'win32';
const absolute = (dir, fallback) => (dir && path.isAbsolute(dir) ? dir : fallback);

export function commandDirs() {
  if (!WIN) return ['/usr/bin', '/bin', '/usr/local/bin'];
  const root = absolute(process.env.SystemRoot, 'C:\\Windows');
  const programFiles = absolute(process.env.ProgramFiles, 'C:\\Program Files');
  const system32 = path.join(root, 'System32');
  return [system32, path.join(system32, 'WindowsPowerShell', 'v1.0'), root, path.join(programFiles, 'Git', 'cmd')];
}

/** `name`'s absolute path in the first of commandDirs() holding it; it throws when none does. */
export function systemCommand(name) {
  if (!/^[A-Za-z0-9_][A-Za-z0-9._+-]*$/.test(name)) throw new Error(`${JSON.stringify(name)} is not a bare command name`);
  const file = WIN && !path.extname(name) ? `${name}.exe` : name;
  for (const dir of commandDirs()) {
    const candidate = path.join(dir, file);
    if (fs.statSync(candidate, { throwIfNoEntry: false })?.isFile()) return candidate;
  }
  throw new Error(`${name}: not found in ${commandDirs().join(', ')}`);
}
