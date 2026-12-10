// Compare les textes visibles de la référence et du Studio : position, taille, police, couleur, par texte identique.
//   node textes.mjs <node_modules de playwright> <référence.html> <url du Studio> [nuit|neutre]
import fs from 'node:fs';
import path from 'node:path';
import http from 'node:http';
import { createRequire } from 'node:module';

const [pwModules, refFile, studioUrl, theme = 'nuit'] = process.argv.slice(2);
const require = createRequire(path.join(pwModules, 'x.js'));
let pw;
try { pw = require('playwright'); } catch { pw = require('playwright-core'); }
let ref = fs.readFileSync(refFile, 'utf8').replace(/<base href="[^"]*">/, '');
if (theme === 'neutre') ref = ref.replace(/class="app( [^"]*)?"/, (m, rest) => `class="app th-neutre${rest || ''}"`);
const server = http.createServer((req, res) => { res.writeHead(200, { 'content-type': 'text/html; charset=utf-8' }); res.end(ref); });
await new Promise(r => server.listen(0, '127.0.0.1', r));
const browser = await pw.chromium.launch(process.env.BANC_CHANNEL ? { channel: process.env.BANC_CHANNEL } : {});
const ctx = await browser.newContext({ viewport: { width: 1440, height: 900 }, deviceScaleFactor: 1, reducedMotion: 'reduce' });
async function texts(url) {
  const page = await ctx.newPage();
  await page.goto(url, { waitUntil: 'networkidle' });
  await page.evaluate(() => document.fonts.ready);
  await page.waitForTimeout(1200);
  const r = await page.evaluate(() => {
    const out = [];
    const w = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
    let n;
    while ((n = w.nextNode())) {
      const t = n.textContent.replace(/\s+/g, ' ').trim();
      if (!t) continue;
      const el = n.parentElement;
      const cs = getComputedStyle(el);
      if (cs.visibility === 'hidden' || cs.display === 'none') continue;
      const rg = document.createRange(); rg.selectNodeContents(n);
      const b = rg.getBoundingClientRect();
      if (b.width === 0 || b.x > 1440 || b.y > 900 || b.right < 0 || b.bottom < 0) continue;
      out.push({ t, x: Math.round(b.x * 10) / 10, y: Math.round(b.y * 10) / 10, w: Math.round(b.width * 10) / 10, h: Math.round(b.height * 10) / 10,
        f: `${cs.fontSize} ${cs.fontWeight} ${cs.fontFamily.split(',')[0].replace(/"/g, '')} ls${cs.letterSpacing}`, c: cs.color });
    }
    return out;
  });
  await page.close();
  return r;
}
const A = await texts(`http://127.0.0.1:${server.address().port}/`);
const B = await texts(studioUrl);
await browser.close(); server.close();
const used = new Set();
const rows = [];
for (const a of A) {
  const i = B.findIndex((b, k) => !used.has(k) && b.t === a.t);
  if (i < 0) { rows.push(`MANQUE  ${a.t}  @${a.x},${a.y}`); continue; }
  used.add(i);
  const b = B[i];
  const d = [];
  if (Math.abs(a.x - b.x) > 0.5 || Math.abs(a.y - b.y) > 0.5) d.push(`pos ${a.x},${a.y} -> ${b.x},${b.y}`);
  if (Math.abs(a.w - b.w) > 0.5 || Math.abs(a.h - b.h) > 0.5) d.push(`taille ${a.w}x${a.h} -> ${b.w}x${b.h}`);
  if (a.f !== b.f) d.push(`police ${a.f} -> ${b.f}`);
  if (a.c !== b.c) d.push(`couleur ${a.c} -> ${b.c}`);
  if (d.length) rows.push(`${a.t.slice(0, 40).padEnd(40)} ${d.join(' | ')}`);
}
B.forEach((b, k) => { if (!used.has(k)) rows.push(`EN TROP ${b.t}  @${b.x},${b.y}`); });
console.log(rows.join('\n'));
console.log(`\n${A.length} textes dans la référence, ${B.length} dans le Studio, ${rows.length} écarts.`);
