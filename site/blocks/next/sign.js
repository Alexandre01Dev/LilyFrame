// The title in space: solid letters. A picture says, for every spot of a line, how far the nearest edge of a letter is (less than 0
// inside). With it the shader follows the ray of each dot of the screen until it meets a letter: its face, or its side (shaders.js, SIGN).
import { write } from './read.js';
const { ceil, max, min, sqrt, sin, cos, PI } = Math, FAR = 1e20;
export const THICK = 0.27, OVER = 0.06, SMALLER = 0.13; // of the letters, in squares; how far they pass the edge; how much smaller they stand

/** Squared distances to the nearest 0 of a grid, along one line of it: the lowest of the parabolas that stand on each spot. */
function sweep(grid, at, step, n, f, v, z) {
  for (let q = 0; q < n; q++) f[q] = grid[at + q * step];
  let k = 0; v[0] = 0; z[0] = -FAR; z[1] = FAR;
  for (let q = 1; q < n; q++) {
    let s = 0; do { const r = v[k]; s = (f[q] - f[r] + q * q - r * r) / (2 * (q - r)); } while (s <= z[k] && --k >= 0);
    v[++k] = q; z[k] = s; z[k + 1] = FAR;
  }
  for (let q = 0, i = 0; q < n; q++) { while (z[i + 1] < q) i++; const d = q - v[i]; grid[at + q * step] = d * d + f[v[i]]; }
}
function spread(grid, w, h) {
  const n = max(w, h), f = new Float64Array(n), v = new Int32Array(n), z = new Float64Array(n + 1);
  for (let x = 0; x < w; x++) sweep(grid, x, w, h, f, v, z);
  for (let y = 0; y < h; y++) sweep(grid, y * w, 1, w, f, v, z);
}

const title = (plan) => plan.words.filter((w) => w.block?.title);
/** Where the letters stand, from left to right: around their own middle, or around the one that the page asks for. */
export function foot(plan) {
  const words = title(plan), from = min(...words.map((w) => w.x)), to = max(...words.map((w) => w.x + w.w)), middle = (from + to) / 2, half = ((to - from) / 2) * (1 - SMALLER), asked = words[0]?.block.middle, aim = asked ? plan.left + asked : middle;
  return { from: aim - half, to: aim + half, middle, aim };
}

/** The lines of the title, one under the other in one picture of distances (in points of the page). */
export function carve(plan) {
  const words = title(plan); if (!words.length) return null;
  const lines = words.map((w) => { const pad = 0.12 * w.size; return { w, base: w.base, x: w.x - pad, y: w.base - w.size - pad, wide: w.w + 2 * pad, tall: 1.3 * w.size + 2 * pad }; });
  const k = min(2.5, 2200 / max(...lines.map((l) => l.wide))); let y = 0;
  for (const l of lines) { l.spot = [0, y, ceil(l.wide * k), ceil(l.tall * k)]; y += l.spot[3]; }
  const canvas = document.createElement('canvas'), pen = canvas.getContext('2d', { willReadFrequently: true }), width = (canvas.width = max(...lines.map((l) => l.spot[2]))), height = (canvas.height = y);
  for (const l of lines) { pen.setTransform(k, 0, 0, k, -l.x * k, l.spot[1] - l.y * k); write(pen, l.w, '#fff'); }
  const { data } = pen.getImageData(0, 0, width, height), n = width * height, ink = new Float32Array(n), out = new Float32Array(n); for (let i = 0; i < n; i++) ink[i] = data[i * 4 + 3] / 255;
  // ---- far from an edge: its distance on a grid four times coarser, a little less than it is (the ray must never jump over a letter)
  const [w, h] = [ceil(width / 4), ceil(height / 4)], full = new Float32Array(w * h), outside = new Float32Array(w * h), inside = new Float32Array(w * h);
  for (let i = 0; i < n; i++) full[(i / width >> 2) * w + (i % width >> 2)] += ink[i] / 16;
  full.forEach((a, i) => { outside[i] = a > 0.996 ? 0 : a < 0.004 ? FAR : max(0, 0.5 - a) ** 2; inside[i] = a < 0.004 ? 0 : a > 0.996 ? FAR : max(0, a - 0.5) ** 2; }); spread(outside, w, h); spread(inside, w, h);
  for (let i = 0; i < w * h; i++) full[i] = 4 * (sqrt(outside[i]) - sqrt(inside[i]));
  // ---- near an edge: how much of the letters one sees there through a soft eye says it, finer than the dots
  soften(ink, out, n, 1); soften(out, ink, n, width);
  for (let y = 0, i = 0; y < height; y++) {
    const j = min(h - 2, max(0, (y - 1.5) / 4)) | 0, b = min(1, max(0, (y - 1.5) / 4 - j));
    for (let x = 0; x < width; x++, i++) {
      const a = ink[i]; if (a > 0.01 && a < 0.99) { out[i] = (0.612 * Math.log((1 - a) / a)) / k; continue; }
      const c = min(w - 2, max(0, (x - 1.5) / 4)) | 0, d = min(1, max(0, (x - 1.5) / 4 - c)), q = j * w + c, far = (full[q] * (1 - d) + full[q + 1] * d) * (1 - b) + (full[q + w] * (1 - d) + full[q + w + 1] * d) * b;
      out[i] = (a > 0.5 ? min(-2.6, far + 3) : max(2.6, far - 3)) / k;
    }
  }
  return { lines, width, height, data: out };
}
function soften(from, to, n, step) { for (let i = 0; i < n; i++) to[i] = (6 * from[i] + 4 * ((from[i - step] || 0) + (from[i + step] || 0)) + (from[i - 2 * step] || 0) + (from[i + 2 * step] || 0)) / 16; }

/** Each line as a box in the world: its corner, the way along, down and back, and where its distances are. `stand`: 0 lying on its block, 1 upright at its edge. */
export function raise({ lines }, { u, blocks, plan }, stand) {
  const block = blocks.find((b) => b.title), base = max(...lines.map((l) => l.base)), { middle, aim } = foot(plan), at = middle + (aim - middle) * stand, small = 1 - SMALLER * stand, [s, c] = [sin((stand * PI) / 2), cos((stand * PI) / 2)];
  const edge = base + (block.hi[1] + OVER * u - base) * stand, top = block.high + 0.012 * u * (1 - stand), thick = max(0.01, THICK * u * stand);
  return new Float32Array(lines.flatMap((l) => {
    const up = (base - l.y) * small, tall = l.tall * small;
    return [at + (l.x - middle) * small, edge - up * c, top + up * s, small, l.wide * small, 0, 0, 0, 0, tall * c, -tall * s, 0, 0, -thick * s, -thick * c, 0, ...l.spot];
  }));
}
