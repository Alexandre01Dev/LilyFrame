#!/usr/bin/env node
'use strict';
// The memory of an app run on unbound-electron: its main process and each window, sampled several times over several
// runs, since a desktop's numbers vary. Footprint is what macOS's `footprint` reports (the memory a process is charged
// for: dirty, compressed, and swapped pages); RSS is `ps`'s resident size (shared pages included).
//
//   node tools/measure.cjs [--runs 3] [--samples 5] [--settle 5000] [--interval 1000] [--json out.json] -- <command…>
//   node tools/measure.cjs -- node bin/unbound-electron.js examples/hello
//   node tools/measure.cjs -- sh target/unbound_electron/cli/unbound-electron examples/hello
//
// The command must start the app's main process and leave it running (hello without UNBOUND_HELLO_TEST); every process
// it started is stopped after the samples. macOS only (footprint).

const { spawn, execFileSync } = require('node:child_process');
const fs = require('node:fs');

function parse(argv) {
  const options = { runs: 3, samples: 5, settle: 5000, interval: 1000, json: null, command: [] };
  const at = argv.indexOf('--');
  const own = at < 0 ? argv : argv.slice(0, at);
  options.command = at < 0 ? [] : argv.slice(at + 1);
  for (let i = 0; i < own.length; i++) {
    const name = own[i].replace(/^--/, '');
    if (!(name in options) || name === 'command') throw new Error(`unknown option ${own[i]}`);
    options[name] = name === 'json' ? own[++i] : Number(own[++i]);
  }
  if (options.command.length === 0) throw new Error('no command: measure.cjs [options] -- <command…>');
  return options;
}

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
const run = (file, args) => {
  try {
    return execFileSync(file, args, { encoding: 'utf8', stdio: ['ignore', 'pipe', 'ignore'] });
  } catch {
    return '';
  }
};

/** Every process below `pid`, with its command line. */
function descendants(pid) {
  const table = run('/bin/ps', ['-axo', 'pid=,ppid=,command=']).split('\n').map((line) => line.trim().match(/^(\d+)\s+(\d+)\s+(\S.*)$/)).filter(Boolean);
  const found = [];
  const queue = [String(pid)];
  while (queue.length) {
    const parent = queue.shift();
    for (const [, child, ppid, command] of table) {
      if (ppid === parent) {
        found.push({ pid: Number(child), command });
        queue.push(child);
      }
    }
  }
  return found;
}

/** The roles of an app's processes: its main process (the first Node below the command, or the command itself) and its windows. */
function roles(root) {
  const below = descendants(root);
  const windows = below.filter((p) => /(^|\/)froglight(\s|$)/.test(p.command.split(' ')[0]));
  const nodes = below.filter((p) => !windows.includes(p) && /(^|\/)node(\s|$)/.test(p.command.split(' ')[0]));
  const self = { pid: root, command: run('/bin/ps', ['-o', 'command=', '-p', String(root)]).trim() };
  const main = /(^|\/)node(\s|$)/.test(self.command.split(' ')[0]) ? self : nodes[0] || null;
  return { main, windows, others: nodes.filter((p) => p !== main) };
}

function footprint(pid) {
  const text = run('/usr/bin/footprint', ['-f', 'bytes', '-p', String(pid)]);
  const m = text.match(/Footprint:\s+(\d+)\s*B/);
  return m ? Number(m[1]) : null;
}

function rss(pid) {
  const kb = Number(run('/bin/ps', ['-o', 'rss=', '-p', String(pid)]).trim());
  return kb > 0 ? kb * 1024 : null;
}

function stop(child) {
  return new Promise((resolve) => {
    if (child.exitCode !== null || child.signalCode !== null) return resolve();
    const kill = (signal) => {
      try {
        process.kill(-child.pid, signal);
      } catch {}
    };
    const timer = setTimeout(() => kill('SIGKILL'), 4000);
    child.on('exit', () => {
      clearTimeout(timer);
      resolve();
    });
    kill('SIGTERM');
  });
}

const MB = (bytes) => bytes / 1048576;
function summary(values) {
  const list = values.filter((v) => v !== null).sort((a, b) => a - b);
  if (list.length === 0) return null;
  const median = list.length % 2 ? list[(list.length - 1) / 2] : (list[list.length / 2 - 1] + list[list.length / 2]) / 2;
  return { median: MB(median), min: MB(list[0]), max: MB(list[list.length - 1]), n: list.length };
}

async function main() {
  const options = parse(process.argv.slice(2));
  const samples = { main: { footprint: [], rss: [] }, window: { footprint: [], rss: [] } };
  for (let r = 0; r < options.runs; r++) {
    const child = spawn(options.command[0], options.command.slice(1), { stdio: 'ignore', detached: true, env: { ...process.env, UNBOUND_ELECTRON_QUIET: '1' } });
    await sleep(options.settle);
    for (let s = 0; s < options.samples; s++) {
      const { main: mainProcess, windows } = roles(child.pid);
      if (mainProcess) {
        samples.main.footprint.push(footprint(mainProcess.pid));
        samples.main.rss.push(rss(mainProcess.pid));
      }
      for (const w of windows) {
        samples.window.footprint.push(footprint(w.pid));
        samples.window.rss.push(rss(w.pid));
      }
      if (!mainProcess || windows.length === 0) process.stderr.write(`run ${r + 1}, sample ${s + 1}: ${mainProcess ? '' : 'no main process '}${windows.length ? '' : 'no window'}\n`);
      await sleep(options.interval);
    }
    await stop(child);
    await sleep(500);
  }
  const result = {
    command: options.command.join(' '),
    runs: options.runs,
    samples: options.samples,
    main: { footprint: summary(samples.main.footprint), rss: summary(samples.main.rss) },
    window: { footprint: summary(samples.window.footprint), rss: summary(samples.window.rss) },
  };
  const cell = (s) => (s ? `${s.median.toFixed(1)} (${s.min.toFixed(1)}–${s.max.toFixed(1)})` : 'n/a');
  process.stdout.write(`${result.command}\n`);
  process.stdout.write(`  main process  footprint ${cell(result.main.footprint)} MB, RSS ${cell(result.main.rss)} MB\n`);
  process.stdout.write(`  window        footprint ${cell(result.window.footprint)} MB, RSS ${cell(result.window.rss)} MB\n`);
  process.stdout.write(`  (median, min–max; ${options.runs} runs × ${options.samples} samples)\n`);
  if (options.json) fs.writeFileSync(options.json, JSON.stringify(result, null, 2));
}

if (require.main === module) {
  main().catch((error) => {
    process.stderr.write(`measure: ${error.message}\n`);
    process.exit(1);
  });
}

module.exports = { parse, summary, roles };
