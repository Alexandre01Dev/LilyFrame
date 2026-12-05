// What differs between two pictures and WHERE, for an agent to read: node diffreport.mjs <a> <b> [outdir] [--thr 8] [--top 8]
// Prints JSON: the numbers, then the regions that differ (differing pixels grouped by 16 px cells that touch), the
// largest first: box, differing pixels, largest channel difference, the mean colour of A and of B there, and a hint
// ("A shifted by dx,dy matches B": the same content moved; "only in A"/"only in B": something drawn on one side).
// Writes in outdir (default: beside b, diff-<a>-vs-<b>/): mask.png (the whole picture, differing pixels magenta over a
// greyed A, each region's box numbered by its order) and region-<n>.png for the top regions (A | B | mask, the box
// with a margin, enlarged with square pixels) — pictures to open with Read. The overlay page for a person: overlay.mjs.
import fs from 'node:fs';
import path from 'node:path';
import { read, writePng } from './pixdiff.mjs';

const argv = process.argv.slice(2);
const opt = (n, d) => { const i = argv.indexOf(n); if (i < 0) return d; const v = argv[i + 1]; argv.splice(i, 2); return v; };
const thr = +opt('--thr', 8), top = +opt('--top', 8);
const [a, b, outArg] = argv;
if (!a || !b) { console.error('usage: node diffreport.mjs <a> <b> [outdir] [--thr 8] [--top 8]'); process.exit(2); }
const A = read(a), B = read(b), W = Math.min(A.w, B.w), H = Math.min(A.h, B.h);
const base = (f) => path.basename(f, path.extname(f));
const out = outArg ?? path.join(path.dirname(b), `diff-${base(a)}-vs-${base(b)}`);
fs.mkdirSync(out, { recursive: true });
const at = (P, x, y) => (y * P.w + x) * 4;
const dmax = (x, y) => { const i = at(A, x, y), j = at(B, x, y); return Math.max(Math.abs(A.px[i] - B.px[j]), Math.abs(A.px[i + 1] - B.px[j + 1]), Math.abs(A.px[i + 2] - B.px[j + 2])); };

// Numbers and the grid of cells that hold a difference.
const C = 16, gw = Math.ceil(W / C), gh = Math.ceil(H / C), cell = new Int32Array(gw * gh);
let same = 0, w8 = 0, w32 = 0, sum = 0;
for (let y = 0; y < H; y++) for (let x = 0; x < W; x++) {
  const d = dmax(x, y); same += d === 0; w8 += d <= 8; w32 += d <= 32; sum += d;
  if (d > thr) cell[Math.trunc(y / C) * gw + Math.trunc(x / C)]++;
}
// Regions: cells that touch (8 neighbours).
const seen = new Uint8Array(gw * gh), regions = [];
for (let s = 0; s < cell.length; s++) {
  if (!cell[s] || seen[s]) continue;
  const stack = [s]; seen[s] = 1; const cells = [];
  while (stack.length) {
    const c = stack.pop(); cells.push(c); const cx = c % gw, cy = Math.trunc(c / gw);
    for (let dy = -1; dy <= 1; dy++) for (let dx = -1; dx <= 1; dx++) {
      const nx = cx + dx, ny = cy + dy; if (nx < 0 || ny < 0 || nx >= gw || ny >= gh) continue;
      const n = ny * gw + nx; if (cell[n] && !seen[n]) { seen[n] = 1; stack.push(n); }
    }
  }
  let x0 = W, y0 = H, x1 = -1, y1 = -1, px = 0, worst = 0; const ma = [0, 0, 0], mb = [0, 0, 0];
  for (const c of cells) {
    const cx = (c % gw) * C, cy = Math.trunc(c / gw) * C;
    for (let y = cy; y < Math.min(cy + C, H); y++) for (let x = cx; x < Math.min(cx + C, W); x++) {
      const d = dmax(x, y); if (d <= thr) continue;
      px++; if (d > worst) worst = d; if (x < x0) x0 = x; if (x > x1) x1 = x; if (y < y0) y0 = y; if (y > y1) y1 = y;
      const i = at(A, x, y), j = at(B, x, y); for (let k = 0; k < 3; k++) { ma[k] += A.px[i + k]; mb[k] += B.px[j + k]; }
    }
  }
  regions.push({ box: [x0, y0, x1, y1], size: `${x1 - x0 + 1}x${y1 - y0 + 1}`, pixels: px, maxDiff: worst, meanA: ma.map((v) => Math.round(v / px)), meanB: mb.map((v) => Math.round(v / px)) });
}
regions.sort((p, q) => q.pixels - p.pixels);

// A hint for each of the top regions: does A, moved by a few pixels, match B there? Or is one side flat (nothing drawn)?
const lum = (P, x, y) => { const i = at(P, x, y); return P.px[i] * 0.3 + P.px[i + 1] * 0.59 + P.px[i + 2] * 0.11; };
function hint(r) {
  const [x0, y0, x1, y1] = r.box, w = x1 - x0 + 1, h = y1 - y0 + 1;
  const step = Math.max(1, Math.floor(Math.sqrt(w * h / 4000)));
  const cost = (dx, dy) => { let s = 0, n = 0; for (let y = y0; y <= y1; y += step) for (let x = x0; x <= x1; x += step) { const ax = x - dx, ay = y - dy; if (ax < 0 || ay < 0 || ax >= W || ay >= H) continue; s += Math.abs(lum(A, ax, ay) - lum(B, x, y)); n++; } return n ? s / n : 1e9; };
  const zero = cost(0, 0); let best = zero, bx = 0, by = 0;
  for (let dy = -6; dy <= 6; dy++) for (let dx = -6; dx <= 6; dx++) { const c = cost(dx, dy); if (c < best - 1e-9) { best = c; bx = dx; by = dy; } }
  const flat = (P) => { let lo = 255, hi = 0; for (let y = y0; y <= y1; y += step) for (let x = x0; x <= x1; x += step) { const v = lum(P, x, y); if (v < lo) lo = v; if (v > hi) hi = v; } return hi - lo < 6; };
  const fa = flat(A), fb = flat(B);
  if (fa && !fb) return 'only in B (A is flat here)';
  if (fb && !fa) return 'only in A (B is flat here)';
  if ((bx || by) && best < zero * 0.5) return `A shifted by ${bx},${by} px matches B (${(100 * (1 - best / zero)).toFixed(0)} % of the difference gone)`;
  if (fa && fb) return 'a flat colour differs';
  return 'same place, different pixels (shape, weight, colour or antialiasing)';
}

// Pictures.
const digits = ['111101101101111', '010110010010111', '111001111100111', '111001111001111', '101101111001001', '111100111001111', '111100111101111', '111001001001001', '111101111101111', '111101111001111'];
function label(px, w, h, x, y, n, k) { let cx = x; for (const ch of String(n)) { const g = digits[+ch]; for (let r = 0; r < 5; r++) for (let c = 0; c < 3; c++) if (g[r * 3 + c] === '1') for (let yy = 0; yy < k; yy++) for (let xx = 0; xx < k; xx++) { const X = cx + c * k + xx, Y = y + r * k + yy; if (X >= 0 && Y >= 0 && X < w && Y < h) { const i = (Y * w + X) * 4; px[i] = 0; px[i + 1] = 90; px[i + 2] = 255; px[i + 3] = 255; } } cx += 4 * k; } }
function maskPixel(x, y, o, i) { const d = dmax(x, y), p = at(A, x, y); if (d > thr) { o[i] = 255; o[i + 1] = 0; o[i + 2] = 255; } else { const g = (A.px[p] * 0.3 + A.px[p + 1] * 0.59 + A.px[p + 2] * 0.11) * 0.5 + 64; o[i] = o[i + 1] = o[i + 2] = g; } o[i + 3] = 255; }
const mask = Buffer.alloc(W * H * 4);
for (let y = 0; y < H; y++) for (let x = 0; x < W; x++) maskPixel(x, y, mask, (y * W + x) * 4);
const shown = regions.slice(0, top);
shown.forEach((r, n) => {
  const [x0, y0, x1, y1] = r.box, X0 = Math.max(0, x0 - 2), Y0 = Math.max(0, y0 - 2), X1 = Math.min(W - 1, x1 + 2), Y1 = Math.min(H - 1, y1 + 2);
  const set = (x, y) => { const i = (y * W + x) * 4; mask[i] = 0; mask[i + 1] = 90; mask[i + 2] = 255; };
  for (let x = X0; x <= X1; x++) { set(x, Y0); set(x, Y1); } for (let y = Y0; y <= Y1; y++) { set(X0, y); set(X1, y); }
  label(mask, W, H, X0 + 2, Math.max(0, Y0 - 12), n + 1, 2);
});
writePng(path.join(out, 'mask.png'), W, H, mask);
shown.forEach((r, n) => {
  r.hint = hint(r);
  const m = 12, x0 = Math.max(0, r.box[0] - m), y0 = Math.max(0, r.box[1] - m), x1 = Math.min(W - 1, r.box[2] + m), y1 = Math.min(H - 1, r.box[3] + m);
  let w = x1 - x0 + 1, h = y1 - y0 + 1;
  // No wider than 1500 px for the three panels: crop around the box's start if needed, then enlarge what is small.
  if (w > 480) w = 480; if (h > 600) h = 600;
  const k = Math.max(1, Math.min(8, Math.floor(480 / w), Math.floor(600 / h))), gap = 6, PW = (w * 3) * k + gap * 2, PH = h * k, px = Buffer.alloc(PW * PH * 4, 40);
  for (let i = 3; i < px.length; i += 4) px[i] = 255;
  for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) {
    const sx = x0 + x, sy = y0 + y, ia = at(A, sx, sy), ib = at(B, sx, sy), mk = [0, 0, 0, 255]; maskPixel(sx, sy, mk, 0);
    const cols = [[A.px[ia], A.px[ia + 1], A.px[ia + 2]], [B.px[ib], B.px[ib + 1], B.px[ib + 2]], mk];
    for (let p = 0; p < 3; p++) for (let yy = 0; yy < k; yy++) for (let xx = 0; xx < k; xx++) { const i = ((y * k + yy) * PW + p * (w * k + gap) + x * k + xx) * 4; px[i] = cols[p][0]; px[i + 1] = cols[p][1]; px[i + 2] = cols[p][2]; }
  }
  r.picture = path.join(out, `region-${n + 1}.png`); r.pictureShows = `A | B | mask, from ${x0},${y0}, ${w}x${h} px, enlarged x${k}`;
  writePng(r.picture, PW, PH, px);
});
const N = W * H, pc = (v) => +(100 * v / N).toFixed(2);
console.log(JSON.stringify({ a, b, size: `${W}x${H}`, sizeA: `${A.w}x${A.h}`, sizeB: `${B.w}x${B.h}`, threshold: thr, identical: pc(same), within8: pc(w8), within32: pc(w32), mean: +(sum / N).toFixed(2), regionCount: regions.length, mask: path.join(out, 'mask.png'), regions: shown, otherRegions: regions.slice(top, top + 30).map((r) => ({ box: r.box, pixels: r.pixels })) }, null, 1));
