// What lives in the pond: two windows that float, a weight under each on a reel of rope, the water. No drawing here, so it
// can be run and checked outside a page. A load is a mass and an area: 400 is what the bottom of the pond stands for.
import { Solid, World } from './physics.js'
import { Surface } from './water.js'
const { abs, min, max, sqrt, sin, hypot, exp, sign } = Math
export const RATE = 240, FULL = 400
const EMPTY = 60, STAYS = 7 // what a window weighs with nothing under it; how long a weight stays where one put it, in seconds

/** The shape of an iron weight of size s: wide at the bottom, its corners cut. The origin is the middle of its top. */
const iron = s => { const b = s * .515, t = s * .39, h = s * .94, k = s * .07; return [[-t + k, 0], [t - k, 0], [t + k * .12, k], [b, h - k], [b - k, h], [-b + k, h], [-b, h - k], [-t - k * .12, k]] }

export class Scene {
  constructor({ calm = false } = {}) {
    this.calm = calm; this.water = new Surface(); this.water.calm = calm ? 0 : 1; this.world = new World(); this.world.line = x => this.flat ? this.y0 : this.water.at(x); this.came = false; this.flat = false; this.zoom = 2; this.far = [0, 0]; this.scale = 200; this.n = 0; this.W = 0
    this.rafts = [0, 1].map(i => { const s = this.world.add(new Solid('window ' + i, { rub: .8 })); s.slow = 5.5; s.deck = true; return s }); this.irons = [0, 1].map(i => { const s = this.world.add(new Solid('weight ' + i, { rub: .6 })); s.load = 3; s.mb = 0; s.idle = 99; return s }); this.ropes = this.irons.map((w, i) => this.world.rope(this.rafts[i], [0, 0], w, [0, 0])); this.lines = [null, null]; this.away = [false, false]; this.link = this.world.rope(this.rafts[0], [0, 0], this.rafts[1], [0, 0]); this.line = null // one more string, from a window to the other
    // a window is a floor, not a wall: a weight goes behind it on its way up, and rests on it when it comes from above
    this.world.gate = (a, b) => { if (!a.deck === !b.deck) return true; const [r, w] = a.deck ? [a, b] : [b, a]; let low = -1e9; for (const [X, Y] of w.world) low = max(low, (Y - r.y) * r.c - (X - r.x) * r.s); return low < 16 - r.h0 / 2 }
  }
  /** What each side weighs, and what the bottom of the pond stands for. */
  weigh(far, scale) { this.far = far; this.scale = scale }
  size(load) { return sqrt(load * 60 / .84) * this.room }
  /** How deep a window sits under its load: a light one skims the pond, a heavy one is drawn into it, up to its last line of text.
   *  Then how much rope brings the ring of the weight to its place on the scale. */
  draught(load) { return (4 + 50 * min(1.05, load / FULL) ** 2) * this.room ** 2 }
  /** What carries a window at that depth; the more it carries, the less the waves move it. */
  bear(i) { const r = this.rafts[i], load = this.irons[i].load, x = min(1, load / FULL) ** 2; r.floats = (EMPTY + load * .87) / this.draught(load) / r.w0; r.slow = 5.5 + 80 * x; r.steady = .92 * x }
  rope(i) { return max(10, this.irons[i].load * this.unit - this.draught(this.irons[i].load)) }
  place({ W, H, y0, room, windows, homes, sides, margin, small, top }) {
    const again = this.W !== W; Object.assign(this, { W, H, y0, room }); this.unit = (H - y0 - margin - this.size(375) * 1.15) / 375; this.water.size(W, y0); [this.world.left, this.world.right] = sides; this.world.floor = H - 6
    this.rafts.forEach((r, i) => { const [w, h] = windows[i]; r.w0 = w; r.h0 = h; r.home = W * homes[i]; this.bear(i); if (again) { r.x = r.home; r.y = y0 + this.draught(this.irons[i].load) - h / 2; r.a = r.vx = r.vy = r.w = 0 } r.form([[-w / 2, -h / 2], [w / 2, -h / 2], [w / 2, h / 2], [-w / 2, h / 2]], EMPTY); r.under = null; this.ropes[i].pa = [0, h / 2 - 1] }); this.world.level = y0; this.world.top = top
    { const [a, b] = this.rafts, up = r => -r.h0 / 2 + (small ? 11 : 13.5), apart = max(8, b.home - a.home - (a.w0 + b.w0) / 2); this.link.pa = [a.w0 / 2, up(a)]; this.link.pb = [-b.w0 / 2, up(b)]; this.link.long = apart * 1.1 + 4; if (again) this.line = null }
    this.irons.forEach((w, i) => { this.cast(w, i); if (again) { this.ropes[i].long = this.rope(i); w.x = this.rafts[i].x; w.y = y0 + w.load * this.unit + w.size * .7; w.vx = w.vy = w.w = w.a = 0; w.place(); this.lines[i] = null } w.under = null })
  }
  cast(w, i) { w.size = this.size(w.load); w.over = w.size * .23; // its ring
    w.form(iron(w.size), w.load); w.floats = .13 * w.m / w.area; this.ropes[i].pb = [0, -w.size * .2] }
  step(h) {
    const { world, water, rafts } = this, q = FULL / this.scale, ease = 1 - exp(-h * 5); this.zoom += (q - this.zoom) * ease
    this.irons.forEach((w, i) => {
      const down = this.came && !this.away[i], mb = down ? this.far[i] : 0, load = down ? mb * q : 3; w.mb += (mb - w.mb) * ease; if (abs(load - w.load) > .02) { w.load += (load - w.load) * ease; this.cast(w, i); this.bear(i) }
      const r = this.ropes[i], held = world.hand?.s === w; w.idle = held ? 0 : w.idle + h; if (w.on instanceof Solid) { w.last = w.on; w.since = 0 } else w.since = (w.since ?? 9) + h
      const on = w.since < .3 ? w.last : null, off = !!on?.deck && !held && w.idle > STAYS; w.rub = off ? .02 : .6 // it lies on something; in the end a window lets it slide
      if (held || on && (on.deck || w.idle < STAYS)) r.long = max(r.long, min(r.far ?? 0, 2400) + 14) // the reel gives rope to the hand, and to a weight that lies somewhere
      else { const d = this.rope(i) - r.long; r.long += sign(d) * min(abs(d), h * max(24, min(620, abs(d) * 2.6))) } // then it winds
      if (off) w.push(sign(on === rafts[i] ? w.x - on.x || 1 : rafts[i].home - w.x) * w.m * 700, 0)
      if (held) w.fw += (-sin(w.a) * 34 - w.w * 5) / w.ii // the heavy end is the lower one
    })
    for (const r of rafts) { r.push((r.home - r.x) * r.m * 3.2 - r.vx * r.m * 1.2, 0); r.fw += -sin(r.a) * (95 / r.ii + 3.4e7) - r.w * 7 / r.ii } // a window wants to stay upright
    if (this.flat && !world.hand) for (const s of world.solids) if (abs(s.vy) < 60) s.push(0, -s.vy * s.m * 2.4) // no waves to carry the swing away: the water that stands still wears it out
    world.step(h); if (this.flat) return; for (const s of world.solids) { water.press(s); if (!this.calm) water.splash(s) } if (this.n++ % 2) water.step(2 * h)
  }
  /** The ropes as one sees them: a row of points that hang between the window and the ring. */
  hang(h) {
    this.ropes.forEach((r, i) => { this.lines[i] = this.droop(r, this.lines[i], h) })
  }
  /** The string between the windows: it hangs in the air, so it also moves where the water is a picture. */
  sway(h) { this.line = this.droop(this.link, this.line, h) }
  droop(r, P, h) {
    const n = 15, p = r.A.out(...r.pa), q = r.B.out(...r.pb), L = max(r.long, hypot(q[0] - p[0], q[1] - p[1])) / (n - 1); P ??= Array.from({ length: n }, (_, k) => { const f = k / (n - 1), x = p[0] + (q[0] - p[0]) * f, y = p[1] + (q[1] - p[1]) * f; return [x, y, x, y] })
      for (const a of P) { const wet = a[1] > this.y0, vx = (a[0] - a[2]) * (wet ? .93 : .99), vy = (a[1] - a[3]) * (wet ? .93 : .99); a[2] = a[0]; a[3] = a[1]; a[0] += vx; a[1] += vy + (wet ? 420 : 1400) * h * h }
      for (let k = 0; k < 24; k++) { P[0][0] = p[0]; P[0][1] = p[1]; P[n - 1][0] = q[0]; P[n - 1][1] = q[1]; for (let j = 1; j < n; j++) { const a = P[j - 1], b = P[j], dx = b[0] - a[0], dy = b[1] - a[1], d = hypot(dx, dy) || 1; if (d <= L) continue; const f = (d - L) / d / 2; a[0] += dx * f; a[1] += dy * f; b[0] -= dx * f; b[1] -= dy * f } } P[0][0] = p[0]; P[0][1] = p[1]; P[n - 1][0] = q[0]; P[n - 1][1] = q[1]; return P
  }
  /** Does the weight hang where it says what it weighs? Not while it goes up behind its window, nor while it comes down. */
  told(i) { const r = this.ropes[i], far = this.far[i]; return this.came && !this.away[i] && abs(this.irons[i].mb - far) < far * .02 && r.long > this.rope(i) - 16 }
  /** Puts everything where it ends, at once: no need to live the seconds that lead there. */
  rest() { const q = FULL / this.scale; this.came = true; this.zoom = q; this.irons.forEach((w, i) => { w.mb = this.far[i]; w.load = w.mb * q; this.cast(w, i) }); this.W = 0 }
  /** Does nothing move any more? Told from where things are, `seconds` after the last time one asked. */
  quiet(seconds) { const now = [...this.rafts, ...this.irons].flatMap(s => [s.x, s.y, s.a * 60]).concat(this.irons.map(w => w.mb)), was = this.was ?? []; this.was = now; return !this.world.hand && now.every((v, i) => abs(v - was[i]) < seconds * .9) && this.irons.every((_, i) => abs(this.ropes[i].long - this.rope(i)) < 1) }
  live(seconds) { for (let i = 0, n = seconds * RATE; i < n; i++) { this.step(1 / RATE); if (i % 4 === 3) { this.hang(1 / 60); this.sway(1 / 60) } } }
}
