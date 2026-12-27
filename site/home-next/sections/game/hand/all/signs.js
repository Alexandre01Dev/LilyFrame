// What is written in the world. What one can do hangs on the thing itself; the name of a friend flies on their mast.
// The words are a page, hud/signs.html. LilyFrame hands a page over as a picture; in a browser its boxes are painted here, on a canvas.
import { SIGN_V, SIGN_F } from './shaders.js'
import { place } from './picture.js'
const { sin, cos, atan2, hypot, min, max, exp, abs, round, ceil, PI } = Math
const clamp = (v, a, b) => max(a, min(b, v)), turned = (a) => atan2(sin(a), cos(a))
/** The size of the letters in the world, in metres for one pixel of the page: on a sign, on a flag. */
const SIGN = 0.092 / 44, FLAG = 0.25 / 44
/** From how far one reads: the next dark lamp, a name. */
const FAR = 15, SEA = 36
/** Two solids for the world's mesh: the arm a sign hangs from, and a little more mast. Both one metre long. */
export const things = { arm: (m) => m.box([0.5, -0.5, 0], [1, 1, 1], '#2B4753'), mast: (m) => m.box([0, 0, 0], [1, 1, 1], '#C98B4B') }

/** Paints an element as its page shows it: boxes, then words. `k`: how many dots for one pixel of the page. */
function paint(e, k) {
  const doc = e.ownerDocument, win = doc.defaultView, all = e.getBoundingClientRect(), c = doc.createElement('canvas'), x = c.getContext('2d'); c.width = ceil(all.width * k) + 4; c.height = ceil(all.height * k) + 4; x.setTransform(k, 0, 0, k, 2 - all.left * k, 2 - all.top * k)
  const long = (text, whole) => [...text.matchAll(/([-+]?)\s*([\d.]+)(px|%)/g)].reduce((n, [, sign, v, unit]) => n + (sign === '-' ? -v : +v) * (unit === '%' ? whole / 100 : 1), 0)
  const walk = (n) => {
    const s = win.getComputedStyle(n), r = n.getBoundingClientRect(); if (s.display === 'none') return
    x.beginPath(); const cut = /^polygon\((.*)\)$/.exec(s.clipPath)
    if (cut) cut[1].split(',').forEach((p, i) => { const [a, b] = p.trim().match(/calc\([^)]*\)|\S+/g); x[i ? 'lineTo' : 'moveTo'](r.left + long(a, r.width), r.top + long(b, r.height)) }); else x.roundRect(r.left, r.top, r.width, r.height, [s.borderTopLeftRadius, s.borderTopRightRadius, s.borderBottomRightRadius, s.borderBottomLeftRadius].map(parseFloat))
    x.fillStyle = s.backgroundColor; x.fill()
    for (const w of n.childNodes) { if (w.nodeType === 1) walk(w); if (w.nodeType !== 3 || !w.data.trim()) continue; const range = doc.createRange(); range.selectNodeContents(w); const b = range.getBoundingClientRect(); x.font = `${s.fontWeight} ${s.fontSize} ${s.fontFamily}`; x.letterSpacing = s.letterSpacing; x.fillStyle = s.color; const m = x.measureText('x'), up = m.fontBoundingBoxAscent, down = m.fontBoundingBoxDescent; x.fillText(w.data.trim(), b.left, b.top + (b.height + up - down) / 2) }
  }
  walk(e); return { c, w: all.width, h: all.height }
}

export class Signs {
  /** `frame`: a hidden frame with hud/signs.html. `lamp`: the words for a lamp one sees from afar. */
  constructor(frame, lamp, calm) { Object.assign(this, { frame, lamp, calm, keys: true, now: null, open: 0, angle: 0, quarter: 0, said: '', flags: [], old: true }) }
  get page() { return this.frame.contentDocument }
  /** Another colour for the page, and so for the signs. */
  style(name, value) { this.frame.contentWindow?.program?.style(name, value); this.old = true }

  // ---- the card
  start(picture) {
    const { g } = picture; this.g = g; this.p = picture.program(SIGN_V, SIGN_F); this.fine = g.getExtension('EXT_texture_filter_anisotropic'); this.flags = []; this.words = null; this.old = true
  }
  /** Paints an element, and gives it to the card. */
  print(e, into) {
    const { g, fine } = this, { c, w, h } = paint(e, 1.5), t = into?.t || g.createTexture(); g.activeTexture(g.TEXTURE2); g.bindTexture(g.TEXTURE_2D, t); g.pixelStorei(g.UNPACK_FLIP_Y_WEBGL, true); g.pixelStorei(g.UNPACK_PREMULTIPLY_ALPHA_WEBGL, true)
    g.texImage2D(g.TEXTURE_2D, 0, g.RGBA, g.RGBA, g.UNSIGNED_BYTE, c); g.generateMipmap(g.TEXTURE_2D); g.pixelStorei(g.UNPACK_FLIP_Y_WEBGL, false); g.pixelStorei(g.UNPACK_PREMULTIPLY_ALPHA_WEBGL, false)
    for (const [k, v] of [[g.TEXTURE_MIN_FILTER, g.LINEAR_MIPMAP_LINEAR], [g.TEXTURE_MAG_FILTER, g.LINEAR], [g.TEXTURE_WRAP_S, g.CLAMP_TO_EDGE], [g.TEXTURE_WRAP_T, g.CLAMP_TO_EDGE]]) g.texParameteri(g.TEXTURE_2D, k, v); if (fine) g.texParameterf(g.TEXTURE_2D, fine.TEXTURE_MAX_ANISOTROPY_EXT, 8); g.activeTexture(g.TEXTURE0)
    return { t, w, h }
  }
  /** The page has other words, or other colours: painted again, only then. */
  renew() {
    const { page, now } = this, program = this.frame.contentWindow?.program; if (!this.g || !program || page.readyState !== 'complete') return
    if (!this.fonts) { this.fonts = page.fonts.load('500 44px Fira').then(() => { this.old = true }, () => {}) }
    const said = now ? `${now.text} ${now.near && this.keys}` : this.said; if (now && (said !== this.said || this.old)) { this.said = said; program.set('do', now.text); program.set('near', !!now.near && this.keys); this.words = this.print(page.querySelector('.sign'), this.words) }
    if (this.old || !this.flags.length) { this.flags = [...page.querySelectorAll('.flag')].map((e, i) => ({ angle: 0, open: 0, ...this.flags[i], ...this.print(e, this.flags[i]) })) } this.old = false
  }

  // ---- where they are
  /** The one thing worth a sign now: what the hand can do; else the nearest dark lamp in front, from afar. */
  wanted(play) {
    const aim = play.aim(), lamps = play.world.lamps; if (play.over || aim?.at === null) return null
    if (aim) return { key: aim.do === 'lamp' ? `lamp${aim.i}` : aim.do === 'plank' ? `plank${aim.cell}` : aim.do || aim.text, text: aim.text, near: true, lamp: aim.do === 'lamp' ? lamps[aim.i] : null, wisp: aim.w, cell: aim.cell, hand: aim.do === 'eat', at: aim.at }
    const i = lamps.map((l, i) => [hypot(l.x + 0.5 - play.x, l.z + 0.5 - play.z), i, l]).filter(([d, i, l]) => d < FAR && !play.lit.includes(i) && play.facing(l.x + 0.5, l.z + 0.5) < 1.1).sort((a, b) => a[0] - b[0])[0]?.[1]
    return i === undefined ? null : { key: `lamp${i}`, text: this.lamp, lamp: lamps[i] }
  }
  step(dt, play) {
    const want = this.wanted(play), { now } = this, soft = (k) => (this.calm ? 1 : 1 - exp(-dt * k))
    // one sign at a time: the old one rolls up, then the new one comes down
    if (now && want?.key === now.key) { Object.assign(now, want); this.open = min(1, this.open + (this.calm ? 1 : dt * 3.4)) } else if (this.open > 0 && !this.calm) this.open = max(0, this.open - dt * 5); else { this.open = 0; this.now = want; this.fresh = true }
    this.renew(); const [ex, , ez] = play.eye
    if (this.now && this.words) {
      const s = this.now, { w, h } = this.words, to = s.lamp ? [s.lamp.x + 0.5, s.lamp.y, s.lamp.z + 0.5] : s.wisp ? [s.wisp.x, s.wisp.y, s.wisp.z] : s.at || null, d = to ? hypot(to[0] - ex, to[2] - ez) : 1, right = to && !s.cell ? atan2(to[0] - ex, ez - to[2]) : play.turn
      // It keeps to the four sides of the world, so that one sees it aslant as one walks around; past the corner it swings to the next.
      if (this.fresh || abs(turned(this.quarter - right)) > 0.95) this.quarter = round(right / (PI / 2)) * PI / 2; const goal = s.wisp ? right : this.quarter; this.angle = this.fresh ? goal : this.angle + turned(goal - this.angle) * soft(9); this.fresh = false
      const k = SIGN * (d < 2.2 ? clamp(0.25 + d * 0.34, 0.5, 1) : (d / 2.2) ** 0.62), o = this.open * (2 - this.open); this.k = k; this.size = [w * k, h * k * o]; this.cut = o
      const X = [cos(this.angle), 0, sin(this.angle)], Y = [0, 1, 0]; let O = null; this.arm = null
      if (s.lamp) { const y = to[1] + 2.24, t = 0.026 + k * 9; O = [to[0] + X[0] * 0.17, y - t - h * k * o, to[2] + X[2] * 0.17]; this.arm = matrix(X.map((v) => v * (0.2 + w * k)), [0, t, 0], [-X[2] * t, 0, X[0] * t], [to[0], y, to[2]]) }
      else if (s.cell) { const F = [X[2], 0, -X[0]], q = min(k * 1.3, 0.95 / w); this.size = [w * q * o, h * q]; this.cut = 1; O = [s.cell[0] + 0.5, play.tide + 0.05 + 0.012 * sin(play.time * 1.4), s.cell[1] + 0.5].map((v, i) => v - X[i] * w * q * o / 2 - F[i] * h * q / 2); this.M = matrix(X, F, [0, 1, 0], O) }
      else if (to) O = to.map((v, i) => v - X[i] * w * k / 2 - (i === 1 ? (s.wisp ? 0.3 : 0) + h * k * o : 0))
      if (O && !s.cell) this.M = matrix(X, Y, [-X[2], 0, X[0]], O)
    }
    // the flags: they fly with the wind, but never so that one could not read them
    play.boats.forEach((b, i) => {
      const f = this.flags[i]; if (!f) return; const m = place([b.x, b.y, b.z], b.turn, 1, b.lean, b.roll), top = [0, 1, 2].map((j) => m[4 + j] * 3.6 + m[8 + j] * 0.2 + m[12 + j]), dx = top[0] - ex, dz = top[2] - ez, d = hypot(dx, dz), k = FLAG * max(1, d / 9) ** 0.62
      f.open = clamp(f.open + (d < SEA ? 1.6 : -1.6) * (this.calm ? 9 : dt), 0, 1); if (!f.open) return; const right = atan2(dx, -dz), wind = 0.5 + 0.22 * sin(play.time * 0.31 + i), goal = right + clamp(turned(wind - right), -0.8, 0.8); f.angle = f.open < 0.1 ? goal : f.angle + turned(goal - f.angle) * soft(2.6)
      const X = [cos(f.angle), 0, sin(f.angle)], o = f.open * (2 - f.open), high = f.h * k; f.size = [f.w * k * o, high]; f.M = matrix(X, [0, 1, 0], [-X[2], 0, X[0]], [top[0] + X[0] * 0.05, top[1] - 0.24, top[2] + X[2] * 0.05]); f.mast = matrix([0.075, 0, 0], [0, max(0.01, high - 0.2), 0], [0, 0, 0.075], [top[0], top[1] + 0.02, top[2]]); f.wave = 0.075 * k / FLAG
    })
  }

  // ---- the picture
  solids(part) { if (this.arm && this.now && this.open > 0 && this.words) part('arm', this.arm); for (const f of this.flags) if (f.open > 0 && f.mast) part('mast', f.mast) }
  stand(picture, s, turned_) {
    if (!this.words && !this.flags.length) return; const { g } = this, u = this.lamps(picture, s, turned_); if (!u) return
    if (this.now && this.open > 0 && this.words && !this.now.hand && !(turned_ && this.now.cell)) this.one(u, this.words, this.M, this.size, 0, this.cut)
    for (const f of this.flags) if (f.open > 0 && f.M) this.one(u, f, f.M, f.size, f.wave, 1); g.disable(g.SAMPLE_ALPHA_TO_COVERAGE); g.activeTexture(g.TEXTURE0)
  }
  /** What one can do with the thing in the hand: a small sign over it, that moves with it. */
  draw(picture, s) {
    if (!this.now?.hand || !this.open || !this.words || !s.held) return; const { right, up, ahead, f } = picture.view, { at: [aside, below, front], size } = s.held, { w, h } = this.words, k = SIGN * 0.42, o = this.open * (2 - this.open), a = min(aside, front * picture.w / picture.h / f - 0.07 - w * k * 0.3)
    const O = [0, 1, 2].map((i) => s.eye[i] + right[i] * (a - w * k / 2) + up[i] * (below + size * 0.56 + h * k * (1 - o)) + ahead[i] * (front - 0.06)), u = this.lamps(picture, s, 0); this.one(u, this.words, matrix(right, up, ahead.map((v) => -v), O), [w * k, h * k * o], 0, o); this.g.disable(this.g.SAMPLE_ALPHA_TO_COVERAGE); this.g.activeTexture(this.g.TEXTURE0)
  }
  lamps(picture, s, turned_) {
    const { g, p: { p, u } } = this, { view, lights } = picture; g.useProgram(p); g.uniformMatrix4fv(u.VP, false, view.VP); g.uniform1f(u.Tide, s.tide); g.uniform1f(u.Turned, turned_); g.uniform1f(u.T, this.calm ? 0 : s.time); g.uniform3fv(u.Eye, s.eye); g.uniform3fv(u.Hand, view.hand); g.uniform1f(u.Power, s.glow * 0.75); g.uniform1f(u.Mist, 0.0105); g.uniform4fv(u.Lamp, lights.lamps); g.uniform1i(u.Words, 2)
    g.activeTexture(g.TEXTURE2); g.bindVertexArray(picture.none); g.enable(g.DEPTH_TEST); g.disable(g.CULL_FACE); if (!turned_) g.enable(g.SAMPLE_ALPHA_TO_COVERAGE); return u
  }
  one(u, { t }, M, size, wave, cut) { const { g } = this; g.bindTexture(g.TEXTURE_2D, t); g.uniformMatrix4fv(u.M, false, M); g.uniform2f(u.Size, ...size); g.uniform1f(u.Wave, wave); g.uniform1f(u.Cut, cut); g.drawArrays(g.TRIANGLE_STRIP, 0, 30) }
}
/** A matrix from its three sides and its corner. */
const matrix = (x, y, z, o) => new Float32Array([...x, 0, ...y, 0, ...z, 0, ...o, 1])
