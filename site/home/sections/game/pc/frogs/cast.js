// The frogs of the marsh are drawings: the SVG of Froglet, moved by its own joints (figure.js), in a page. LilyFrame hands a page over as a picture; in a
// browser it is painted here, on a canvas. The game stands that picture on a lily pad, always turned to who looks. It is flat, like paper, but it stands
// in the light: the lamps, the lanterns and the moon light it from where they are (shaders.js, skin 6), and the water shows it.
import { figure, el, set, mix, clamp, TONGUE, GROUND } from './figure.js'
import { FLIES, buzz } from './flies.js'
const { sin, cos, PI, abs, min, max, hypot, atan2, floor, exp } = Math
/** The part of the drawing that is painted, in its own units; how large one unit is, in metres; which place of it stands on the middle of the pad; the picture's size. */
const BOX = [-160, 130, 900, 700], UNIT = 0.0026, STAND = [120, 806], DOTS = [720, 560]
export const SPRITE = 6, INK = 5
/** The four times of a catch, in seconds; how long a fly takes to come near, and hesitates. */
const AIM = 0.1, OUT = 0.15, STICK = 0.06, BACK = 0.26, COMES = 2.1, WAITS = 0.7
/** Two flat solids: the picture's own face, and a line that is a tongue. Both one metre large, seen from +z. */
export const flat = { 'frog-sheet': (m) => m.face([-0.5, 0, 0], [1, 0, 0], [0, 1, 0], [0, 0, 1], '#ffffff', { uv: [1, -1], from: [0, 1], skin: SPRITE }), 'frog-tongue': (m) => m.face([0, -0.5, 0], [1, 0, 0], [0, 1, 0], [0, 0, 1], TONGUE, { uv: [0, 0], skin: INK }), 'frog-tip': (m) => m.box([0, -0.5, 0], [1, 1, 0.3], TONGUE, { skin: INK }) }

/** Paints an SVG on a canvas: groups, paths, round and square shapes, their colours, their cuts. */
const paths = new WeakMap(), pathOf = (e, d) => { let v = paths.get(e); if (v?.d !== d) paths.set(e, v = { d, p: new Path2D(d) }); return v.p }
const paint = (x, node, ids) => {
  for (const e of node.children) {
    const kind = e.tagName; if (kind === 'defs') continue; const get = (k) => e.getAttribute(k), clear = +(get('opacity') ?? 1); if (clear < 0.01) continue; x.save(); x.globalAlpha *= clear
    for (const [, name, inside] of (get('transform') || '').matchAll(/(\w+)\(([^)]*)\)/g)) { const [a, b = 0, c = 0] = inside.split(/[\s,]+/).map(Number); if (name === 'translate') x.translate(a, b); else if (name === 'rotate') { x.translate(b, c); x.rotate(a * PI / 180); x.translate(-b, -c) } else x.scale(a, inside.trim().includes(' ') ? b : a) }
    const shade = get('stroke-opacity'); if (shade) x.globalAlpha *= +shade; const cut = get('clip-path'); if (cut) { const from = ids[cut.slice(5, -1)].firstElementChild; x.clip(pathOf(from, from.getAttribute('d') || '')) }
    if (kind === 'g') paint(x, e, ids); else {
      let p; const n = (k) => +(get(k) ?? 0); if (kind === 'path') p = pathOf(e, get('d') || ''); else { p = new Path2D; if (kind === 'circle') p.arc(n('cx'), n('cy'), n('r'), 0, 7); else if (kind === 'ellipse') p.ellipse(n('cx'), n('cy'), n('rx'), n('ry'), 0, 0, 7); else p.roundRect(n('x'), n('y'), n('width'), n('height'), n('rx')) }
      const ink = (v) => { if (!v.startsWith('url')) return v; const g = ids[v.slice(5, -1)], c = x.createLinearGradient(...['x1', 'y1', 'x2', 'y2'].map((k) => +(g.getAttribute(k) || 0))); for (const s of g.children) { const [r, q, b] = [1, 3, 5].map((i) => parseInt(s.getAttribute('stop-color').slice(i, i + 2), 16)); c.addColorStop(+s.getAttribute('offset'), `rgba(${r},${q},${b},${s.getAttribute('stop-opacity') ?? 1})`) } return c }
      const fill = get('fill') ?? '#000', line = get('stroke'); if (fill !== 'none') { x.fillStyle = ink(fill); x.fill(p) } if (line) { x.strokeStyle = ink(line); x.lineWidth = n('stroke-width') || 1; x.lineCap = get('stroke-linecap') || 'butt'; x.lineJoin = get('stroke-linejoin') || 'miter'; x.stroke(p) }
    } x.restore()
  }
}

export class Cast {
  constructor(world) {
    this.world = world; this.swarm = world.lamps.map(() => 0)
    this.all = world.lamps.map((l, i) => { const svg = el('svg'), fig = figure(svg, l.colour), ids = {}; set(fig.shadow, 'opacity', 0); for (const e of svg.querySelectorAll('[id]')) ids[e.id] = e; const sheet = Object.assign(document.createElement('canvas'), { width: DOTS[0], height: DOTS[1] }); return { i, svg, fig, ids, sheet, ink: sheet.getContext('2d'), side: 1, thick: 1, since: 9, q: null, rest: 1 + i * 0.6, clock: i * 1.7, wait: i * 0.008, wake: 0, stale: true, level: 0 } })
  }
  /** The card is new, or was lost. */
  start({ g }) {
    for (const f of this.all) { f.tex = g.createTexture(); f.stale = true; g.bindTexture(g.TEXTURE_2D, f.tex); g.texStorage2D(g.TEXTURE_2D, 8, g.RGBA8, ...DOTS); const fine = g.getExtension('EXT_texture_filter_anisotropic'); for (const [k, v] of [[g.TEXTURE_MIN_FILTER, g.LINEAR_MIPMAP_LINEAR], [g.TEXTURE_MAG_FILTER, g.LINEAR], [g.TEXTURE_WRAP_S, g.CLAMP_TO_EDGE], [g.TEXTURE_WRAP_T, g.CLAMP_TO_EDGE]]) g.texParameteri(g.TEXTURE_2D, k, v); if (fine) g.texParameterf(g.TEXTURE_2D, fine.TEXTURE_MAX_ANISOTROPY_EXT, 4) }
  }

  /** Before a picture: who looks where, who eats, and their drawings painted again. `settled`: no movement, everything is where it ends. */
  step(picture, s, settled) {
    const { world, swarm } = this, dt = min(0.05, max(0, s.time - (this.then ?? s.time))), { eye } = s; this.then = s.time; this.time = s.time; this.eye = eye; this.flies = []; this.s = s
    world.lamps.forEach((l, i) => { const on = s.lamps[i] > 0.5; swarm[i] = settled ? +on : clamp(swarm[i] + (on ? dt / 3.4 : -dt / 1.6), 0, 1) })
    s.pads.forEach((v, i) => {
      const f = this.all[i], l = world.lamps[i].light, { P } = f.fig, out = [eye[0] - v.x, eye[2] - v.z], far = hypot(...out) || 1, n = [out[0] / far, 0, out[1] / far]; Object.assign(f, { far, n, right: [n[2], 0, -n[0]], foot: [v.x, v.y + 0.245, v.z], roll: v.roll * 0.8 }); f.clock += dt; f.since += dt
      const food = swarm[i] > 0.55 || v.chase, near = !v.chase && swarm[i] > 0.8 && hypot(l[0] - v.x, l[2] - v.z) < 8; f.wake = settled ? +!!food : clamp(f.wake + (food ? dt / 0.5 : -dt / 2), 0, 1)
      // Which way she looks: to her lamp, or where the pad goes. She turns over like a card.
      const way = v.chase || !food ? [-sin(v.turn), 0, -cos(v.turn)] : [l[0] - v.x, 0, l[2] - v.z], a = (way[0] * f.right[0] + way[2] * f.right[2]) / (hypot(way[0], way[2]) || 1); if (abs(a) > 0.12 || !f.known) f.side = a < 0 ? -1 : 1; if (!f.known || settled) { f.known = true; f.thick = f.side } else f.thick += clamp(f.side - f.thick, -dt * 7, dt * 7)
      // The meal: a fly leaves the lamp, comes before the snout, stays a moment too long.
      let prey = null; const t = f.clock
      if (near) {
        if (f.q === null && (f.rest -= dt) < 0) { f.q = -(COMES + WAITS * (1 + 0.6 * sin(t * 7))); f.up = 1.35 + 0.35 * sin(t * 3.7); f.aside = 1.75 + 0.3 * sin(t * 5.1) }
        if (f.q !== null) {
          f.q += dt; const bait = this.at(f, f.aside * f.side + 0.07 * sin(t * 5.3), f.up + 0.06 * sin(t * 7.9)); if (f.q < AIM + OUT) { const k = clamp(1 + (f.q + WAITS) / COMES, 0, 1), e = k * k * (3 - 2 * k), b = buzz(l, FLIES, s.time, 1).at; prey = b.map((w, j) => mix(w, bait[j], e)); f.last = prey; this.flies.push({ at: prey, turn: atan2(b[0] - bait[0], b[2] - bait[2]), size: 1.1, far }) } else prey = f.last
          if (f.q > AIM + OUT + STICK + BACK) { f.q = null; f.since = 0; f.rest = 1.1 + 1.5 * abs(sin(t)); P.gulp = 0 }
        }
      } else f.q = null
      const hunts = f.q !== null && f.q >= 0, aims = hunts && f.q < AIM, shoots = hunts && !aims; let tilt = -9 + 3 * sin(t * 0.7), look = [6 + 8 * sin(t * 0.43), -2 + 5 * sin(t * 0.61)]
      const goal = prey ?? (near ? l : v.chase ? this.at(f, 1.9 * f.side, 1.25 + 0.12 * sin(t * 3.1)) : null); if (v.chase) this.flies.push({ at: goal, turn: v.turn + PI, size: 1.15, far })
      if (goal) { const m = this.place(f, f.fig.point(420, 190)), dx = ((goal[0] - m[0]) * f.right[0] + (goal[2] - m[2]) * f.right[2]) * f.side, a = atan2(-(goal[1] - m[1]), max(0.5, dx)), aim = clamp(a * 180 / PI + 11, -44, 22); tilt = hunts ? aim : mix(-11, aim, prey ? 0.85 : 0.6); look = [15 * cos(a), 15 * sin(a)] }
      const asleep = f.wake < 0.5, pose = asleep ? { rise: -0.42, dx: 0, tilt: 9 + 1.5 * sin(t * 0.9), mouth: 0, px: 0, py: 8, shut: 1, iris: 1, breath: 1.2 * sin(t * 0.9), gulp: 0 } : { rise: aims ? -0.42 : shoots ? 0.62 : v.chase ? 0.45 + 0.12 * sin(t * 6) : 0.1 * sin(t * 1.1), dx: aims ? -16 : shoots ? 16 : v.chase ? 8 * sin(t * 6 + 1) : 0, tilt: tilt - (aims ? 5 : 0), mouth: shoots && f.q < AIM + OUT + STICK + BACK * 0.86 ? 1 : 0, px: look[0], py: look[1], shut: f.since < 0.34 ? 1 : 0, iris: hunts ? 1.16 : prey ? 1.09 : 1, breath: hunts ? 0 : sin(t * 1.9), gulp: sin(PI * clamp(f.since / 0.42, 0, 1)) }
      if (settled) Object.assign(P, pose); else f.fig.to(pose, dt, { _: asleep ? 4 : 13, mouth: 42, tilt: hunts ? 30 : asleep ? 3 : 9, rise: hunts ? 24 : asleep ? 3 : 9, dx: hunts ? 24 : 9, px: 20, py: 20, shut: 60, iris: 18, gulp: 30 }); f.fig.step(dt, true) /* (painted 24 times a second at most, and only where one sees it: its lines are made then) */
      f.tongue = null; if (shoots) { const m = this.place(f, f.fig.mouth); let e; if (f.q < AIM + OUT) { const z = (f.q - AIM) / OUT; e = 1 - (1 - z) ** 3 } else if (f.q < AIM + OUT + STICK) e = 1; else { const z = clamp((f.q - AIM - OUT - STICK) / BACK, 0, 1); e = 1 - z * z * (0.35 + 0.65 * z) } const end = m.map((w, j) => mix(w, f.last[j], e)); f.tongue = [m, end]; if (f.q > AIM + OUT) this.flies.push({ at: end, turn: s.time * 9, size: 1, far }) }
      // Painted when it is seen, as a drawing moves: 24 times a second from near, 10 from far, and no larger than it is in the picture.
      const seen = settled || !picture.view || this.shown(picture, v, far); f.wait -= dt; if ((seen && f.wait <= 0) || f.stale) { f.wait = max(f.wait, -0.02) + (far < 13 ? 1 / 24 : 0.1); f.stale = false; const tall = picture.view ? BOX[3] * UNIT * picture.view.f * picture.h / 2 / max(0.5, far) : DOTS[1]; f.level = clamp(floor(Math.log2(DOTS[1] / tall)), 0, 3); this.draw(picture.g, f) }
    })
  }
  /** In front of the eye, and between the sides of the picture, with its own width to spare. */
  shown({ view: { right, ahead, f }, w, h }, v, far) { const d = [v.x - this.eye[0], v.z - this.eye[2]], deep = d[0] * ahead[0] + d[1] * ahead[2]; return far < 4 || (far < 70 && deep > 0 && abs(d[0] * right[0] + d[1] * right[2]) < deep * w / h / f + 1.8) }
  /** A place of the drawing, in the world; a place beside the pad: so far to the right of who looks, so high. */
  place(f, [x, y]) { const a = (x - STAND[0]) * UNIT * f.side, b = (STAND[1] - y) * UNIT; return this.at(f, a - b * sin(f.roll), b + a * sin(f.roll)) }
  at(f, x, y) { return [f.foot[0] + f.right[0] * x, f.foot[1] + y, f.foot[2] + f.right[2] * x] }
  draw(g, f) {
    // (The size of a level of the texture: the levels under it are not read, those over it are made from it.)
    const x = f.ink, n = f.level, W = DOTS[0] >> n, H = DOTS[1] >> n, k = W / BOX[2]; if (f.sheet.width !== W) { f.sheet.width = W; f.sheet.height = H } x.setTransform(1, 0, 0, 1, 0, 0); x.clearRect(0, 0, W, H); x.setTransform(k, 0, 0, k, -BOX[0] * k, -BOX[1] * k); f.fig.draw(); paint(x, f.svg, f.ids)
    g.activeTexture(g.TEXTURE4); g.bindTexture(g.TEXTURE_2D, f.tex); g.texParameteri(g.TEXTURE_2D, g.TEXTURE_BASE_LEVEL, n); g.pixelStorei(g.UNPACK_PREMULTIPLY_ALPHA_WEBGL, true); g.texSubImage2D(g.TEXTURE_2D, n, 0, 0, g.RGBA, g.UNSIGNED_BYTE, f.sheet); g.pixelStorei(g.UNPACK_PREMULTIPLY_ALPHA_WEBGL, false); g.generateMipmap(g.TEXTURE_2D); g.activeTexture(g.TEXTURE0)
  }

  /** Among the solids of the game, with their light. `put(name, matrix)` draws one. */
  solids({ g }, u, put, place, turned) {
    const flap = floor(this.time * 24); for (const [k, v] of this.flies.entries()) if (!turned || v.far < 22) put('fly-' + (flap + k) % 2, place(v.at, v.turn, v.size))
    this.world.lamps.forEach((l, i) => { const far = hypot(l.light[0] - this.eye[0], l.light[2] - this.eye[2]); if (this.swarm[i] > 0.005 && far < (turned ? 22 : 48)) for (let k = 0; k < FLIES; k++) { const b = buzz(l.light, k, this.time, this.swarm[i]); if (b.q > 0.002) put('fly-' + (flap + k) % 2, place(b.at, b.turn, min(1, b.q * 6))) } })
    g.disable(g.CULL_FACE); g.activeTexture(g.TEXTURE4); g.uniform1i(u.Cast, 4); if (!turned) g.enable(g.SAMPLE_ALPHA_TO_COVERAGE)
    this.s.pads.forEach((v, i) => {
      if (!v.out) return; const f = this.all[i], { n, right: r } = f, [w, h] = [BOX[2] * UNIT * (abs(f.thick) < 0.06 ? 0.06 : f.thick), BOX[3] * UNIT], x = (BOX[0] + BOX[2] / 2 - STAND[0]) * UNIT * f.thick, y = (STAND[1] - BOX[1] - BOX[3]) * UNIT, o = this.at(f, x, y), tip = sin(f.roll)
      g.bindTexture(g.TEXTURE_2D, f.tex); g.uniform3f(u.Side, r[0] * (f.thick < 0 ? -1 : 1), 0, r[2] * (f.thick < 0 ? -1 : 1)); put('frog-sheet', new Float32Array([r[0] * w, tip * w, r[2] * w, 0, -r[0] * tip * h, h, -r[2] * tip * h, 0, n[0], n[1], n[2], 0, ...o, 1]))
      if (f.tongue) { const [a, b] = f.tongue.map((p) => p.map((q, j) => q + n[j] * 0.02)), d = b.map((q, j) => q - a[j]), l = hypot(...d) || 1e-6, t = d.map((q) => q / l), c = [n[1] * t[2] - n[2] * t[1], n[2] * t[0] - n[0] * t[2], n[0] * t[1] - n[1] * t[0]]; put('frog-tongue', new Float32Array([...d, 0, ...c.map((q) => q * 0.036), 0, ...n, 0, ...a, 1])); put('frog-tip', new Float32Array([...t.map((q) => q * 0.075), 0, ...c.map((q) => q * 0.075), 0, ...n.map((q) => q * 0.075), 0, ...b, 1])) }
    })
    g.disable(g.SAMPLE_ALPHA_TO_COVERAGE); g.enable(g.CULL_FACE); g.activeTexture(g.TEXTURE0)
  }
}
