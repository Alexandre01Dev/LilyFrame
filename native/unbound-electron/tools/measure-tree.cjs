#!/usr/bin/env node
'use strict';
// The memory of every process an app runs, for several ways of running it measured alike: an app on unbound-electron
// and the same app on Electron (VS Code's desktop and the real VS Code), each started, left to settle, sampled, and
// stopped, the cases taking turns run after run so that the machine's drift (swap, other work) falls on each alike.
//
//   node tools/measure-tree.cjs [--runs 3] [--at 40000] [--samples 3] [--interval 2000] [--json out.json]
//        --case <name> <command…> [--case <name> <command…>]…
//
// For each sample, every process below the command (the shells and `env`s that only start it left out) is given a role
// from its command line (main, window, renderer, gpu, network, utility, extension host, …) and measured: footprint as
// macOS's `footprint` reports it (dirty, compressed and swapped pages: what the process is charged for) and RSS (shared
// pages counted in each process that maps them, so a sum over processes overstates). Reported per case: the median
// over all samples of the process count, the total footprint, the RSS sum, and each role's footprint and RSS. macOS only.

const { spawn, execFileSync } = require('node:child_process');
const fs = require('node:fs');

function parse(argv) {
  const options = { runs: 3, at: 40000, samples: 3, interval: 2000, json: null, cases: [] };
  let i = 0;
  for (; i < argv.length && argv[i] !== '--case'; i++) {
    const name = argv[i].replace(/^--/, '');
    if (!(name in options) || name === 'cases' || i + 1 >= argv.length) throw new Error(`unknown option ${argv[i]}`);
    options[name] = name === 'json' ? argv[++i] : Number(argv[++i]);
  }
  for (; i < argv.length; i++) {
    if (argv[i] === '--case') {
      if (i + 1 >= argv.length) throw new Error('--case needs a name and a command');
      options.cases.push({ name: argv[++i], command: [] });
    } else {
      options.cases[options.cases.length - 1].command.push(argv[i]);
    }
  }
  if (options.cases.length === 0) throw new Error('no case: --case <name> <command…>');
  for (const c of options.cases) if (c.command.length === 0) throw new Error(`case ${c.name} has no command`);
  return options;
}

/** What VS Code's utility processes are, by the module each one starts (VSCODE_ESM_ENTRYPOINT in its environment). */
const VSCODE_UTILITIES = {
  'vs/workbench/api/node/extensionHostProcess': 'extension host',
  'vs/code/electron-utility/sharedProcess/sharedProcessMain': 'shared process',
  'vs/platform/terminal/node/ptyHostMain': 'pty host',
  'vs/platform/agentHost/node/agentHostMain': 'agent host',
  'vs/platform/files/node/watcher/watcherMain': 'file watcher',
};

/**
 * A process's role, from its command line and environment: Chromium's helpers by their --type (and the network service
 * by its sub-type), FrogLight's windows, a language server, a utility process (Electron's or unbound-electron's) by
 * what it runs when VS Code says so in its environment, and the main process (`main`, the process the others are below).
 */
function roleOf(command, isTop, environment = '') {
  if (/(^|\/)froglight(\s|$)/i.test(command)) return 'window';
  // (scalpel's launcher, above its window's main process, unbound-electron's: that one is the main, wherever it is.)
  if (/(^|[\s/])scalpel\.cjs(\s|$)/.test(command)) return 'launcher';
  if (/(^|\/)unbound-electron\.js(\s|$)/.test(command) && !/utility-child\.cjs/.test(command)) return 'main';
  if (/--type=renderer\b/.test(command)) return 'renderer';
  if (/--type=gpu-process\b/.test(command)) return 'gpu';
  if (/--utility-sub-type=network\.mojom\.NetworkService\b/.test(command)) return 'network';
  // (TypeScript's servers, which VS Code's TypeScript extension forks with Electron's Plugin helper or Node.)
  if (/[\/\\]tsserver\.js\b/.test(command)) return 'tsserver';
  if (/[\/\\]typingsInstaller\.js\b/.test(command)) return 'typings installer';
  if (/--node-ipc\b|ServerMain(\.js)?\s.*--stdio\b/.test(command)) return 'language server';
  const entry = environment.match(/(?:^|\s)VSCODE_ESM_ENTRYPOINT=(\S+)/);
  const utility = /--type=utility\b|utility-child\.cjs\b|Helper \(Plugin\)/.test(command);
  if (utility && entry) return VSCODE_UTILITIES[entry[1]] || `utility ${entry[1].split('/').pop()}`;
  if (/Helper \(Plugin\)/.test(command)) return 'extension host';
  if (utility) return 'utility';
  const type = command.match(/--type=([\w-]+)/);
  if (type) return type[1];
  if (/crashpad_handler/.test(command)) return 'crashpad';
  if (isTop) return 'main';
  return command.split(/\s--?\w/)[0].split('/').pop() || 'other';
}

/** A short label for a process: what VS Code or the app says it is on its command line, else its executable. */
function labelOf(command) {
  const module = command.match(/utility-child\.cjs\s+(\S+)/);
  const bits = [];
  if (module) bits.push(module[1].split('/').slice(-2).join('/'));
  for (const m of command.matchAll(/--(type|utility-sub-type|inspect(?:-brk)?)=(\S+)/g)) bits.push(`${m[1]}=${m[2]}`);
  if (/--nolazy/.test(command)) bits.push('--nolazy');
  return bits.join(' ') || command.split(/\s--?\w/)[0].split('/').pop().slice(0, 60);
}

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
const run = (file, args) => {
  try {
    return execFileSync(file, args, { encoding: 'utf8', stdio: ['ignore', 'pipe', 'ignore'], maxBuffer: 1 << 26 });
  } catch {
    return '';
  }
};

/**
 * The processes of a `ps -axww -o pid=,ppid=,command=` table below `pid` (and `pid` itself), shells and `env` left
 * out; `environments` the same table with `-E` (each command followed by its environment), or ''; `except` pids whose
 * own trees are left out (a tree running below this one but counted apart).
 */
function tree(table, pid, environments = '', except = []) {
  const rows = rowsOf(table);
  const inside = new Set([pid]);
  const out = new Set(except.filter((p) => p !== pid));
  for (let grew = true; grew; ) {
    grew = false;
    for (const r of rows) if (inside.has(r.ppid) && !inside.has(r.pid) && !out.has(r.pid)) inside.add(r.pid), (grew = true);
  }
  // (Windows' too, as the list leaves them out: cmd and the console host each console program has.)
  const wrapper = (c) => /^(\S*\/)?(sh|bash|zsh|env|cmd|conhost)(\s|$)/i.test(c);
  return described(rows, rows.filter((r) => inside.has(r.pid) && !wrapper(r.command)), environments);
}

/**
 * The processes `pids` of such a table, those still running, described as a tree's are: each with its role and label,
 * the main role for one with no picked ancestor (a hand-picked set of processes, from any trees).
 */
function picked(table, pids, environments = '') {
  const rows = rowsOf(table);
  const wanted = new Set(pids);
  return described(rows, rows.filter((r) => wanted.has(r.pid)), environments);
}

function rowsOf(table) {
  return table
    .split('\n')
    .map((line) => line.trim().match(/^(\d+)\s+(\d+)\s+(\S.*)$/))
    .filter(Boolean)
    .map(([, p, pp, command]) => ({ pid: Number(p), ppid: Number(pp), command }));
}

/** `kept` (rows of the table `rows`) with their roles and labels. */
function described(rows, kept, environments) {
  // The main process: the first kept process none of whose ancestors was kept.
  const keptPids = new Set(kept.map((r) => r.pid));
  const parent = new Map(rows.map((r) => [r.pid, r.ppid]));
  const isTop = (r) => {
    for (let p = r.ppid; p && p !== 1; p = parent.get(p)) if (keptPids.has(p)) return false;
    return true;
  };
  const environmentOf = (r) => {
    const line = environments.split('\n').find((l) => l.trim().startsWith(`${r.pid} ${r.ppid} `) || new RegExp(`^\\s*${r.pid}\\s+${r.ppid}\\s`).test(l));
    return line ? line.slice(line.indexOf(r.command) + r.command.length) : '';
  };
  return kept.map((r) => ({ ...r, role: roleOf(r.command, isTop(r), environmentOf(r)), label: labelOf(r.command) }));
}

function footprint(pid) {
  const m = run('/usr/bin/footprint', ['-f', 'bytes', '-p', String(pid)]).match(/Footprint:\s+(\d+)\s*B/);
  return m ? Number(m[1]) : null;
}

function rss(table, pid) {
  const m = table.match(new RegExp(`^\\s*${pid}\\s+(\\d+)\\s*$`, 'm'));
  return m ? Number(m[1]) * 1024 : null;
}

function stop(child) {
  return new Promise((resolve) => {
    if (child.exitCode !== null || child.signalCode !== null) return resolve();
    const kill = (signal) => {
      try {
        process.kill(-child.pid, signal);
      } catch {}
    };
    const timer = setTimeout(() => kill('SIGKILL'), 5000);
    child.on('exit', () => {
      clearTimeout(timer);
      // (What it started may outlive it a moment: the group is told again.)
      setTimeout(() => kill('SIGKILL'), 1000);
      setTimeout(resolve, 1500);
    });
    kill('SIGTERM');
  });
}

const MB = (bytes) => bytes / 1048576;
function median(values) {
  const list = values.filter((v) => v !== null && v !== undefined).sort((a, b) => a - b);
  if (list.length === 0) return null;
  return list.length % 2 ? list[(list.length - 1) / 2] : (list[list.length / 2 - 1] + list[list.length / 2]) / 2;
}

/** One case's samples (each a list of processes with role, footprint and rss) summed per sample, then their medians. */
function summarize(samples) {
  const sum = (list, key) => list.reduce((s, p) => s + (p[key] || 0), 0);
  const roles = [...new Set(samples.flat().map((p) => p.role))];
  const result = {
    samples: samples.length,
    processes: median(samples.map((s) => s.length)),
    footprint: MB(median(samples.map((s) => sum(s, 'footprint'))) || 0),
    footprintRange: [MB(Math.min(...samples.map((s) => sum(s, 'footprint')))), MB(Math.max(...samples.map((s) => sum(s, 'footprint'))))],
    rss: MB(median(samples.map((s) => sum(s, 'rss'))) || 0),
    roles: {},
  };
  for (const role of roles) {
    const of = samples.map((s) => s.filter((p) => p.role === role));
    result.roles[role] = { count: median(of.map((l) => l.length)), footprint: MB(median(of.map((l) => sum(l, 'footprint'))) || 0), rss: MB(median(of.map((l) => sum(l, 'rss'))) || 0) };
  }
  return result;
}

async function main() {
  const options = parse(process.argv.slice(2));
  const samples = Object.fromEntries(options.cases.map((c) => [c.name, []]));
  const processes = Object.fromEntries(options.cases.map((c) => [c.name, []]));
  for (let r = 0; r < options.runs; r++) {
    for (const c of options.cases) {
      const child = spawn(c.command[0], c.command.slice(1), { stdio: 'ignore', detached: true, env: { ...process.env, UNBOUND_ELECTRON_QUIET: '1' } });
      await sleep(options.at);
      for (let s = 0; s < options.samples; s++) {
        const table = run('/bin/ps', ['-axww', '-o', 'pid=,ppid=,command=']);
        const environments = run('/bin/ps', ['-axwwE', '-o', 'pid=,ppid=,command=']);
        const rssTable = run('/bin/ps', ['-ax', '-o', 'pid=,rss=']);
        const list = tree(table, child.pid, environments).map((p) => ({ ...p, footprint: footprint(p.pid), rss: rss(rssTable, p.pid) }));
        samples[c.name].push(list);
        if (s === options.samples - 1) processes[c.name].push(list.map(({ role, label, footprint: f, rss: m }) => ({ role, label, footprint: MB(f || 0), rss: MB(m || 0) })));
        process.stderr.write(`${c.name} run ${r + 1} sample ${s + 1}: ${list.length} processes, footprint ${MB(list.reduce((t, p) => t + (p.footprint || 0), 0)).toFixed(0)} MB\n`);
        if (s < options.samples - 1) await sleep(options.interval);
      }
      await stop(child);
      await sleep(2000);
    }
  }
  const result = { at: options.at, runs: options.runs, cases: {} };
  for (const c of options.cases) result.cases[c.name] = { command: c.command.join(' '), ...summarize(samples[c.name]), lastSampleOfEachRun: processes[c.name] };
  const f = (n) => n.toFixed(0).padStart(5);
  for (const [name, r] of Object.entries(result.cases)) {
    process.stdout.write(`${name}: ${r.processes} processes, footprint ${f(r.footprint)} MB (${r.footprintRange.map((n) => n.toFixed(0)).join('–')}), RSS sum ${f(r.rss)} MB\n`);
    for (const [role, v] of Object.entries(r.roles).sort((a, b) => b[1].footprint - a[1].footprint)) process.stdout.write(`    ${role.padEnd(16)} ×${v.count}  footprint ${f(v.footprint)} MB  RSS ${f(v.rss)} MB\n`);
  }
  process.stdout.write(`(medians of ${options.runs} runs × ${options.samples} samples, from ${options.at / 1000} s after start)\n`);
  if (options.json) fs.writeFileSync(options.json, JSON.stringify(result, null, 2));
}

if (require.main === module) {
  main().catch((error) => {
    process.stderr.write(`measure-tree: ${error.message}\n`);
    process.exit(1);
  });
}

module.exports = { parse, roleOf, labelOf, tree, picked, summarize, stop };
