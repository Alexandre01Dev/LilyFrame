// Every fidelity suite against Edge 158 in one command, then one report. Each suite runs in processes started once and
// fed page after page (FrogLight's --batch, lilyframe-wpt's workers), never a process a page:
//
//   bench     the site corpus and lily-tests, pixels within 8 of Edge's GPU pictures (fast.mjs);
//   boxes     WPT, every element's box against Edge's to 0.5 px (lilyframe-wpt run, Edge's walk cached);
//   reftests  WPT's reftests by picture, the test and its reference drawn and compared by FrogLight (reftest.mjs).
//
//   node all.mjs <config.json> [--only bench,boxes,reftests] [--label text] [--before <run folder>]
//                [--hot <froglight_core.dll>] [--watch]
//
// --hot (or "hotCore" in the config): every FrogLight of the run runs from that DLL (froglight --hot: the build of
// native/froglight-core, `cargo build --profile hot`, seconds after a change where the release build of froglight.exe
// takes minutes); the run takes a copy of it first, so a build landing during the run is the next run's. --watch (with
// --hot): once the run is done, each new build of the DLL runs the suites again (--only's), each run compared with the one
// before in its report. WPT's boxes are lilyframe-wpt's, not FrogLight's: --hot leaves them to their own build.
//
// The config (JSON; paths of this machine, kept outside the repository):
//   { "froglight": froglight.exe, "engine": Engine.dll, "wptBench": lilyframe-wpt.exe, "workers": 8,
//     "runs": folder of the runs, "wpt": WPT checkout, "wptEdgeCache": Edge's walks (edge-refs.mjs),
//     "reftestSize": "800x600", "reftestFrames": 3, "suites": [ fast.mjs's suites ] }
// A run writes <runs>/<date>-<label>/: bench.json, boxes/ and reftests/ (each suite's own files), summary.json and
// report.md: by suite; by WPT domain, boxes and reftests side by side (what of HTML and CSS holds); the worst pages of
// the bench; what was won and lost since the run before (--before, else the last run of the folder).
import fs from 'node:fs';
import path from 'node:path';
import { spawn, spawnSync } from 'node:child_process';

const argv = process.argv.slice(2);
const flag = (name) => { const i = argv.indexOf(name); return i >= 0 ? argv[i + 1] : null; };
if (!argv[0] || argv[0].startsWith('--')) {
  console.error('node all.mjs <config.json> [--only bench,boxes,reftests] [--label text] [--before <run folder>] [--hot <froglight_core.dll>] [--watch]');
  process.exit(2);
}
const config = JSON.parse(fs.readFileSync(argv[0], 'utf8'));
const only = flag('--only')?.split(',');
const wanted = (s) => !only || only.includes(s);
const here = path.dirname(new URL(import.meta.url).pathname.replace(/^\/([A-Za-z]:)/, '$1'));
const repo = path.resolve(here, '..', '..');
const label = (flag('--label') ?? '').replace(/[^\w.-]+/g, '-');
const stamp = new Date().toISOString().slice(0, 16).replace(/[:T]/g, '-');
const runs = path.resolve(config.runs);
fs.mkdirSync(runs, { recursive: true });
const previous = fs.readdirSync(runs).filter((d) => fs.existsSync(path.join(runs, d, 'summary.json'))).sort().pop();
const before = flag('--before') ?? (previous ? path.join(runs, previous) : null);
const out = path.join(runs, stamp + (label ? '-' + label : ''));
fs.mkdirSync(out, { recursive: true });
const workers = config.workers || 8;
// --hot: this run's FrogLights on a copy of the DLL as it is now (FROGLIGHT_HOT, which froglight.exe reads), removed at
// the end.
const hotDll = flag('--hot') ?? config.hotCore ?? null;
let hotCopy = null;
if (hotDll) {
  if (!fs.existsSync(hotDll)) { console.error(`${hotDll} not found: cargo build --profile hot --manifest-path native/froglight-core/Cargo.toml`); process.exit(2); }
  hotCopy = path.join(out, path.basename(hotDll));
  fs.copyFileSync(hotDll, hotCopy);
  process.env.FROGLIGHT_HOT = hotCopy;
}
const t0 = Date.now();
const seconds = (t) => Math.round((Date.now() - t) / 1000);

function run(exe, args, log) {
  return new Promise((resolve) => {
    const file = fs.createWriteStream(log);
    const p = spawn(exe, args, { windowsHide: true });
    p.stdout.pipe(file, { end: false });
    p.stderr.pipe(file, { end: false });
    p.on('close', (code) => { file.end(); resolve(code); });
  });
}
const steps = {};
async function step(name, f) {
  if (!wanted(name)) return;
  const t = Date.now();
  process.stdout.write(`${name}... `);
  const code = await f();
  steps[name] = { seconds: seconds(t), code };
  console.log(`${steps[name].seconds} s${code ? ` (exit code ${code}, see ${name}.log)` : ''}`);
}

// Edge's pictures, cached: taken (edgeref.mjs, Edge headless) only for a suite marked "takeEdge" and only for its pages
// that have none or changed since theirs (a file of the site newer than edgegpu.json): a new case costs a second or two.
const newest = (dir) => fs.readdirSync(dir, { withFileTypes: true }).reduce((m, e) => Math.max(m, e.isDirectory() ? newest(path.join(dir, e.name)) : fs.statSync(path.join(dir, e.name)).mtimeMs), 0);
for (const suite of wanted('bench') ? config.suites.filter((s) => s.takeEdge) : []) {
  const stale = fs.readdirSync(suite.sites).filter((name) => {
    if (!fs.existsSync(path.join(suite.sites, name, 'index.html'))) return false;
    const ref = path.join(suite.edge, 'site-' + name, 'edgegpu.json');
    return !fs.existsSync(ref) || fs.statSync(ref).mtimeMs < newest(path.join(suite.sites, name));
  });
  if (!stale.length) continue;
  const t = Date.now();
  process.stdout.write(`Edge's pictures for ${stale.length} page(s) of ${suite.name}... `);
  await new Promise((resolve) => spawn(process.execPath, [path.join(here, 'edgeref.mjs'), runs, runs, 'edge', ...stale],
    { windowsHide: true, stdio: 'ignore', env: { ...process.env, EDGEREF_SITES: suite.sites, EDGEREF_OUT: suite.edge } }).on('close', resolve));
  console.log(`${seconds(t)} s`);
}

// The bench: fast.mjs over the suites that have Edge's pictures.
await step('bench', async () => {
  const cfg = path.join(out, 'bench-config.json');
  fs.writeFileSync(cfg, JSON.stringify({ froglight: config.froglight, engine: config.engine, workers, cache: path.join(runs, 'bench-cache'),
    // (The C# host's last pictures, where a suite has them; a new suite has none.)
    suites: config.suites.map((s) => ({ name: s.name, sites: s.sites, edge: s.edge, cs: s.cs ?? path.join(runs, 'no-cs') })) }, null, 1));
  return run(process.execPath, [path.join(here, 'fast.mjs'), cfg, '--out', path.join(out, 'bench.json')], path.join(out, 'bench.log'));
});

// WPT's page list: the checkout walked once per commit (minutes), kept beside the runs.
let list = null;
if (wanted('boxes') || wanted('reftests')) {
  const head = spawnSync('git', ['-C', config.wpt, 'rev-parse', 'HEAD'], { encoding: 'utf8', windowsHide: true });
  const commit = head.status === 0 ? head.stdout.trim() : 'unknown';
  list = config.wptList ?? path.join(runs, `wpt-pages-${commit.slice(0, 8)}.tsv`);
  if (!fs.existsSync(list)) {
    const t = Date.now();
    process.stdout.write(`listing WPT's pages once for ${commit.slice(0, 8)} (kept as ${path.basename(list)})... `);
    const text = await new Promise((resolve) => {
      let s = '';
      const p = spawn(config.wptBench, ['list', '--all', '--wpt', config.wpt], { windowsHide: true });
      p.stdout.on('data', (b) => (s += b));
      p.on('close', () => resolve(s));
    });
    fs.writeFileSync(list + '.part', text);
    fs.renameSync(list + '.part', list);
    console.log(`${seconds(t)} s`);
  }
}

await step('boxes', () => run(config.wptBench, ['run', '--wpt', config.wpt, '--cache', config.wptEdgeCache, '--list', list, '--out', path.join(out, 'boxes'), '--jobs', String(workers), '--label', label || stamp], path.join(out, 'boxes.log')));

await step('reftests', () => run(process.execPath, [path.join(repo, 'native', 'lilyframe-wpt', 'reftest.mjs'), '--wpt', config.wpt, '--froglight', config.froglight,
  ...(config.engine ? ['--engine', config.engine] : []), '--list', list, '--out', path.join(out, 'reftests'), '--workers', String(workers),
  '--size', config.reftestSize || '800x600', ...(config.reftestFrames ? ['--frames', String(config.reftestFrames)] : []), '--label', label || stamp], path.join(out, 'reftests.log')));

// The summary: what each suite says, by domain for WPT.
const read = (dir, file) => { try { return JSON.parse(fs.readFileSync(path.join(dir, file), 'utf8')); } catch { return null; } };
function summarize(dir) {
  const s = { bench: {}, boxes: null, reftests: null, domains: {} };
  const bench = read(dir, 'bench.json');
  if (bench) {
    for (const [key, r] of Object.entries(bench)) (s.bench[key.split('/')[0]] ||= {})[key.split('/').slice(1).join('/')] = +r.fl.toFixed(3);
  }
  for (const kind of ['boxes', 'reftests']) {
    const r = read(path.join(dir, kind), kind === 'boxes' ? 'results.json' : 'reftests.json');
    if (!r) continue;
    const pages = {};
    const totals = { tried: 0, pass: 0 };
    for (const p of r.pages) {
      if (p.status === 'skipped' || p.status === 'no-reference') continue;
      pages[p.page] = p.status;
      const d = (s.domains[p.domain] ||= {});
      const c = (d[kind] ||= { tried: 0, pass: 0 });
      c.tried++; totals.tried++;
      if (p.status === 'pass') { c.pass++; totals.pass++; }
    }
    s[kind] = { ...totals, seconds: r.meta?.seconds, pages };
  }
  return s;
}
const now = summarize(out);
const then = before ? summarize(before) : null;
const pct = (n, d) => (d ? (100 * n / d).toFixed(1) + ' %' : '–');
const mean = (o) => { const v = Object.values(o); return v.length ? v.reduce((a, b) => a + b, 0) / v.length : NaN; };

let md = `# Fidelity against Edge 158, ${stamp}${label ? ` (${label})` : ''}\n\n`;
md += `FrogLight \`${config.froglight}\`${hotDll ? ` running \`${hotDll}\` (--hot)` : ''}, engine \`${config.engine}\`, ${workers} processes a suite. ${seconds(t0)} s in all`
  + ` (${Object.entries(steps).map(([k, v]) => `${k} ${v.seconds} s`).join(', ')}).${before ? ` Compared with \`${path.basename(before)}\`.` : ''}\n\n`;
md += '| Suite | What | Result | Before |\n|---|---|---|---|\n';
for (const [suite, pages] of Object.entries(now.bench)) {
  const old = then?.bench[suite];
  md += `| bench ${suite} | ${Object.keys(pages).length} pages, pixels within 8 of Edge | ${mean(pages).toFixed(2)} % | ${old ? mean(old).toFixed(2) + ' %' : ''} |\n`;
}
for (const kind of ['boxes', 'reftests']) {
  const r = now[kind];
  if (!r) continue;
  const old = then?.[kind];
  md += `| WPT ${kind} | ${r.tried} pages ${kind === 'boxes' ? 'laid out, every box within 0.5 px' : 'drawn with their reference'} | ${r.pass} passed, ${pct(r.pass, r.tried)} | ${old ? `${old.pass}, ${pct(old.pass, old.tried)}` : ''} |\n`;
}
// What moved since the run before.
if (then) {
  md += '\n## Moved since the run before\n\n';
  for (const kind of ['boxes', 'reftests']) {
    if (!now[kind] || !then[kind]) continue;
    const won = [], lost = [];
    for (const [p, st] of Object.entries(now[kind].pages)) {
      const was = then[kind].pages[p];
      if (!was || was === st) continue;
      if (st === 'pass') won.push(p); else if (was === 'pass') lost.push(p);
    }
    md += `- WPT ${kind}: ${won.length} won, ${lost.length} lost${lost.length ? `: ${lost.slice(0, 15).join(', ')}${lost.length > 15 ? ', …' : ''}` : ''}\n`;
    fs.writeFileSync(path.join(out, `${kind}-moved.json`), JSON.stringify({ won, lost }, null, 1));
  }
  for (const [suite, pages] of Object.entries(now.bench)) {
    const old = then.bench[suite] || {};
    const moved = Object.keys(pages).filter((p) => old[p] !== undefined && Math.abs(pages[p] - old[p]) > 0.05).sort((a, b) => (pages[a] - old[a]) - (pages[b] - old[b]));
    md += `- bench ${suite}: ${moved.length} pages moved by more than 0.05 point${moved.length ? ': ' + moved.slice(0, 15).map((p) => `${p} ${(pages[p] - old[p] >= 0 ? '+' : '') + (pages[p] - old[p]).toFixed(2)}`).join(', ') : ''}\n`;
  }
}
// By domain: what of HTML and CSS holds.
const domains = Object.keys(now.domains).sort();
if (domains.length) {
  md += '\n## WPT by domain\n\n| Domain | Boxes passed | Reftests passed |\n|---|---|---|\n';
  for (const d of domains) {
    const { boxes, reftests } = now.domains[d];
    md += `| ${d} | ${boxes ? `${boxes.pass}/${boxes.tried} (${pct(boxes.pass, boxes.tried)})` : '–'} | ${reftests ? `${reftests.pass}/${reftests.tried} (${pct(reftests.pass, reftests.tried)})` : '–'} |\n`;
  }
}
for (const [suite, pages] of Object.entries(now.bench)) {
  const worst = Object.entries(pages).sort((a, b) => a[1] - b[1]).slice(0, 15);
  md += `\n## Bench ${suite}: the 15 pages furthest from Edge\n\n${worst.map(([p, v]) => `- ${p}: ${v.toFixed(2)} %`).join('\n')}\n`;
}
md += `\nFiles: \`bench.json\`, \`boxes/\` (results.json, report.md), \`reftests/\` (reftests.json, report.md, failures/ with masks), the logs.\n`;
fs.writeFileSync(path.join(out, 'report.md'), md);
fs.writeFileSync(path.join(out, 'summary.json'), JSON.stringify({ stamp, label, seconds: seconds(t0), steps, ...now }, null, 0));
console.log('\n' + md.split('\n## ')[0].trim());
console.log(`\n${out}\\report.md`);
if (hotCopy) fs.rmSync(hotCopy, { force: true });

// --watch: each new build of the DLL (its size or time changed, then still for 400 ms) runs the suites again, as this
// command without --watch; Ctrl+C ends it.
if (hotDll && argv.includes('--watch')) {
  const script = new URL(import.meta.url).pathname.replace(/^\/([A-Za-z]:)/, '$1');
  const once = argv.filter((a) => a !== '--watch');
  const stampOf = () => { try { const st = fs.statSync(hotDll); return `${st.size}:${st.mtimeMs}`; } catch { return null; } };
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  let last = stampOf();
  for (;;) {
    console.log(`\nwatching ${hotDll}: the next build runs ${only ? only.join(', ') : 'every suite'} again (Ctrl+C to stop)`);
    for (;;) {
      await sleep(300);
      const now = stampOf();
      if (!now || now === last) continue;
      await sleep(400);
      if (stampOf() !== now) continue;
      last = now;
      break;
    }
    await new Promise((resolve) => spawn(process.execPath, [script, ...once], { stdio: 'inherit', windowsHide: true }).on('close', resolve));
  }
}
