// The surface of the pond, seen from the side: a row of columns that pull on each other and that solids push, with the
// drops and the bubbles they make.
const { abs, min, max, exp, sin, floor, ceil, random } = Math
export const STEP = 6
const SPEED = 250, REACH = 90 // px between two columns, px/s of a wave, how deep a movement still shows at the top

export class Surface {
  constructor() { this.u = new Float32Array(2); this.v = new Float32Array(2); this.y0 = 0; this.t = 0; this.calm = 1; this.drops = []; this.bubbles = [] }
  size(W, y0) { const n = ceil(W / STEP) + 2; if (n !== this.u.length) { this.u = new Float32Array(n); this.v = new Float32Array(n) } this.W = W; this.y0 = y0 }
  swell(x) { const t = this.t; return this.calm * (2.6 * sin(x * .011 + t * 1.05) + 1.7 * sin(x * .026 - t * .8) + .7 * sin(x * .061 + t * 1.9)) }
  /** Where the surface is at x. */
  at(x) { const i = max(0, min(this.u.length - 1.001, x / STEP)), k = floor(i), f = i - k; return this.y0 + this.swell(x) - this.u[k] * (1 - f) - this.u[k + 1] * f }
  /** The water that a solid takes the place of: what changes since the last time rises or falls around it. */
  press(s) {
    const n = this.u.length, now = new Float32Array(n), [l, , r] = s.box, W = s.world; for (let i = max(0, ceil(l / STEP)); i <= min(n - 1, floor(r / STEP)); i++) { const X = i * STEP; let a = 1e9, b = -1e9
        for (let j = 0; j < W.length; j++) { const p = W[j], q = W[(j + 1) % W.length]; if ((p[0] <= X) === (q[0] <= X)) continue; const y = p[1] + (q[1] - p[1]) * (X - p[0]) / (q[0] - p[0]); a = min(a, y); b = max(b, y) } if (b > this.y0) { a = max(a, this.y0); now[i] = (b - a) * exp((this.y0 - a) / REACH) } }
    const old = s.under; s.under = now; if (!old || old.length !== n) return; for (let i = 1; i < n - 1; i++) { const d = (now[i] - old[i]) * .3; if (d) { this.u[i] += d * .5; this.u[i - 1] += d * .25; this.u[i + 1] += d * .25 } }
  }
  step(h) {
    this.t += h; const { u, v } = this, n = u.length, k = (SPEED / STEP) ** 2 * h, slow = 1 - .8 * h; for (let i = 0; i < n; i++) v[i] = (v[i] + (u[max(0, i - 1)] + u[min(n - 1, i + 1)] - 2 * u[i]) * k) * slow
    for (let i = 0; i < n; i++) { const edge = min(i, n - 1 - i); if (edge < 14) { v[i] *= .94 + .004 * edge; u[i] *= .985 } u[i] = max(-70, min(70, (u[i] + v[i] * h) * (1 - .3 * h))) }
    for (const d of this.drops) { d.vy += 1400 * h; d.x += d.vx * h; d.y += d.vy * h; if (d.vy > 0 && d.y > this.at(d.x)) { d.gone = true; this.poke(d.x, -d.r * .9) } } this.drops = this.drops.filter(d => !d.gone && d.y < 4000)
    for (const b of this.bubbles) { b.v = min(b.v + 260 * h, 42 + b.r * 22); b.y -= b.v * h; b.x += sin(this.t * 7 + b.p) * 14 * h; if (b.y < this.at(b.x) + b.r) { b.gone = true; this.poke(b.x, b.r * .5) } } this.bubbles = this.bubbles.filter(b => !b.gone)
  }
  poke(x, by) { const i = Math.round(x / STEP); if (i > 1 && i < this.u.length - 2) { this.v[i] += by * 9; this.v[i - 1] += by * 4; this.v[i + 1] += by * 4 } }
  /** What a solid throws up when it goes through the surface. */
  splash(s) {
    const change = s.wet - s.was, [l, , r] = s.box, w = r - l; if (abs(change) < 1e-4 || abs(s.vy) < 110 || s.wet > .995 || s.wet < .005) return; s.foam = (s.foam || 0) + abs(change) * w * min(1.6, abs(s.vy) / 420) * .55
    while (s.foam > 1) { s.foam--; if (this.drops.length > 170) return; const side = random() < .5 ? -1 : 1, x = side < 0 ? l + random() * w * .12 : r - random() * w * .12, up = min(620, abs(s.vy) * (.45 + random() * .75)); this.drops.push({ x, y: this.at(x) - 2, vx: side * (30 + random() * 190) + s.vx * .25, vy: -up, r: .8 + random() ** 2 * 3 })
      if (s.vy > 0 && random() < .55) this.bubbles.push({ x: l + random() * w, y: this.at(x) + 10 + random() * 50, r: 1 + random() ** 2 * 4.5, v: -abs(s.vy) * .25, p: random() * 7 }) }
  }
}

