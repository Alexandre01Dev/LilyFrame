'use strict';
// What scalpel reads of the machine's processes on Windows and Linux, where macOS's ps -E, footprint, osascript and lsof
// are not: the same tables and figures, so that the rest of scalpel (its trees, roles, samples, interface) reads them
// unchanged. macOS keeps its own tools (tools/scalpel.cjs, scalpel-ui.cjs, scalpel-hardware.cjs); nothing here runs there.
//
//   Windows  one reader kept open, hidden (a request a line, its answer ended by a marker): FrogLight's own
//            (`froglight --scalpel-proc`, native/froglight/src/proc_server.rs: the process table in 10 to 15 ms, 10 to
//            11 MB of private bytes) when a FrogLight that has it is found, else a PowerShell (the table in about 0.15 s,
//            the GPU's memory in 0.02 s, against 0.7 s and 3 s for a PowerShell started for each, but 100 to 125 MB of
//            private bytes for as long as scalpel runs, more than the scalpel window and its page together). The same
//            answers from both: Win32_Process's fields (pid, parent, command line, working set, private bytes, CPU
//            time, threads), the GPU Process Memory counters (dedicated and shared, by pid), a process's modules (the
//            JS bridge mapped). SCALPEL_PROC=powershell takes the PowerShell whatever is found.
//            A command line is said as ps says one: the program's path with forward slashes and without its .exe, its
//            arguments after it, without quotes (C:/Program Files/Microsoft VS Code/Code --type=renderer …). A parent
//            started after its child is another process that took a dead parent's pid: the child has none. Another
//            process's environment is not read: no heap folder, no VS Code utility named by its entry point.
//   Linux    /proc: stat, status, cmdline and environ for the table; smaps for the footprint (private dirty pages and
//            swap, mapping by mapping: the heap, named anonymous mappings, stacks, libraries' data, mapped files, the
//            GPU driver's), status's VmPTE for page tables; the DRM clients' fdinfo for the GPU's memory; io for the
//            disk; maps for the JS bridge.
//
// The footprint (Windows): private bytes, what the process committed, plus the GPU memory it holds, dedicated and
// shared, each a category of its own; the GPU's part is those two (what the list says apart from the RAM).
// CPU: the time a process used since the last read, as ps's %CPU on macOS (100 is one core); at the first read, its
// average since it started.

const { spawn } = require('node:child_process');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { systemCommand, commandDirs } = require('../lib/system-command.cjs');

const supported = process.platform === 'win32' || process.platform === 'linux';

// ---- Windows: one PowerShell, kept open ----

/** The PowerShell's loop: each request "<id> <verb> <argument>", its answer ended by "<<end id>>". */
const PS_LOOP = String.raw`
$ErrorActionPreference = 'SilentlyContinue'
[Console]::OutputEncoding = New-Object System.Text.UTF8Encoding $false
$out = [Console]::Out
function Frog-Processes {
  $sb = New-Object System.Text.StringBuilder
  foreach ($x in Get-CimInstance Win32_Process -Property ProcessId,ParentProcessId,CommandLine,Name,ExecutablePath,WorkingSetSize,PrivatePageCount,CreationDate,KernelModeTime,UserModeTime,ThreadCount) {
    if ($x.ProcessId -ne $PID -and $x.ParentProcessId -ne $PID) {
      $created = 0
      if ($x.CreationDate) { $created = $x.CreationDate.ToFileTimeUtc() }
      $cmd = ([string]$x.CommandLine) -replace '[\t\r\n]', ' '
      $cpu = [uint64]$x.KernelModeTime + [uint64]$x.UserModeTime
      [void]$sb.Append($x.ProcessId).Append("` + '`t' + String.raw`").Append($x.ParentProcessId).Append("` + '`t' + String.raw`").Append($created).Append("` + '`t' + String.raw`").Append($cpu).Append("` + '`t' + String.raw`").Append([uint64]$x.WorkingSetSize).Append("` + '`t' + String.raw`").Append([uint64]$x.PrivatePageCount).Append("` + '`t' + String.raw`").Append($x.ThreadCount).Append("` + '`t' + String.raw`").Append($x.Name).Append("` + '`t' + String.raw`").Append($x.ExecutablePath).Append("` + '`t' + String.raw`").Append($cmd).Append("` + '`n' + String.raw`")
    }
  }
  $out.Write($sb.ToString())
}
function Frog-Gpu {
  foreach ($g in Get-CimInstance Win32_PerfRawData_GPUPerformanceCounters_GPUProcessMemory) {
    if ($g.Name -match '^pid_(\d+)_') { $out.WriteLine($Matches[1] + ' ' + $g.DedicatedUsage + ' ' + $g.SharedUsage) }
  }
}
function Frog-Modules($list) {
  foreach ($id in ($list -split ',')) {
    $p = Get-Process -Id ([int]$id)
    if ($p) { foreach ($m in $p.Modules) { if ($m.ModuleName -match '^(lib)?lilyframe_jsbridge') { $out.WriteLine('p' + $id); $out.WriteLine('n' + $m.FileName) } } }
  }
}
function Frog-Engines {
  foreach ($e in Get-CimInstance Win32_PerfRawData_GPUPerformanceCounters_GPUEngine) {
    if ($e.Name -match '^pid_(\d+)_.*_engtype_3D$' -and $e.RunningTime) { $out.WriteLine($Matches[1] + ' ' + $e.RunningTime) }
  }
}
function Frog-Machine {
  foreach ($v in Get-CimInstance Win32_VideoController) { if ($v.Name -and ([string]$v.PNPDeviceID).StartsWith('PCI\')) { $out.WriteLine('gpu ' + $v.Name) } }
}
while ($null -ne ($line = [Console]::In.ReadLine())) {
  $parts = $line -split ' ', 3
  try {
    if ($parts[1] -eq 'processes') { Frog-Processes }
    elseif ($parts[1] -eq 'gpu') { Frog-Gpu }
    elseif ($parts[1] -eq 'modules') { Frog-Modules $parts[2] }
    elseif ($parts[1] -eq 'machine') { Frog-Machine }
    elseif ($parts[1] -eq 'engines') { Frog-Engines }
  } catch {}
  $out.WriteLine('<<end ' + $parts[0] + '>>')
  $out.Flush()
}
`;

/** How long a request may take before the reader is taken as stuck (stopped, started again at the next). */
const PS_TIMEOUT = 20000;

/**
 * The FrogLight whose `--scalpel-proc` reads the processes (lib/froglight.cjs's: UNBOUND_ELECTRON_FROGLIGHT, the
 * package's, this checkout's build), or null for the PowerShell (SCALPEL_PROC=powershell, or no FrogLight).
 */
function nativeReader() {
  if (process.env.SCALPEL_PROC === 'powershell') return null;
  try {
    return require('../lib/froglight.cjs').froglightPath();
  } catch {
    return null;
  }
}

/**
 * The reader kept open: FrogLight's when there is one, else the PowerShell. A FrogLight that ends without having
 * answered anything (one built before --scalpel-proc: it says its usage and ends) gives way to the PowerShell, which
 * is asked again what was waiting.
 */
class Reader {
  constructor(native = nativeReader()) {
    this.native = native;
    this.child = null;
    this.pending = [];
    this.text = '';
    this.next = 1;
    this.answered = false;
  }

  /** Which reader runs: 'froglight', 'powershell', or null before the first request. */
  get kind() {
    return this.child ? (this.childNative ? 'froglight' : 'powershell') : null;
  }

  start() {
    const native = this.native;
    let child;
    if (native) {
      child = spawn(native, ['--scalpel-proc'], { windowsHide: true, stdio: ['pipe', 'pipe', 'ignore'] });
    } else {
      const encoded = Buffer.from(PS_LOOP, 'utf16le').toString('base64');
      // (Never through PATH: Windows' own PowerShell, its usual place when not found, which then fails as a missing one.)
      const powershell = systemCommand('powershell.exe') || path.win32.join(commandDirs('win32')[1], 'powershell.exe');
      child = spawn(powershell, ['-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-EncodedCommand', encoded], { windowsHide: true, stdio: ['pipe', 'pipe', 'ignore'] });
    }
    this.child = child;
    this.childNative = Boolean(native);
    this.answered = false;
    this.text = '';
    child.stdout.setEncoding('utf8');
    child.stdout.on('data', (chunk) => this.received(chunk));
    const gone = () => {
      if (this.child !== child) return;
      this.child = null;
      if (native && !this.answered) {
        // (A FrogLight without the reader, or none that starts: the PowerShell from now on, asked what waits.)
        this.native = null;
        const waiting = this.pending.filter((p) => p.request);
        if (waiting.length) {
          this.start();
          for (const p of waiting) this.send(p.request);
          this.hold();
        }
        return;
      }
      for (const p of this.pending.splice(0)) p.done('');
    };
    child.on('exit', gone);
    child.on('error', gone);
    child.stdin.on('error', () => {});
  }

  send(request) {
    try {
      this.child.stdin.write(request);
      return true;
    } catch {
      return false;
    }
  }

  received(chunk) {
    this.answered = true;
    this.text += chunk;
    for (let m = this.text.match(/^<<end (\d+)>>\r?$/m); m; m = this.text.match(/^<<end (\d+)>>\r?$/m)) {
      const answer = this.text.slice(0, m.index);
      this.text = this.text.slice(m.index + m[0].length).replace(/^\n/, '');
      const at = this.pending.findIndex((p) => p.id === Number(m[1]));
      // (An answer to a request given up on, late: nothing waits for it.)
      if (at >= 0) this.pending.splice(at, 1)[0].done(answer);
    }
    this.hold();
  }

  /** The reader keeps this process alive only while a request waits for it. */
  hold() {
    if (!this.child) return;
    const on = this.pending.length > 0;
    for (const handle of [this.child, this.child.stdin, this.child.stdout]) if (handle && typeof handle[on ? 'ref' : 'unref'] === 'function') handle[on ? 'ref' : 'unref']();
  }

  ask(verb, argument = '') {
    return new Promise((resolve) => {
      if (!this.child) this.start();
      const id = this.next++;
      const timer = setTimeout(() => {
        const at = this.pending.findIndex((p) => p.id === id);
        if (at < 0) return;
        this.pending.splice(at, 1);
        resolve('');
        if (this.child) this.child.kill();
      }, PS_TIMEOUT);
      timer.unref();
      const request = `${id} ${verb} ${argument}\n`;
      this.pending.push({
        id,
        request,
        done: (text) => {
          clearTimeout(timer);
          resolve(text);
        },
      });
      this.hold();
      if (!this.send(request)) resolve('');
    });
  }
}

let reader = null;
const ask = (verb, argument) => (reader || (reader = new Reader())).ask(verb, argument);
/** Which reader answers (for the tests and the window's figures): 'froglight', 'powershell', or null before any. */
const readerKind = () => (reader ? reader.kind : null);

/** A FILETIME (100 ns since 1601) in ms since 1970; 0 for none. */
const fileTimeMs = (ft) => (ft > 0 ? ft / 10000 - 11644473600000 : 0);

/**
 * A Windows command line as ps would say it: the program's path (the \\?\ prefix dropped) with forward slashes and
 * without .exe, then its arguments, their backslashes forward and their quotes gone; the executable's path, else its
 * name, for a process whose command line Windows does not give (another user's, a protected one).
 */
function windowsCommand(line, exe = '', name = '') {
  let text = String(line || '').trim();
  if (!text) text = exe ? `"${exe}"` : name ? `"${name}"` : '';
  let program;
  let rest;
  if (text.startsWith('"')) {
    const end = text.indexOf('"', 1);
    program = end < 0 ? text.slice(1) : text.slice(1, end);
    rest = end < 0 ? '' : text.slice(end + 1);
  } else {
    const m = text.match(/^(\S*)([\s\S]*)$/);
    program = m[1];
    rest = m[2];
  }
  const plain = (s) => s.replace(/\\\\\?\\/g, '').replace(/\\/g, '/');
  program = plain(program).replace(/\.exe$/i, '');
  rest = plain(rest.replace(/"/g, '')).replace(/\s+/g, ' ').trim();
  return rest ? `${program} ${rest}` : program;
}

/**
 * The reader's process table (Frog-Processes, proc_server.rs's processes: pid, parent, creation FILETIME, CPU in
 * 100 ns, working set, private bytes, threads, name, executable, command line, tab-separated) as rows: { pid, ppid,
 * created (ms), cpuNs, rss,
 * private, threads, name, command }. A parent created after its child took a dead parent's pid: the child has none.
 */
function parseWindowsProcesses(text) {
  const rows = [];
  for (const line of String(text || '').split(/\r?\n/)) {
    const f = line.split('\t');
    // (Pid 0 is the System Idle Process: the idle cores' time, no process.)
    if (f.length < 10 || !/^\d+$/.test(f[0]) || f[0] === '0') continue;
    rows.push({
      pid: Number(f[0]),
      ppid: Number(f[1]),
      created: fileTimeMs(Number(f[2])),
      cpuNs: Number(f[3]) * 100,
      rss: Number(f[4]),
      private: Number(f[5]),
      threads: Number(f[6]) || null,
      name: f[7],
      command: windowsCommand(f.slice(9).join(' '), f[8], f[7]),
    });
  }
  const byPid = new Map(rows.map((r) => [r.pid, r]));
  for (const r of rows) {
    const parent = byPid.get(r.ppid);
    if (r.ppid === r.pid || (parent && parent.created && r.created && parent.created > r.created)) r.ppid = 0;
  }
  return rows;
}

/** Frog-Gpu's lines ("pid dedicated shared", one per adapter and segment) summed by pid: { dedicated, shared }. */
function parseWindowsGpu(text) {
  const byPid = new Map();
  for (const line of String(text || '').split(/\r?\n/)) {
    const m = line.trim().match(/^(\d+) (\d+) (\d+)$/);
    if (!m) continue;
    const g = byPid.get(Number(m[1])) || { dedicated: 0, shared: 0 };
    g.dedicated += Number(m[2]);
    g.shared += Number(m[3]);
    byPid.set(Number(m[1]), g);
  }
  return byPid;
}

// ---- Linux: /proc ----

let procRoot = '/proc';
/** Where /proc is read from (a copy of one, for the tests). */
function setProcRoot(root) {
  procRoot = root;
}

const readText = (...parts) => {
  try {
    return fs.readFileSync(path.join(procRoot, ...parts.map(String)), 'utf8');
  } catch {
    return null;
  }
};

/** The kernel's clock ticks per second (USER_HZ: 100 wherever Linux runs for a desktop). */
const TICKS = 100;

/** When the machine started, in ms since 1970 (/proc/stat's btime). */
function bootMs() {
  const m = (readText('stat') || '').match(/^btime (\d+)$/m);
  return m ? Number(m[1]) * 1000 : 0;
}

/**
 * /proc's processes as rows (as parseWindowsProcesses's): stat for the parent, CPU time and start, status for the
 * resident memory and threads, cmdline for the command (the kernel's threads left out); `environments`
 * true: each with its environment, as ps -E gives it ("KEY=value", space-separated).
 */
function linuxProcesses({ environments = false } = {}) {
  const boot = bootMs();
  let names = [];
  try {
    names = fs.readdirSync(procRoot).filter((n) => /^\d+$/.test(n));
  } catch {
    return [];
  }
  const rows = [];
  for (const n of names) {
    const stat = readText(n, 'stat');
    if (!stat) continue;
    // (The command's name, in parentheses, may hold spaces and parentheses: the fields start after its last one.)
    const close = stat.lastIndexOf(')');
    const name = stat.slice(stat.indexOf('(') + 1, close);
    const f = stat.slice(close + 2).split(' ');
    const ppid = Number(f[1]);
    const pid = Number(n);
    // (The kernel's threads by their flags' PF_KTHREAD: pid 2 is not kthreadd everywhere, WSL's is its init.)
    if (Number(f[6]) & 0x200000) continue;
    const status = readText(n, 'status') || '';
    const kb = (key) => {
      const m = status.match(new RegExp(`^${key}:\\s+(\\d+)`, 'm'));
      return m ? Number(m[1]) : null;
    };
    const argv = (readText(n, 'cmdline') || '').split('\0');
    while (argv.length && argv[argv.length - 1] === '') argv.pop();
    const row = {
      pid,
      ppid,
      created: boot + (Number(f[19]) * 1000) / TICKS,
      cpuNs: ((Number(f[11]) + Number(f[12])) * 1e9) / TICKS,
      rss: (kb('VmRSS') || 0) * 1024,
      private: null,
      threads: kb('Threads'),
      name,
      command: argv.length ? argv.join(' ').replace(/\s+/g, ' ').trim() : `[${name}]`,
    };
    if (environments) {
      const env = (readText(n, 'environ') || '').split('\0').filter((e) => /^[^=\s]+=/.test(e));
      row.environment = env.join(' ');
    }
    rows.push(row);
  }
  return rows.sort((a, b) => a.pid - b.pid);
}

/** A mapping of smaps, by its name: the footprint category its dirty pages are counted in (null: none, [vdso]…). */
function linuxCategory(name, executable) {
  if (name === '[heap]') return 'malloc heap';
  if (name === '[stack]' || /^\[stack:\d+\]$/.test(name)) return 'Stack';
  if (/^\[(vdso|vvar|vvar_vclock|vsyscall|uprobes)\]$/.test(name)) return null;
  const anon = name.match(/^\[anon(?:_shmem)?:(.*)\]$/);
  if (anon) {
    if (/partition_?alloc/i.test(anon[1])) return 'PartitionAlloc';
    if (/malloc|jemalloc|tcmalloc|scudo/i.test(anon[1])) return 'malloc arena';
    if (/\bv8\b|v8[:_ ]|\bjs\b/i.test(anon[1])) return 'V8 heap';
    if (/stack/i.test(anon[1])) return 'Stack';
    return `anon: ${anon[1]}`.slice(0, 48);
  }
  if (name === '') return 'anonymous';
  if (/^\/dev\/(dri|nvidia|kfd|mali|kgsl|accel)|^anon_inode:(drm|i915|amdgpu|dmabuf)|^\/dmabuf/.test(name)) return 'graphics (GPU driver)';
  if (/^\/memfd:|^\/SYSV|^\/dev\/shm\//.test(name)) return 'shared memory';
  if (name.startsWith('/')) return executable.has(name) || /\.so(\.\d+)*( \(deleted\))?$/.test(name) ? 'library data' : 'mapped file';
  return name.startsWith('[') ? `${name}` : 'mapped file';
}

/**
 * A process's footprint from its smaps (and its status's VmPTE): each mapping's private dirty pages and swap (its
 * proportional share where the kernel gives SwapPss), counted by category, as parseFootprint's processes are:
 * { name, pid, footprint, categories: [{ category, dirty, clean, reclaimable, regions }] }.
 */
function parseSmaps(text, { pid = 0, name = '', status = '' } = {}) {
  const lines = String(text || '').split(/\r?\n/);
  const head =/^([0-9a-f]+)-([0-9a-f]+)\s+(\S{4})\s+\S+\s+\S+\s+\d+\s*(.*)$/;
  // (A file mapped executable somewhere is a binary: its written pages are its data, wherever they are.)
  const executable = new Set();
  for (const line of lines) {
    const m = line.match(head);
    if (m && m[3][2] === 'x' && m[4].startsWith('/')) executable.add(m[4]);
  }
  const byCategory = new Map();
  let current = null;
  const flush = () => {
    if (!current || current.category === null) return;
    const swap = current.swapPss !== null ? current.swapPss : current.swap;
    const dirty = current.dirty + swap;
    const c = byCategory.get(current.category) || { category: current.category, dirty: 0, clean: 0, reclaimable: 0, regions: 0 };
    c.dirty += dirty;
    c.clean += current.clean;
    c.regions += 1;
    byCategory.set(current.category, c);
  };
  for (const line of lines) {
    const m = line.match(head);
    if (m) {
      flush();
      current = { category: linuxCategory(m[4].trim(), executable), dirty: 0, clean: 0, swap: 0, swapPss: null };
      continue;
    }
    const v = line.match(/^(\w+):\s+(\d+) kB$/);
    if (!current || !v) continue;
    const bytes = Number(v[2]) * 1024;
    if (v[1] === 'Private_Dirty') current.dirty = bytes;
    else if (v[1] === 'Private_Clean') current.clean = bytes;
    else if (v[1] === 'Swap') current.swap = bytes;
    else if (v[1] === 'SwapPss') current.swapPss = bytes;
  }
  flush();
  const pte = String(status || '').match(/^VmPTE:\s+(\d+) kB\r?$/m);
  if (pte && Number(pte[1])) byCategory.set('page table', { category: 'page table', dirty: Number(pte[1]) * 1024, clean: 0, reclaimable: 0, regions: 0 });
  const categories = [...byCategory.values()].filter((c) => c.dirty > 0).sort((a, b) => b.dirty - a.dirty);
  return { name, pid, footprint: categories.reduce((s, c) => s + c.dirty, 0), categories };
}

/**
 * The GPU memory a process's DRM clients hold (their fdinfo; each client once, however many descriptors share it):
 * { dedicated (VRAM, the device's own), shared (the system's RAM mapped for the GPU: GTT, system), bytes; busyNs the
 * time its drawing engine ran for it (drm-engine-gfx, -render, -gpu, -fragment: ns), null where the driver says none }.
 */
function parseDrmFdinfo(texts) {
  const seen = new Set();
  let dedicated = 0;
  let shared = 0;
  let busyNs = null;
  const bytesOf = (n, unit) => Number(n) * ({ '': 1, KiB: 1024, MiB: 1048576, GiB: 1073741824 }[unit || ''] || 1);
  for (const text of texts) {
    const client = String(text).match(/^drm-client-id:\s+(\d+)$/m);
    if (!client) continue;
    const driver = (String(text).match(/^drm-driver:\s+(\S+)$/m) || [])[1] || '';
    const key = `${driver} ${(String(text).match(/^drm-pdev:\s+(\S+)$/m) || [])[1] || ''} ${client[1]}`;
    if (seen.has(key)) continue;
    seen.add(key);
    // (drm-total-<region> where the driver gives it (the newer common keys), else amdgpu's drm-memory-<region>.)
    const regions = new Map();
    for (const m of String(text).matchAll(/^drm-(total|memory)-([\w-]+):\s+(\d+)\s*(KiB|MiB|GiB)?$/gm)) {
      const region = m[2];
      if (m[1] === 'total' || !regions.has(region)) regions.set(region, { kind: m[1], bytes: bytesOf(m[3], m[4]) });
    }
    for (const [region, { bytes }] of regions) {
      if (/^(vram|local)\d*$/.test(region)) dedicated += bytes;
      else if (/^(gtt|system|stolen-system|shared)\d*$/.test(region)) shared += bytes;
    }
    for (const m of String(text).matchAll(/^drm-engine-(gfx|render|gpu|3d|fragment):\s+(\d+) ns$/gm)) busyNs = (busyNs || 0) + Number(m[2]);
  }
  return { dedicated, shared, busyNs };
}

function linuxGpuOf(pid) {
  let fds = [];
  try {
    fds = fs.readdirSync(path.join(procRoot, String(pid), 'fdinfo'));
  } catch {
    return { dedicated: 0, shared: 0 };
  }
  const texts = [];
  for (const fd of fds) {
    const t = readText(pid, 'fdinfo', fd);
    if (t && t.includes('drm-client-id')) texts.push(t);
  }
  return parseDrmFdinfo(texts);
}

// ---- both ----

/** The processes now, read once for every caller within half a second (the list asks the table and CPU together). */
let cached = null;
function processes({ environments = false } = {}) {
  const now = Date.now();
  // (Windows gives no environment: a table read without one is as good.)
  if (process.platform === 'win32') environments = false;
  if (cached && now - cached.at < 500 && (!environments || cached.environments)) return cached.rows;
  const rows = process.platform === 'win32' ? ask('processes').then(parseWindowsProcesses) : Promise.resolve(linuxProcesses({ environments }));
  cached = { at: now, environments, rows };
  return rows;
}

/** The last CPU time read of each process (by pid, with its start, so that a pid taken again starts afresh). */
const lastCpu = new Map();

/**
 * Each row's CPU, ps's %CPU (100 is one core): its CPU time since the last read over the time passed; at its first
 * read, over its life.
 */
function cpuShares(rows, now = Date.now()) {
  const out = new Map();
  for (const r of rows) {
    const last = lastCpu.get(r.pid);
    let share;
    if (last && last.created === r.created && now > last.at) share = ((r.cpuNs - last.cpuNs) / 1e6 / (now - last.at)) * 100;
    else share = r.created && now > r.created ? (r.cpuNs / 1e6 / (now - r.created)) * 100 : 0;
    out.set(r.pid, Math.max(0, share));
    lastCpu.set(r.pid, { cpuNs: r.cpuNs, created: r.created, at: now });
  }
  return out;
}

/**
 * A ps table of the processes now: `columns` 'tree' (`pid ppid command`, ps -axww -o pid=,ppid=,command=), 'rss'
 * (`pid ppid rss command`, rss in KB) or 'environments' (as 'tree', each command followed by its environment, ps -E's;
 * Linux only, Windows giving none).
 */
async function table(columns = 'tree') {
  const rows = await processes({ environments: columns === 'environments' });
  return rows
    .map((r) => {
      if (columns === 'rss') return `${r.pid} ${r.ppid} ${Math.round(r.rss / 1024)} ${r.command}`;
      if (columns === 'environments' && r.environment) return `${r.pid} ${r.ppid} ${r.command} ${r.environment}`;
      return `${r.pid} ${r.ppid} ${r.command}`;
    })
    .join('\n');
}

/** `pid %cpu` lines, ps -axo pid=,%cpu='s. */
async function cpu() {
  const shares = cpuShares(await processes());
  return [...shares].map(([pid, share]) => `${pid} ${share.toFixed(1)}`).join('\n');
}

/** Whether a process is running (one of another user's included). */
function running(pid) {
  try {
    process.kill(pid, 0);
    return true;
  } catch (error) {
    return Boolean(error && error.code === 'EPERM');
  }
}

/** The GPU memory of these processes, by pid: { dedicated, shared }, bytes. */
async function gpuOf(pids) {
  if (process.platform === 'win32') {
    const all = parseWindowsGpu(await ask('gpu'));
    return new Map(pids.map((pid) => [pid, all.get(pid) || { dedicated: 0, shared: 0 }]));
  }
  return new Map(pids.map((pid) => [pid, linuxGpuOf(pid)]));
}

/** The categories the GPU's memory is said in, in a footprint (scalpel.GROUPS' graphics, scalpel-hardware's VRAM). */
const GPU_DEDICATED = 'GPU dedicated memory';
const GPU_SHARED = 'GPU shared memory';

function withGpu(p, g) {
  if (!g) return p;
  const categories = [...p.categories];
  if (g.dedicated > 0) categories.push({ category: GPU_DEDICATED, dirty: g.dedicated, clean: 0, reclaimable: 0, regions: 0 });
  if (g.shared > 0) categories.push({ category: GPU_SHARED, dirty: g.shared, clean: 0, reclaimable: 0, regions: 0 });
  categories.sort((a, b) => b.dirty - a.dirty);
  return { ...p, footprint: categories.reduce((s, c) => s + c.dirty, 0), categories };
}

/**
 * The footprints of these processes, as parseFootprint's (by pid): { name, pid, footprint, categories }. Windows: the
 * private bytes and the GPU's memory; Linux: smaps' categories and the GPU's dedicated memory (its shared part is the
 * process's own pages, already in them). A process gone, or one whose memory cannot be read, is left out.
 */
async function footprints(pids) {
  const out = new Map();
  if (!pids.length) return out;
  if (process.platform === 'win32') {
    const [rows, gpu] = await Promise.all([processes(), gpuOf(pids)]);
    const byPid = new Map(rows.map((r) => [r.pid, r]));
    for (const pid of pids) {
      const r = byPid.get(pid);
      if (!r) continue;
      const base = { name: r.name, pid, footprint: r.private, categories: [{ category: 'private memory', dirty: r.private, clean: 0, reclaimable: 0, regions: 0 }] };
      out.set(pid, withGpu(base, gpu.get(pid)));
    }
    return out;
  }
  for (const pid of pids) {
    const smaps = readText(pid, 'smaps');
    if (smaps === null || smaps === '') continue;
    const status = readText(pid, 'status') || '';
    const name = (status.match(/^Name:\s+(.*)$/m) || [])[1] || '';
    const g = linuxGpuOf(pid);
    out.set(pid, withGpu(parseSmaps(smaps, { pid, name, status }), { dedicated: g.dedicated, shared: 0 }));
  }
  return out;
}

/**
 * The trees' memory for the list (scalpel-ui's readMemory): `footprint` every process's, `gpu` what of it is the GPU's
 * in `gpuPids`, bytes by pid. Linux reads smaps_rollup for the whole figure (cheaper than smaps).
 */
async function memory(pids, gpuPids) {
  const footprint = {};
  const gpu = {};
  if (!pids.length) return { footprint, gpu };
  if (process.platform === 'win32') {
    const [rows, g] = await Promise.all([processes(), gpuOf(pids)]);
    const wanted = new Set(pids);
    for (const r of rows) {
      if (!wanted.has(r.pid)) continue;
      const own = g.get(r.pid) || { dedicated: 0, shared: 0 };
      footprint[r.pid] = r.private + own.dedicated + own.shared;
    }
    for (const pid of gpuPids) {
      const own = g.get(pid);
      if (footprint[pid] !== undefined && own) gpu[pid] = own.dedicated + own.shared;
    }
    return { footprint, gpu };
  }
  for (const pid of pids) {
    const rollup = readText(pid, 'smaps_rollup');
    if (!rollup) continue;
    const kb = (key) => Number((rollup.match(new RegExp(`^${key}:\\s+(\\d+) kB$`, 'm')) || [])[1] || 0) * 1024;
    const swap = /^SwapPss:/m.test(rollup) ? kb('SwapPss') : kb('Swap');
    footprint[pid] = kb('Private_Dirty') + swap;
  }
  for (const pid of gpuPids) {
    if (footprint[pid] === undefined) continue;
    const g = linuxGpuOf(pid);
    footprint[pid] += g.dedicated;
    gpu[pid] = g.dedicated;
  }
  return { footprint, gpu };
}

/** Which of these processes map the JS bridge, as lsof -Fpn says it ("p<pid>", then "n<path>"). */
async function bridgeText(pids) {
  if (!pids.length) return '';
  if (process.platform === 'win32') return ask('modules', pids.join(','));
  const lines = [];
  for (const pid of pids) {
    const maps = readText(pid, 'maps') || '';
    const m = maps.match(/\s(\/\S*(lib)?lilyframe_jsbridge(_[a-z0-9]+)?\.so)$/m);
    if (m) lines.push(`p${pid}`, `n${m[1]}`);
  }
  return lines.join('\n');
}

/**
 * The hardware counters of these processes, as scalpel-hardware's parseCounters gives them: CPU time and threads
 * (Windows and Linux), the disk's bytes (Linux, the user's own processes); the rest null.
 */
async function counters(pids) {
  const byPid = new Map();
  const wanted = new Set(pids);
  const rows = (await processes()).filter((r) => wanted.has(r.pid));
  for (const r of rows) {
    const c = { cpuNs: r.cpuNs, cpuPNs: null, wakeups: null, pageins: null, footprint: null, diskRead: null, diskWritten: null, instructions: null, cycles: null, energyNj: null, energyPNj: null, neural: null, threads: r.threads, running: null };
    if (process.platform === 'linux') {
      const io = readText(r.pid, 'io');
      const n = (key) => {
        const m = (io || '').match(new RegExp(`^${key}:\\s+(\\d+)$`, 'm'));
        return m ? Number(m[1]) : null;
      };
      c.diskRead = n('read_bytes');
      c.diskWritten = n('write_bytes');
    }
    byPid.set(r.pid, c);
  }
  return { timebase: { numer: 1, denom: 1 }, byPid };
}

/**
 * The time the GPU's drawing engine ran for each of these processes, in ns, since it started, by pid, as
 * scalpel-hardware's parseGpu gives it (a process that never drew is left out): Windows' GPU Engine counters (the 3D
 * engines' running time), Linux's DRM fdinfo (busyNs).
 */
async function gpuTime(pids) {
  const byPid = new Map();
  if (!pids.length) return byPid;
  const wanted = new Set(pids);
  if (process.platform === 'win32') {
    for (const line of String(await ask('engines')).split(/\r?\n/)) {
      const m = line.trim().match(/^(\d+) (\d+)$/);
      if (m && wanted.has(Number(m[1]))) byPid.set(Number(m[1]), (byPid.get(Number(m[1])) || 0) + Number(m[2]) * 100);
    }
    return byPid;
  }
  for (const pid of pids) {
    const g = linuxGpuOf(pid);
    if (g.busyNs !== null) byPid.set(pid, g.busyNs);
  }
  return byPid;
}

let machineOnce = null;
/** The machine, read once, as scalpel-hardware's parseMachine gives it: its CPU and cores, its memory, its GPU. */
function machine() {
  if (!machineOnce) {
    const cpus = os.cpus();
    const base = { cpu: cpus.length ? cpus[0].model.trim() : null, cores: cpus.length || null, performance: null, efficiency: null, memory: os.totalmem(), gpu: null, gpuCores: null };
    machineOnce =
      process.platform === 'win32'
        ? ask('machine').then((text) => {
            const names = [...String(text).matchAll(/^gpu (.+?)\r?$/gm)].map((m) => m[1].replace(/\s+/g, ' ').trim());
            return { ...base, gpu: names.length ? names.join(' + ') : null };
          })
        : Promise.resolve(base);
  }
  return machineOnce;
}

/** Whether an executable's folder is an Electron app's (its resources hold the app, or Electron's own default app). */
function electronFolder(folder) {
  const resources = path.join(folder, 'resources');
  return ['app.asar', 'app', 'default_app.asar', 'electron.asar'].some((n) => fs.existsSync(path.join(resources, n)));
}

module.exports = {
  supported,
  table,
  cpu,
  running,
  footprints,
  memory,
  bridgeText,
  counters,
  gpuTime,
  machine,
  electronFolder,
  GPU_DEDICATED,
  GPU_SHARED,
  // (For the tests.)
  windowsCommand,
  parseWindowsProcesses,
  parseWindowsGpu,
  parseSmaps,
  parseDrmFdinfo,
  linuxProcesses,
  linuxCategory,
  cpuShares,
  setProcRoot,
  readerKind,
  Reader,
};
