// One camera, from the page seen flat to the eyes of a visitor. A pose is ten numbers, and every change of view is only a change of these:
//   x y z   the point looked at, on the page (z: above it)
//   tilt    how far the page is tipped back: 0 facing the eye, a quarter turn lying flat as a ground
//   yaw     its turn about the upright axis, after the tilt: the same order as Unbound Browser's relief
//   look    the eyes up or down
//   size    the scale at the point looked at (its logarithm)
//   deep    1 / the distance of the eye: 0 has no perspective at all, and that is why the page can be truly flat
//   near    0 the colours of the page, 1 the light of the world          stand   0 the title lies on its block, 1 it stands
const { sin, cos, tan, log, exp, max, min, PI } = Math;
export const KEYS = ['x', 'y', 'z', 'tilt', 'yaw', 'look', 'size', 'deep', 'near', 'stand'];
const FIELD = (62 * PI) / 180; // what a visitor sees, from the bottom of the window to its top; more when it is narrow

/** What Unbound Browser gives a page that leans: the eye 1300 points away, the page at 0.77 of its size. */
export const EYE = 1300, SMALLER = 0.23, LOWER = 0.3; // (LOWER: see `view`)

/** The pose of a visitor at `p`, looking towards `heading` and `look`. `away`: how far ahead the point looked at is. */
export function eyesAt(p, heading, look, away, height, width) {
  const k = cos(look) * away, half = max(tan(FIELD / 2), min(tan(0.68), (0.46 * height) / width));
  return { x: p.x + sin(heading) * k, y: p.y - cos(heading) * k, z: p.z + sin(look) * away, tilt: PI / 2, yaw: heading, look, size: log(height / 2 / half / away), deep: 1 / away, near: 1, stand: 1 };
}

/** The pose as a matrix (page to screen, by columns), the eye (x, y, z, w: at infinity when w is 0), and its three directions. */
export function view(pose, width, height, lean = null) {
  const s = exp(pose.size), [st, ct, sy, cy, sl, cl] = [sin(pose.tilt), cos(pose.tilt), sin(pose.yaw), cos(pose.yaw), sin(pose.look), cos(pose.look)];
  let right = [cy, st * sy, ct * sy], down = [0, ct, -st], back = [-sy, st * cy, ct * cy];
  [down, back] = [down.map((v, i) => v * cl - back[i] * sl), down.map((v, i) => v * sl + back[i] * cl)];
  let eye = [0, 1, 2].map((i) => [pose.x, pose.y, pose.z][i] * pose.deep + back[i]);
  // (A browser that leans the page turns its plane itself: what stands on it is only drawn as seen from the side, on that plane.
  // It is drawn less high: the plane ends with the window, and a tower would be cut by its edge.)
  if (lean) { [right, down, back] = [[1, 0, lean.x * LOWER], [0, 1, lean.y * LOWER], [0, 0, LOWER]]; eye = [pose.x * pose.deep - lean.x, pose.y * pose.deep - lean.y, 1 / LOWER]; }
  const k = pose.deep, near = k > 0 ? min(1 / k - 3, 6000) : 6000, far = -14000;
  const a = (1 - k * far + (1 - k * near)) / (far - near), b = -(1 - k * near) - a * near;
  const at = (v) => v[0] * pose.x + v[1] * pose.y + v[2] * pose.z, [r, d, z] = [at(right), at(down), at(back)], [X, Y] = [(2 * s) / width, (-2 * s) / height];
  const m = new Float32Array(16);
  for (let i = 0; i < 3; i++) { m[i * 4] = X * right[i]; m[i * 4 + 1] = Y * down[i]; m[i * 4 + 2] = a * back[i]; m[i * 4 + 3] = -k * back[i]; }
  m[12] = -X * r; m[13] = -Y * d; m[14] = b - a * z; m[15] = 1 + k * z;
  const ray = new Float32Array([...right.map((v) => (v * k * width) / 2 / s), ...down.map((v) => (-v * k * height) / 2 / s), ...back.map((v) => -v)]);
  return { m, ray, eye: [...eye, k], right, down, back, plane: !!lean };
}

/** Where a point of the page is seen: x, y in the window, and how near (0 or less: behind the eye). */
export function seen({ m }, width, height, x, y, z) {
  const w = m[3] * x + m[7] * y + m[11] * z + m[15];
  return [((m[0] * x + m[4] * y + m[8] * z + m[12]) / w + 1) * width / 2, (1 - (m[1] * x + m[5] * y + m[9] * z + m[13]) / w) * height / 2, w];
}
/** The ray under a point of the window: from where, and towards where. */
export function under({ eye, ray }, pose, width, height, px, py) {
  const X = (px / width) * 2 - 1, Y = 1 - (py / height) * 2, dir = [0, 1, 2].map((i) => ray[i] * X + ray[3 + i] * Y + ray[6 + i]);
  if (eye[3] > 1e-6) return { from: eye.slice(0, 3).map((v) => v / eye[3]), dir };
  return { from: [pose.x + px - width / 2, pose.y + py - height / 2, 5000], dir };
}

/** What is left of the way from an old pose to the one wanted. It keeps the speed it has when it is turned elsewhere, and ends on time. */
export class Glide {
  constructor() { this.left = null; this.time = 0; this.all = 0; }
  get goes() { return !!this.left; }
  /** `from`: the pose now, `to`: the pose wanted, `speed`: how fast each number is changing now. */
  start(from, to, speed, all) {
    const T = all; this.all = all; this.time = 0; this.left = {};
    for (const k of KEYS) {
      let x = from[k] - to[k]; if (k === 'yaw') x = Math.atan2(sin(x), cos(x));
      const v = speed?.[k] || 0, a = -7 * x / (T * T); // (It leaves a little quicker than it arrives.)
      this.left[k] = [x, v, a / 2, -(3 * a * T * T + 12 * v * T + 20 * x) / (2 * T ** 3), (3 * a * T * T + 16 * v * T + 30 * x) / (2 * T ** 4), -(a * T * T + 6 * v * T + 12 * x) / (2 * T ** 5)];
    }
  }
  step(dt) { if (this.left && (this.time += dt) >= this.all) this.left = null; }
  /** The pose, a part of the way behind `to`. */
  put(to) {
    if (!this.left) return to;
    const t = this.time, out = { ...to };
    for (const k of KEYS) { const c = this.left[k]; out[k] += c[0] + t * (c[1] + t * (c[2] + t * (c[3] + t * (c[4] + t * c[5])))); }
    out.deep = max(0, out.deep); out.near = min(1, max(0, out.near)); out.stand = min(1, max(0, out.stand));
    return out;
  }
}
