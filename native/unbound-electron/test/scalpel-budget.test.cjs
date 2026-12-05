'use strict';
// scalpel's memory budget (docs/scalpel-memory.md): its window, the FrogLight process that draws scalpel v3, holds 50 MB
// of private bytes at most, its peak included, through a minute of use: two panes (scalpel's own tree, then the first
// tree the list offers), each sampled every second, Tables shown. The peak is Windows' own (PeakPagefileUsage, the
// private bytes' highest since the process started), read every two seconds until the window quits.
//
// It needs a FrogLight build and Windows: SCALPEL_BUDGET_FROGLIGHT=<froglight.exe> runs it (with FROG_ENGINE and
// FROG_JSBRIDGE as the window needs them), and it is skipped without. The page's Froglet library must be built
// (tools/scalpel-window/.lily/froglet, `frog build --lib v3/scalpel.flet --shared -o .lily/froglet`); SCALPEL_BUDGET_ROOT
// names another unbound-electron folder that has it. SCALPEL_BUDGET_MB changes the budget; FROGLIGHT_RENDERER (gpu or
// cpu) is passed on to the window as it is.
const test = require('node:test');
const assert = require('node:assert/strict');
const path = require('node:path');
const { spawn, execFile } = require('node:child_process');

const fs = require('node:fs');

const ROOT = process.env.SCALPEL_BUDGET_ROOT || path.join(__dirname, '..');
const FROGLIGHT = process.env.SCALPEL_BUDGET_FROGLIGHT || '';
const BUDGET_MB = Number(process.env.SCALPEL_BUDGET_MB || 50);
const KB = 1024;
const MB = 1048576;
/** How long the run may take, its start included, before it is stopped and failed. */
const DEADLINE_MS = 150000;

/**
 * Every process's pid, parent, private bytes and their peak (in bytes), whether it is scalpel's process reader
 * (`froglight --scalpel-proc`) rather than a window, and its name, from Windows (Win32_Process).
 */
function processes() {
  const script =
    "Get-CimInstance Win32_Process | ForEach-Object { '{0} {1} {2} {3} {4} {5}' -f $_.ProcessId, $_.ParentProcessId, $_.PageFileUsage, $_.PeakPageFileUsage, [int]($_.CommandLine -match '--scalpel-proc'), $_.Name }";
  return new Promise((resolve) => {
    execFile('powershell.exe', ['-NoProfile', '-NonInteractive', '-Command', script], { windowsHide: true, maxBuffer: 16 * MB }, (error, out) => {
      if (error) return resolve([]);
      resolve(
        String(out)
          .split(/\r?\n/)
          .map((line) => line.trim().split(' '))
          .filter((f) => f.length >= 6 && /^\d+$/.test(f[0]))
          .map(([pid, parent, now, peak, reader, ...name]) => ({ pid: Number(pid), parent: Number(parent), now: Number(now) * KB, peak: Number(peak) * KB, reader: reader === '1', name: name.join(' ') })),
      );
    });
  });
}

/** Stops a process and every process below it (Windows: taskkill /T); a window left by a run is not left running. */
const killTree = (pid) => new Promise((resolve) => execFile('taskkill', ['/PID', String(pid), '/T', '/F'], { windowsHide: true }, () => resolve()));

/** The FrogLight processes below `root` (its children, theirs, and so on). */
function frogLightsBelow(list, root) {
  const below = new Set([root]);
  for (let grew = true; grew; ) {
    grew = false;
    for (const p of list) {
      if (!below.has(p.pid) && below.has(p.parent)) {
        below.add(p.pid);
        grew = true;
      }
    }
  }
  return list.filter((p) => p.pid !== root && below.has(p.pid) && /^froglight(\.exe)?$/i.test(p.name));
}

test('scalpel v3 window stays within its memory budget, its peak included', { skip: process.platform !== 'win32' || !FROGLIGHT ? 'needs Windows and SCALPEL_BUDGET_FROGLIGHT' : false, timeout: 180000 }, async () => {
  const library = path.join(ROOT, 'tools', 'scalpel-window', '.lily', 'froglet', 'scalpel.dll');
  assert.ok(fs.existsSync(library), `no Froglet library at ${library}: build it (frog build --lib v3/scalpel.flet --shared -o .lily/froglet) or name a folder that has it (SCALPEL_BUDGET_ROOT)`);
  const steps = [
    { wait: 3000 },
    { inputs: ['n'], wait: 3000 },
    { inputs: ['enter'], wait: 4000 },
    { inputs: ['t'], wait: 3000 },
    { wait: 60000 },
  ];
  const child = spawn(process.execPath, [path.join(ROOT, 'tools', 'scalpel.cjs'), '--window', '--v3', '--every', '1', '--pid', String(process.pid)], {
    env: {
      ...process.env,
      UNBOUND_ELECTRON_FROGLIGHT: FROGLIGHT,
      SCALPEL_WINDOW_TEST: JSON.stringify(steps),
      UNBOUND_ELECTRON_QUIET: '1',
      UNBOUND_ELECTRON_BRIDGE_CHECK: '0',
      UNBOUND_ELECTRON_FROGLIGHT_ARGS: '--hidden',
    },
    stdio: ['ignore', 'pipe', 'pipe'],
  });
  let stdout = '';
  let stderr = '';
  child.stdout.on('data', (c) => (stdout += c));
  child.stderr.on('data', (c) => (stderr += c));
  const exited = new Promise((resolve) => child.on('exit', resolve));
  let done = false;
  exited.then(() => (done = true));
  // (A window that closed early leaves its main process waiting: stopped at the deadline, the test failed.)
  let late = false;
  const deadline = setTimeout(() => {
    late = true;
    killTree(child.pid);
  }, DEADLINE_MS);
  // (Each window seen: its highest peak, and its private bytes at each read.)
  const seen = new Map();
  try {
    while (!done) {
      for (const p of frogLightsBelow(await processes(), child.pid)) {
        const was = seen.get(p.pid) || { peak: 0, reads: [], reader: p.reader };
        seen.set(p.pid, { peak: Math.max(was.peak, p.peak), reads: [...was.reads, p.now], reader: was.reader });
      }
      await Promise.race([exited, new Promise((r) => setTimeout(r, 2000))]);
    }
    const code = await exited;
    clearTimeout(deadline);
    assert.ok(!late, `the window did not finish in ${DEADLINE_MS / 1000} s; stderr:\n${stderr.slice(-2000)}`);
    assert.ok(stdout.includes('SCALPEL-WINDOW '), `the window did not finish its steps; stderr:\n${stderr.slice(-2000)}`);
    assert.equal(code, 0, stderr.slice(-2000));
    // (The window: the FrogLight drawing a page, read most often, the one that lived through the run. The process
    // reader is said beside it, outside the budget.)
    const windows = [...seen.entries()].filter(([, w]) => !w.reader).sort((a, b) => b[1].reads.length - a[1].reads.length);
    assert.ok(windows.length >= 1, 'no FrogLight window found below scalpel');
    const [pid, window] = windows[0];
    for (const [readerPid, r] of [...seen.entries()].filter(([, w]) => w.reader)) {
      process.stdout.write(`scalpel budget: process reader ${readerPid}: peak ${(r.peak / MB).toFixed(1)} MB (not counted)\n`);
    }
    const peak = window.peak / MB;
    const last = window.reads[window.reads.length - 1] / MB;
    process.stdout.write(`scalpel budget: window ${pid}: peak ${peak.toFixed(1)} MB, last read ${last.toFixed(1)} MB, ${window.reads.length} reads; budget ${BUDGET_MB} MB\n`);
    assert.ok(window.reads.length >= 20, `the window was read ${window.reads.length} times only`);
    assert.ok(peak <= BUDGET_MB, `scalpel's window peaked at ${peak.toFixed(1)} MB of private bytes, over its budget of ${BUDGET_MB} MB`);
  } finally {
    clearTimeout(deadline);
    if (child.exitCode === null && child.signalCode === null) await killTree(child.pid);
  }
});
