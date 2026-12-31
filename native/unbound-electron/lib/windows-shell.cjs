'use strict';
// What this runtime asks PowerShell on Windows with a value from outside: an address to open, a file's path, a
// message's text. Each script is fixed. The values never enter it, nor any command line: they go through the standard
// input, as JSON in Base64. So a character PowerShell or cmd.exe reads as code ($, `, ", &, |, %) stays a character.

const { spawn, spawnSync } = require('node:child_process');
const { systemCommand } = require('./system-command.cjs');

const READ = "$ErrorActionPreference = 'Stop'; $v = [Text.Encoding]::UTF8.GetString([Convert]::FromBase64String([Console]::In.ReadLine())) | ConvertFrom-Json; ";

const SCRIPTS = Object.freeze({
  // (UseShellExecute with a FileName and no arguments is ShellExecuteEx with the address alone, as FrogLight's
  // external.rs: no command line for a shell to read.)
  open: `${READ}$i = New-Object Diagnostics.ProcessStartInfo; $i.FileName = $v.target; $i.UseShellExecute = $true; [void][Diagnostics.Process]::Start($i)`,
  trash: `${READ}Add-Type -AssemblyName Microsoft.VisualBasic; if (Test-Path -LiteralPath $v.file -PathType Container) { [Microsoft.VisualBasic.FileIO.FileSystem]::DeleteDirectory($v.file, 'OnlyErrorDialogs', 'SendToRecycleBin') } else { [Microsoft.VisualBasic.FileIO.FileSystem]::DeleteFile($v.file, 'OnlyErrorDialogs', 'SendToRecycleBin') }`,
  messageBox: `${READ}Add-Type -AssemblyName System.Windows.Forms; [System.Windows.Forms.MessageBox]::Show([string]$v.text, [string]$v.title, [string]$v.buttons)`,
  // (For the tests: the value as it was received, in Base64.)
  echo: `${READ}[Convert]::ToBase64String([Text.Encoding]::UTF8.GetBytes([string]$v.text))`,
});

/** The arguments and the input that run the script `name` with `values`. */
function invocation(name, values) {
  if (!Object.hasOwn(SCRIPTS, name)) throw new Error(`unbound-electron: no Windows script ${JSON.stringify(name)}`);
  return {
    args: ['-NoProfile', '-NonInteractive', '-EncodedCommand', Buffer.from(SCRIPTS[name], 'utf16le').toString('base64')],
    input: `${Buffer.from(JSON.stringify(values), 'utf8').toString('base64')}\n`,
  };
}

/** The script `name` run to its end: spawnSync's result, or a failed one with no PowerShell. */
function runWindows(name, values, options = {}) {
  const file = systemCommand('powershell.exe');
  if (!file) return { status: null, stdout: '', stderr: '' };
  const { args, input } = invocation(name, values);
  return spawnSync(file, args, { encoding: 'utf8', windowsHide: true, ...options, input });
}

/** The script `name` started without waiting for it: its process, or null with no PowerShell. */
function startWindows(name, values) {
  const file = systemCommand('powershell.exe');
  if (!file) return null;
  const { args, input } = invocation(name, values);
  const child = spawn(file, args, { stdio: ['pipe', 'ignore', 'ignore'], windowsHide: true });
  child.stdin.on('error', () => {}); // (Gone before it read: its exit code says so.)
  child.stdin.end(input);
  return child;
}

module.exports = { invocation, runWindows, startWindows, SCRIPTS };
