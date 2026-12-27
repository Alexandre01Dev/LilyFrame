// The visitor: a round body that walks, slides along the walls, climbs a low step, jumps, and wades in the thin water. Lengths in squares (u).
import { foot } from './sign.js';
const { sin, cos, hypot, min, max, exp, abs, PI } = Math;
export const EYES = 0.56;
const BODY = 0.17, STEP = 0.16, PACE = 1.7, RUN = 3.6, PULL = 9.5, LEAP = 3.35, OUT = 7; // how far one may go into the water around

export class Visitor {
  constructor(world, happens) {
    const { u } = world; Object.assign(this, { world, happens, u, x: 0, y: 0, z: 0, vx: 0, vy: 0, vz: 0, heading: 0, look: 0, turn: 0, nod: 0, way: 0, sway: 0, low: 0, floor: true, keys: new Set(), stick: [0, 0], ringAt: 0 });
    this.blocks = world.blocks.map((b) => ({ b, x0: b.lo[0] / u, y0: b.lo[1] / u, x1: b.hi[0] / u, y1: b.hi[1] / u, top: b.high / u, gate: b.gate && { side: b.gate.side, lo: b.gate.lo.map((v) => v / u), hi: b.gate.hi.map((v) => v / u) }, all: b.glow > 0 }));
    // (The letters of the title stand on their block, at its edge: one walks behind them, not through them.)
    const sign = world.plan.words.filter((w) => w.block?.title), title = this.blocks.find((k) => k.b.title);
    if (sign.length && title) { const { from, to } = foot(world.plan); this.blocks.push({ b: title.b, x0: from / u, x1: to / u, y0: title.y1 - 0.22, y1: title.y1, top: title.top + 2.4 }); }
    this.pools = world.plan.shapes.filter((s) => s.pool).map((s) => [s.x / u, s.y / u, (s.x + s.w) / u, (s.y + s.h) / u]); this.wide = world.plan.w / u; this.long = world.plan.h / u;
  }
  /** Puts the visitor at a place, on the ground or on the low block that is there. */
  stand(x, y, heading, look = 0) {
    Object.assign(this, { x, y, heading, look, turn: heading, nod: look, vx: 0, vy: 0, vz: 0, way: 0, ringAt: 0, sway: 0, inside: null }); this.z = this.under(x, y, 0);
    for (const k of this.blocks) if (k.top < 0.7 && x > k.x0 && x < k.x1 && y > k.y0 && y < k.y1) this.z = max(this.z, k.top); this.low = this.z;
  }
  /** Is there room for a body here, outside every block? */
  free() { return !this.blocks.some((k) => k.top > this.z + STEP && this.x > k.x0 - BODY && this.x < k.x1 + BODY && this.y > k.y0 - BODY && this.y < k.y1 + BODY); }
  wet(x, y) { return x < 0 || y < 0 || x > this.wide || y > this.long || this.pools.some(([a, b, c, d]) => x > a && x < c && y > b && y < d); }
  /** What is under the feet: a block low enough to be stepped on, the ground, or the water. */
  under(x, y, z) {
    let h = this.wet(x, y) ? -0.1 : 0;
    for (const k of this.blocks) if (k.top <= z + STEP && k.top > h && x > k.x0 - BODY * 0.6 && x < k.x1 + BODY * 0.6 && y > k.y0 - BODY * 0.6 && y < k.y1 + BODY * 0.6) h = k.top;
    return h;
  }
  /** Is this place in front of a lit door, close enough to pass it? */
  door(k) {
    if (k.all) return this.z < k.top - STEP;
    const g = k.gate; if (!g || this.z > 0.4 * (g.hi[2] || 1)) return false;
    return g.side % 2 ? this.x > g.lo[0] + 0.02 && this.x < g.hi[0] - 0.02 && (g.side === 1 ? this.y > k.y1 - 0.5 : this.y < k.y0 + 0.5) : this.y > g.lo[1] + 0.02 && this.y < g.hi[1] - 0.02 && (g.side === 2 ? this.x < k.x0 + 0.5 : this.x > k.x1 - 0.5);
  }
  jump() { if (this.floor) { this.vz = LEAP; this.floor = false; } }
  get still() { return this.floor && hypot(this.vx, this.vy) < 0.004 && !this.keys.size && !this.stick[0] && !this.stick[1] && abs(this.turn - this.heading) < 2e-4 && abs(this.nod - this.look) < 2e-4 && abs(this.low - this.z) < 5e-4 && this.sway < 1e-3; }

  step(dt) {
    const { keys } = this, has = (...all) => all.some((k) => keys.has(k));
    let ahead = (has('KeyW', 'ArrowUp') ? 1 : 0) - (has('KeyS', 'ArrowDown') ? 1 : 0) - this.stick[1], beside = (has('KeyD', 'ArrowRight') ? 1 : 0) - (has('KeyA', 'ArrowLeft') ? 1 : 0) + this.stick[0];
    const l = max(1, hypot(ahead, beside)), pace = has('ShiftLeft', 'ShiftRight') || hypot(...this.stick) > 0.96 ? RUN : PACE; ahead /= l; beside /= l;
    // (The eyes follow the hand with a hair of softness, the body with a little weight.)
    const soft = 1 - exp(-dt / 0.028); this.turn += (this.heading - this.turn) * soft; this.nod += (this.look - this.nod) * soft;
    const [s, c] = [sin(this.turn), cos(this.turn)], grip = 1 - exp(-dt * (this.floor ? 10 : 2.2)), tx = (s * ahead + c * beside) * pace, ty = (-c * ahead + s * beside) * pace;
    this.vx += (tx - this.vx) * grip; this.vy += (ty - this.vy) * grip; if (!ahead && !beside && hypot(this.vx, this.vy) < 0.01) this.vx = this.vy = 0;
    const from = [this.x, this.y]; this.x += this.vx * dt; this.y += this.vy * dt; this.inside = null;
    for (let round = 0; round < 3; round++) for (const k of this.blocks) {
      if (k.top <= this.z + STEP) continue;
      const nx = max(k.x0, min(this.x, k.x1)), ny = max(k.y0, min(this.y, k.y1)); let dx = this.x - nx, dy = this.y - ny, d = hypot(dx, dy);
      if (d >= BODY) continue;
      if (this.door(k)) { this.inside = k.b; if (!k.all) continue; }
      if (d > 1e-6) { this.x = nx + (dx / d) * BODY; this.y = ny + (dy / d) * BODY; } else { const w = [this.x - k.x0, k.x1 - this.x, this.y - k.y0, k.y1 - this.y], m = w.indexOf(min(...w)); if (m === 0) this.x = k.x0 - BODY; if (m === 1) this.x = k.x1 + BODY; if (m === 2) this.y = k.y0 - BODY; if (m === 3) this.y = k.y1 + BODY; }
    }
    this.x = max(-OUT, min(this.wide + OUT, this.x)); this.y = max(-OUT, min(this.long + OUT, this.y));
    if (dt > 0) { this.vx = (this.x - from[0]) / dt; this.vy = (this.y - from[1]) / dt; }
    // ---- up and down
    const under = this.under(this.x, this.y, this.z); this.vz -= PULL * dt; this.z += this.vz * dt;
    const landed = !this.floor; if (this.z <= under || (this.floor && this.z - under < STEP + 0.02 && this.vz <= 0)) { if (landed && this.vz < -1 && this.wet(this.x, this.y) && under < 0) this.happens.ring?.(this.x, this.y, 1.5); this.z = under; this.vz = 0; this.floor = true; } else this.floor = false;
    this.low += (this.z - this.low) * (this.floor ? 1 - exp(-dt * 13) : 1); // (A step up is a movement, not a jolt.)
    // ---- the steps: a very light sway, and rings on the water
    const gone = hypot(this.x - from[0], this.y - from[1]), speed = gone / (dt || 1); this.way += this.floor ? gone : 0; this.sway += ((this.floor ? min(1, speed / PACE) : 0) - this.sway) * (1 - exp(-dt * 7));
    if (this.floor && under < 0 && this.way - this.ringAt > 0.62) { this.ringAt = this.way; const side = (this.foot = -(this.foot || 1)) * 0.09; const ahead = 0.4 / (hypot(this.vx, this.vy) || 1); this.happens.ring?.(this.x + c * side + this.vx * ahead, this.y + s * side + this.vy * ahead, min(1, 0.5 + speed * 0.14)); }
    if (this.inside) this.happens.enter?.(this.inside);
  }
  /** Where the eyes are, in the page's points. */
  eyes(calm) {
    const k = calm ? 0 : this.sway, a = this.way * PI / 0.62, up = 0.011 * k * abs(sin(a)) , aside = 0.007 * k * cos(a), { u } = this;
    return { x: (this.x + cos(this.turn) * aside) * u, y: (this.y + sin(this.turn) * aside) * u, z: (this.low + EYES + up) * u };
  }
}
