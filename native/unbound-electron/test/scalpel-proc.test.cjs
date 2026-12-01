'use strict';
// scalpel on Windows and Linux (tools/scalpel-proc.cjs): the PowerShell's process table and GPU counters read as ps and
// footprint would say them, /proc's processes, smaps' categories and the DRM clients' memory, the CPU's shares; then
// the trees found in such a table; then once live on this process, on the platform the tests run on. The Linux texts
// are /proc's as WSL's Debian gave them (a `sleep`), cut down; the DRM ones as amdgpu and i915 write them.

const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const proc = require('../tools/scalpel-proc.cjs');
const ui = require('../tools/scalpel-ui.cjs');

const KB = 1024;

// ---- Windows ----

test('a Windows command line as ps says it: the program without .exe, forward slashes, no quotes; the path, else the name, where none is given', () => {
  assert.equal(proc.windowsCommand('"C:\\Users\\a\\AppData\\Local\\Discord\\app-1.0.9\\Discord.exe" --type=renderer --lang=fr'), 'C:/Users/a/AppData/Local/Discord/app-1.0.9/Discord --type=renderer --lang=fr');
  assert.equal(proc.windowsCommand('C:\\tools\\froglight.exe --site "C:\\sites\\my site" --page index.html'), 'C:/tools/froglight --site C:/sites/my site --page index.html');
  assert.equal(proc.windowsCommand('\\\\?\\C:\\Windows\\system32\\conhost.exe 0x4'), 'C:/Windows/system32/conhost 0x4');
  assert.equal(proc.windowsCommand('', 'C:\\Program Files\\App\\App.exe', 'App.exe'), 'C:/Program Files/App/App', 'its path');
  assert.equal(proc.windowsCommand('', '', 'System'), 'System', 'its name');
});

test("the PowerShell's process table: pid 0 left out, CPU in ns, a parent that started after its child is no parent", () => {
  // (pid, ppid, created FILETIME, CPU in 100 ns, working set, private bytes, threads, name, executable, command line)
  const ft = (ms) => (ms + 11644473600000) * 10000;
  const rows = proc.parseWindowsProcesses(
    [
      ['0', '0', '0', '99999999', '8192', '0', '16', 'System Idle Process', '', ''],
      ['4', '0', ft(1000), '5000000', '1048576', '204800', '200', 'System', '', ''],
      ['500', '4', ft(2000), '30000000', String(300 * 1048576), String(250 * 1048576), '37', 'froglight.exe', 'C:\\f\\froglight.exe', '"C:\\f\\froglight.exe" --site C:\\s'],
      // (Its parent's pid, 900, now another process's, started after it.)
      ['600', '900', ft(3000), '0', '4096', '4096', '1', 'orphan.exe', '', ''],
      ['900', '4', ft(9000), '0', '4096', '4096', '1', 'later.exe', '', 'later.exe --x'],
      ['bad line'],
    ]
      .map((f) => f.join('\t'))
      .join('\r\n'),
  );
  assert.deepEqual(
    rows.map((r) => [r.pid, r.ppid, r.command]),
    [
      [4, 0, 'System'],
      [500, 4, 'C:/f/froglight --site C:/s'],
      [600, 0, 'orphan'],
      [900, 4, 'later --x'],
    ],
  );
  const f = rows[1];
  assert.equal(f.cpuNs, 3e9);
  assert.ok(Math.abs(f.created - 2000) < 1, 'its start, in ms since 1970');
  assert.equal(f.private, 250 * 1048576);
  assert.equal(f.threads, 37);
  assert.equal(f.name, 'froglight.exe');
});

test("the GPU's memory by process: each adapter's and segment's line summed", () => {
  const g = proc.parseWindowsGpu('500 1000 20\r\n500 24 0\r\n  7 0 4096\r\nnot a line\r\n');
  assert.deepEqual(g.get(500), { dedicated: 1024, shared: 20 });
  assert.deepEqual(g.get(7), { dedicated: 0, shared: 4096 });
  assert.equal(g.size, 2);
});

// ---- Linux ----

/** One smaps entry: its line, then the fields that count (in kB) and one that does not. */
const entry = (head, { dirty = 0, clean = 0, swap = 0, swapPss = null } = {}) =>
  [head, 'Size:                 16 kB', `Private_Clean:     ${clean} kB`, `Private_Dirty:     ${dirty} kB`, `Swap:     ${swap} kB`, ...(swapPss === null ? [] : [`SwapPss:     ${swapPss} kB`]), 'VmFlags: rd wr mr mw me ac sd '].join('\n');

/** `sleep 30`'s smaps on WSL's Debian, every region it had written. */
const SLEEP_SMAPS = [
  entry('6483faa9b000-6483faa9d000 r--p 00000000 08:50 468                        /usr/bin/sleep', { clean: 8 }),
  entry('6483faa9d000-6483faaa2000 r-xp 00002000 08:50 468                        /usr/bin/sleep', { clean: 20 }),
  entry('6483faaa5000-6483faaa6000 r--p 00009000 08:50 468                        /usr/bin/sleep', { dirty: 4 }),
  entry('6483faaa6000-6483faaa7000 rw-p 0000a000 08:50 468                        /usr/bin/sleep', { dirty: 4 }),
  entry('648402735000-648402756000 rw-p 00000000 00:00 0                          [heap]', { dirty: 16 }),
  entry('71e1dcc00000-71e1dceec000 r--p 00000000 08:50 2241                       /usr/lib/locale/locale-archive', { clean: 12 }),
  entry('71e1dd09a000-71e1dd09d000 rw-p 00000000 00:00 0 ', { dirty: 8 }),
  entry('71e1dd0c5000-71e1dd229000 r-xp 00028000 08:50 18387                      /usr/lib/x86_64-linux-gnu/libc.so.6'),
  entry('71e1dd27f000-71e1dd283000 r--p 001e1000 08:50 18387                      /usr/lib/x86_64-linux-gnu/libc.so.6', { dirty: 16 }),
  entry('71e1dd283000-71e1dd285000 rw-p 001e5000 08:50 18387                      /usr/lib/x86_64-linux-gnu/libc.so.6', { dirty: 8 }),
  entry('71e1dd285000-71e1dd292000 rw-p 00000000 00:00 0 ', { dirty: 20 }),
  entry('71e1dd296000-71e1dd298000 rw-p 00000000 00:00 0 ', { dirty: 4 }),
  entry('71e1dd299000-71e1dd2c1000 r-xp 00001000 08:50 18383                      /usr/lib/x86_64-linux-gnu/ld-linux-x86-64.so.2'),
  entry('71e1dd2cc000-71e1dd2ce000 r--p 00034000 08:50 18383                      /usr/lib/x86_64-linux-gnu/ld-linux-x86-64.so.2', { dirty: 8 }),
  entry('71e1dd2ce000-71e1dd2cf000 rw-p 00036000 08:50 18383                      /usr/lib/x86_64-linux-gnu/ld-linux-x86-64.so.2', { dirty: 4 }),
  entry('71e1dd2cf000-71e1dd2d0000 rw-p 00000000 00:00 0 ', { dirty: 4 }),
  entry('7ffc07655000-7ffc07676000 rw-p 00000000 00:00 0                          [stack]', { dirty: 12 }),
  entry('7ffc076c6000-7ffc076ca000 r--p 00000000 00:00 0                          [vvar]', { dirty: 16 }),
  entry('7ffc076ca000-7ffc076cc000 r-xp 00000000 00:00 0                          [vdso]', { clean: 8 }),
].join('\n');

const SLEEP_STATUS = 'Name:\tsleep\nUmask:\t0022\nState:\tS (sleeping)\nPid:\t748\nPPid:\t743\nVmRSS:\t    1920 kB\nVmPTE:\t      56 kB\nThreads:\t1\n';

test("smaps as footprint's categories: a binary's written pages its data, the heap, the stack, the anonymous ones, the page table; the kernel's own left out", () => {
  const p = proc.parseSmaps(SLEEP_SMAPS, { pid: 748, name: 'sleep', status: SLEEP_STATUS });
  assert.equal(p.name, 'sleep');
  assert.equal(p.pid, 748);
  const by = Object.fromEntries(p.categories.map((c) => [c.category, c.dirty / KB]));
  // (The rollup's Private_Dirty, 108 kB, and VmPTE's 56: vvar's pages are the kernel's.)
  assert.deepEqual(by, { 'library data': 44, anonymous: 36, 'malloc heap': 16, Stack: 12, 'page table': 56 });
  assert.equal(p.footprint, 164 * KB);
  assert.deepEqual(
    p.categories.map((c) => c.category),
    ['page table', 'library data', 'anonymous', 'malloc heap', 'Stack'],
    'the biggest first',
  );
  assert.equal(p.categories.find((c) => c.category === 'library data').regions, 10, "the binaries' mappings, written or not");
  assert.deepEqual(proc.parseSmaps(SLEEP_SMAPS.replace(/\n/g, '\r\n'), { status: SLEEP_STATUS.replace(/\n/g, '\r\n') }).footprint, 164 * KB, 'whatever ends its lines');
});

test('swapped pages count, by their proportional share where the kernel gives one; named anonymous regions by what names them', () => {
  const p = proc.parseSmaps(
    [
      entry('7f0000000000-7f0000100000 rw-p 00000000 00:00 0                          [anon:partition_alloc]', { dirty: 100, swap: 50 }),
      entry('7f0000100000-7f0000200000 rw-p 00000000 00:00 0                          [anon:v8]', { dirty: 10, swap: 40, swapPss: 20 }),
      entry('7f0000200000-7f0000300000 rw-p 00000000 00:00 0                          [anon:libc_malloc]', { dirty: 7 }),
      entry('7f0000300000-7f0000400000 rw-s 00000000 00:05 9                          /dev/dri/renderD128', { dirty: 30 }),
      entry('7f0000400000-7f0000500000 rw-s 00000000 00:01 7                          /memfd:wayland-shm (deleted)', { dirty: 5 }),
      entry('7f0000500000-7f0000600000 rw-p 00000000 00:00 0                          [anon:something else]', { dirty: 3 }),
      entry('7f0000600000-7f0000700000 rw-p 00000000 08:50 3                          /home/a/data.bin', { dirty: 2 }),
    ].join('\n'),
  );
  const by = Object.fromEntries(p.categories.map((c) => [c.category, c.dirty / KB]));
  assert.deepEqual(by, { PartitionAlloc: 150, 'V8 heap': 30, 'graphics (GPU driver)': 30, 'malloc arena': 7, 'shared memory': 5, 'anon: something else': 3, 'mapped file': 2 });
});

test("the DRM clients' memory: VRAM dedicated, GTT shared, each client once, the drawing engine's time", () => {
  const amdgpu = 'pos:\t0\nflags:\t02100002\ndrm-driver:\tamdgpu\ndrm-pdev:\t0000:03:00.0\ndrm-client-id:\t14\npasid:\t32790\ndrm-memory-vram:\t154788 KiB\ndrm-memory-gtt: \t3472 KiB\ndrm-memory-cpu: \t0 KiB\ndrm-engine-gfx:\t1063285834 ns\ndrm-engine-compute:\t5 ns\n';
  // (The same client through a second descriptor, and the newer keys a driver gives beside the old.)
  const same = amdgpu.replace('pos:\t0', 'pos:\t64');
  const i915 = 'drm-driver:\ti915\ndrm-pdev:\t0000:00:02.0\ndrm-client-id:\t7\ndrm-total-system0:\t2 MiB\ndrm-total-local0:\t1 GiB\ndrm-memory-local0:\t9 KiB\ndrm-engine-render:\t500 ns\n';
  const g = proc.parseDrmFdinfo([amdgpu, same, i915, 'pos:\t0\nflags:\t02\n']);
  assert.equal(g.dedicated, 154788 * KB + 1073741824);
  assert.equal(g.shared, 3472 * KB + 2 * 1048576);
  assert.equal(g.busyNs, 1063285834 + 500);
  assert.deepEqual(proc.parseDrmFdinfo([]), { dedicated: 0, shared: 0, busyNs: null }, 'no client: none, and no time');
});

test("/proc's processes: the parent, CPU and start from stat, memory and threads from status, the command from cmdline; the kernel's threads left out", (t) => {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'scalpel-proc-'));
  t.after(() => fs.rmSync(root, { recursive: true, force: true }));
  const put = (pid, file, text) => {
    fs.mkdirSync(path.join(root, String(pid)), { recursive: true });
    fs.writeFileSync(path.join(root, String(pid), file), text);
  };
  fs.writeFileSync(path.join(root, 'stat'), 'cpu  6403 0 10951\nctxt 5769652\nbtime 1796120239\nprocesses 1909\n');
  // (WSL's pid 2 is its init, not kthreadd: the flags tell the kernel's threads, PF_KTHREAD.)
  put(2, 'stat', '2 (init-systemd(De) S 1 0 0 0 -1 4194624 182 3566 0 130 1 3 2 6 20 0 2 0 331 3133440 416 18446744073709551615 1 1 0 0');
  put(2, 'cmdline', '/init\0');
  put(743, 'stat', '743 (sh) S 2 743 743 34820 743 4194304 96 0 0 0 0 0 0 0 20 0 1 0 1043900 5709824 480');
  put(743, 'cmdline', 'sh\0/mnt/c/cap.sh\0');
  put(748, 'stat', '748 (sleep) S 743 743 743 34820 743 4194304 96 0 0 0 250 50 0 0 20 0 1 0 1043933 5709824 480 18446744073709551615');
  put(748, 'status', SLEEP_STATUS);
  put(748, 'cmdline', 'sleep\x0030\x00');
  put(748, 'environ', 'HOME=/home/a\0LANG=C.UTF-8\0\0');
  put(9, 'stat', '9 (kworker/0:1-events) I 2 0 0 0 -1 69238880 0 0 0 0 0 7 0 0 20 0 1 0 12 0 0');
  // (A name with a space and a parenthesis: the fields start after its last one.)
  put(800, 'stat', '800 (my (odd) app) R 748 0 0 0 -1 0 0 0 0 0 1 1 0 0 20 0 3 0 1043999 0 0');
  put(801, 'status', 'gone mid-read: no stat');
  proc.setProcRoot(root);
  t.after(() => proc.setProcRoot('/proc'));
  const rows = proc.linuxProcesses({ environments: true });
  assert.deepEqual(
    rows.map((r) => [r.pid, r.ppid, r.command]),
    [
      [2, 1, '/init'],
      [743, 2, 'sh /mnt/c/cap.sh'],
      [748, 743, 'sleep 30'],
      [800, 748, '[my (odd) app]'],
    ],
  );
  const sleep = rows[2];
  assert.equal(sleep.cpuNs, 3e9, '300 ticks of user and system time');
  assert.equal(sleep.created, 1796120239000 + 10439330);
  assert.equal(sleep.rss, 1920 * KB);
  assert.equal(sleep.threads, 1);
  assert.equal(sleep.environment, 'HOME=/home/a LANG=C.UTF-8');
  assert.equal(rows[3].name, 'my (odd) app');
});

test("the CPU's shares: over its life at the first read, then over the time since the last; a pid taken again starts afresh", () => {
  const row = (pid, cpuNs, created = 0) => ({ pid, ppid: 1, created, cpuNs });
  let shares = proc.cpuShares([row(70001, 2e9, 10000)], 14000);
  assert.equal(shares.get(70001), 50, '2 s of CPU in its 4 s');
  shares = proc.cpuShares([row(70001, 3.5e9, 10000)], 15000);
  assert.equal(shares.get(70001), 150, '1.5 s in the last second: one core and a half');
  shares = proc.cpuShares([row(70001, 0.1e9, 14900)], 15100);
  assert.equal(shares.get(70001), 50, 'another process with that pid');
});

test('the trees in a Windows table: FrogLight as Windows names it, an Electron app by its folder, cmd and the console host left out', () => {
  const table = [
    '4 0 1024 System',
    '100 4 2048 C:/Windows/explorer',
    '500 100 300000 C:/tools/FrogLight --site C:/sites/a --page index.html',
    '510 500 4096 C:/Windows/system32/conhost 0x4',
    '600 100 90000 C:/Users/a/AppData/Local/Programs/Microsoft VS Code/Code',
    '601 600 50000 C:/Users/a/AppData/Local/Programs/Microsoft VS Code/Code --type=gpu-process --field-trial-handle=1',
    '602 600 70000 C:/Users/a/AppData/Local/Programs/Microsoft VS Code/Code --type=renderer',
  ].join('\n');
  const trees = ui.findTrees(table, 0, (folder) => folder.endsWith('Microsoft VS Code'));
  const froglight = trees.find((t) => t.kind === 'froglight');
  assert.equal(froglight.name, 'FrogLight 500');
  assert.deepEqual(froglight.pids, [500], 'conhost is no part of it');
  assert.deepEqual(froglight.froglights, [500]);
  const code = trees.find((t) => t.kind === 'electron');
  assert.equal(code.name, 'Code 600');
  assert.equal(code.vscode, true);
  assert.deepEqual([...code.pids].sort(), [600, 601, 602]);
  assert.deepEqual([...code.gpuPids].sort(), [600, 601]);
});

test("a FrogLight window maps the bridge, as Windows' modules say it (backslashes, \\r\\n)", () => {
  const mapped = ui.bridgeMapped('p500\r\nnC:\\lf\\target\\release\\lilyframe_jsbridge_v8.dll\r\np501\r\nnC:\\lf\\other.dll\r\n');
  assert.deepEqual([...mapped], [500]);
});

// ---- live ----

const windows = process.platform === 'win32';

test("live: a FrogLight that has no reader (here Node, which refuses --scalpel-proc and ends) gives way to the PowerShell, which answers what waited", { skip: !windows && 'the PowerShell reader is Windows only' }, async () => {
  const reader = new proc.Reader(process.execPath);
  try {
    const answer = await reader.ask('machine');
    assert.equal(reader.kind, 'powershell');
    assert.match(answer, /\S/, 'an answer from the PowerShell');
  } finally {
    if (reader.child) reader.child.kill();
  }
});

test("live: FrogLight's own reader (`froglight --scalpel-proc`) answers the process table with this process in it", { skip: !windows && 'Windows only' }, async (t) => {
  // (No probe of the binary: the compiler matches `--scalpel-proc` as integers, so an older FrogLight is known only by
  // ending unanswered, and the PowerShell answering in its place.)
  const exe = require('../lib/froglight.cjs').froglightPath();
  if (!exe) return t.skip('no FrogLight built');
  const reader = new proc.Reader(exe);
  try {
    const table = await reader.ask('processes');
    if (reader.kind !== 'froglight') return t.skip(`${exe} has no --scalpel-proc (built before it)`);
    const rows = proc.parseWindowsProcesses(table);
    const mine = rows.find((r) => r.pid === process.pid);
    assert.ok(mine, 'this process in the table');
    assert.equal(mine.ppid, process.ppid);
    assert.ok(mine.private > 1048576 && mine.threads >= 1);
  } finally {
    if (reader.child) reader.child.kill();
  }
});

test('live: this process in the table, its CPU, its footprint and its memory, the machine', { skip: !proc.supported && 'scalpel-proc reads Windows and Linux' }, async () => {
  const table = await proc.table('rss');
  const mine = table.split('\n').find((line) => line.startsWith(`${process.pid} `));
  assert.ok(mine, `this process (${process.pid}) is in the table`);
  assert.match(mine, new RegExp(`^${process.pid} ${process.ppid} \\d+ .*node`, 'i'));
  assert.match(await proc.cpu(), new RegExp(`^${process.pid} \\d+\\.\\d$`, 'm'));
  const footprints = await proc.footprints([process.pid]);
  const p = footprints.get(process.pid);
  assert.ok(p && p.footprint > 1048576, 'a footprint of more than 1 MB');
  assert.equal(p.footprint, p.categories.reduce((s, c) => s + c.dirty, 0));
  const memory = await proc.memory([process.pid], [process.pid]);
  assert.ok(memory.footprint[process.pid] > 1048576);
  assert.ok(memory.gpu[process.pid] >= 0);
  const counters = await proc.counters([process.pid]);
  assert.ok(counters.byPid.get(process.pid).cpuNs > 0);
  assert.ok(counters.byPid.get(process.pid).threads >= 1);
  const machine = await proc.machine();
  assert.ok(machine.cores >= 1 && machine.memory > 0);
  assert.equal(proc.running(process.pid), true);
  assert.equal(proc.running(2 ** 22 + 7), false);
});
