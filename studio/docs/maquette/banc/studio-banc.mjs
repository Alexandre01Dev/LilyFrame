// Le banc du Studio : la référence figée d'une maquette (un HTML autonome, sans script) contre le Studio construit,
// page entière à 1440x900, deviceScaleFactor 1, polices chargées et animations finies. Même mesure que le banc de
// Tadpole (banc.mjs, copié d'ici) : part des pixels qui diffèrent (stricte : un canal ; tolérante : distance YIQ
// au-dessus de 0,1, sans passe anti-crénelage), SSIM, et une image de différence (rouge : au-dessus du seuil).
//   node studio-banc.mjs <node_modules de playwright> <référence.html> <url du Studio> <dossier de sortie> <nuit|neutre> [libellé]
import fs from 'node:fs';
import path from 'node:path';
import http from 'node:http';
import { createRequire } from 'node:module';

const [pwModules, refFile, studioUrl, out, theme = 'nuit', label = 'passe'] = process.argv.slice(2);
const require = createRequire(path.join(pwModules, 'x.js'));
let pw;
try { pw = require('playwright'); } catch { pw = require('playwright-core'); }
const { chromium } = pw;

// La référence, servie telle quelle (Neutre : la classe th-neutre sur .app, comme dans la maquette).
let ref = fs.readFileSync(refFile, 'utf8').replace(/<base href="[^"]*">/, '');
if (theme === 'neutre') ref = ref.replace(/class="app( [^"]*)?"/, (m, rest) => `class="app th-neutre${rest || ''}"`);
const server = http.createServer((req, res) => { res.writeHead(200, { 'content-type': 'text/html; charset=utf-8' }); res.end(ref); });
await new Promise(r => server.listen(0, '127.0.0.1', r));
const refUrl = `http://127.0.0.1:${server.address().port}/ref.html`;

fs.mkdirSync(out, { recursive: true });
const browser = await chromium.launch(process.env.BANC_CHANNEL ? { channel: process.env.BANC_CHANNEL } : {});
const ctx = await browser.newContext({ viewport: { width: 1440, height: 900 }, deviceScaleFactor: 1, reducedMotion: 'reduce' });

async function shoot(url, file) {
  const page = await ctx.newPage();
  const errors = [];
  page.on('pageerror', e => errors.push(String(e)));
  await page.goto(url, { waitUntil: 'networkidle' });
  await page.evaluate(() => document.fonts.ready);
  await page.waitForTimeout(1200);
  await page.screenshot({ path: file, animations: 'disabled' });
  await page.close();
  return errors;
}

async function compare(a, b, diffOut) {
  const page = await ctx.newPage();
  const ua = 'data:image/png;base64,' + fs.readFileSync(a).toString('base64');
  const ub = 'data:image/png;base64,' + fs.readFileSync(b).toString('base64');
  const r = await page.evaluate(async ([ua, ub]) => {
    const load = u => new Promise(res => { const i = new Image(); i.onload = () => res(i); i.src = u; });
    const [ia, ib] = await Promise.all([load(ua), load(ub)]);
    const w = Math.min(ia.width, ib.width), h = Math.min(ia.height, ib.height);
    const data = img => { const c = document.createElement('canvas'); c.width = w; c.height = h; const x = c.getContext('2d'); x.drawImage(img, 0, 0); return x.getImageData(0, 0, w, h).data; };
    const A = data(ia), B = data(ib);
    const outc = document.createElement('canvas'); outc.width = w; outc.height = h;
    const ox = outc.getContext('2d'); const od = ox.createImageData(w, h);
    const yiq = (r, g, b) => [r * 0.29889531 + g * 0.58662247 + b * 0.11448223, r * 0.59597799 - g * 0.2741761 - b * 0.32180189, r * 0.21147017 - g * 0.52261711 + b * 0.31114694];
    const maxDelta = 35215 * 0.1 * 0.1;
    let strict = 0, tolerant = 0;
    const ga = new Float64Array(w * h), gb = new Float64Array(w * h);
    for (let i = 0, p = 0; p < w * h; p++, i += 4) {
      ga[p] = 0.299 * A[i] + 0.587 * A[i + 1] + 0.114 * A[i + 2];
      gb[p] = 0.299 * B[i] + 0.587 * B[i + 1] + 0.114 * B[i + 2];
      const same = A[i] === B[i] && A[i + 1] === B[i + 1] && A[i + 2] === B[i + 2];
      const [y1, i1, q1] = yiq(A[i], A[i + 1], A[i + 2]), [y2, i2, q2] = yiq(B[i], B[i + 1], B[i + 2]);
      const d = 0.5053 * (y1 - y2) ** 2 + 0.299 * (i1 - i2) ** 2 + 0.1957 * (q1 - q2) ** 2;
      if (!same) strict++;
      const g = 255 - 0.1 * (255 - ga[p]);
      if (d > maxDelta) { tolerant++; od.data.set([255, 0, 0, 255], i); }
      else if (!same) od.data.set([255, 200, 0, 255], i);
      else od.data.set([g, g, g, 255], i);
    }
    ox.putImageData(od, 0, 0);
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
    return { w, h, strict: 100 * strict / (w * h), tolerant: 100 * tolerant / (w * h), ssim: 100 * sum / n, png: outc.toDataURL('image/png') };
  }, [ua, ub]);
  fs.writeFileSync(diffOut, Buffer.from(r.png.split(',')[1], 'base64'));
  delete r.png;
  await page.close();
  return r;
}

const refPng = path.join(out, `ref-${theme}.png`), studioPng = path.join(out, `studio-${theme}.png`), diffPng = path.join(out, `diff-${theme}.png`);
const e1 = await shoot(refUrl, refPng);
const e2 = await shoot(studioUrl, studioPng);
const r = await compare(refPng, studioPng, diffPng);
await browser.close();
server.close();
const line = { label, theme, ...r, errors: [...e1, ...e2] };
fs.appendFileSync(path.join(out, 'results.jsonl'), JSON.stringify(line) + '\n');
console.log(`${label} ${theme}: strict ${r.strict.toFixed(3)} %, tolerant ${r.tolerant.toFixed(3)} %, SSIM ${r.ssim.toFixed(3)} %${line.errors.length ? ' errors: ' + line.errors.join(' | ') : ''}`);
