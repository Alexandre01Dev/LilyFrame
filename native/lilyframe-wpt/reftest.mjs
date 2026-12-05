// The reftests judged by their pictures: each test page and its reference (`<link rel=match>`) drawn by FrogLight (the
// Rust compiler and the core, through `froglight --batch` with `site:<folder>|<page>` lines), then compared with the
// image-diff skill's reader (pixdiff.mjs). WPT's rule: the two pictures are the same, but for what the test's
// `<meta name=fuzzy>` allows (a largest channel difference and a number of differing pixels). A failure keeps
// diffreport.mjs's JSON (regions, hints); its mask.png and region-<n>.png only for the first --masks failures of a domain.
// The BMPs are deleted as soon as a pair is judged (twenty thousand of them would be 60 GB).
//
//   node reftest.mjs --wpt <checkout> --froglight <froglight.exe> --engine <Engine.dll> --list <pages.tsv> --out <folder>
//                    [--workers 4] [--size 800x600] [--masks 5] [--domain css/css-flexbox,…] [--filter <text>]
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
const DOMAINS = opt('domain')?.split(',').map(d => d.trim());
const FILTER = opt('filter')?.toLowerCase();
const SKILL = process.env.IMAGE_DIFF_SKILL || 'C:/Users/Alexandre/.claude/skills/image-diff';
const { read } = await import(new URL('file:///' + path.join(SKILL, 'pixdiff.mjs').replace(/\\/g, '/')).href);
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

// The shots, deduplicated (references are shared), shared out among the FrogLights.
const shots = new Map();
const shotOf = page => {
  if (!shots.has(page)) shots.set(page, { page, file: path.join(OUT, 'shots', `${shots.size}.bmp`), done: false, error: null, waiting: [] });
  return shots.get(page);
};
for (const p of pairs) { p.a = shotOf(p.page); p.b = shotOf(p.ref); p.a.waiting.push(p); p.b.waiting.push(p); }
const list = [...shots.values()];
console.log(`${pages.length} pages: ${pairs.length} reftests to draw (${list.length} pictures), ${outcomes.length} not judged by picture.`);

const env = { ...process.env, FROG_WINDOW_HIDDEN_ON_CREATE: '1' };
if (ENGINE) env.FROG_ENGINE = ENGINE;
let judged = 0, masksBy = new Map();
function judge(p) {
  if (p.judged || !p.a.done || !p.b.done) return;
  p.judged = true;
  const o = { page: p.page, domain: p.domain, reference: p.ref };
  if (p.a.error || p.b.error) {
    o.status = 'not-compiled';
    o.reason = p.a.error ? `the test: ${p.a.error}` : `the reference: ${p.b.error}`;
  } else {
    try {
      const A = read(p.a.file), B = read(p.b.file);
      const { diff, pixels } = fuzzy(p.html);
      let over = 0, worst = 0, within8 = 0, flat = true;
      const W = Math.min(A.w, B.w), H = Math.min(A.h, B.h);
      for (let y = 0; y < H; y++) for (let x = 0; x < W; x++) {
        const i = (y * A.w + x) * 4, j = (y * B.w + x) * 4;
        if (flat && (A.px[i] !== A.px[0] || A.px[i + 1] !== A.px[1] || A.px[i + 2] !== A.px[2])) flat = false;
        const d = Math.max(Math.abs(A.px[i] - B.px[j]), Math.abs(A.px[i + 1] - B.px[j + 1]), Math.abs(A.px[i + 2] - B.px[j + 2]));
        if (d > worst) worst = d;
        if (d > 0) over++;
        if (d <= 8) within8++;
      }
      const pass = A.w === B.w && A.h === B.h && (over === 0 || (worst <= diff && over <= pixels));
      Object.assign(o, { status: pass ? 'pass' : 'fail', differing: over, maxDiff: worst, within8: +(100 * within8 / (W * H)).toFixed(3), fuzzy: diff || pixels ? `${diff};${pixels}` : '' });
      // Two pictures of one flat colour pass but prove little (a page whose content is not drawn at all): counted.
      if (flat) o.blank = true;
      if (!pass) {
        // What differs and where: diffreport.mjs (its JSON for every failure; its pictures for a few a domain).
        const n = masksBy.get(p.domain) || 0;
        masksBy.set(p.domain, n + 1);
        const folder = path.join(OUT, 'failures', p.page.replace(/[\/\\:]/g, '__'));
        o.signature = worst <= 8 ? 'antialiasing (every pixel within 8)' : over < 50 ? `a few pixels (${over}, up to ${worst})` : 'drawn differently';
        pending.push(new Promise(done => {
          const child = spawn(process.execPath, [path.join(SKILL, 'diffreport.mjs'), p.b.file, p.a.file, folder, '--top', '4'], { windowsHide: true });
          let text = '';
          child.stdout.on('data', b => text += b);
          child.on('close', () => {
            try {
              const r = JSON.parse(text);
              o.regions = (r.regions || []).slice(0, 4).map(g => ({ box: g.box, pixels: g.pixels, hint: g.hint }));
              if (o.regions[0]?.hint) o.signature = o.regions[0].hint.replace(/-?\d+/g, '<n>');
            } catch { }
            if (n < MASKS) o.mask = path.relative(OUT, path.join(folder, 'mask.png')).replace(/\\/g, '/');
            else fs.rmSync(folder, { recursive: true, force: true });
            release(p);
            done();
          });
        }));
        outcomes.push(o);
        if (++judged % 500 === 0) console.log(`  ${judged}/${pairs.length} judged in ${((Date.now() - started) / 1000).toFixed(0)} s`);
        return;
      }
    } catch (e) { o.status = 'not-compiled'; o.reason = 'the picture could not be read: ' + e.message; }
  }
  outcomes.push(o);
  release(p);
  if (++judged % 500 === 0) console.log(`  ${judged}/${pairs.length} judged in ${((Date.now() - started) / 1000).toFixed(0)} s`);
}
const pending = [];
// A picture is deleted once every pair that needs it is judged.
function release(p) {
  for (const s of [p.a, p.b]) if (s.waiting.every(q => q.judged) && !s.kept) { fs.rmSync(s.file, { force: true }); s.kept = true; }
}

// Each FrogLight draws its share, a line a shot; a FrogLight that dies leaves its remaining shots to the next one.
const byPage = new Map(list.map(s => [s.page, s]));
async function worker(n, queue) {
  while (queue.length) {
    const plan = path.join(OUT, `plan-${n}.txt`);
    fs.writeFileSync(plan, queue.map(s => [s.page, 0, `site:${WPT}|${s.page}`, 0, '-', '-', s.file].join('\t')).join('\n'));
    await new Promise(resolve => {
      const child = spawn(FROGLIGHT, ['--batch', plan, '--size', SIZE, '--color-scheme', 'light', '--scripts', 'off', '--scrollbar', 'chrome'], { env, windowsHide: true });
      let rest = '';
      child.stdout.on('data', b => {
        rest += b; const lines = rest.split(/\r?\n/); rest = lines.pop();
        for (const l of lines) {
          const f = l.split('\t');
          const s = byPage.get(f[1]);
          if (!s || s.done || (f[0] !== 'RESULT' && f[0] !== 'ERROR')) continue;
          s.done = true;
          if (f[0] === 'ERROR') s.error = f.slice(3).join(' ');
          else if (!fs.existsSync(s.file)) s.error = 'no picture written';
          for (const p of s.waiting) judge(p);
        }
      });
      child.stderr.on('data', () => { });
      child.on('close', resolve);
    });
    // What it did not reach: the shot it was on is the one that ended it, the rest go to a new FrogLight.
    const left = queue.filter(s => !s.done);
    if (left.length) { left[0].done = true; left[0].error = 'FrogLight ended on this page'; for (const p of left[0].waiting) judge(p); }
    queue = left.slice(1);
  }
  fs.rmSync(path.join(OUT, `plan-${n}.txt`), { force: true });
}
const queues = Array.from({ length: Math.min(WORKERS, list.length) }, () => []);
list.forEach((s, i) => queues[i % queues.length].push(s));
await Promise.all(queues.map((q, n) => worker(n, q)));
await Promise.all(pending);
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
