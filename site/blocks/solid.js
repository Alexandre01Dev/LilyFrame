// From the page's rectangles to a world: every block gets its sides, the ground its tiles, the water its holes, and each face its
// place in the light map. All is made of flat four-sided faces: a corner, the way along, the way down.
import { write } from './read.js';
export const MOST = 64, FACE = 26; // blocks at most; numbers for a face
export const STONE = 0, GROUND = 1, WATER = 2;
export const linear = (c) => c.map((v) => (v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4));
const { min, max, ceil, abs } = Math;

/** Shelves of rectangles in one picture. */
class Shelves {
  constructor(width, gap) { Object.assign(this, { width, gap, x: gap, y: gap, tall: 0 }); }
  put(w, h) { if (this.x + w + this.gap > this.width) { this.x = this.gap; this.y += this.tall + this.gap; this.tall = 0; } const at = [this.x, this.y]; this.x += w + this.gap; this.tall = max(this.tall, h); return at; }
  get height() { return this.y + this.tall + this.gap; }
}

export function build(plan, moon) {
  const { u } = plan, level = -0.1 * u, foot = 2 * level, faces = [], lamps = [], charts = [], shelf = new Shelves(1024, 2);
  // (Tall things first on the shelves; the ground is the largest.)
  const blocks = plan.blocks.slice(0, MOST).map((b) => ({ ...b, lo: [b.x, b.y, foot], hi: [b.x + b.w, b.y + b.h, b.high], tint: linear(b.colour), wet: plan.shapes.some((s) => s.pool && b.x >= s.x && b.y >= s.y && b.x + b.w <= s.x + s.w && b.y + b.h <= s.y + s.h) }));
  const fine = u / 15, land = [ceil(plan.w / fine), ceil(plan.h / fine)], ground = [...shelf.put(...land), ...land];
  /** The blocks that can come between a face and the moon: only those are asked for its shadow. */
  const shades = (corner, along, down, own) => {
    const a = [0, 1, 2].map((i) => corner[i] + min(0, along[i], down[i], along[i] + down[i])), b = [0, 1, 2].map((i) => corner[i] + max(0, along[i], down[i], along[i] + down[i])), bits = [0, 0], soft = 0.3 * u;
    blocks.forEach((k, n) => {
      if (n === own) return; let t0 = 0, t1 = 1e9;
      for (let i = 0; i < 3; i++) { const s = (k.lo[i] - soft - b[i]) / moon[i], e = (k.hi[i] + soft - a[i]) / moon[i]; t0 = max(t0, min(s, e)); t1 = min(t1, max(s, e)); }
      if (t0 < t1) bits[n >> 5] |= 1 << (n & 31);
    });
    return bits;
  };
  const face = (corner, along, down, { kind = STONE, tint, glow = 0, own = -1, chart = [0, 0, 0, 0], door = [0, 0, 0, 0] }) => {
    const n = [along[1] * down[2] - along[2] * down[1], along[2] * down[0] - along[0] * down[2], along[0] * down[1] - along[1] * down[0]], lit = n[0] * moon[0] + n[1] * moon[1] + n[2] * moon[2] > 0;
    faces.push([...corner, kind, ...along, glow, ...down, own, ...tint, 0, ...chart, ...door, ...(lit ? shades(corner, along, down, own) : [0, 0])]);
  };
  blocks.forEach((b, own) => {
    const [x0, y0] = b.lo, [x1, y1, z1] = b.hi, deep = z1 - foot, w = x1 - x0, h = y1 - y0, one = { tint: b.tint, glow: b.glow, own };
    // top, south, west, north, east: each as someone in front of it sees it, from left to right and downwards
    const all = [[[x0, y0, z1], [w, 0, 0], [0, h, 0], w, h], [[x0, y1, z1], [w, 0, 0], [0, 0, -deep], w, deep], [[x0, y0, z1], [0, h, 0], [0, 0, -deep], h, deep], [[x1, y0, z1], [-w, 0, 0], [0, 0, -deep], w, deep], [[x1, y1, z1], [0, -h, 0], [0, 0, -deep], h, deep]];
    b.faces = all.map(([corner, along, down, wide, tall], side) => {
      const grain = u / (side ? 12 : 6), size = [max(2, ceil(wide / grain)), max(2, ceil(tall / grain))], chart = [...shelf.put(...size), ...size]; charts.push(...chart);
      let door = [0, 0, 0, 0];
      if (b.door && b.door.side === side) {
        const s = min(b.door.size, wide, z1), left = (wide - s) * b.door.at; door = [left, z1 - s, s, s];
        const p = [0, 1, 2].map((i) => corner[i] + (along[i] / wide) * left), q = [0, 1, 2].map((i) => corner[i] + (along[i] / wide) * (left + s));
        lamps.push({ lo: [min(p[0], q[0]), min(p[1], q[1]), 0], hi: [max(p[0], q[0]), max(p[1], q[1]), s], side, own, tint: b.tint, door: true });
        b.gate = { side, left, size: s, lo: lamps.at(-1).lo, hi: lamps.at(-1).hi };
      }
      if (b.glow && side) lamps.push({ lo: [min(corner[0], corner[0] + along[0]), min(corner[1], corner[1] + along[1]), 0], hi: [max(corner[0], corner[0] + along[0]), max(corner[1], corner[1] + along[1]), z1], side, own, tint: b.tint, door: false });
      face(corner, along, down, { ...one, chart, door });
      return { corner, along: along.map((v) => v / wide), down: down.map((v) => v / tall), wide, tall: z1, door };
    });
  });
  const solids = faces.length;
  // ---- the ground, a sheet lying on the water, and the holes that let the water be seen
  const pools = plan.shapes.filter((s) => s.pool), cuts = (end, edges, from) => { const all = new Set([0, end, ...edges]); for (let v = from; v < end; v += 3 * u) if (v > 0) all.add(v); return [...all].sort((a, b) => a - b); };
  const xs = cuts(plan.w, pools.flatMap((p) => [p.x, p.x + p.w]), plan.left % (3 * u)), ys = cuts(plan.h, pools.flatMap((p) => [p.y, p.y + p.h]), 0), paper = linear(plan.paper), chartOf = (x, y, w, h) => [ground[0] + (x / plan.w) * land[0], ground[1] + (y / plan.h) * land[1], (w / plan.w) * land[0], (h / plan.h) * land[1]];
  const edge = (corner, along) => face(corner, along, [0, 0, foot], { tint: paper.map((v) => (plan.light ? v * 0.84 : v * 1.5 + 0.004)) });
  for (let j = 0; j + 1 < ys.length; j++) for (let i = 0; i + 1 < xs.length; i++) {
    const [x, y, w, h] = [xs[i], ys[j], xs[i + 1] - xs[i], ys[j + 1] - ys[j]], pool = pools.find((p) => x + w / 2 > p.x && x + w / 2 < p.x + p.w && y + h / 2 > p.y && y + h / 2 < p.y + p.h);
    face([x, y, pool ? level : 0], [w, 0, 0], [0, h, 0], { kind: pool ? WATER : GROUND, tint: pool ? linear(pool.colour) : paper, chart: chartOf(x, y, w, h) });
  }
  for (const p of pools) { edge([p.x, p.y, 0], [p.w, 0, 0]); edge([p.x + p.w, p.y, 0], [0, p.h, 0]); edge([p.x + p.w, p.y + p.h, 0], [-p.w, 0, 0]); edge([p.x, p.y + p.h, 0], [0, -p.h, 0]); }
  edge([0, plan.h, 0], [plan.w, 0, 0]); edge([0, 0, 0], [0, plan.h, 0]); edge([plan.w, 0, 0], [-plan.w, 0, 0]); edge([plan.w, plan.h, 0], [0, -plan.h, 0]);
  // ---- and the still water, all around, to the horizon
  const far = 260 * u, sea = { kind: WATER, tint: linear(plan.water) }, inside = 0.02 * u;
  for (const [x, y, w, h] of [[-far, -far, 2 * far + plan.w, far + inside], [-far, plan.h - inside, 2 * far + plan.w, far], [-far, 0, far + inside, plan.h], [plan.w - inside, 0, far, plan.h]]) face([x, y, level], [w, 0, 0], [0, h, 0], sea);
  const data = new Float32Array(faces.length * FACE), whole = new Uint32Array(data.buffer);
  faces.forEach((f, n) => { data.set(f.slice(0, 24), n * FACE); whole.set(f.slice(24).map((v) => v >>> 0), n * FACE + 24); });
  return { plan, u, level, blocks, lamps, charts, ground, data, count: faces.length, solids, size: [1024, 2 ** ceil(Math.log2(shelf.height))] };
}

/** Every line of text, large, in one picture: where it is in the picture and where it is in the world. */
export function letter(world, most, glow) {
  const { plan, u, blocks } = world, all = [];
  const top = (w) => (w.block ? (blocks.find((b) => b.e === w.block.e)?.high ?? 0) : 0) + 0.012 * u;
  for (const w of plan.words) {
    const sharp = w.block?.title ? 2.5 : w.block ? (w.size < 40 ? 6 : 3) : 9; // (dots of the picture for one point: what one walks on is seen from very near, and a title rises before that)
    all.push({ w, sharp, corner: [w.x, w.y, top(w)], along: [w.w, 0, 0], down: [0, w.h, 0], colour: linear(w.colour.match(/[\d.]+/g).slice(0, 3).map((v) => v / 255)), sign: !!w.block?.title });
  }
  // ---- a room says its number and its name beside its door, in letters cut through the wall: the light inside shines in them
  const CAPITAL = 0.689, WIDE = 0.53, ruler = document.createElement('canvas').getContext('2d'); // (of the letters' size, in Fira)
  for (const b of blocks) {
    const side = b.gate ? b.gate.side : 1, f = b.faces[side], g = b.gate; if (b.title || !(g || b.glow)) continue;
    const said = plan.words.filter((w) => w.block?.e === b.e).sort((a, c) => c.size - a.size), number = said.find((w) => /^\d$/.test(w.text)), name = said.find((w) => w !== number); if (!name) continue;
    const before = g ? g.left : f.wide, after = g ? f.wide - g.left - g.size : 0, room = max(before, after), from = after > before ? g.left + g.size : 0, pad = 0.3 * u, foot = 0.3 * u;
    const cut = (text, size, up, x = from + pad) => {
      const w = { ...name, text, font: `normal 500 ${size}px ${name.font.replace(/^.*?px\s*/, '')}`, spacing: `${-0.022 * size}px`, size, x: 0, y: 0, h: size * 1.3, base: size, marks: null };
      ruler.font = w.font; if ('letterSpacing' in ruler) ruler.letterSpacing = w.spacing; w.w = ruler.measureText(text).width;
      const [axis, way] = [[2, 1], [1, 1], [0, -1], [1, -1], [0, 1]][side], y = f.tall - up - size;
      all.push({ w, sharp: min(6, 260 / size), corner: f.corner.map((v, k) => v + f.along[k] * x + f.down[k] * y + (k === axis ? way * 0.012 * u : 0)), along: f.along.map((v) => v * w.w), down: f.down.map((v) => v * w.h), late: !g, colour: g && glow ? glow : linear(name.colour.match(/[\d.]+/g).slice(0, 3).map((v) => v / 255)) });
    };
    if (number && f.tall > 1.9 * u) { const size = min(0.62 * u, (room - 2 * pad) / name.text.length / WIDE), up = foot + size * 1.32; cut(name.text, size, foot); cut(number.text, (g.size - up) / CAPITAL, up, from + pad - 0.03 * u); }
    else { const text = number ? `${number.text}\u2002${name.text}` : name.text; cut(text, min(0.46 * u, (room - 1.6 * pad) / text.length / WIDE), foot * 0.9); }
  }
  const shelf = new Shelves(most, 14); let k = 1; // (wide gaps: seen small, a line must not read its neighbour)
  const lay = () => { Object.assign(shelf, { x: 14, y: 14, tall: 0 }); all.sort((a, b) => b.w.h * b.sharp - a.w.h * a.sharp).forEach((t) => { t.size = [ceil(t.w.w * t.sharp * k) + 2, ceil(t.w.h * t.sharp * k) + 2]; t.at = shelf.put(...t.size); }); return shelf.height; };
  while (lay() > most || all.some((t) => t.size[0] > most - 28)) k *= 0.85;
  const canvas = document.createElement('canvas'); canvas.width = most; canvas.height = min(most, 2 ** ceil(Math.log2(shelf.height)));
  const pen = canvas.getContext('2d');
  for (const t of all) { pen.setTransform(t.sharp * k, 0, 0, t.sharp * k, t.at[0] + 1 - t.w.x * t.sharp * k, t.at[1] + 1 - t.w.y * t.sharp * k); write(pen, t.w, '#fff'); t.uv = [(t.at[0] + 1) / canvas.width, (t.at[1] + 1) / canvas.height, (t.w.w * t.sharp * k) / canvas.width, (t.w.h * t.sharp * k) / canvas.height]; }
  return { canvas, all };
}
