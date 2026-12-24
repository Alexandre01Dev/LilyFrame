// The page over the game, as a thing in space. In play it stands before the eye, and its own style sheet does everything. Lifted off, one
// looks at it from the side: it then stands in the same room as the picture, its curve and its three depths with it.
// This file knows where each piece is on the screen: for the glass the game draws under it, for what one points at, for the sheet.
const { min, max, sin, cos, asin, sqrt, hypot, PI } = Math
/** The eye of the stage, as game.css sets it: `perspective: 2300px`, a little above the middle. */
const ROOM = 2300, HIGH = 0.42
/** The frame is taller than the stage by this much, at the top: lifted, the page rises above the picture, and a frame cuts what leaves it. */
export const ABOVE = 120

/** What `perspective: d` does to what it holds, seen from (x, y). */
const lens = (d, x, y) => { const p = new DOMMatrix(); if (d) p.m34 = -1 / d; return new DOMMatrix().translateSelf(x, y).multiplySelf(p).translateSelf(-x, -y) }
/** A transformation about a point that is not the corner. */
const about = (m, x, y, z = 0) => new DOMMatrix().translateSelf(x, y, z).multiplySelf(m).translateSelf(-x, -y, -z)
/** Where a matrix brings a point: on the screen, then in space. */
const on = (m, [x, y, z = 0]) => { const w = m.m14 * x + m.m24 * y + m.m34 * z + m.m44; return [(m.m11 * x + m.m21 * y + m.m31 * z + m.m41) / w, (m.m12 * x + m.m22 * y + m.m32 * z + m.m42) / w] }
const at = (m, [x, y, z = 0]) => [m.m11 * x + m.m21 * y + m.m31 * z + m.m41, m.m12 * x + m.m22 * y + m.m32 * z + m.m42, m.m13 * x + m.m23 * y + m.m33 * z + m.m43]
/** The same matrix for flat things: from a place on the piece to a place on the screen. By columns, as the card reads it. */
const flat = (m) => [m.m11, m.m12, m.m14, m.m21, m.m22, m.m24, m.m41, m.m42, m.m44]
const times = (a, b) => { const o = []; for (let c = 0; c < 3; c++) for (let r = 0; r < 3; r++) o.push(a[r] * b[c * 3] + a[3 + r] * b[c * 3 + 1] + a[6 + r] * b[c * 3 + 2]); return o }
const inverse = ([a, b, c, d, e, f, g, h, i]) => { const A = e * i - f * h, B = f * g - d * i, C = d * h - e * g, k = 1 / (a * A + b * B + c * C); return [A, c * h - b * i, b * f - c * e, B, a * i - c * g, c * d - a * f, C, b * g - a * h, a * e - b * d].map((v) => v * k) }

export class Visor {
  /** `stage`: the room. `deck`: what turns in it, with the picture. `frame`: the page. `sheet`: the canvas between the two. */
  constructor(stage, deck, frame, sheet) { Object.assign(this, { stage, deck, frame, sheet, come: 0, out: 420, known: new Map(), key: '' }) }

  /** The page is there. */
  open() { this.win = this.frame.contentWindow; this.doc = this.frame.contentDocument; this.main = this.doc.querySelector('main'); Object.assign(this.frame.style, { top: `${-ABOVE}px`, height: `calc(100% + ${ABOVE}px)` }); this.fit() }
  /** What the page has at a place of the stage. */
  under(x, y) { return this.doc.elementFromPoint(x, y + ABOVE) }
  /** The stage has another size. */
  fit() {
    this.W = this.stage.clientWidth; this.H = this.stage.clientHeight; this.key = ''; Object.assign(this.doc.body.style, { top: `${ABOVE}px`, height: `${this.H}px` }); this.out = parseFloat(getComputedStyle(this.stage).getPropertyValue('--out')) || 420
    const c = this.sheet, k = this.k = min(2, devicePixelRatio || 1); this.edge = 100; c.width = (this.W + 200) * k; c.height = (this.H + 200) * k
  }

  /** At every picture: how far off the page is (`--come`, from 0 to 1, moved by game.css), and what follows from it. True when something moved. */
  pose() {
    this.known.clear(); if (!this.main) return false; const { W, H, out, main } = this, come = this.come = +getComputedStyle(this.stage).getPropertyValue('--come') || 0
    // (The turn of the picture is read too, not only `--come`: with reduced motion it arrives a moment after it.)
    const look = this.win.getComputedStyle(this.doc.documentElement), bend = parseFloat(look.getPropertyValue('--bend')) || 0, turn = come ? getComputedStyle(this.deck).transform : '', key = [come, turn, W, H, bend, look.fontSize, look.getPropertyValue('--rim'), this.doc.documentElement.dataset.side].join(); if (key === this.key) return false; this.key = key; this.bend = bend * PI / 180
    this.doc.querySelector('.frost').style.opacity = come ? `calc(var(--cold) * ${(1 - come).toFixed(3)})` : '' // (the frost melts as the page leaves the game: from the side it would stand out of the pane)
    if (!come) { main.style.removeProperty('transform'); main.style.removeProperty('transform-origin'); this.room = null; this.sheet.hidden = true; return true }
    // The page keeps its own lens (`body { perspective }`); one matrix on <main> undoes it, and puts the room's in its place little by little.
    const own = parseFloat(this.win.getComputedStyle(this.doc.body).perspective) || 1e5, turned = about(new DOMMatrix(turn), W / 2, H / 2), d = 1 / (1 / own + (1 / ROOM - 1 / own) * come)
    this.eye = [W / 2, H / 2, own]; this.room = lens(ROOM, W / 2, H * HIGH).multiply(turned); this.page = lens(d, W / 2, H * (0.5 + (HIGH - 0.5) * come)).multiply(turned).translate(0, 0, out * come)
    main.style.transformOrigin = '0 0'; main.style.transform = lens(own, W / 2, H / 2).inverse().multiply(this.page).toString(); this.sheet.hidden = false; this.drawn = null; return true
  }

  /** From an element's own corner to its place on the screen, with what all its parents do to it. */
  place(e) {
    const known = this.known.get(e); if (known) return known
    if (e === this.doc.body) return new DOMMatrix(); const s = this.win.getComputedStyle(e), up = e.offsetParent; let m = new DOMMatrix().translateSelf(e.offsetLeft, e.offsetTop)
    if (s.transform !== 'none') { const [x, y, z = 0] = s.transformOrigin.split(' ').map(parseFloat); m.multiplySelf(about(new DOMMatrix(s.transform), x, y, z)) }
    if (up) { const p = this.win.getComputedStyle(up); if (p.perspective !== 'none') m = lens(parseFloat(p.perspective), ...p.perspectiveOrigin.split(' ').map(parseFloat)).multiply(m); m = this.place(up).multiply(m) }
    this.known.set(e, m); return m
  }
  /** The pieces that want glass, each with its shape, its filter, and the matrix that lays it on the picture, wherever the picture itself has gone. */
  panes() {
    if (!this.main || this.frame.hidden) return []; const back = this.room && inverse(flat(this.room)), all = []
    for (const e of this.win.program.glass()) {
      if (!e.offsetWidth || !e.offsetHeight) continue; const s = this.win.getComputedStyle(e), shown = +s.opacity * +this.win.getComputedStyle(e.parentElement).opacity; if (shown < 0.02) continue
      const m = flat(this.place(e)); all.push({ m: back ? times(back, m) : m, w: e.offsetWidth, h: e.offsetHeight, shown, ...this.win.program.filter(s), rim: parseFloat(s.borderLeftWidth) || 0, round: [s.borderTopLeftRadius, s.borderTopRightRadius, s.borderBottomRightRadius, s.borderBottomLeftRadius].map(parseFloat) })
    }
    return all
  }
  /** Where no picture is drawn by itself: true when a piece is no longer where the last call saw it. A message leaves, and its glass must go too. */
  moved() { const was = this.seen; this.seen = JSON.stringify(this.panes()); return this.seen !== was }
  /** Lays a button of the site exactly over a piece of the page, `more` pixels larger on every side. */
  cover(button, e, more = 0) {
    const m = this.place(e), s = this.win.getComputedStyle(e); button.style.cssText = `width:${e.offsetWidth + 2 * more}px;height:${e.offsetHeight + 2 * more}px;border-radius:${e.offsetWidth ? `${s.borderTopLeftRadius} ${s.borderTopRightRadius} ${s.borderBottomRightRadius} ${s.borderBottomLeftRadius}` : '50%'};transform:${m.translate(-more, -more)}`
  }

  /** The sheet: the pane the pieces stand on, bent as they are; four threads to the corners of the picture; and from what stands before the
   *  glass, or behind it, threads back to it. `head`: where the page hangs now, so that nothing is drawn twice. */
  draw(head = '') {
    if (!this.room || this.drawn === head) return; this.drawn = head
    const { W, H, k, edge, come, page, room, eye } = this, x = this.sheet.getContext('2d'); x.setTransform(k, 0, 0, k, edge * k, edge * k); x.clearRect(-edge, -edge, W + 2 * edge, H + 2 * edge)
    // (A piece at the side is turned by --bend: the pane is the round wall it leans on.)
    const b = asin(min(0.94, sin(this.bend) * 1.18)), R = b > 0.001 ? W / 2 / sin(b) : 0, deep = (v) => (R ? R * cos(b) - sqrt(max(0, R * R - (v - W / 2) ** 2)) : 0), round = 12, S = (u, v) => on(page, [u, v, deep(u)]), line = []
    const corner = (cx, cy, from) => { for (let i = 0; i <= 6; i++) { const a = from + i / 6 * PI / 2; line.push(S(cx + round * cos(a), cy + round * sin(a))) } }, along = (y, a, c) => { for (let i = 1; i < 40; i++) line.push(S(a + (c - a) * i / 40, y)) }
    corner(round, round, PI); along(0, round, W - round); corner(W - round, round, -PI / 2); corner(W - round, H - round, 0); along(H, W - round, round); corner(round, H - round, PI / 2)
    const near = min(1, come * 2.4), path = new Path2D(); line.forEach(([a, c], i) => (i ? path.lineTo(a, c) : path.moveTo(a, c))); path.closePath()
    // the glass is a little paler where it turns away from the light: that is how one sees that it is round
    const [x0] = S(0, H / 2), [x1] = S(W, H / 2), shade = x.createLinearGradient(x0, 0, x1, 0); for (let i = 0; i <= 12; i++) { const u = i / 12, slope = (u - 0.5) * 2 * sin(b); shade.addColorStop(min(1, max(0, (S(u * W, H / 2)[0] - x0) / (x1 - x0))), `rgba(207,243,255,${(0.07 + 0.16 * max(0, -slope) ** 1.5 + 0.05 * max(0, slope)) * near})`) }
    x.fillStyle = shade; x.fill(path); x.lineWidth = 1.25; x.strokeStyle = `rgba(228,251,255,${0.55 * near})`; x.stroke(path)
    const thread = (a, c, light) => { const g = x.createLinearGradient(...a, ...c); g.addColorStop(0, `rgba(228,251,255,${light})`); g.addColorStop(1, 'rgba(228,251,255,0)'); x.strokeStyle = g; x.beginPath(); x.moveTo(...a); x.lineTo(...c); x.stroke() }
    x.lineWidth = 1; for (const [u, v] of [[0, 0], [W, 0], [0, H], [W, H]]) thread(S(u, v), on(room, [u, v]), 0.5 * near)
    // (The three depths lie on the same lines of sight: a thread follows one of them, from a corner of the piece to the pane.)
    const back = this.place(this.main).inverse(), light = 0.6 * max(0, come * 2 - 1); if (light > 0.02) for (const e of this.doc.querySelectorAll('.health, .bag, .aim')) {
      const m = back.multiply(this.place(e)), [w, h] = [e.offsetWidth, e.offsetHeight]
      for (const c of w ? [[0, 0], [w, 0], [w, h], [0, h]] : [[0, 0]]) { const p = at(m, c); let q = p; for (let i = 0; i < 3; i++) { const s = (eye[2] - deep(q[0])) / (eye[2] - p[2]); q = [eye[0] + (p[0] - eye[0]) * s, eye[1] + (p[1] - eye[1]) * s] } if (q[1] > H || q[1] < 0) continue; const from = on(page, p), to = S(...q); thread(from, to, light); if (!w) { x.beginPath(); x.arc(...to, 2, 0, 7); x.fillStyle = `rgba(228,251,255,${light})`; x.fill() } }
    }
  }
}
