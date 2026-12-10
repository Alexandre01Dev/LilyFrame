// The comparison bench: Tadpole's Câblage (studio.fletx, CablageView) against the Studio's mock-up
// (../Flux.dc.html), both at 1440x900, the same <main> region, in « Nuit » and « Neutre ».
//   node banc.mjs <frog.exe> <work folder> <playwright's node_modules folder> [label]
// Writes <work>/shots/{ref,tadpole,diff}-<theme>.png and prints, per theme, the share of pixels that differ (strict:
// any channel; tolerant: pixelmatch's YIQ distance above 0.1, without its anti-aliasing pass) and a SSIM.
import fs from 'node:fs';
import path from 'node:path';
import http from 'node:http';
import { execFileSync } from 'node:child_process';
import { createRequire } from 'node:module';
import { fileURLToPath } from 'node:url';

const here = path.dirname(fileURLToPath(import.meta.url));
const app = path.resolve(here, '..', '..', '..');
const [frog, work, pwModules, label = 'pass'] = process.argv.slice(2);
const require = createRequire(path.join(pwModules, 'x.js'));
const { chromium } = require('playwright');

const copy = (from, to) => fs.cpSync(from, to, { recursive: true });
fs.rmSync(path.join(work, 'proj'), { recursive: true, force: true });
fs.mkdirSync(path.join(work, 'proj'), { recursive: true });
copy(path.join(app, 'src'), path.join(work, 'proj', 'src'));
copy(path.join(app, 'styles'), path.join(work, 'proj', 'styles'));
fs.copyFileSync(path.join(app, 'project.pad'), path.join(work, 'proj', 'project.pad'));
fs.rmSync(path.join(work, 'proj', 'src', 'tadpole.html'));
fs.copyFileSync(path.join(here, 'banc.fletx'), path.join(work, 'proj', 'src', 'banc.fletx'));

const mock = fs.readFileSync(path.join(here, '..', 'Flux.dc.html'), 'utf8');
function reference(themeClass) {
  return mock.replace('<script src="./support.js"></script>', '')
    .replace(/<\/?x-dc>/g, '').replace(/<\/?helmet>/g, '')
    .replace(/<script type="text\/x-dc"[\s\S]*?<\/script>/, '')
    .replace('{{themeClass}}', themeClass);
}
function bench(themeClass, theme) {
  const ref = reference(themeClass);
  const open = ref.indexOf('<main ');
  const close = ref.indexOf('</main>');
  const tag = ref.slice(open, ref.indexOf('>', open) + 1).replace('<main ', `<main id="tadpole-main" data-theme="${theme}" data-view="${process.env.BANC_VIEW || 'lanes'}" `);
  const script = `<script type="application/froglet" src="banc.fletx"></script>`;
  return ref.slice(0, open) + tag + ref.slice(close).replace('</body>', script + '</body>');
}
fs.writeFileSync(path.join(work, 'proj', 'src', 'banc.html'), bench('', 'dark'));
const site = path.join(work, 'site');
fs.rmSync(site, { recursive: true, force: true });
execFileSync(frog, ['build', '--target', 'web', 'src', '-o', site], { cwd: path.join(work, 'proj'), stdio: 'inherit' });
const themes = [['nuit', '', 'dark'], ['neutre', 'th-neutre', 'light']];
for (const [name, cls, theme] of themes) {
  fs.writeFileSync(path.join(site, `ref-${name}.html`), reference(cls));
  const page = fs.readFileSync(path.join(site, 'banc.html'), 'utf8');
  fs.writeFileSync(path.join(site, `code-${name}.html`), page.replace('id="tadpole-main" data-theme="dark"', `id="tadpole-main" data-theme="${theme}"`)
    .replace(/data-view="[a-z]+"/, 'data-view="code"').replace('<div class="app ">', `<div class="app ${cls}">`));
  fs.writeFileSync(path.join(site, `tadpole-${name}.html`), page.replace('id="tadpole-main" data-theme="dark"', `id="tadpole-main" data-theme="${theme}"`)
    .replace('<div class="app ">', `<div class="app ${cls}">`));
}

const types = { '.html': 'text/html', '.js': 'text/javascript', '.css': 'text/css', '.fletx': 'text/plain', '.png': 'image/png' };
const server = http.createServer((req, res) => {
  const file = path.join(site, decodeURIComponent(req.url.split('?')[0]));
  if (!file.startsWith(site) || !fs.existsSync(file) || fs.statSync(file).isDirectory()) { res.writeHead(404); res.end(); return; }
  res.writeHead(200, { 'content-type': types[path.extname(file)] || 'application/octet-stream' });
  fs.createReadStream(file).pipe(res);
});
await new Promise(r => server.listen(0, '127.0.0.1', r));
const base = `http://127.0.0.1:${server.address().port}/`;
const shots = path.join(work, 'shots');
fs.mkdirSync(shots, { recursive: true });
const browser = await chromium.launch();
const ctx = await browser.newContext({ viewport: { width: 1440, height: 900 }, deviceScaleFactor: 1 });

async function shoot(url, out, wait) {
  const page = await ctx.newPage();
  const errors = [];
  page.on('pageerror', e => errors.push(String(e)));
  page.on('console', m => { if (m.type() === 'error') errors.push(m.text()); });
  await page.goto(base + url, { waitUntil: 'networkidle' });
  if (wait) await page.waitForSelector('body[data-ready]', { timeout: 15000 }).catch(() => errors.push('never ready'));
  await page.evaluate(() => document.fonts.ready);
  await page.waitForTimeout(400);
  const box = await page.evaluate(() => { const r = document.querySelector('main').getBoundingClientRect(); return { x: r.x, y: r.y, width: r.width, height: r.height }; });
  await page.screenshot({ path: out, clip: box, fullPage: true, animations: 'disabled' });
  await page.close();
  return { box, errors };
}

const cmp = await ctx.newPage();
async function compare(a, b, diffOut) {
  const ua = 'data:image/png;base64,' + fs.readFileSync(a).toString('base64');
  const ub = 'data:image/png;base64,' + fs.readFileSync(b).toString('base64');
  const r = await cmp.evaluate(async ([ua, ub]) => {
    const load = u => new Promise(res => { const i = new Image(); i.onload = () => res(i); i.src = u; });
    const [ia, ib] = await Promise.all([load(ua), load(ub)]);
    const w = Math.min(ia.width, ib.width), h = Math.min(ia.height, ib.height);
    const data = img => { const c = document.createElement('canvas'); c.width = w; c.height = h; const x = c.getContext('2d'); x.drawImage(img, 0, 0); return x.getImageData(0, 0, w, h).data; };
    const A = data(ia), B = data(ib);
    const out = document.createElement('canvas'); out.width = w; out.height = h;
    const ox = out.getContext('2d'); const od = ox.createImageData(w, h);
    const yiq = (r, g, b) => [r * 0.29889531 + g * 0.58662247 + b * 0.11448223, r * 0.59597799 - g * 0.2741761 - b * 0.32180189, r * 0.21147017 - g * 0.52261711 + b * 0.31114694];
    const blend = (c, a) => 255 + (c - 255) * a;
    const maxDelta = 35215 * 0.1 * 0.1;
    let strict = 0, tolerant = 0;
    const ga = new Float64Array(w * h), gb = new Float64Array(w * h);
    for (let i = 0, p = 0; p < w * h; p++, i += 4) {
      const aa = A[i + 3] / 255, ba = B[i + 3] / 255;
      const ra = blend(A[i], aa), gA = blend(A[i + 1], aa), bA = blend(A[i + 2], aa);
      const rb = blend(B[i], ba), gB = blend(B[i + 1], ba), bB = blend(B[i + 2], ba);
      ga[p] = 0.299 * ra + 0.587 * gA + 0.114 * bA; gb[p] = 0.299 * rb + 0.587 * gB + 0.114 * bB;
      const same = A[i] === B[i] && A[i + 1] === B[i + 1] && A[i + 2] === B[i + 2] && A[i + 3] === B[i + 3];
      const [y1, i1, q1] = yiq(ra, gA, bA), [y2, i2, q2] = yiq(rb, gB, bB);
      const d = 0.5053 * (y1 - y2) ** 2 + 0.299 * (i1 - i2) ** 2 + 0.1957 * (q1 - q2) ** 2;
      if (!same) strict++;
      const g = 255 - 0.1 * (255 - ga[p]);
      if (d > maxDelta) { tolerant++; od.data.set([255, 0, 0, 255], i); }
      else if (!same) od.data.set([255, 200, 0, 255], i);
      else od.data.set([g, g, g, 255], i);
    }
    ox.putImageData(od, 0, 0);
    // SSIM on the luminance, 8x8 windows every 4 pixels.
    const C1 = (0.01 * 255) ** 2, C2 = (0.03 * 255) ** 2;
    let sum = 0, n = 0;
    for (let y = 0; y + 8 <= h; y += 4) for (let x = 0; x + 8 <= w; x += 4) {
      let ma = 0, mb = 0;
      for (let j = 0; j < 8; j++) for (let k = 0; k < 8; k++) { const p = (y + j) * w + x + k; ma += ga[p]; mb += gb[p]; }
      ma /= 64; mb /= 64;
      let va = 0, vb = 0, cov = 0;
      for (let j = 0; j < 8; j++) for (let k = 0; k < 8; k++) { const p = (y + j) * w + x + k; const da = ga[p] - ma, db = gb[p] - mb; va += da * da; vb += db * db; cov += da * db; }
      va /= 63; vb /= 63; cov /= 63;
      sum += ((2 * ma * mb + C1) * (2 * cov + C2)) / ((ma * ma + mb * mb + C1) * (va + vb + C2)); n++;
    }
    return { w, h, sizeA: [ia.width, ia.height], sizeB: [ib.width, ib.height], strict: 100 * strict / (w * h), tolerant: 100 * tolerant / (w * h), ssim: 100 * sum / n, png: out.toDataURL('image/png') };
  }, [ua, ub]);
  fs.writeFileSync(diffOut, Buffer.from(r.png.split(',')[1], 'base64'));
  delete r.png;
  return r;
}

const results = [];
for (const [name] of themes) {
  const ref = await shoot(`ref-${name}.html`, path.join(shots, `ref-${name}.png`), false);
  const tp = await shoot(`tadpole-${name}.html`, path.join(shots, `tadpole-${name}.png`), true);
  const r = await compare(path.join(shots, `ref-${name}.png`), path.join(shots, `tadpole-${name}.png`), path.join(shots, `diff-${name}.png`));
  const code = await shoot(`code-${name}.html`, path.join(shots, `code-${name}.png`), true);
  if (code.errors.length) console.log(`code ${name}: ${code.errors.join(' | ')}`);
  results.push({ label, theme: name, ...r, refBox: ref.box, tadpoleBox: tp.box, errors: [...ref.errors, ...tp.errors] });
}
await browser.close();
server.close();
fs.appendFileSync(path.join(work, 'results.jsonl'), results.map(r => JSON.stringify(r)).join('\n') + '\n');
for (const r of results) console.log(`${r.label} ${r.theme}: strict ${r.strict.toFixed(3)} %, tolerant ${r.tolerant.toFixed(3)} %, SSIM ${r.ssim.toFixed(3)} %, ${r.w}x${r.h} (ref ${r.sizeA}, tadpole ${r.sizeB})${r.errors.length ? ' errors: ' + r.errors.join(' | ') : ''}`);
