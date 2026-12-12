// The reftests judged by their pictures: each test page and its reference (`<link rel=match>`) drawn by FrogLight (the
// Rust compiler and the core, through `froglight --batch`, `site:<folder>|<page>` lines), which compares the two in
// memory and answers the pixels differing and the largest difference. WPT's rule: the two pictures are the same, but
// for what the test's `<meta name=fuzzy>` allows (a largest channel difference and a number of differing pixels). The
// first --masks failures of a domain are drawn again and kept: diffreport.mjs's regions and hints, mask.png and
// region-<n>.png. Until 2026-12-12 every picture went through a BMP that this script read and compared on its one
// thread, with a diffreport.mjs process a failure: 27 min for the 18,050 reftests.
//
//   node reftest.mjs --wpt <checkout> --froglight <froglight.exe> --engine <Engine.dll> --list <pages.tsv> --out <folder>
//                    [--workers 4] [--size 800x600] [--masks 5] [--frames n] [--domain css/css-flexbox,…] [--filter <text>]
//
// --frames: the frames each page is drawn before its picture (FrogLight's --frames, 30 by default; scripts are off and
// a page still settling is drawn on until it rests).
//
// pages.tsv: `lilyframe-wpt list --wpt <checkout>` (path, domain, why not tried, reference). Writes <out>/reftests.json
// (a results file lilyframe-wpt and the dashboard read: status pass, fail, not-compiled, skipped) and <out>/report.md.
import fs from 'node:fs';
import path from 'node:path';
import os from 'node:os';
import { spawn } from 'node:child_process';

const args = process.argv.slice(2);
const opt = (name, fallback) => { const i = args.indexOf('--' + name); return i < 0 ? fallback : args[i + 1]; };
const WPT = path.resolve(opt('wpt'));
const FROGLIGHT = path.resolve(opt('froglight'));
const ENGINE = opt('engine') ? path.resolve(opt('engine')) : null;
const OUT = path.resolve(opt('out', 'reftest-out'));
const WORKERS = Number(opt('workers', 4));
const SIZE = opt('size', '800x600');
const MASKS = Number(opt('masks', 5));
const FRAMES = opt('frames') ? Number(opt('frames')) : null;
const DOMAINS = opt('domain')?.split(',').map(d => d.trim());
const FILTER = opt('filter')?.toLowerCase();
const SKILL = process.env.IMAGE_DIFF_SKILL || 'C:/Users/Alexandre/.claude/skills/image-diff';
const started = Date.now();
fs.mkdirSync(path.join(OUT, 'shots'), { recursive: true });
fs.mkdirSync(path.join(OUT, 'failures'), { recursive: true });

// The pairs: tried pages with a reference whose file exists.
const pages = fs.readFileSync(opt('list'), 'utf8').split(/\r?\n/).filter(Boolean).map(l => { const [page, domain, skipped, reference] = l.split('\t'); return { page, domain, skipped, reference }; })
  .filter(p => (!DOMAINS || DOMAINS.includes(p.domain)) && (!FILTER || p.page.toLowerCase().includes(FILTER)));
const outcomes = [];
const pairs = [];
for (const p of pages) {
  if (p.skipped) { outcomes.push({ page: p.page, domain: p.domain, status: 'skipped', reason: p.skipped }); continue; }
  if (!p.reference) { outcomes.push({ page: p.page, domain: p.domain, status: 'skipped', reason: 'not a reftest (no rel=match)' }); continue; }
  const ref = p.reference.startsWith('/') ? p.reference.slice(1) : path.posix.normalize(path.posix.join(path.posix.dirname(p.page), p.reference.split(/[?#]/)[0]));
  if (!fs.existsSync(path.join(WPT, ref))) { outcomes.push({ page: p.page, domain: p.domain, status: 'skipped', reason: 'its reference is not in the checkout' }); continue; }
  if (/\.svg$/i.test(ref)) { outcomes.push({ page: p.page, domain: p.domain, status: 'skipped', reason: 'its reference is an SVG document' }); continue; }
  pairs.push({ ...p, ref, html: fs.readFileSync(path.join(WPT, p.page), 'utf8') });
}

// WPT's fuzzy: `maxDifference=a-b;totalPixels=c-d` (or `a-b;c-d`), possibly for one reference: the upper bounds taken.
function fuzzy(html) {
  const m = /<meta\s+name=["']?fuzzy["']?\s+content=["']([^"']+)["']/i.exec(html);
  if (!m) return { diff: 0, pixels: 0 };
  const value = m[1].includes(':') ? m[1].slice(m[1].indexOf(':') + 1) : m[1];
  const parts = value.split(';').map(s => s.trim());
  const upper = s => { const r = s.replace(/^[a-zA-Z]+\s*=\s*/, '').split('-'); return Number(r[r.length - 1]) || 0; };
  return { diff: upper(parts[0] || '0'), pixels: upper(parts[1] || '0') };
}

// The pairs, the tests sharing a reference kept together (FrogLight draws a reference once for the lines that follow),
// shared out among the FrogLights by their number of pages. Each line draws the test, then its reference
// (`site:<folder>|<page>` in Edge's column), and FrogLight compares the two in memory: no picture written, none read
// again here. FROGLIGHT_BATCH answers `RESULT page 0 within8 - - ms frames differing max flat`.
const groups = new Map();
for (const p of pairs) { if (!groups.has(p.ref)) groups.set(p.ref, []); groups.get(p.ref).push(p); }
console.log(`${pages.length} pages: ${pairs.length} reftests to draw (${groups.size} references), ${outcomes.length} not judged by picture.`);
const env = { ...process.env, FROG_WINDOW_HIDDEN_ON_CREATE: '1' };
if (ENGINE) env.FROG_ENGINE = ENGINE;
const batchArgs = plan => ['--batch', plan, '--size', SIZE, '--color-scheme', 'light', '--scripts', 'off', '--scrollbar', 'chrome', ...(FRAMES ? ['--frames', String(FRAMES)] : [])];
const lineOf = (p, keepA = '-', keepB = '-') => [p.page, 0, `site:${WPT}|${p.page}`, 0, `site:${WPT}|${p.ref}`, '-', keepA].join('\t')
  + (keepB === '-' ? '' : `\n${[p.ref, 0, `site:${WPT}|${p.ref}`, 0, '-', '-', keepB].join('\t')}`);
let judged = 0;
const masksBy = new Map();
const toMask = [];
function judge(p, f) {
  const o = { page: p.page, domain: p.domain, reference: p.ref };
  if (f[0] === 'ERROR') {
    const why = f.slice(3).join(' ');
    o.status = 'not-compiled';
    o.reason = why.startsWith('the reference:') ? why : `the test: ${why}`;
  } else {
    const [within8, differing, worst, flat] = [+f[3], +f[8], +f[9], f[10] === '1'];
    const { diff, pixels } = fuzzy(p.html);
    const pass = differing === 0 || (worst <= diff && differing <= pixels);
    Object.assign(o, { status: pass ? 'pass' : 'fail', differing, maxDiff: worst, within8: +within8.toFixed(3), fuzzy: diff || pixels ? `${diff};${pixels}` : '' });
    if (flat) o.blank = true;
    if (!pass) {
      o.signature = worst <= 8 ? 'antialiasing (every pixel within 8)' : differing < 50 ? `a few pixels (${differing}, up to ${worst})` : 'drawn differently';
      const n = masksBy.get(p.domain) || 0;
      masksBy.set(p.domain, n + 1);
      if (n < MASKS) toMask.push({ p, o });
    }
  }
  outcomes.push(o);
  if (++judged % 2000 === 0) console.log(`  ${judged}/${pairs.length} judged in ${((Date.now() - started) / 1000).toFixed(0)} s`);
}

// A FrogLight a queue; one that ends on a page leaves that page not drawn, the rest go to a new FrogLight.
async function batch(n, queue, line, onLine) {
  while (queue.length) {
    const plan = path.join(OUT, `plan-${n}.txt`);
    fs.writeFileSync(plan, queue.map(line).join('\n'));
    const seen = new Set();
    await new Promise(resolve => {
      const child = spawn(FROGLIGHT, batchArgs(plan), { env, windowsHide: true });
      let rest = '';
      child.stdout.on('data', b => {
        rest += b; const lines = rest.split(/\r?\n/); rest = lines.pop();
        for (const l of lines) {
          const f = l.split('\t');
          if (f[0] !== 'RESULT' && f[0] !== 'ERROR') continue;
          if (!seen.has(f[1])) { seen.add(f[1]); onLine(f); }
        }
      });
      child.stderr.on('data', () => { });
      child.on('close', resolve);
    });
    fs.rmSync(plan, { force: true });
    const left = queue.filter(p => !seen.has(p.page));
    if (left.length) onLine(['ERROR', left[0].page, '0', 'FrogLight ended on this page'], left[0]);
    queue = left.slice(1);
  }
}
// Pages cost very different times (a domain of big grids, one of tiny boxes): the pairs go in chunks of about a sixth
// of a FrogLight's share, each FrogLight taking the next chunk when it is done (a FrogLight started a chunk: half a
// second), so that none is left alone at the end with a slow domain. A reference's tests stay in one chunk.
const chunks = [];
const size = Math.max(50, Math.ceil(pairs.length / (WORKERS * 6)));
for (const g of groups.values()) {
  if (!chunks.length || chunks[chunks.length - 1].length >= size) chunks.push([]);
  chunks[chunks.length - 1].push(...g);
}
const byPage = new Map(pairs.map(p => [p.page, p]));
let nextChunk = 0;
await Promise.all(Array.from({ length: Math.min(WORKERS, chunks.length) }, async (_, n) => {
  while (nextChunk < chunks.length) await batch(n, chunks[nextChunk++], p => lineOf(p), (f, p) => { const pair = p || byPage.get(f[1]); if (pair && !pair.judged) { pair.judged = true; judge(pair, f); } });
}));

// The first --masks failures of each domain looked at: both pictures drawn again and kept, diffreport.mjs's regions
// (its hint names the failure's kind), its mask.png and region-<n>.png kept.
if (toMask.length) {
  const masksAt = Date.now();
  fs.mkdirSync(path.join(OUT, 'shots'), { recursive: true });
  toMask.forEach((m, i) => { m.a = path.join(OUT, 'shots', `${i}a.bmp`); m.b = path.join(OUT, 'shots', `${i}b.bmp`); });
  const chunks = Array.from({ length: Math.min(WORKERS, toMask.length) }, (_, n) => toMask.filter((_, i) => i % WORKERS === n));
  await Promise.all(chunks.map((chunk, n) => {
    const plan = path.join(OUT, `plan-masks-${n}.txt`);
    fs.writeFileSync(plan, chunk.map(m => lineOf(m.p, m.a, m.b)).join('\n'));
    return new Promise(resolve => spawn(FROGLIGHT, batchArgs(plan), { env, windowsHide: true, stdio: 'ignore' }).on('close', () => { fs.rmSync(plan, { force: true }); resolve(); }));
  }));
  const ready = toMask.filter(m => fs.existsSync(m.a) && fs.existsSync(m.b));
  let next = 0;
  await Promise.all(Array.from({ length: Math.min(WORKERS, ready.length) }, async () => {
    while (next < ready.length) {
      const { p, o, a, b } = ready[next++];
      const folder = path.join(OUT, 'failures', p.page.replace(/[\/\\:]/g, '__'));
      await new Promise(done => {
        const child = spawn(process.execPath, [path.join(SKILL, 'diffreport.mjs'), b, a, folder, '--top', '4'], { windowsHide: true });
        let text = '';
        child.stdout.on('data', d => text += d);
        child.on('close', () => {
          try {
            const r = JSON.parse(text);
            o.regions = (r.regions || []).slice(0, 4).map(g => ({ box: g.box, pixels: g.pixels, hint: g.hint }));
            if (o.regions[0]?.hint) o.signature = o.regions[0].hint.replace(/-?\d+/g, '<n>');
          } catch { }
          o.mask = path.relative(OUT, path.join(folder, 'mask.png')).replace(/\\/g, '/');
          done();
        });
      });
    }
  }));
  console.log(`${ready.length} failures looked at (mask.png, regions) in ${((Date.now() - masksAt) / 1000).toFixed(0)} s`);
}
fs.rmSync(path.join(OUT, 'shots'), { recursive: true, force: true });

// The results, in the bench's shape (lilyframe-wpt report / --before --after read it).
outcomes.sort((a, b) => a.page < b.page ? -1 : 1);
const meta = { label: opt('label', ''), kind: 'reftests by picture (FrogLight)', size: SIZE, wpt: WPT, seconds: String(Math.round((Date.now() - started) / 1000)), froglight: FROGLIGHT };
fs.writeFileSync(path.join(OUT, 'reftests.json'), JSON.stringify({ meta, pages: outcomes }, null, 0).replace(/\},\{/g, '},\n{'));
const by = new Map();
for (const o of outcomes) { const c = by.get(o.domain) || { existing: 0, judged: 0, pass: 0, fail: 0, nc: 0 }; c.existing++; if (o.status !== 'skipped') c.judged++; if (o.status === 'pass') c.pass++; if (o.status === 'fail') c.fail++; if (o.status === 'not-compiled') c.nc++; by.set(o.domain, c); }
const pct = (n, d) => d ? (100 * n / d).toFixed(1) + ' %' : '–';
let md = `# Reftests by picture: FrogLight draws the test and its reference (${SIZE})\n\nA reftest passes when both pictures are the same, but for what its \`<meta name=fuzzy>\` allows. Pages that are not reftests (or whose reference is missing or is an SVG document) are not judged here.\n\n| Domain | Pages | Judged | Passed | Failed | Not drawn | Passed / judged |\n|---|---|---|---|---|---|---|\n`;
for (const [d, c] of [...by].sort((a, b) => (a[0] < b[0] ? -1 : a[0] > b[0] ? 1 : 0))) md += `| ${d} | ${c.existing} | ${c.judged} | ${c.pass} | ${c.fail} | ${c.nc} | ${pct(c.pass, c.judged)} |\n`;
const t = [...by.values()].reduce((a, c) => { for (const k in c) a[k] = (a[k] || 0) + c[k]; return a; }, {});
md += `| **All** | ${t.existing} | ${t.judged} | ${t.pass} | ${t.fail} | ${t.nc} | ${pct(t.pass, t.judged)} |\n\n`;
const blank = outcomes.filter(o => o.status === 'pass' && o.blank);
md += `Passed with both pictures of one flat colour (nothing drawn, or a test that draws nothing on purpose): ${blank.length}${blank.length ? ` (e.g. ${blank.slice(0, 5).map(o => o.page).join(', ')})` : ''}.\n\n## Failures by kind\n\n`;
const kinds = new Map();
for (const o of outcomes.filter(o => o.status === 'fail')) kinds.set(o.signature, (kinds.get(o.signature) || 0) + 1);
for (const [k, n] of [...kinds].sort((a, b) => b[1] - a[1]).slice(0, 25)) md += `- ${n}: ${k}\n`;
fs.writeFileSync(path.join(OUT, 'report.md'), md);
console.log(md.split('\n## ')[0]);
console.log(`${((Date.now() - started) / 1000).toFixed(0)} s. ${OUT} (reftests.json, report.md, failures/)`);
