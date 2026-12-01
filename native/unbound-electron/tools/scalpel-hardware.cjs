'use strict';
// What a tree's processes take of the machine beyond their memory, for scalpel (tools/scalpel-ui.cjs): each process's
// CPU (on the performance cores and the efficiency ones), its threads and wakeups, its GPU time, its GPU memory, its
// energy, what it reads from and writes to disk, what it sends and receives on the network, its Neural Engine memory.
// Nothing here needs root, and macOS gives each only for the user's own processes:
//
//   proc_pid_rusage (RUSAGE_INFO_V6) and proc_pidinfo (PROC_PIDTASKINFO), called through JavaScript for Automation
//      (osascript -l JavaScript, its ObjC bridge binding the C functions): CPU time, on the performance cores too,
//      wakeups, disk bytes, instructions and cycles, energy in nanojoules (the CPU's), Neural Engine memory, threads
//   ioreg's GPU clients (IOAccelerator's children): each one's accumulated GPU time, the pid that opened it; and the
//      GPU's own statistics (how busy it is, the memory it has in use, every app's)
//   nettop -P: each process's bytes in and out, on the sockets it has open
//
// Two reads, a second apart at least (a sample's footprint calls run between them), give rates: CPU as Activity
// Monitor gives it (100% is one core), the GPU as a share of its time, energy in watts, disk and network in bytes per
// second. GPU memory needs none of this: footprint already charges it (its graphics categories), so it is read from the
// sample. Everything is plain data, the parsers pure, for the tests; a field macOS does not give (another user's
// process, an older macOS without RUSAGE_INFO_V6) is null.
// Windows and Linux (tools/scalpel-proc.cjs): CPU time and threads, the disk's bytes (Linux, the user's own
// processes), the GPU's drawing time (Windows' GPU Engine counters, the 3D engines; Linux's DRM fdinfo), the machine;
// no energy, wakeups, instructions or network (null, or nothing).

const { execFile } = require('node:child_process');
const proc = require('./scalpel-proc.cjs');
const { tr } = require('./scalpel-i18n.cjs');

const MIB = 1048576;

/** What scalpel can size its tree by, in the order its tabs show them. */
const MEASURES = [
  { key: 'memory', label: 'Memory', unit: 'MB', about: "Physical footprint, in MB: the memory macOS charges each process, what it wrote (dirty) plus what was compressed or swapped. Activity Monitor's Memory column." },
  { key: 'cpu', label: 'CPU', unit: '% CPU', about: 'How busy each process kept the CPU over the last second. 100% is one core fully busy, so a tree with several cores busy passes 100%.' },
  { key: 'gpu', label: 'GPU', unit: '% GPU', about: "The share of the GPU's time each process used over the last second, out of the whole GPU." },
  { key: 'vram', label: 'GPU memory', unit: 'MB', about: 'Memory held for the GPU, in MB: textures, buffers and surfaces. On Apple silicon it is the same RAM, already counted in Memory.' },
  { key: 'energy', label: 'Energy', unit: 'W', about: "The power each process's CPU work drew over the last second, in watts, as macOS estimates it. The GPU and the screen are not in it." },
  { key: 'disk', label: 'Disk', unit: 'per s', about: 'Bytes read from and written to storage per second, over the last second: real disk work, not reads the cache answered.' },
  { key: 'network', label: 'Network', unit: 'per s', about: "Bytes received and sent per second on each process's sockets that are open now." },
  { key: 'threads', label: 'Threads', unit: 'threads', about: 'How many threads each process has: a count, not a load. Running: how many were on a core at that instant.' },
];

/** footprint's categories that are the GPU's memory: what the GPU driver maps, what a process owns unmapped, IOSurfaces. */
const VRAM = /^(Owned physical footprint \(unmapped\) \(graphics\)|IOAccelerator( \(graphics\))?|IOSurface|GPU dedicated memory|GPU shared memory|graphics \(GPU driver\))$/;

/** A process's GPU memory, in bytes: its footprint's GPU categories, each (footprint's own, parseFootprint's). */
function gpuMemoryOf(p) {
  const parts = (p.categories || []).filter((c) => c.dirty > 0 && VRAM.test(c.category));
  return { bytes: parts.reduce((s, c) => s + c.dirty, 0), parts };
}

// ---- reading ----

/**
 * The script osascript runs: for each pid, its rusage (v6, else v4) and task info, base64, after the clock's timebase
 * (rusage's times are in ticks of it).
 */
const JXA = `ObjC.import('Foundation');
function run(argv) {
  ObjC.bindFunction('proc_pid_rusage', ['int', ['int', 'int', 'void *']]);
  ObjC.bindFunction('proc_pidinfo', ['int', ['int', 'int', 'unsigned long long', 'void *', 'int']]);
  ObjC.bindFunction('mach_timebase_info', ['int', ['void *']]);
  const b64 = (d) => d.base64EncodedStringWithOptions(0).js;
  const tb = $.NSMutableData.dataWithLength(8);
  $.mach_timebase_info(tb.mutableBytes);
  const out = ['timebase ' + b64(tb)];
  for (const a of argv) {
    const pid = Number(a);
    const ru = $.NSMutableData.dataWithLength(512);
    let flavor = 6;
    if ($.proc_pid_rusage(pid, 6, ru.mutableBytes) !== 0) flavor = $.proc_pid_rusage(pid, 4, ru.mutableBytes) === 0 ? 4 : 0;
    const ti = $.NSMutableData.dataWithLength(96);
    const n = $.proc_pidinfo(pid, 4, 0, ti.mutableBytes, 96);
    out.push([pid, flavor, flavor ? b64(ru) : '-', n === 96 ? b64(ti) : '-'].join(' '));
  }
  return out.join('\\n');
}`;

/**
 * osascript's output (JXA's): by pid, the counters it read, null where it could not. rusage_info_v6 is 16 bytes of
 * UUID then 64-bit fields, by index: 0 user time, 1 system time (ticks), 2 and 3 wakeups (idle, interrupt), 4 page-ins,
 * 7 physical footprint (bytes: top's MEM, Activity Monitor's Memory), 16 and 17 disk bytes read and written, 29
 * instructions, 30 cycles, 36 and 37 user and system time on the performance cores, 40 energy (nJ), 41 its share on the
 * performance cores, 44 Neural Engine memory (v6 only from 35 on).
 * proc_taskinfo: threads at byte 84, the running ones at 88.
 */
function parseCounters(text) {
  const lines = String(text || '').trim().split('\n');
  let numer = 1;
  let denom = 1;
  const byPid = new Map();
  for (const line of lines) {
    const [first, ...rest] = line.trim().split(' ');
    if (first === 'timebase') {
      const tb = Buffer.from(rest[0] || '', 'base64');
      if (tb.length >= 8 && tb.readUInt32LE(4)) [numer, denom] = [tb.readUInt32LE(0), tb.readUInt32LE(4)];
      continue;
    }
    const pid = Number(first);
    if (!Number.isInteger(pid) || pid <= 0) continue;
    const [flavorText, ruText, tiText] = rest;
    const flavor = Number(flavorText);
    const ru = ruText && ruText !== '-' ? Buffer.from(ruText, 'base64') : null;
    const ti = tiText && tiText !== '-' ? Buffer.from(tiText, 'base64') : null;
    const c = { cpuNs: null, cpuPNs: null, wakeups: null, pageins: null, footprint: null, diskRead: null, diskWritten: null, instructions: null, cycles: null, energyNj: null, energyPNj: null, neural: null, threads: null, running: null };
    if (ru && flavor >= 4 && ru.length >= 16 + 35 * 8) {
      const u = (i) => Number(ru.readBigUInt64LE(16 + i * 8));
      const ns = (ticks) => (ticks * numer) / denom;
      Object.assign(c, { cpuNs: ns(u(0) + u(1)), wakeups: u(2) + u(3), pageins: u(4), footprint: u(7), diskRead: u(16), diskWritten: u(17), instructions: u(29), cycles: u(30) });
      if (flavor >= 6 && ru.length >= 16 + 45 * 8) Object.assign(c, { cpuPNs: ns(u(36) + u(37)), energyNj: u(40), energyPNj: u(41), neural: u(44) });
    }
    if (ti && ti.length >= 92) Object.assign(c, { threads: ti.readInt32LE(84), running: ti.readInt32LE(88) });
    byPid.set(pid, c);
  }
  return { timebase: { numer, denom }, byPid };
}

/**
 * ioreg's IOAccelerator tree (`ioreg -r -c IOAccelerator -l -w0`): each pid's GPU time, its clients' summed (ns); the
 * GPU's model, its cores, how busy it is (a share) and the memory it has in use (bytes), every app's.
 */
function parseGpu(text) {
  const byPid = new Map();
  const blocks = String(text || '').split('+-o ');
  for (const block of blocks) {
    const creator = block.match(/"IOUserClientCreator" = "pid (\d+), /);
    if (!creator) continue;
    const pid = Number(creator[1]);
    let ns = 0;
    for (const m of block.matchAll(/"accumulatedGPUTime"=(\d+)/g)) ns += Number(m[1]);
    byPid.set(pid, (byPid.get(pid) || 0) + ns);
  }
  const num = (re) => {
    const m = String(text || '').match(re);
    return m ? Number(m[1]) : null;
  };
  const model = String(text || '').match(/"model" = "([^"]+)"/);
  const busy = num(/"Device Utilization %"=(\d+)/);
  return { byPid, model: model ? model[1] : null, cores: num(/"gpu-core-count" = (\d+)/), busy: busy === null ? null : busy / 100, inUse: num(/"In use system memory"=(\d+)/) };
}

/** nettop's CSV (`nettop -P -L 1 -x -n -J bytes_in,bytes_out`): by pid, the bytes in and out of its open sockets. */
function parseNettop(text) {
  const byPid = new Map();
  for (const line of String(text || '').split('\n')) {
    const m = line.trim().match(/^(.*)\.(\d+),(\d+),(\d+),?$/);
    if (m) byPid.set(Number(m[2]), { in: Number(m[3]), out: Number(m[4]) });
  }
  return byPid;
}

/** `sysctl` with names (not -n): the machine's CPU, its cores of each kind, its memory. */
function parseMachine(sysctlText, gpu = {}) {
  const v = Object.fromEntries(
    String(sysctlText || '')
      .split('\n')
      .map((l) => l.match(/^([\w.]+):\s*(.*)$/))
      .filter(Boolean)
      .map((m) => [m[1], m[2].trim()]),
  );
  const n = (key) => (v[key] !== undefined && v[key] !== '' && Number.isFinite(Number(v[key])) ? Number(v[key]) : null);
  return {
    cpu: v['machdep.cpu.brand_string'] || null,
    cores: n('hw.logicalcpu'),
    performance: n('hw.perflevel0.logicalcpu'),
    efficiency: n('hw.perflevel1.logicalcpu'),
    memory: n('hw.memsize'),
    gpu: gpu.model || null,
    gpuCores: gpu.cores ?? null,
  };
}

const runAsync = (file, args) =>
  new Promise((resolve) => {
    execFile(file, args, { encoding: 'utf8', maxBuffer: 1 << 26, timeout: 15000 }, (error, stdout) => resolve(typeof stdout === 'string' ? stdout : ''));
  });

const IOREG = ['-r', '-c', 'IOAccelerator', '-l', '-w0'];

/** The counters of these processes now: { at (ms), counters (parseCounters'), gpu (parseGpu's), net (parseNettop's) }. */
async function read(pids) {
  if (process.platform !== 'darwin' && proc.supported && pids.length) {
    const [counters, gpuNs] = await Promise.all([proc.counters(pids), proc.gpuTime(pids)]);
    return { at: Date.now(), counters, gpu: { ...parseGpu(''), byPid: gpuNs }, net: new Map() };
  }
  if (process.platform !== 'darwin' || !pids.length) return { at: Date.now(), counters: parseCounters(''), gpu: parseGpu(''), net: new Map() };
  const [counters, gpu, net] = await Promise.all([
    runAsync('/usr/bin/osascript', ['-l', 'JavaScript', '-e', JXA, ...pids.map(String)]),
    runAsync('/usr/sbin/ioreg', IOREG),
    runAsync('/usr/bin/nettop', ['-P', '-L', '1', '-x', '-n', '-J', 'bytes_in,bytes_out']),
  ]);
  return { at: Date.now(), counters: parseCounters(counters), gpu: parseGpu(gpu), net: parseNettop(net) };
}

let machineOnce = null;
/** The machine, read once: its CPU and cores, its memory, its GPU and GPU cores. */
function machine() {
  if (!machineOnce) {
    machineOnce =
      process.platform !== 'darwin'
        ? proc.supported
          ? proc.machine()
          : Promise.resolve(parseMachine(''))
        : Promise.all([
            runAsync('/usr/sbin/sysctl', ['machdep.cpu.brand_string', 'hw.logicalcpu', 'hw.perflevel0.logicalcpu', 'hw.perflevel1.logicalcpu', 'hw.memsize']),
            runAsync('/usr/sbin/ioreg', ['-r', '-c', 'IOAccelerator', '-d', '1', '-w0']),
          ]).then(([sysctl, gpu]) => parseMachine(sysctl, parseGpu(gpu)));
  }
  return machineOnce;
}

/**
 * What each process took between two reads: per second (or per core-second, or per GPU-second), with its totals so far
 * and what it holds now. A counter that went back (a socket or a GPU client closed meanwhile) counts as nothing.
 */
function rates(before, after) {
  const seconds = Math.max(0.001, (after.at - before.at) / 1000);
  const per = (a, b) => (a === null || a === undefined || b === null || b === undefined ? null : Math.max(0, b - a) / seconds);
  const byPid = new Map();
  for (const [pid, c] of after.counters.byPid) {
    const b = before.counters.byPid.get(pid) || {};
    const gpuA = before.gpu.byPid.get(pid);
    const gpuB = after.gpu.byPid.get(pid);
    const netA = before.net.get(pid);
    const netB = after.net.get(pid);
    const cpu = per(b.cpuNs, c.cpuNs);
    const cycles = per(b.cycles, c.cycles);
    const instructions = per(b.instructions, c.instructions);
    const cpuP = per(b.cpuPNs, c.cpuPNs);
    const energy = per(b.energyNj, c.energyNj);
    const energyP = per(b.energyPNj, c.energyPNj);
    byPid.set(pid, {
      cpu: cpu === null ? null : cpu / 1e9,
      cpuP: cpuP === null ? null : cpuP / 1e9,
      threads: c.threads,
      running: c.running,
      wakeups: per(b.wakeups, c.wakeups),
      ipc: cycles ? instructions / cycles : null,
      // (A process that opened no GPU client, or no socket, has used none of it.)
      gpu: per(gpuA ?? 0, gpuB ?? 0) / 1e9,
      energy: energy === null ? null : energy / 1e9,
      energyP: energyP === null ? null : energyP / 1e9,
      diskRead: per(b.diskRead, c.diskRead),
      diskWrite: per(b.diskWritten, c.diskWritten),
      netIn: per(netA ? netA.in : 0, netB ? netB.in : 0),
      netOut: per(netA ? netA.out : 0, netB ? netB.out : 0),
      neural: c.neural,
      totals: {
        cpu: c.cpuNs === null ? null : c.cpuNs / 1e9,
        gpu: gpuB === undefined ? 0 : gpuB / 1e9,
        energy: c.energyNj === null ? null : c.energyNj / 1e9,
        diskRead: c.diskRead,
        diskWrite: c.diskWritten,
        netIn: netB ? netB.in : 0,
        netOut: netB ? netB.out : 0,
      },
    });
  }
  return { seconds, byPid, gpuBusy: after.gpu.busy, gpuInUse: after.gpu.inUse };
}

/**
 * A sample (scalpel's collectAsync's) given what its processes took between `before` and a read made now, a second
 * after `before` at least: each process's `hardware` (rates' fields), the sample's own (its seconds, the GPU's state,
 * the machine). `wait` how a pause is made (the tests' own).
 */
async function attach(sample, before, { least = 1000, wait = (ms) => new Promise((resolve) => setTimeout(resolve, ms)) } = {}) {
  const pids = sample.processes.map((p) => p.pid);
  const left = before.at + least - Date.now();
  if (left > 0) await wait(left);
  const [after, about] = await Promise.all([read(pids), machine()]);
  const r = rates(before, after);
  for (const p of sample.processes) p.hardware = r.byPid.get(p.pid) || null;
  sample.hardware = { seconds: r.seconds, gpuBusy: r.gpuBusy, gpuInUse: r.gpuInUse, machine: about };
  return sample;
}

// ---- said ----

/** A rate in bytes per second, said. */
function perSecond(v) {
  if (v === null || v === undefined) return '–';
  if (v >= MIB) return `${(v / MIB).toFixed(1)} MB/s`;
  if (v >= 1024) return `${(v / 1024).toFixed(1)} KB/s`;
  return `${Math.round(v)} B/s`;
}

/** Bytes, said: MB, GB past a thousand of them. */
function bytesText(v) {
  if (v === null || v === undefined) return '–';
  if (v >= 1024 * MIB) return `${(v / 1024 / MIB).toFixed(2)} GB`;
  if (v >= MIB) return `${(v / MIB).toFixed(1)} MB`;
  return `${(v / 1024).toFixed(0)} KB`;
}

/** A measure's value said in its unit: MB, a percentage (of one core, of the GPU), watts, bytes per second, a count. */
function format(measure, v) {
  if (v === null || v === undefined || Number.isNaN(v)) return '–';
  switch (measure) {
    case 'memory':
    case 'vram':
      return (v / MIB).toFixed(1);
    case 'cpu':
    case 'gpu':
      return `${(v * 100).toFixed(1)}%`;
    case 'energy':
      return v >= 1 ? `${v.toFixed(2)} W` : `${Math.round(v * 1000)} mW`;
    case 'disk':
    case 'network':
      return perSecond(v);
    case 'threads':
      return String(Math.round(v));
    default:
      return String(v);
  }
}

/** The difference of two values of a measure, said with its sign ('·' when it is nothing worth saying). */
function formatDelta(measure, d) {
  if (d === null || d === undefined || Number.isNaN(d)) return '·';
  const small = { memory: 0.05 * MIB, vram: 0.05 * MIB, cpu: 0.0005, gpu: 0.0005, energy: 0.0005, disk: 0.5, network: 0.5, threads: 0.5 }[measure] ?? 0;
  if (Math.abs(d) < small) return '·';
  return `${d > 0 ? '+' : '−'}${format(measure, Math.abs(d))}`;
}

/** The machine, said in a line. */
function machineText(m, gpuBusy = null) {
  if (!m) return '';
  // (In the interface's language: tools/scalpel-i18n.cjs; English outside it.)
  const cores = m.cores ? `${tr('{n} cores', { n: m.cores })}${m.performance && m.efficiency ? ` (${tr('{p} performance, {e} efficiency', { p: m.performance, e: m.efficiency })})` : ''}` : null;
  const gpu = m.gpu ? `${m.gpuCores ? tr('{n}-core GPU', { n: m.gpuCores }) : 'GPU'}${gpuBusy === null || gpuBusy === undefined ? '' : `, ${tr('{pct}% busy now (every app)', { pct: Math.round(gpuBusy * 100) })}`}` : null;
  return [m.cpu, cores, gpu, m.memory ? tr('{n} GB of memory', { n: Math.round(m.memory / 1024 / MIB) }) : null].filter(Boolean).join(' · ');
}

module.exports = { MEASURES, VRAM, gpuMemoryOf, JXA, parseCounters, parseGpu, parseNettop, parseMachine, read, machine, rates, attach, format, formatDelta, perSecond, bytesText, machineText };
