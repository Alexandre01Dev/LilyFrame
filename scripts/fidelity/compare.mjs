// Pixels and text ink, per host, against Edge 158's GPU screenshots (edgeref.mjs): node compare.mjs <conformance-data> <run>
// Hosts: cs = LilyFrameDesktop (native-<i>.png, from the site bench), fl = FrogLight (fl-<i>.png), and the same under
// FROG_TEXT_RENDERING=grayscale when captured (csgray-<i>.png, flgray-<i>.png). Writes report/<run>/fidelity-data.json.
//
// Text ink, line by line (lines over a flat background in Edge only): each text line Edge laid out (its client rectangle, from edgeref.mjs) is looked at in both
// pictures, widened by 2 px across and 1 px down and up (glyphs overhang their line box). In each picture the line's
// background is the most frequent colour on the rectangle's border; ink is every pixel further than 48 from it on its most
// distant channel. A line matches when the ink's bounding box is Edge's within 1 px on all four sides and 90 % of the
// rectangle's pixels are within 8 of Edge's.
import fs from 'node:fs';
import path from 'node:path';
import { read } from './pixdiff.mjs';
const [R, RUN] = process.argv.slice(2);
const OUT = path.join(R, 'report', RUN);
const HOSTS = [['cs', 'native'], ['fl', 'fl'], ['csgray', 'csgray'], ['flgray', 'flgray']];
const INK = 48, LINE_OK = 0.9;
function mode(img, x0, y0, x1, y1) {
  const counts = new Map(); const add = (x, y) => { if (x < 0 || y < 0 || x >= img.w || y >= img.h) return; const i = (y * img.w + x) * 4; const k = (img.px[i] << 16) | (img.px[i + 1] << 8) | img.px[i + 2]; counts.set(k, (counts.get(k) || 0) + 1); };
  for (let x = x0; x <= x1; x++) { add(x, y0); add(x, y1); } for (let y = y0; y <= y1; y++) { add(x0, y); add(x1, y); }
  let best = 0, bk = 0xffffff, all = 0; for (const [k, c] of counts) { all += c; if (c > best) { best = c; bk = k; } } const m = [bk >> 16, (bk >> 8) & 255, bk & 255]; m.share = all ? best / all : 0; return m;
}
function inkBox(img, x0, y0, x1, y1, bg) {
  let a = Infinity, b = Infinity, c = -1, d = -1, n = 0;
  for (let y = y0; y <= y1; y++) for (let x = x0; x <= x1; x++) {
    const i = (y * img.w + x) * 4;
    if (Math.max(Math.abs(img.px[i] - bg[0]), Math.abs(img.px[i + 1] - bg[1]), Math.abs(img.px[i + 2] - bg[2])) > INK) { n++; if (x < a) a = x; if (y < b) b = y; if (x > c) c = x; if (y > d) d = y; }
  }
  return n ? { box: [a, b, c, d], n } : null;
}
function within8(A, B, x0, y0, x1, y1) {
  let ok = 0, all = 0;
  for (let y = y0; y <= y1; y++) for (let x = x0; x <= x1; x++) { const i = (y * A.w + x) * 4, j = (y * B.w + x) * 4; all++; if (Math.max(Math.abs(A.px[i] - B.px[j]), Math.abs(A.px[i + 1] - B.px[j + 1]), Math.abs(A.px[i + 2] - B.px[j + 2])) <= 8) ok++; }
  return all ? ok / all : 1;
}
function whole(A, B) {
  let same = 0, w8 = 0; const n = Math.min(A.w, B.w) * Math.min(A.h, B.h);
  for (let y = 0; y < Math.min(A.h, B.h); y++) for (let x = 0; x < Math.min(A.w, B.w); x++) { const i = (y * A.w + x) * 4, j = (y * B.w + x) * 4; const d = Math.max(Math.abs(A.px[i] - B.px[j]), Math.abs(A.px[i + 1] - B.px[j + 1]), Math.abs(A.px[i + 2] - B.px[j + 2])); same += d === 0; w8 += d <= 8; }
  return { identical: 100 * same / n, within8: 100 * w8 / n };
}
const data = {};
for (const d of fs.readdirSync(OUT).filter(d => d.startsWith('site-')).sort()) {
  const name = d.slice(5), dir = path.join(OUT, d), refFile = path.join(dir, 'edgegpu.json');
  if (!fs.existsSync(refFile)) continue;
  const ref = JSON.parse(fs.readFileSync(refFile, 'utf8'));
  const page = { groupOpacity: ref.groupOpacity ?? null, error: ref.error || null, hosts: {} };
  for (const [host, prefix] of HOSTS) {
    const shots = [], lines = { n: 0, match: 0, ink1: 0, pix: 0, dxSum: 0, sized: 0, drawn: 0, busy: 0 };
    for (let i = 0; i < (ref.scrolls || []).length; i++) {
      const ef = path.join(dir, `edgegpu-${i}.png`), nf = path.join(dir, `${prefix}-${i}.png`);
      if (!fs.existsSync(ef) || !fs.existsSync(nf)) continue;
      const E = read(ef), N = read(nf);
      shots.push({ scroll: ref.scrolls[i], ...whole(E, N) });
      for (const l of ref.lines[i] || []) {
        const x0 = Math.max(0, Math.floor(l.x) - 2), y0 = Math.max(0, Math.floor(l.y) - 1), x1 = Math.min(Math.min(E.w, N.w) - 1, Math.ceil(l.x + l.w) + 1), y1 = Math.min(Math.min(E.h, N.h) - 1, Math.ceil(l.y + l.h));
        if (x1 - x0 < 2 || y1 - y0 < 2) continue;
        const ebg = mode(E, x0, y0, x1, y1);
        // Text over a picture or a gradient (its rectangle's border not 90 % one colour in Edge) is left out: what is behind it
        // would count as text.
        if (ebg.share < 0.9) { lines.busy++; continue; }
        const eb = inkBox(E, x0, y0, x1, y1, ebg);
        if (!eb) continue; // nothing visible to compare (text of the background's colour, clipped…)
        const nb = inkBox(N, x0, y0, x1, y1, mode(N, x0, y0, x1, y1));
        const delta = nb ? Math.max(...eb.box.map((v, k) => Math.abs(v - nb.box[k]))) : 99;
        const pix = within8(E, N, x0, y0, x1, y1);
        lines.n++; lines.pix += pix; lines.ink1 += delta <= 1; lines.match += delta <= 1 && pix >= LINE_OK; lines.dxSum += Math.min(delta, 20);
        // Drawn like Edge wherever it is placed: the native ink, moved onto Edge's ink box when both boxes have the same size
        // within 1 px, compared pixel by pixel (90 % within 8).
        if (nb && Math.abs((eb.box[2] - eb.box[0]) - (nb.box[2] - nb.box[0])) <= 1 && Math.abs((eb.box[3] - eb.box[1]) - (nb.box[3] - nb.box[1])) <= 1) {
          const dx = nb.box[0] - eb.box[0], dy = nb.box[1] - eb.box[1];
          let ok = 0, all = 0;
          for (let y = eb.box[1] - 1; y <= eb.box[3] + 1; y++) for (let x = eb.box[0] - 1; x <= eb.box[2] + 1; x++) {
            const xn = x + dx, yn = y + dy;
            if (x < 0 || y < 0 || x >= E.w || y >= E.h || xn < 0 || yn < 0 || xn >= N.w || yn >= N.h) continue;
            const i2 = (y * E.w + x) * 4, j2 = (yn * N.w + xn) * 4; all++;
            if (Math.max(Math.abs(E.px[i2] - N.px[j2]), Math.abs(E.px[i2 + 1] - N.px[j2 + 1]), Math.abs(E.px[i2 + 2] - N.px[j2 + 2])) <= 8) ok++;
          }
          lines.sized++; if (all && ok / all >= LINE_OK) lines.drawn++;
        }
      }
    }
    if (!shots.length) continue;
    page.hosts[host] = {
      shots: shots.length, identical: shots.reduce((a, s) => a + s.identical, 0) / shots.length, within8: shots.reduce((a, s) => a + s.within8, 0) / shots.length,
      top: shots[0].within8, lines: lines.n, linesMatch: lines.n ? 100 * lines.match / lines.n : null, linesInk1: lines.n ? 100 * lines.ink1 / lines.n : null,
      linePixels: lines.n ? 100 * lines.pix / lines.n : null, inkDelta: lines.n ? lines.dxSum / lines.n : null,
      linesSized: lines.n ? 100 * lines.sized / lines.n : null, linesDrawn: lines.n ? 100 * lines.drawn / lines.n : null, linesBusy: lines.busy,
    };
  }
  // Host parity: FrogLight's picture against the C# host's, shot by shot.
  const parity = [];
  for (let i = 0; i < (ref.scrolls || []).length; i++) {
    const cf = path.join(dir, `native-${i}.png`), ff = path.join(dir, `fl-${i}.png`);
    if (fs.existsSync(cf) && fs.existsSync(ff)) parity.push(whole(read(cf), read(ff)));
  }
  if (parity.length) page.parity = { identical: parity.reduce((a, p) => a + p.identical, 0) / parity.length, within8: parity.reduce((a, p) => a + p.within8, 0) / parity.length };
  data[name] = page;
}
fs.writeFileSync(path.join(OUT, 'fidelity-data.json'), JSON.stringify(data, null, 1));
const hosts = HOSTS.map(h => h[0]);
for (const h of hosts) {
  const v = Object.values(data).map(p => p.hosts[h]).filter(Boolean);
  if (!v.length) continue;
  const m = k => (v.filter(x => x[k] != null).reduce((a, x) => a + x[k], 0) / v.filter(x => x[k] != null).length).toFixed(1);
  console.log(`${h}: ${v.length} pages, pixels within 8 ${m('within8')} %, identical ${m('identical')} %, text lines matching ${m('linesMatch')} % (ink box within 1 px ${m('linesInk1')} %, line pixels ${m('linePixels')} %; ink of Edge's size ${m('linesSized')} %, drawn like Edge once aligned ${m('linesDrawn')} %), ${v.reduce((a, x) => a + x.lines, 0)} lines`);
}
