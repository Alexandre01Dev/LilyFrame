// A small world seen from the side: solid convex shapes, contacts that rub, ropes on a reel, a hand that pulls through a
// spring, and water that pushes back. Pixels and seconds, y goes down; a mass is what the scene says (megabytes here).
const { abs, min, max, hypot, sin, cos, sqrt } = Math
export const GRAVITY = 1400
const SLOP = .4, PUSH = .2, ROUNDS = 10

/** A convex solid. `shape` is a list of corners, clockwise on the screen; the body turns around their centre of mass. */
export class Solid {
  constructor(name, { floats = 0, rub = .5 } = {}) { Object.assign(this, { name, floats, rub, x: 0, y: 0, a: 0, vx: 0, vy: 0, w: 0, im: 0, ii: 0, m: 1, fx: 0, fy: 0, fw: 0, wet: 0, corners: [], world: [], normals: [], box: [0, 0, 0, 0], ox: 0, oy: 0, touches: 0 }) }
  /** Gives the body its shape and its mass; what it was doing goes on. */
  form(shape, mass) {
    let A = 0, cx = 0, cy = 0, I = 0
    for (let i = 0; i < shape.length; i++) { const [x1, y1] = shape[i], [x2, y2] = shape[(i + 1) % shape.length], c = x1 * y2 - x2 * y1; A += c / 2; cx += (x1 + x2) * c / 6; cy += (y1 + y2) * c / 6 } cx /= A; cy /= A
    this.corners = shape.map(([x, y]) => [x - cx, y - cy]); for (let i = 0; i < shape.length; i++) { const [x1, y1] = this.corners[i], [x2, y2] = this.corners[(i + 1) % shape.length], c = x1 * y2 - x2 * y1; I += c * (x1 * x1 + x1 * x2 + x2 * x2 + y1 * y1 + y1 * y2 + y2 * y2) / 12 }
    this.area = A; this.ox = cx; this.oy = cy; this.m = mass; this.im = 1 / mass; this.ii = 1 / (I / A * mass); this.place(); return this
  }
  place() {
    const c = this.c = cos(this.a), s = this.s = sin(this.a); let l = 1e9, t = 1e9, r = -1e9, b = -1e9
    this.world = this.corners.map(([x, y]) => { const X = this.x + x * c - y * s, Y = this.y + x * s + y * c; l = min(l, X); r = max(r, X); t = min(t, Y); b = max(b, Y); return [X, Y] }); this.box = [l, t, r, b]
    this.normals = this.world.map(([x, y], i, W) => { const [x2, y2] = W[(i + 1) % W.length], L = hypot(x2 - x, y2 - y) || 1; return [(y2 - y) / L, -(x2 - x) / L] })
  }
  /** A place of the drawing (whose origin is the one of `shape`) in the world, and back. */
  out(x, y) { x -= this.ox; y -= this.oy; return [this.x + x * this.c - y * this.s, this.y + x * this.s + y * this.c] }
  back(X, Y) { X -= this.x; Y -= this.y; return [X * this.c + Y * this.s + this.ox, -X * this.s + Y * this.c + this.oy] }
  speed(X, Y) { return [this.vx - this.w * (Y - this.y), this.vy + this.w * (X - this.x)] }
  hit(px, py, X, Y) { this.vx += px * this.im; this.vy += py * this.im; this.w += ((X - this.x) * py - (Y - this.y) * px) * this.ii }
  push(fx, fy, X = this.x, Y = this.y) { this.fx += fx; this.fy += fy; this.fw += (X - this.x) * fy - (Y - this.y) * fx }
  holds(X, Y, more = 0) { return this.world.every(([x, y], i) => (X - x) * this.normals[i][0] + (Y - y) * this.normals[i][1] <= more) }
}

const furthest = (A, B) => { // the edge of A that B is the furthest beyond
  let best = -1e9, at = 0; for (let i = 0; i < A.world.length; i++) { const [nx, ny] = A.normals[i], [x, y] = A.world[i]; let d = 1e9; for (const [X, Y] of B.world) d = min(d, (X - x) * nx + (Y - y) * ny); if (d > best) { best = d; at = i } } return [best, at]
}
/** The contacts of two solids: at most two places, how deep, and the way that parts them (from A to B). */
function meet(A, B) {
  const a = A.box, b = B.box; if (a[0] > b[2] || b[0] > a[2] || a[1] > b[3] || b[1] > a[3]) return null
  const [da, ia] = furthest(A, B); if (da > 0) return null; const [db, ib] = furthest(B, A); if (db > 0) return null
  const flip = db > da + .1, R = flip ? B : A, I = flip ? A : B, i = flip ? ib : ia, n = R.normals[i], p = R.world[i], q = R.world[(i + 1) % R.world.length]
  let k = 0, low = 1e9; I.normals.forEach((m, j) => { const d = m[0] * n[0] + m[1] * n[1]; if (d < low) { low = d; k = j } }); let u = I.world[k], v = I.world[(k + 1) % I.world.length]
  const tx = -n[1], ty = n[0], cut = (o, s) => { const d = ([x, y]) => ((x - o[0]) * tx + (y - o[1]) * ty) * s, du = d(u), dv = d(v); if (du < 0 && dv < 0) return false; if (du < 0) { const f = du / (du - dv); u = [u[0] + (v[0] - u[0]) * f, u[1] + (v[1] - u[1]) * f] } else if (dv < 0) { const f = dv / (dv - du); v = [v[0] + (u[0] - v[0]) * f, v[1] + (u[1] - v[1]) * f] } return true }
  if (!cut(p, 1) || !cut(q, -1)) return null
  const at = [u, v].map((c, j) => ({ x: c[0], y: c[1], deep: -((c[0] - p[0]) * n[0] + (c[1] - p[1]) * n[1]), id: `${flip ? 1 : 0}${i}.${k}.${j}`, pn: 0, pt: 0 })).filter(c => c.deep > 0)
  return at.length ? { A, B, n: flip ? [-n[0], -n[1]] : n, at } : null
}

export class World {
  constructor() { Object.assign(this, { solids: [], ropes: [], hand: null, kept: new Map(), left: -1e9, right: 1e9, top: -1e9, floor: 1e9, line: () => 1e9, level: 0, gate: null, contacts: [] }) }
  add(s) { this.solids.push(s); return s }
  /** A rope from a place of one solid to a place of another: it pulls when it is tight, and `long` is what is let out. */
  rope(A, pa, B, pb) { const r = { A, B, pa, pb, long: 0, p: 0, tight: 0 }; this.ropes.push(r); return r }
  /** Takes a solid by one of its points. `stiff` is the same for every mass: a heavy one hangs lower and comes later. The
   *  arm then strains, a little more each instant (`strain`), until the thing is where the hand wants it. */
  take(s, X, Y, { stiff = 4600, most = 1.1e6, strain = 3400 } = {}) { this.hand = { s, at: s.back(X, Y), x: X, y: Y, stiff, most, strain, sx: 0, sy: 0, px: 0, py: 0 }; return this.hand }
  let() { this.hand = null }
  step(h) {
    const S = this.solids
    for (const s of S) { s.fy += s.m * GRAVITY; this.water(s); s.vx += s.fx * s.im * h; s.vy += s.fy * s.im * h; s.w += s.fw * s.ii * h; s.fx = s.fy = s.fw = 0; s.touches = 0; s.on = null }
    // who touches whom, with what each contact held a moment ago
    const C = []; for (let i = 0; i < S.length; i++) for (let j = i + 1; j < S.length; j++) { const m = this.gate && !this.gate(S[i], S[j]) ? null : meet(S[i], S[j]); if (m) { m.key = i + '/' + j + '/'; C.push(m); S[i].touches++; S[j].touches++; if (m.n[1] < -.6) S[j].on = S[i]; if (m.n[1] > .6) S[i].on = S[j] } }
    for (const s of S) for (const [n, d, key] of [[[0, -1], this.floor, 'f'], [[1, 0], -this.left, 'l'], [[-1, 0], this.right, 'r'], [[0, 1], -this.top - (s.over ?? 0), 't']]) { // the bottom of the pond, the two sides, and the height nothing goes above
      const at = []; s.world.forEach(([x, y], k) => { const deep = -(x * n[0] + y * n[1] + d); if (deep > 0) at.push({ x, y, deep, id: 'c' + k, pn: 0, pt: 0 }) }); if (at.length) { C.push({ A: null, B: s, n, at: at.sort((a, b) => b.deep - a.deep).slice(0, 2), key: key + S.indexOf(s) + '/' }); if (key === 'f') s.on = 'floor' } }
    const old = this.kept, kept = this.kept = new Map(); for (const c of C) for (const p of c.at) { const k = old.get(c.key + p.id); if (k) { p.pn = k.pn; p.pt = k.pt } kept.set(c.key + p.id, p) }
    for (const c of C) { const { A, B, n } = c, tx = -n[1], ty = n[0]; c.rub = A ? sqrt(A.rub * B.rub) : B.rub
      for (const p of c.at) { const ra = A ? [p.x - A.x, p.y - A.y] : [0, 0], rb = [p.x - B.x, p.y - B.y], mass = (x, y) => 1 / ((A ? A.im + (ra[0] * y - ra[1] * x) ** 2 * A.ii : 0) + B.im + (rb[0] * y - rb[1] * x) ** 2 * B.ii); p.mn = mass(n[0], n[1]); p.mt = mass(tx, ty)
        const vb = B.speed(p.x, p.y), va = A ? A.speed(p.x, p.y) : [0, 0], v = (vb[0] - va[0]) * n[0] + (vb[1] - va[1]) * n[1]; p.out = min(260, PUSH / h * max(0, p.deep - SLOP)) + (v < -160 ? -v * .12 : 0); p.hit = -v
        const x = n[0] * p.pn + tx * p.pt, y = n[1] * p.pn + ty * p.pt; B.hit(x, y, p.x, p.y); A?.hit(-x, -y, p.x, p.y) } }
    for (const r of this.ropes) { const p = r.p0 = r.A.out(...r.pa), q = r.q0 = r.B.out(...r.pb), dx = q[0] - p[0], dy = q[1] - p[1], d = r.far = hypot(dx, dy) || 1; r.n = [dx / d, dy / d]; r.over = d - r.long
      if (r.over > 0) { const f = (o, s) => ((o[0] - s.x) * r.n[1] - (o[1] - s.y) * r.n[0]) ** 2 * s.ii; r.mass = 1 / (r.A.im + r.B.im + f(p, r.A) + f(q, r.B)); r.home = min(420, .12 / h * r.over); r.B.hit(r.n[0] * r.p, r.n[1] * r.p, ...q); r.A.hit(-r.n[0] * r.p, -r.n[1] * r.p, ...p) } else r.p = 0 }
    const H = this.hand; if (H) { const s = H.s, k = H.stiff, d = 2 * .8 * sqrt(k * s.m), [X, Y] = s.out(...H.at), rx = X - s.x, ry = Y - s.y; s.w *= .985; H.g = 1 / (h * (d + h * k)); const b = h * k * H.g; H.X = X; H.Y = Y; const top = 1.25 * s.m * GRAVITY; H.sx = max(-top, min(top, H.sx * (1 - h * .4) + (H.x - X) * H.strain * h)); H.sy = max(-top, min(top, H.sy + (H.y - Y) * H.strain * h)); s.hit(H.sx * h, H.sy * h, X, Y)
      const a11 = s.im + ry * ry * s.ii + H.g, a12 = -rx * ry * s.ii, a22 = s.im + rx * rx * s.ii + H.g, det = 1 / (a11 * a22 - a12 * a12); H.M = [a22 * det, -a12 * det, a11 * det]; H.bx = (X - H.x) * b; H.by = (Y - H.y) * b; H.px *= .98; H.py *= .98; s.hit(H.px, H.py, X, Y) }
    for (let k = 0; k < ROUNDS; k++) {
      if (H) { const [vx, vy] = H.s.speed(H.X, H.Y), x = -(vx + H.bx + H.g * H.px), y = -(vy + H.by + H.g * H.py); let px = H.px + H.M[0] * x + H.M[1] * y, py = H.py + H.M[1] * x + H.M[2] * y; const L = hypot(px, py), M = H.most * h; if (L > M) { px *= M / L; py *= M / L } H.s.hit(px - H.px, py - H.py, H.X, H.Y); H.px = px; H.py = py }
      for (const r of this.ropes) if (r.over > 0) { const [ax, ay] = r.A.speed(...r.p0), [bx, by] = r.B.speed(...r.q0), v = (bx - ax) * r.n[0] + (by - ay) * r.n[1], p = min(0, r.p - (v + r.home) * r.mass), d = p - r.p; r.p = p; r.B.hit(r.n[0] * d, r.n[1] * d, ...r.q0); r.A.hit(-r.n[0] * d, -r.n[1] * d, ...r.p0) }
      for (const { A, B, n, at, rub } of C) for (const p of at) { const tx = -n[1], ty = n[0]
        let vb = B.speed(p.x, p.y), va = A ? A.speed(p.x, p.y) : [0, 0], v = (vb[0] - va[0]) * tx + (vb[1] - va[1]) * ty, most = rub * p.pn, t = max(-most, min(most, p.pt - v * p.mt)), d = t - p.pt; p.pt = t; B.hit(tx * d, ty * d, p.x, p.y); A?.hit(-tx * d, -ty * d, p.x, p.y)
        vb = B.speed(p.x, p.y); va = A ? A.speed(p.x, p.y) : [0, 0]; v = (vb[0] - va[0]) * n[0] + (vb[1] - va[1]) * n[1]; const q = max(0, p.pn - (v - p.out) * p.mn); d = q - p.pn; p.pn = q; B.hit(n[0] * d, n[1] * d, p.x, p.y); A?.hit(-n[0] * d, -n[1] * d, p.x, p.y) }
    }
    for (const r of this.ropes) r.tight = -r.p / h
    for (const s of S) { s.x += s.vx * h; s.y += s.vy * h; s.a += s.w * h; s.place() } this.contacts = C
  }
  /** What the water does to a solid: it lifts the part that is under, and slows it. */
  water(s) {
    const [l, t, r, b] = s.box, still = s.steady ?? 0, line = x => { const y = this.line(x); return y + (this.level - y) * still }, yl = line(l + 4), yr = line(r - 4); s.was = s.wet; if (b < min(yl, yr)) { s.wet = 0; return }
    const under = ([x, y]) => y - (yl + (yr - yl) * (x - l) / (r - l || 1)), W = s.world, P = []; W.forEach((p, i) => { const q = W[(i + 1) % W.length], a = under(p), c = under(q); if (a >= 0) P.push(p); if (a >= 0 !== c >= 0) { const f = a / (a - c); P.push([p[0] + (q[0] - p[0]) * f, p[1] + (q[1] - p[1]) * f]) } }); if (P.length < 3) { s.wet = 0; return }
    let A = 0, x = 0, y = 0; P.forEach(([x1, y1], i) => { const [x2, y2] = P[(i + 1) % P.length], c = x1 * y2 - x2 * y1; A += c / 2; x += (x1 + x2) * c / 6; y += (y1 + y2) * c / 6 }); if (A < 1e-3) { s.wet = 0; return } x /= A; y /= A
    const f = s.wet = min(1, A / s.area), v = hypot(s.vx, s.vy); s.push(0, -A * s.floats * GRAVITY, x, y); s.push(-s.vx * s.m * f * (1.1 + v * .0016), -s.vy * s.m * f * (s.slow ?? 1.1 + v * .0016)); s.fw -= s.w * f * 2.6 / s.ii
  }
}
