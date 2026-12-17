// Where a FrogLight window's start-up time goes, by phase, over several starts of one command.
//
//   node scripts/froglight-start-times.mjs --froglight <froglight.exe> [--runs 5] [--seconds 6] [--label warm]
//        [--fresh-cache] [--keep <folder>] [--json <file>] -- <froglight arguments>
//
// Each start runs `<froglight> <arguments> --exit-after <seconds>` with FROGLIGHT_TRACE_START=1 and
// FROGLIGHT_TRACE_TIMES=1 and reads the stages and the frames it prints on the error output. Times are milliseconds
// counted from the process's creation by the system. `--fresh-cache` gives each start an empty LILYFRAME_CACHE (no
// start-up snapshot from the start before). `--keep` keeps each start's output there (run-<n>.err, run-<n>.out).
// The window is a real one: nothing else should be using the machine while this runs.
import { spawn } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

const argv = process.argv.slice(2);
const split = argv.indexOf('--');
if (split < 0) {
  console.error('usage: node scripts/froglight-start-times.mjs --froglight <exe> [--runs N] [--seconds S] [--label L] [--fresh-cache] [--keep <folder>] [--json <file>] -- <froglight arguments>');
  process.exit(2);
}
const own = argv.slice(0, split);
const appArgs = argv.slice(split + 1);
const option = (name, fallback) => {
  const i = own.indexOf(name);
  return i >= 0 && i + 1 < own.length ? own[i + 1] : fallback;
};
const froglight = option('--froglight', process.env.FROGLIGHT || 'froglight');
const runs = Number(option('--runs', '5'));
const seconds = Number(option('--seconds', '6'));
const label = option('--label', '');
const keep = option('--keep', '');
const jsonFile = option('--json', '');
const freshCache = own.includes('--fresh-cache');
// A frame this long, in milliseconds, is one the user waits for.
const LONG_FRAME = 50;

const STAGE = /^start: (.+?) at ([\d.]+) ms \(cpu: process ([\d.]+) ms, main thread ([\d.]+) ms\)/;
const FRAME =
  /^times: frame (\d+) at ([\d.]+)s: waited ([\d.]+), input ([\d.]+) \(\d+ events\), steps ([\d.]+), scripts ([\d.]+), view ([\d.]+), (?:draw ([\d.]+), present ([\d.]+)|not drawn) ms/;

function runOnce(n) {
  return new Promise((resolve, reject) => {
    const env = { ...process.env, FROGLIGHT_TRACE_START: '1', FROGLIGHT_TRACE_TIMES: '1' };
    let cache = null;
    if (freshCache) {
      cache = fs.mkdtempSync(path.join(os.tmpdir(), 'froglight-start-cache-'));
      env.LILYFRAME_CACHE = cache;
    }
    const child = spawn(froglight, [...appArgs, '--exit-after', String(seconds)], { env, stdio: ['ignore', 'pipe', 'pipe'] });
    let out = '';
    let err = '';
    child.stdout.on('data', (d) => (out += d));
    child.stderr.on('data', (d) => (err += d));
    child.on('error', reject);
    child.on('close', (code) => {
      if (keep) {
        fs.mkdirSync(keep, { recursive: true });
        fs.writeFileSync(path.join(keep, `run-${n}.err`), err);
        fs.writeFileSync(path.join(keep, `run-${n}.out`), out);
      }
      if (cache) fs.rmSync(cache, { recursive: true, force: true });
      resolve({ code, out, err });
    });
  });
}

function read(err) {
  const stage = new Map();
  const frames = [];
  for (const line of err.split(/\r?\n/)) {
    let m = STAGE.exec(line);
    if (m) {
      const name = m[1].replace(/^frame (\d+) drawn \(\d+ quads\)$/, 'frame $1 drawn');
      if (!stage.has(name)) stage.set(name, { at: +m[2], cpu: +m[3], main: +m[4] });
      continue;
    }
    m = FRAME.exec(line);
    if (m) {
      const [scripts, view, draw, present] = [+m[6], +m[7], +(m[8] || 0), +(m[9] || 0)];
      frames.push({ n: +m[1], end: +m[2] * 1000, input: +m[4], scripts, view, draw, present, work: +m[4] + +m[5] + scripts + view + draw + present });
    }
  }
  return { stage, frames };
}

function phases({ stage, frames }) {
  const at = (name) => stage.get(name)?.at;
  const between = (a, b) => (at(a) != null && at(b) != null ? at(b) - at(a) : null);
  // (The frames' times count from `run`'s entry, the "start" stage.)
  const offset = at('start') ?? 0;
  const long = frames.filter((f) => f.work >= LONG_FRAME);
  const last = long.at(-1);
  const worst = frames.reduce((a, f) => (a && a.work >= f.work ? a : f), null);
  return {
    'process to main': at('main entered') ?? null,
    'engine library': between('main entered', 'engine loaded'),
    'engine start': between('engine loaded', 'engine set up'),
    'page compiled (waited)': between('engine set up', 'bundle opened'),
    "scripts' world": between('bundle opened', "scripts' world made"),
    'icon, identity': between("scripts' world made", 'app identity given'),
    'window (GPU device)': between('app identity given', 'window created'),
    renderer: between('window created', 'renderer created'),
    'first layout': between('renderer created', 'frame 1 laid out'),
    'first frame drawn, presented': between('frame 1 laid out', 'first frame presented'),
    'FIRST FRAME ON SCREEN': at('first frame presented') ?? null,
    'scripts started': at('scripts started') ?? null,
    'LAST LONG FRAME DONE': last ? last.end + offset : (at('first frame presented') ?? null),
    'long frames': long.length,
    'longest frame': worst ? worst.work : null,
    'its scripts': worst ? worst.scripts : null,
    'its view': worst ? worst.view : null,
    'its draw': worst ? worst.draw : null,
    'its present': worst ? worst.present : null,
    'main thread CPU at first frame': stage.get('first frame presented')?.main ?? null,
  };
}

const results = [];
for (let n = 1; n <= runs; n++) {
  const r = await runOnce(n);
  const p = phases(read(r.err));
  if (p['FIRST FRAME ON SCREEN'] == null) {
    console.error(`start ${n}: no first frame (exit code ${r.code}); its error output:\n${r.err.split(/\r?\n/).slice(-8).join('\n')}`);
    process.exit(1);
  }
  results.push(p);
}

const names = Object.keys(results[0]);
const number = (v) => (v == null ? '-' : Number.isInteger(v) && v < 20 ? String(v) : v.toFixed(0));
const median = (values) => {
  const v = values.filter((x) => x != null).sort((a, b) => a - b);
  return v.length ? v[Math.floor((v.length - 1) / 2)] : null;
};
console.log(`${froglight} ${appArgs.join(' ')}${label ? `  [${label}]` : ''}`);
console.log(`| phase (ms) | ${results.map((_, i) => `start ${i + 1}`).join(' | ')} | median |`);
console.log(`|---|${results.map(() => '---:').join('|')}|---:|`);
for (const name of names) {
  console.log(`| ${name} | ${results.map((r) => number(r[name])).join(' | ')} | ${number(median(results.map((r) => r[name])))} |`);
}
if (jsonFile) fs.writeFileSync(jsonFile, JSON.stringify({ froglight, arguments: appArgs, label, results }, null, 2));
