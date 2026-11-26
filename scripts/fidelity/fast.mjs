// The fidelity bench's fast mode: FrogLight against Edge 158 and the C# host, page by page, in well under a minute.
// node fast.mjs <config.json> [--before results.json] [--out results.json] [--only page,page] [--keep] [--keep-pages page,page]
//   [--rust-host <LilyFrameDesktop folder>]
//   [--overlay folder [n]]
//   [--site-mode]
//
// What makes the slow way slow is starting processes: a .NET LilyFrameDesktop per page to write its bundle (2-10 s) and
// a FrogLight per shot (3 s before its first frame). Here:
// - bundles are kept in a cache and written again only when the page's files or the C# writer change (then on every
//   core at once);
// - shots are shared out among `workers` FrogLights started once each (`froglight --batch`): each opens its pages one
//   after the other from their bundles, draws each until it has settled as `--capture` does, and compares it on the
//   spot with Edge's picture and the C# host's (pixels within 8 on every channel).
//
// The config (JSON): { "desktop": LilyFrameDesktop's folder (its Engine.dll and lilyframe_ui.dll are used too),
//   "froglight": froglight.exe, "cache": a folder for the bundles, "workers": 16,
//   "engine" (optional): the Engine.dll FrogLight draws with, else the one beside the C# writer,
//   "suites": [ { "name": "corpus", "sites": <folder of sites>, "edge": <folder of site-<page>/edgegpu-<i>.png and
//   edgegpu.json>, "cs": <folder of site-<page>/native-<i>.png> }, … ] }
// Prints the pages where FrogLight is more than 0.1 point under the C# host and, with --before, every page that moved.
// --rust-host <folder>: LilyHostView instead of FrogLight (H4.4): that folder's LilyFrameDesktop --host rust takes each
// shot from the same bundles, `workers` hidden at once, into the cache's rusthost folder; froglight --batch then compares
// those pictures in place of its own.
// --site-mode: FrogLight opens each page's site folder (compiled in the process, as --site and lily-pages show it)
// instead of its bundle; compare with a bundle run's --out to find the pages where the two ways differ.
import fs from 'node:fs';
import path from 'node:path';
import os from 'node:os';
import { spawn } from 'node:child_process';

const argv = process.argv.slice(2);
const flag = (name) => { const i = argv.indexOf(name); return i >= 0 ? argv[i + 1] : null; };
const config = JSON.parse(fs.readFileSync(argv[0], 'utf8'));
const only = flag('--only')?.split(',');
const workers = config.workers || os.availableParallelism?.() || 8;
const t0 = Date.now();
const desktopExe = path.join(config.desktop, 'LilyFrameDesktop.exe');
const env = {
  ...process.env,
  FROG_ENGINE: path.join(config.desktop, 'Engine.dll'),
  LILYFRAME_RUST_UI_LIBRARY: path.join(config.desktop, 'lilyframe_ui.dll'),
  FROG_WINDOW_HIDDEN_ON_CREATE: '1',
  // A video's first picture waited for up to 20 s (5 s otherwise): sixteen FrogLights at once slow its decoder down.
  LILYFRAME_VIDEO_WAIT: process.env.LILYFRAME_VIDEO_WAIT || '20',
};
fs.mkdirSync(config.cache, { recursive: true });

// The C# writer's identity: its assemblies' sizes and times.
const writer = ['LilyFrame.FrogEngine.dll', 'LilyFrameDesktop.dll', 'lilyframe_ui.dll']
  .map((f) => { try { const s = fs.statSync(path.join(config.desktop, f)); return `${f}:${s.size}:${s.mtimeMs}`; } catch { return f; } })
  .join('|');
function newest(dir) {
  let t = 0;
  for (const e of fs.readdirSync(dir, { withFileTypes: true })) {
    const p = path.join(dir, e.name);
    t = Math.max(t, e.isDirectory() ? newest(p) : fs.statSync(p).mtimeMs);
  }
  return t;
}

// The shots: every page of every suite with Edge's references, at each of its scrolls.
const pages = [];
const wrongScheme = [], unknownScheme = [];
for (const suite of config.suites) {
  for (const d of fs.readdirSync(suite.edge).filter((d) => d.startsWith('site-')).sort()) {
    const name = d.slice(5);
    if (only && !only.includes(name)) continue;
    const site = path.join(suite.sites, name);
    const refFile = path.join(suite.edge, d, 'edgegpu.json');
    if (!fs.existsSync(path.join(site, 'index.html')) || !fs.existsSync(refFile)) continue;
    const ref = JSON.parse(fs.readFileSync(refFile, 'utf8'));
    // The hosts are captured in the light scheme: a reference shot in another one measures nothing (twelve pages of
    // the corpus scored about 1 % against dark references, 2026-11-26). edgeref.mjs writes the scheme it shot in.
    if (ref.colorScheme && ref.colorScheme !== 'light') wrongScheme.push(`${suite.name}/${name} (${ref.colorScheme})`);
    else if (!ref.colorScheme) unknownScheme.push(`${suite.name}/${name}`);
    const scrolls = ref.scrolls || [0];
    const bundle = path.join(config.cache, `${suite.name}-${name}.lfb`);
    pages.push({ suite: suite.name, name, site, bundle, scrolls, edge: path.join(suite.edge, d), cs: path.join(suite.cs, d) });
  }
}

if (wrongScheme.length) {
  console.error(`fast.mjs: ${wrongScheme.length} Edge reference(s) not shot in the light colour scheme: ${wrongScheme.join(', ')}.`);
  console.error('Retake them with edgeref.mjs (it forces the light scheme); nothing measured.');
  process.exit(2);
}
if (unknownScheme.length) {
  const shown = unknownScheme.slice(0, 12).join(', ') + (unknownScheme.length > 12 ? `, … (${unknownScheme.length})` : '');
  console.error(`WARNING: ${unknownScheme.length} Edge reference(s) do not say their colour scheme (taken before edgeref.mjs wrote it): ${shown}.`);
  console.error('WARNING: their scores are not to be trusted until they are retaken; FIDELITY_STRICT_SCHEME=1 makes this an error.');
  if (process.env.FIDELITY_STRICT_SCHEME === '1') process.exit(2);
}

// Bundles written again where the page or the writer changed, on every core at once.
function run(exe, args, onLine, log, environment = env) {
  return new Promise((resolve) => {
    const p = spawn(exe, args, { env: environment, windowsHide: true, cwd: config.cache });
    const errors = log ? fs.createWriteStream(log) : null;
    let rest = '';
    p.stdout.on('data', (b) => {
      rest += b.toString();
      const lines = rest.split(/\r?\n/);
      rest = lines.pop();
      for (const l of lines) onLine?.(l);
    });
    p.stderr.on('data', (b) => errors?.write(b));
    p.on('close', (code) => { if (rest) onLine?.(rest); errors?.end(); resolve(code); });
  });
}
async function pool(items, n, f) {
  let next = 0;
  await Promise.all(Array.from({ length: Math.min(n, items.length) }, async () => {
    while (next < items.length) await f(items[next++]);
  }));
}
const stale = pages.filter((p) => {
  const stamp = `${writer}|${newest(p.site)}`;
  p.stamp = stamp;
  try { return !fs.existsSync(p.bundle) || fs.readFileSync(p.bundle + '.stamp', 'utf8') !== stamp; } catch { return true; }
});
// The sites whose state sections honestly take more matching than a bundle's budget (250 million steps; big-mdn-grid
// takes 816 million, big-bootstrap-docs-navbar 628 million): written with the offline tool's explicit budget, and said
// at every run, so that they neither leave the corpus in silence nor stay in it by a budget nobody sees (the audit's
// decision of 2026-11-26). A writer older than the option refuses it: the bundle is then written without.
const RAISED = ['big-mdn-grid', 'big-bootstrap-docs-navbar'];
const raisedHere = pages.filter((p) => RAISED.includes(p.name)).map((p) => `${p.suite}/${p.name}`);
if (raisedHere.length) console.log(`state budget: ${raisedHere.join(', ')} written with --state-budget unlimited (more than a bundle's 250 million steps)`);
await pool(stale, workers, async (p) => {
  fs.rmSync(p.bundle, { force: true });
  const write = (more) => run(desktopExe, ['--site', p.site, '--size', '1000x1000', '--color-scheme', 'light', ...more, '--bundle', p.bundle]);
  if (RAISED.includes(p.name)) {
    await write(['--state-budget', 'unlimited']);
    if (!fs.existsSync(p.bundle)) {
      console.log(`state budget: ${p.suite}/${p.name}: no bundle with --state-budget (a writer older than the option?): written without`);
      await write([]);
    }
  } else {
    await write([]);
  }
  if (fs.existsSync(p.bundle)) fs.writeFileSync(p.bundle + '.stamp', p.stamp);
  else if (RAISED.includes(p.name)) console.log(`state budget: ${p.suite}/${p.name}: NOT WRITTEN (refused?): the page is missing from this run`);
});
// --cs: the C# host's pictures taken again (another C# or core), `workers` hidden LilyFrameDesktops at once, as
// native-<i>.bmp in each suite's "cs" folder (preferred to a native-<i>.png there).
if (argv.includes('--cs')) {
  const jobs = pages.flatMap((p) => p.scrolls.map((y, i) => ({ p, y, i })));
  await pool(jobs, workers, async ({ p, y, i }) => {
    fs.mkdirSync(p.cs, { recursive: true });
    const args = ['--site', p.site, '--size', '1000x1000', '--color-scheme', 'light', '--hidden', '--capture', path.join(p.cs, `native-${i}.bmp`)];
    if (y > 0) args.push('--scroll', String(y));
    // The old picture goes first: a capture that fails must not leave yesterday's standing for today's.
    fs.rmSync(path.join(p.cs, `native-${i}.bmp`), { force: true });
    await run(desktopExe, args);
  });
  // A picture that was not written is an error, said loudly: a LilyFrameDesktop without --hidden (FrogEngine-Csharp
  // before 2026-11-26) wrote none, and the C# column came out as NaN without a word.
  const missing = jobs.filter(({ p, i }) => !fs.existsSync(path.join(p.cs, `native-${i}.bmp`)));
  if (missing.length) {
    console.error(`--cs: ${missing.length} of ${jobs.length} pictures of the C# host were not written (${missing.slice(0, 5).map(({ p, i }) => `${p.name}#${i}`).join(', ')}${missing.length > 5 ? ', …' : ''}); is ${desktopExe} a LilyFrameDesktop that knows --hidden?`);
    process.exit(2);
  }
  console.log(`the C# host's pictures taken again: ${jobs.length} in ${((Date.now() - t0) / 1000).toFixed(1)} s`);
}
const rustHost = flag('--rust-host');
const who = rustHost ? 'LilyHostView' : 'FrogLight';
const rustShot = (p, i) => path.join(config.cache, 'rusthost', `${p.suite}-${p.name}-${i}.bmp`);
if (rustHost) {
  fs.mkdirSync(path.join(config.cache, 'rusthost'), { recursive: true });
  const exe = path.join(rustHost, 'LilyFrameDesktop.exe');
  const jobs = pages.filter((p) => fs.existsSync(p.bundle)).flatMap((p) => p.scrolls.map((y, i) => ({ p, y, i })));
  await pool(jobs, workers, async ({ p, y, i }) => {
    const shot = rustShot(p, i);
    fs.rmSync(shot, { force: true });
    const args = ['--host', 'rust', '--open-bundle', p.bundle, '--site', p.site, '--size', '1000x1000', '--hidden', '--capture', shot];
    if (y > 0) args.push('--scroll', String(y));
    await run(exe, args);
  });
  console.log(`LilyHostView's pictures taken: ${jobs.length} in ${((Date.now() - t0) / 1000).toFixed(1)} s`);
}
const t1 = Date.now();

// The plans: the longest shots first, each to the FrogLight with the least to do so far, by what each shot took last
// time (kept in the cache; a page not timed yet: 50 ms a 100 KB of bundle and 300 ms).
const timesFile = path.join(config.cache, 'times.json');
let times = {};
try { times = JSON.parse(fs.readFileSync(timesFile, 'utf8')); } catch { }
const shots = [];
for (const p of pages) {
  if (!fs.existsSync(p.bundle)) continue;
  const size = fs.statSync(p.bundle).size;
  p.scrolls.forEach((y, i) => {
    const pic = (dir, prefix) => [`${prefix}-${i}.bmp`, `${prefix}-${i}.png`].map((f) => path.join(dir, f)).find((f) => fs.existsSync(f)) ?? '-';
    const keepPages = flag('--keep-pages')?.split(',');
    const keep = argv.includes('--keep') || keepPages?.includes(p.name) ? path.join(p.cs, `flfast-${i}.bmp`) : '-';
    const key = `${p.suite}/${p.name}`;
    const cost = times[`${key}#${i}`] ?? 300 + size / 2000;
    shots.push({ key, index: i, line: [key, i, rustHost ? rustShot(p, i) : argv.includes('--site-mode') ? p.site : p.bundle, y, pic(p.edge, 'edgegpu'), pic(p.cs, 'native'), keep, p.site].join('\t'), cost });
  });
}
shots.sort((a, b) => b.cost - a.cost);
const plans = Array.from({ length: Math.min(workers, shots.length) }, () => ({ lines: [], cost: 0 }));
for (const s of shots) {
  const lightest = plans.reduce((a, b) => (b.cost < a.cost ? b : a));
  lightest.lines.push(s.line);
  lightest.cost += s.cost;
}
// FrogLight draws with the config's "engine" when it names one (an engine it needs ahead of the C# writer's).
const flEnv = config.engine ? { ...env, FROG_ENGINE: config.engine } : env;
const results = {};
// --boxes out.json: the boxes of the nodes with a box-shadow (FROGLIGHT_BATCH_BOXES=1 is set for the FrogLights).
const boxes = {};
if (flag('--boxes')) env.FROGLIGHT_BATCH_BOXES = '1';
const errors = [];
const shotDone = new Set();
await Promise.all(plans.map(async (plan, k) => {
  const file = path.join(config.cache, `plan-${process.pid}-${k}.txt`);
  fs.writeFileSync(file, plan.lines.join('\n'));
  await run(config.froglight, ['--batch', file, '--size', '1000x1000', '--color-scheme', 'light', '--scripts', 'off'], (l) => {
    const f = l.split('\t');
    if (f[0] === 'BOX') (boxes[f[1]] ||= []).push({ shot: +f[2], node: +f[3], tag: f[4], name: f[5], box: [+f[6], +f[7], +f[8], +f[9]] });
    if (f[0] === 'RESULT') {
      (results[f[1]] ||= []).push({ fl: +f[3], cs: +f[4], parity: +f[5], ms: +f[6], frames: +f[7] });
      // (A picture compared, not taken: the shots' costs kept as FrogLight's.)
      if (!rustHost) times[`${f[1]}#${f[2]}`] = +f[6];
      shotDone.add(`${f[1]}#${f[2]}`);
    }
    else if (f[0] === 'ERROR') errors.push(`${f[1]} shot ${f[2]}: ${f[3]}`);
  }, path.join(config.cache, `froglight-${k}.log`), flEnv);
  fs.rmSync(file, { force: true });
}));
const t2 = Date.now();
fs.writeFileSync(timesFile, JSON.stringify(times));
// Every page and every shot answered, or the run says so and fails: a page that gave no picture (FrogLight's shot lost
// under load, a bundle not written) must not leave the corpus silently (2026-11-26: 174 pages counted instead of 175).
const unshot = shots.filter((s) => !shotDone.has(`${s.key}#${s.index}`)).map((s) => `${s.key} shot ${s.index}`);
const unbundled = pages.filter((p) => !fs.existsSync(p.bundle)).map((p) => `${p.suite}/${p.name}`);
if (unshot.length || unbundled.length) {
  console.error(`INCOMPLETE: ${unbundled.length} pages without a bundle, ${unshot.length} shots without a result; the figures below leave them out`);
  for (const l of [...unbundled.map((k) => `${k}: no bundle`), ...unshot].slice(0, 40)) console.error(`  ${l}`);
  process.exitCode = 3;
}

// Per page: the mean of its shots.
const mean = (a, k) => a.reduce((s, x) => s + x[k], 0) / a.length;
const table = {};
for (const [key, list] of Object.entries(results)) {
  table[key] = { fl: mean(list, 'fl'), cs: mean(list, 'cs'), parity: mean(list, 'parity'), shots: list.length, ms: Math.max(...list.map((x) => x.ms)), frames: Math.max(...list.map((x) => x.frames)) };
  table[key].gap = table[key].fl - table[key].cs;
}
if (flag('--boxes')) fs.writeFileSync(flag('--boxes'), JSON.stringify(boxes, null, 1));
const out = flag('--out');
if (out) fs.writeFileSync(out, JSON.stringify(table, null, 1));
const keys = Object.keys(table).sort();
for (const suite of config.suites) {
  const ks = keys.filter((k) => k.startsWith(suite.name + '/'));
  if (!ks.length) continue;
  const m = (f) => ks.reduce((s, k) => s + table[k][f], 0) / ks.length;
  console.log(`${suite.name}: ${ks.length} pages; within 8 of Edge: C# ${m('cs').toFixed(2)} %, ${who} ${m('fl').toFixed(2)} %; parity ${m('parity').toFixed(2)} %`);
}
const under = keys.filter((k) => table[k].gap < -0.1).sort((a, b) => table[a].gap - table[b].gap);
console.log(`${under.length} pages where ${who} is more than 0.1 point under the C# host${under.length ? ':' : ''}`);
for (const k of under) console.log(`  ${k.padEnd(40)} C# ${table[k].cs.toFixed(2).padStart(6)}  ${rustHost ? 'LHV' : 'FL'} ${table[k].fl.toFixed(2).padStart(6)}  gap ${table[k].gap.toFixed(2).padStart(6)}  parity ${table[k].parity.toFixed(2)}`);
const before = flag('--before');
if (before && fs.existsSync(before)) {
  const b = JSON.parse(fs.readFileSync(before, 'utf8'));
  const moved = keys.filter((k) => b[k] && Math.abs(table[k].fl - b[k].fl) > 0.005).sort((x, y) => (table[x].fl - b[x].fl) - (table[y].fl - b[y].fl));
  console.log(`${moved.length} pages moved since ${path.basename(before)}:`);
  for (const k of moved) console.log(`  ${k.padEnd(40)} ${b[k].fl.toFixed(2).padStart(6)} -> ${table[k].fl.toFixed(2).padStart(6)} (${(table[k].fl - b[k].fl >= 0 ? '+' : '') + (table[k].fl - b[k].fl).toFixed(2)})`);
}
if (errors.length) console.log(`${errors.length} shots not taken:\n  ${errors.slice(0, 20).join('\n  ')}`);

// --overlay <folder> [n]: the pictures looked at, not only counted. For the n worst pages against Edge (5 by default)
// and every page that moved by more than 0.05 point since --before, FrogLight's shots are taken again and kept in
// <folder>, each superposed on Edge's and on the C# host's: overlay.mjs's page for a person, diffreport.mjs's JSON,
// mask.png and region-<n>.png for an agent to open; index.html lists them. A percentage alone is no proof.
const overlayAt = argv.indexOf('--overlay');
if (overlayAt >= 0 && argv[overlayAt + 1]) {
  const folder = path.resolve(argv[overlayAt + 1]);
  const worst = /^\d+$/.test(argv[overlayAt + 2] ?? '') ? +argv[overlayAt + 2] : 5;
  const old = before && fs.existsSync(before) ? JSON.parse(fs.readFileSync(before, 'utf8')) : {};
  const delta = (k) => (old[k] ? table[k].fl - old[k].fl : 0);
  const names = Object.keys(table);
  const chosen = [...new Set([...names.slice().sort((x, y) => table[x].fl - table[y].fl).slice(0, worst), ...names.filter((k) => Math.abs(delta(k)) > 0.05)])];
  fs.mkdirSync(folder, { recursive: true });
  const byKey = new Map(pages.map((p) => [`${p.suite}/${p.name}`, p]));
  const found = (dir, prefix, i) => [`${prefix}-${i}.bmp`, `${prefix}-${i}.png`].map((f) => path.join(dir, f)).find((f) => fs.existsSync(f)) ?? '-';
  const kept = [];
  for (const k of chosen) {
    const p = byKey.get(k);
    p.scrolls.forEach((y, i) => {
      const stem = `${p.suite}-${p.name}-${i}`;
      kept.push({ k, i, stem, fl: path.join(folder, `${stem}.bmp`), edge: found(p.edge, 'edgegpu', i), cs: found(p.cs, 'native', i), line: [k, i, p.bundle, y, found(p.edge, 'edgegpu', i), found(p.cs, 'native', i), path.join(folder, `${stem}.bmp`), p.site].join('\t') });
    });
  }
  const plan = path.join(config.cache, `plan-${process.pid}-overlay.txt`);
  fs.writeFileSync(plan, kept.map((s) => s.line).join('\n'));
  await run(config.froglight, ['--batch', plan, '--size', '1000x1000', '--color-scheme', 'light', '--scripts', 'off'], null, path.join(config.cache, 'froglight-overlay.log'));
  fs.rmSync(plan, { force: true });
  const here = path.dirname(new URL(import.meta.url).pathname.replace(/^\/([A-Za-z]:)/, '$1'));
  const rows = [];
  await pool(kept.filter((s) => fs.existsSync(s.fl)), workers, async (s) => {
    const links = [];
    for (const [other, name] of [[s.edge, 'Edge'], [s.cs, 'C#']]) {
      if (other === '-') continue;
      const tag = name === 'Edge' ? 'edge' : 'cs';
      const page = path.join(folder, `${s.stem}-vs-${tag}.html`);
      const report = path.join(folder, `${s.stem}-vs-${tag}`);
      await run(process.execPath, [path.join(here, 'overlay.mjs'), other, s.fl, page, '--a', name, '--b', 'FrogLight']);
      let json = '';
      await run(process.execPath, [path.join(here, 'diffreport.mjs'), other, s.fl, report], (l) => { json += l + '\n'; });
      fs.mkdirSync(report, { recursive: true });
      fs.writeFileSync(path.join(report, 'report.json'), json);
      links.push(`<a href="${path.basename(page)}">${name}</a> (<a href="${path.basename(report)}/mask.png">mask</a>, <a href="${path.basename(report)}/report.json">report</a>)`);
    }
    rows.push({ k: s.k, i: s.i, html: `<tr><td>${s.k}</td><td>${s.i}</td><td>${table[s.k].fl.toFixed(2)}</td><td>${old[s.k] ? (delta(s.k) >= 0 ? '+' : '') + delta(s.k).toFixed(2) : ''}</td><td>${links.join(' · ')}</td></tr>` });
  });
  rows.sort((a, b) => (a.k < b.k ? -1 : a.k > b.k ? 1 : a.i - b.i));
  fs.writeFileSync(path.join(folder, 'index.html'), `<!doctype html><meta charset="utf-8"><title>overlays</title><style>body{font:14px system-ui;margin:20px}td,th{padding:3px 10px;text-align:left}</style>`
    + `<h1>FrogLight superposed on Edge and on the C# host</h1><p>The ${worst} worst pages against Edge and every page that moved by more than 0.05 point${before ? ' since ' + path.basename(before) : ''}.</p>`
    + `<table><tr><th>page</th><th>shot</th><th>FrogLight %</th><th>moved</th><th>superposed on</th></tr>${rows.map((r) => r.html).join('')}</table>`);
  console.log(`overlays: ${rows.length} shots of ${chosen.length} pages in ${folder} (index.html; each <shot>-vs-edge/ and -vs-cs/ has report.json, mask.png, region-<n>.png)`);
}
const slow = keys.sort((a, b) => table[b].ms - table[a].ms).slice(0, 3).map((k) => `${k} ${table[k].ms} ms`).join(', ');
console.log(`${shots.length} shots compared on ${plans.length} FrogLights: bundles ${((t1 - t0) / 1000).toFixed(1)} s (${stale.length} written), shots ${((t2 - t1) / 1000).toFixed(1)} s; slowest shots: ${slow}`);
