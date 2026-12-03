'use strict';
// Mutants of the report reader, by hand (there is no mutation tool for Froglet): one small change at a time to a
// source of tools/scalpel-report/ (a comparison turned, a bound moved by one, a condition forced, a constant halved),
// the reader built again, and the tests run: test/scalpel-report.test.cjs and the reader's own *_test.flet. A mutant
// the tests do not notice is printed with its place.
//
//   FROG_CLI=<frog> node tools/scalpel-report/mutants.cjs [--files scan,text,…] [--every n] [--max n] [--minutes m] [--out file]
//
// --every n takes one mutant in n of each file (1: all). Everything happens in a copy of tools/, lib/ and the test,
// under the system's temporary folder: this checkout is not touched.
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { spawnSync } = require('node:child_process');

const ROOT = path.join(__dirname, '..', '..');
const FROG = process.env.FROG_CLI || 'frog';
const arg = (name, fallback) => {
  const i = process.argv.indexOf(`--${name}`);
  return i > 0 ? process.argv[i + 1] : fallback;
};
const FILES = arg('files', 'scan,text,sort,model,reader,trace,logs,blackbox,memory,saved,interpret,report').split(',');
const EVERY = Number(arg('every', '1'));
const MINUTES = Number(arg('minutes', '600'));
const OUT = arg('out', null);
// (--max n: at most n mutants of each file, spread over it.)
const MAX = Number(arg('max', '0'));

/** The changes tried on a line of code: [what, the line changed], each a different program. */
function mutantsOf(line) {
  const code = line.replace(/\/\/.*$/, '');
  if (!code.trim() || code.trim().startsWith('///') || /^\s*(include|export record|record)\b/.test(code)) return [];
  const out = [];
  // (Text between quotes is left alone: a message's words are not the program's.)
  const spans = [];
  for (const m of code.matchAll(/"(?:[^"\\]|\\.)*"/g)) spans.push([m.index, m.index + m[0].length]);
  const inText = (i) => spans.some(([a, b]) => i >= a && i < b);
  const swap = (pattern, replacement, what) => {
    for (const m of code.matchAll(pattern)) {
      if (inText(m.index)) continue;
      const to = typeof replacement === 'function' ? replacement(m) : replacement;
      if (to === null) continue;
      out.push([`${what} at column ${m.index + 1}`, line.slice(0, m.index) + to + line.slice(m.index + m[0].length)]);
    }
  };
  swap(/ <= /g, ' < ', '<= to <');
  swap(/ >= /g, ' > ', '>= to >');
  swap(/ < /g, ' <= ', '< to <=');
  swap(/ > /g, ' >= ', '> to >=');
  swap(/ == /g, ' != ', '== to !=');
  swap(/ != /g, ' == ', '!= to ==');
  swap(/ && /g, ' || ', '&& to ||');
  swap(/ \|\| /g, ' && ', '|| to &&');
  swap(/ \+ 1\b/g, ' + 2', '+ 1 to + 2');
  swap(/ - 1\b/g, ' - 0', '- 1 to - 0');
  swap(/\btrue\b/g, 'false', 'true to false');
  swap(/\bfalse\b/g, 'true', 'false to true');
  swap(/\bif \((?!true\)|false\))/g, 'if (false && (', null);
  // A condition forced off: the line's block never runs.
  const guard = /^(\s*)(?:\} else )?if \((.*)\) \{(.*)$/.exec(code);
  if (guard && !/^\s*\} else if/.test(code)) out.push(['condition forced false', line.replace(/if \(/, 'if (false && (').replace(/\) \{/, ')) {')]);
  // A bound halved or doubled.
  const bound = /^(export fun [A-Z_]+\(\): Int \{ return )(\d+)(; \})/.exec(code);
  if (bound && Number(bound[2]) > 3) {
    out.push(['bound halved', `${bound[1]}${Math.floor(Number(bound[2]) / 2)}${bound[3]}`]);
    out.push(['bound doubled', `${bound[1]}${Number(bound[2]) * 2}${bound[3]}`]);
  }
  // A statement dropped: a break, a continue, an early return.
  if (/^\s*(break|continue);\s*$/.test(code)) out.push(['statement dropped', line.replace(/(break|continue);/, '')]);
  return out;
}

function run(command, args, options = {}) {
  return spawnSync(command, args, { encoding: 'utf8', timeout: 180000, ...options });
}

function main() {
  const work = fs.mkdtempSync(path.join(os.tmpdir(), 'scalpel-report-mutants-'));
  for (const part of ['tools', 'lib', 'package.json']) fs.cpSync(path.join(ROOT, part), path.join(work, part), { recursive: true });
  fs.mkdirSync(path.join(work, 'test'));
  fs.copyFileSync(path.join(ROOT, 'test', 'scalpel-report.test.cjs'), path.join(work, 'test', 'scalpel-report.test.cjs'));
  const sources = path.join(work, 'tools', 'scalpel-report');
  const BUILT = path.join(sources, 'built', 'scalpel_report.mjs');
  const TEST = path.join(work, 'test', 'scalpel-report.test.cjs');
  const tests = fs.readdirSync(sources).filter((x) => x.endsWith('_test.flet')).map((x) => path.join(sources, x));
  const started = Date.now();
  const tally = { tried: 0, killed: 0, unviable: 0, survived: [] };
  const say = (line) => {
    process.stdout.write(`${line}\n`);
    if (OUT) fs.appendFileSync(OUT, `${line}\n`);
  };
  /** Whether the tests notice the sources as they are in the copy: 'killed', 'survived' or 'unviable'. */
  const judge = () => {
    const out = path.join(work, 'out');
    fs.rmSync(out, { recursive: true, force: true });
    const built = run(FROG, ['build', '--target', 'web', path.join(sources, 'scalpel_report.flet'), '-o', out, '--plain']);
    if (built.status !== 0) return 'unviable';
    const own = run(FROG, ['test', ...tests, '--plain']);
    if (own.status !== 0) return 'killed';
    fs.writeFileSync(BUILT, fs.readFileSync(path.join(out, 'scalpel_report.js'), 'utf8'));
    const node = run(process.execPath, ['--test', TEST], { env: { ...process.env, FROG_CLI: '' } });
    return node.status === 0 ? 'survived' : 'killed';
  };
  try {
    if (judge() !== 'survived') throw new Error('the tests do not pass before any mutant');
    for (const name of FILES) {
      const file = path.join(sources, `${name}.flet`);
      const text = fs.readFileSync(file, 'utf8');
      const lines = text.split('\n');
      const all = [];
      lines.forEach((line, i) => mutantsOf(line).forEach(([what, changed]) => all.push({ line: i, what, changed })));
      const every = MAX > 0 ? Math.max(EVERY, Math.ceil(all.length / MAX)) : EVERY;
      const picked = all.filter((_, i) => i % every === 0);
      say(`${name}.flet: ${all.length} mutants, ${picked.length} tried`);
      for (const mutant of picked) {
        if (Date.now() - started > MINUTES * 60000) {
          say(`stopped after ${MINUTES} minutes`);
          break;
        }
        const changed = lines.slice();
        changed[mutant.line] = mutant.changed;
        fs.writeFileSync(file, changed.join('\n'));
        const verdict = judge();
        tally.tried += 1;
        if (verdict === 'killed') tally.killed += 1;
        else if (verdict === 'unviable') tally.unviable += 1;
        else {
          tally.survived.push(`${name}.flet:${mutant.line + 1}: ${mutant.what}`);
          say(`SURVIVED ${name}.flet:${mutant.line + 1}: ${mutant.what}\n    ${lines[mutant.line].trim()}\n    ${mutant.changed.trim()}`);
        }
      }
      fs.writeFileSync(file, text);
    }
  } finally {
    fs.rmSync(work, { recursive: true, force: true });
  }
  say(`${tally.tried} tried: ${tally.killed} killed, ${tally.survived.length} survived, ${tally.unviable} do not build (${Math.round((Date.now() - started) / 1000)} s)`);
  process.exitCode = tally.survived.length ? 1 : 0;
}

main();
