// The phone in the hand. Its body and the glove that holds it are solids of the game, lit by the lamps and by its own screen. Its screen is
// a real page, in a frame laid exactly on the glass. Both are drawn for one and the same eye: the game's while the sheets lie on each other,
// the visitor's when they come apart, so that the phone then stands out of the picture as a thing would. JOIN.md says how the game uses it.
const { sin, cos, min, max, abs, hypot, atan2, sqrt, exp, round, PI } = Math
const clamp = (v, a, b) => max(a, min(b, v)), mix = (a, b, t) => a + (b - a) * t, turned = (a) => atan2(sin(a), cos(a))

// ---- matrices by columns; x to the right, y up, z towards the eye
export const mul = (...l) => l.reduce((a, b) => { const o = new Array(16); for (let c = 0; c < 4; c++) for (let r = 0; r < 4; r++) o[c * 4 + r] = a[r] * b[c * 4] + a[4 + r] * b[c * 4 + 1] + a[8 + r] * b[c * 4 + 2] + a[12 + r] * b[c * 4 + 3]; return o })
export const move = (x, y, z = 0) => [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, x, y, z, 1], size = (k) => [k, 0, 0, 0, 0, k, 0, 0, 0, 0, k, 0, 0, 0, 0, 1]
export const turnX = (a) => [1, 0, 0, 0, 0, cos(a), sin(a), 0, 0, -sin(a), cos(a), 0, 0, 0, 0, 1], turnY = (a) => [cos(a), 0, -sin(a), 0, 0, 1, 0, 0, sin(a), 0, cos(a), 0, 0, 0, 0, 1], turnZ = (a) => [cos(a), sin(a), 0, 0, -sin(a), cos(a), 0, 0, 0, 0, 1, 0, 0, 0, 0, 1]
const at = (m, [x, y, z]) => [0, 1, 2].map((i) => m[i] * x + m[4 + i] * y + m[8 + i] * z + m[12 + i]), axis = (m, i) => m.slice(i * 4, i * 4 + 3)
const minus = (a, b) => a.map((v, i) => v - b[i]), along = (a, b, k) => a.map((v, i) => v + b[i] * k), dot = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
const cross = (a, b) => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]], unit = (v) => { const l = hypot(...v) || 1; return v.map((x) => x / l) }

// ---- solids of flat facets, for the game's own mesh
const light = (h) => [1, 3, 5].map((i) => (parseInt(h.slice(i, i + 2), 16) / 255) ** 2.2)
/** One flat piece with any number of corners; it looks away from `inside`. */
export function facet(m, points, inside, colour, shade = 1) {
  let n = [0, 0, 0]
  points.forEach((p, i) => { const q = points[(i + 1) % points.length]; n = [n[0] + (p[1] - q[1]) * (p[2] + q[2]), n[1] + (p[2] - q[2]) * (p[0] + q[0]), n[2] + (p[0] - q[0]) * (p[1] + q[1])] })
  const middle = [0, 1, 2].map((i) => points.reduce((s, p) => s + p[i], 0) / points.length)
  if (dot(n, minus(middle, inside)) < 0) { points = [...points].reverse(); n = n.map((v) => -v) }
  const k = m.rows.length, c = light(colour); n = unit(n)
  for (const p of points) m.rows.push({ p, n, c, shade, uv: [0, 0], sway: 0, floats: 0, glow: 0, skin: 0 })
  for (let i = 2; i < points.length; i++) m.index.push(k, k + i - 1, k + i)
}
/** A block with every edge cut by `r`, placed by `M`. */
export function block(m, [w, h, d], r, colour, M = move(0, 0), shade = 1) {
  const [a, b, c] = [w / 2, h / 2, d / 2], two = [-1, 1], middle = at(M, [0, 0, 0]), put = (...p) => facet(m, p, middle, colour, shade)
  const V = (k, x, y, z) => at(M, [x * (k === 0 ? a : a - r), y * (k === 1 ? b : b - r), z * (k === 2 ? c : c - r)])
  for (const s of two) { put(V(0, s, -1, -1), V(0, s, 1, -1), V(0, s, 1, 1), V(0, s, -1, 1)); put(V(1, -1, s, -1), V(1, 1, s, -1), V(1, 1, s, 1), V(1, -1, s, 1)); put(V(2, -1, -1, s), V(2, 1, -1, s), V(2, 1, 1, s), V(2, -1, 1, s)) }
  for (const s of two) for (const t of two) { put(V(0, s, t, -1), V(0, s, t, 1), V(1, s, t, 1), V(1, s, t, -1)); put(V(0, s, -1, t), V(0, s, 1, t), V(2, s, 1, t), V(2, s, -1, t)); put(V(1, -1, s, t), V(1, 1, s, t), V(2, 1, s, t), V(2, -1, s, t)) }
  for (const x of two) for (const y of two) for (const z of two) put(V(0, x, y, z), V(1, x, y, z), V(2, x, y, z))
}
/** The outline of a rectangle with cut corners, `n` facets for each. */
export const outline = (w, h, r, y = 0, n = 3) => [0, 1, 2, 3].flatMap((c) => Array.from({ length: n + 1 }, (_, j) => { const a = (c + j / n) * PI / 2; return [[1, -1, -1, 1][c] * (w / 2 - r) + r * cos(a), y + [1, 1, -1, -1][c] * (h / 2 - r) + r * sin(a)] }))
/** Loops of points, one behind the other, joined by facets; the first and the last are closed. */
export function loft(m, loops, colour) {
  const all = loops.flat(), middle = [0, 1, 2].map((i) => all.reduce((s, p) => s + p[i], 0) / all.length)
  for (let k = 1; k < loops.length; k++) loops[k].forEach((p, i) => { const j = (i + 1) % loops[k].length; facet(m, [p, loops[k][j], loops[k - 1][j], loops[k - 1][i]], middle, colour) })
  facet(m, loops[0], middle, colour); facet(m, loops.at(-1), middle, colour)
}
const arc = (r, x, y, z, from, to, n) => Array.from({ length: n + 1 }, (_, i) => { const a = from + (to - from) * i / n; return [x + r * cos(a), y + r * sin(a), z] })
/** The mark of the old computer: a leaf and its flower. */
export function mark(m, x, y, z, k, inside) {
  for (const [a, b] of [[0.5, 1.25], [1.25, 2]]) facet(m, [[x, y, z], ...arc(10 * k, x, y, z, a * PI, b * PI, 4)], inside, '#4FB36B')
  facet(m, arc(3.6 * k, x + 5.4 * k, y + 5.4 * k, z + (z > inside[2] ? 0.1 : -0.1), 0, 1.8 * PI, 9), inside, '#F9B4D0')
}

// ---- the phone and its hand. One unit is one pixel of a page 300 wide; the middle of the screen is zero
export const SCREEN = [300, 620], RADIUS = 20
const SIDE = 17, TOP = 28, CHIN = 44, W = SCREEN[0] + 2 * SIDE, H = SCREEN[1] + TOP + CHIN, Y = (TOP - CHIN) / 2, FOOT = -SCREEN[1] / 2
const HUES = { body: '#FF6B57', key: '#D94B3C', glass: '#0B1216', hole: '#7E2A22', glove: '#3F6580', cuff: '#E9A32F', sleeve: '#FFC24D' }
/** How long the two parts of the thumb are, where it is fixed to the hand, and where its tip rests. */
const THUMB = [110, 98], ROOT = [196, FOOT + 48, -14], REST = [168, FOOT + 246, 24]
/** A finger or a part of it: loops with cut corners along y, each [y, width, depth]. */
const limb = (all) => all.map(([y, w, d]) => outline(w, d, min(w, d) * 0.3, 0, 1).map(([x, z]) => [x, y, z]))
const PARTS = { thumb: limb([[-68, 50, 46], [-34, 68, 58], [34, 60, 52], [66, 46, 40]]), tip: limb([[-53, 42, 34], [-30, 54, 42], [22, 52, 38], [44, 40, 28], [54, 22, 15]]) }
export const solids = {
  phone(m) {
    const ring = (z, d) => outline(W - 2 * d, H - 2 * d, 46 - d * 0.6, Y).map((p) => [...p, z]), behind = [0, 0, -40]
    loft(m, [ring(-36, 9), ring(-27, 0), ring(-8, 0), ring(0, 7)], HUES.body)
    facet(m, outline(SCREEN[0] + 14, SCREEN[1] + 14, RADIUS + 7, 0, 4).map((p) => [...p, 0.5]), behind, HUES.glass)
    facet(m, outline(58, 6, 3, -FOOT + 16, 2).map((p) => [...p, 0.5]), behind, HUES.hole); mark(m, 0, FOOT - 25, 0.5, 1.15, behind)
    for (const y of [180, 122]) block(m, [9, 44, 13], 3, HUES.key, move(-W / 2, y, -17.5))
  },
  /** Four fingers come round the left edge, the palm holds the back, the sleeve goes down to the right. */
  glove(m) {
    for (const [i, short] of [6, 0, 1, 8].entries()) {
      const M = mul(move(-W / 2, FOOT + 236 - i * 55), turnZ(0.09 - i * 0.05))
      block(m, [128, 49, 38], 9, HUES.glove, mul(M, move(38, 0, -60))); block(m, [31, 51, 86], 10, HUES.glove, mul(M, move(-17, 0, -34)))
      loft(m, limb([[-33, 40, 18], [-26, 50, 27], [-3 - short, 48, 26], [11 - short, 37, 18], [17 - short, 21, 9]]).map((l) => l.map((p) => at(mul(M, move(0, 0, 14), turnY(0.12), turnZ(-PI / 2)), p))), HUES.glove)
    }
    block(m, [214, 250, 58], 12, HUES.glove, mul(move(66, FOOT + 130, -68), turnZ(-0.05))); block(m, [84, 168, 78], 13, HUES.glove, mul(move(160, FOOT + 74, -42), turnZ(0.1)))
    block(m, [132, 150, 80], 13, HUES.glove, mul(move(122, FOOT - 38, -74), turnZ(0.34))); block(m, [190, 66, 126], 12, HUES.cuff, mul(move(163, FOOT - 130, -78), turnZ(0.4))); block(m, [172, 460, 110], 14, HUES.sleeve, mul(move(268, FOOT - 370, -82), turnZ(0.4)))
  },
  thumb(m) { loft(m, PARTS.thumb, HUES.glove) },
  tip(m) { loft(m, PARTS.tip, HUES.glove) },
}

// ---- what an eye sees of space on the picture (the plane z = 0, whose top left corner is zero): for a page, and for the card
const seen = ([x, y, z]) => [z, 0, 0, 0, 0, z, 0, 0, -x, -y, 0, -1, 0, 0, 0, z]
const lens = ([x, y, z], w, h) => { const n = z * 0.03, f = z * 4, a = (f + n) / (f - n), b = -2 * f * n / (f - n); return [2 * z / w, 0, 0, 0, 0, 2 * z / h, 0, 0, 1 - 2 * x / w, -1 - 2 * y / h, -a, -1, -z, z, a * z + b, z] }
/** The line around some points, and whether a place is within it. */
const around = (P) => { P = [...P].sort((a, b) => a[0] - b[0] || a[1] - b[1]); const half = (l) => { const o = []; for (const p of l) { while (o.length > 1 && (o.at(-1)[0] - o.at(-2)[0]) * (p[1] - o.at(-2)[1]) - (o.at(-1)[1] - o.at(-2)[1]) * (p[0] - o.at(-2)[0]) <= 0) o.pop(); o.push(p) } o.pop(); return o }; return [...half(P), ...half(P.reverse())] }
const within = (P, x, y) => { let s = 0; for (let i = 0; i < P.length; i++) { const [a, b] = [P[i], P[(i + 1) % P.length]], v = (b[0] - a[0]) * (y - a[1]) - (b[1] - a[1]) * (x - a[0]); if (v * s < 0) return false; if (v) s = v } return P.length > 2 }

/** The outline of two such shapes that lie on each other. */
const both = (A, B) => {
  const cuts = []; if (A.length < 3 || B.length < 3) return A.length < 3 ? B : A
  A.forEach((a, i) => { const b = A[(i + 1) % A.length]; B.forEach((c, j) => { const d = B[(j + 1) % B.length], k = (b[0] - a[0]) * (d[1] - c[1]) - (b[1] - a[1]) * (d[0] - c[0]), t = ((c[0] - a[0]) * (d[1] - c[1]) - (c[1] - a[1]) * (d[0] - c[0])) / k, u = ((c[0] - a[0]) * (b[1] - a[1]) - (c[1] - a[1]) * (b[0] - a[0])) / k; if (t >= 0 && t <= 1 && u >= 0 && u <= 1) cuts.push([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]) }) })
  if (cuts.length < 2) return within(B, ...A[0]) ? B : A; const x = cuts.reduce((s, p) => s + p[0], 0) / cuts.length, y = cuts.reduce((s, p) => s + p[1], 0) / cuts.length
  return [...A.filter((p) => !within(B, ...p)), ...B.filter((p) => !within(A, ...p)), ...cuts].map((p) => [atan2(p[1] - y, p[0] - x), p]).sort((a, b) => a[0] - b[0]).map((v) => v[1])
}

export class Phone {
  /** `picture`: the game's. `stage` holds `deck`, what turns when the sheets come apart; the phone's page is put in it, just before `before`
   *  (or last). `src`, `title`: the page. `calm`: no movement. `turn(out)`: told when it is taken out or put away. */
  constructor({ picture, stage, deck, before = null, src, title, calm = false, turn }) {
    Object.assign(this, { picture, stage, deck, calm, turn, held: false, p: 0, v: 0, on: 0, x: 0, y: 0, vx: 0, vy: 0, walk: [0, 0], tip: [...REST], aim: REST, tint: [1, 0.95, 0.86], bright: 0.8, owed: true, clock: 0, since: 0, page: [0, 0] })
    this.hand = Object.assign(document.createElement('div'), { className: 'phone', hidden: true, inert: true }); this.hand.innerHTML = `<div><iframe title="${title}" src="${src}"></iframe></div>`
    this.sheet = this.hand.firstChild; this.frame = this.sheet.firstChild; deck.insertBefore(this.hand, before); this.frame.addEventListener('load', () => this.wire())
    this.sheet.addEventListener('pointerenter', () => { this.under = true }); this.sheet.addEventListener('pointerleave', () => { this.under = false })
  }
  /** Out of the pocket, or in it. */
  get out() { return this.held }
  set out(on) { on = !!on; if (on === this.held) return; this.held = on; this.hand.inert = !on; this.stage.classList.toggle('reading', on); if (!on) { this.aim = REST; this.under = false } this.turn?.(on) }
  scroll(by) { this.frame.contentWindow?.scrollBy(0, by) }

  /** The page in the frame. Its keys are the game's too, unless one writes in it or presses something of it; its wheel never moves the site around it. */
  wire() {
    const win = this.frame.contentWindow, doc = win.document; doc.documentElement.style.scrollbarWidth = 'none'; for (const name of ['Fira', 'News']) doc.fonts.load(`500 16px ${name}`).catch(() => {})
    const send = (e) => {
      const { type, code, key, repeat, shiftKey, ctrlKey, altKey, metaKey, target: t } = e; if (e.defaultPrevented || t.closest?.('input,textarea,select,[contenteditable]') || (/^(Enter|Space)$/.test(code) && t.closest?.('a,button'))) return
      if (!window.dispatchEvent(new KeyboardEvent(type, { code, key, repeat, shiftKey, ctrlKey, altKey, metaKey, bubbles: true, cancelable: true }))) e.preventDefault()
    }
    win.addEventListener('keydown', send); win.addEventListener('keyup', send); win.addEventListener('blur', () => window.dispatchEvent(new Event('blur')))
    // (The thumb goes along the edge with the pointer, and leans in when one presses. It never covers what one points at.)
    const near = (e) => { if (this.self || this.calm || e.pointerType === 'touch') return; const press = e.buttons & 1; this.aim = [REST[0] - 13 * press, clamp((0.5 - e.clientY / this.page[1]) * SCREEN[1] - 24, REST[1] - 36, REST[1] + 96), REST[2] - 8 * press] }; for (const k of ['pointermove', 'pointerdown', 'pointerup']) win.addEventListener(k, near); doc.documentElement.addEventListener('pointerleave', () => { if (!this.self) this.aim = REST })
    new IntersectionObserver((all) => doc.documentElement.classList.toggle('asleep', !all.at(-1).isIntersecting)).observe(this.stage) // (out of sight its water stops; in the pocket the frame is not there at all)
    win.addEventListener('click', (e) => { if (e.detail) doc.activeElement?.blur() }) // (after a press with the mouse, Space jumps again)
    win.addEventListener('wheel', (e) => { const s = doc.scrollingElement; if (e.deltaY < 0 ? s.scrollTop <= 0 : s.scrollTop + s.clientHeight >= s.scrollHeight - 1) e.preventDefault() }, { passive: false })
  }

  // ---- how it hangs in the hand
  step(dt, play) {
    if (dt <= 0) return; this.self = play.alone; if (play.over) this.out = false; this.hint(play); if (this.self && !this.calm) this.alone(dt, play); else if (this.show !== undefined) { this.show = undefined; this.out = false }
    // it comes up, and goes down, on a spring
    if (this.calm) { this.p = +this.held; this.v = 0 } else { const w = this.held ? 9 : 12, z = this.held ? 0.82 : 1; for (let i = 0; i < 4; i++) { this.v += ((+this.held - this.p) * w * w - 2 * z * w * this.v) * dt / 4; this.p = max(0, this.p + this.v * dt / 4) } if (!this.held && this.p < 0.004) this.p = this.v = 0 }
    this.on = this.calm ? +this.held : clamp(this.on + (this.held && this.p > 0.4 ? 5 : -9) * dt, 0, 1); play.stow = this.p; if (this.on && (this.since += dt) > 0.7) { this.since = 0; this.colours() }
    // it stays a little behind the head, then comes back; a jump lets it float, a landing makes it nod; the steps rock it
    const was = this.was ?? play, turn = turned(play.turn - was.turn) / dt, nod = (play.nod - was.nod) / dt, fall = play.floor ? 0 : play.vy; if (play.floor && !was.floor) this.vy -= 110; this.was = { turn: play.turn, nod: play.nod, floor: play.floor }
    const k = this.calm ? 1 : 1 - exp(-dt * 13); this.tip = this.tip.map((v, i) => v + (this.aim[i] - v) * k); if (this.calm) return
    const to = [clamp(-turn * 9, -15, 15), clamp(-nod * 9 - fall * 2.6, -13, 13)]; for (let i = 0; i < 4; i++) { this.vx += ((to[0] - this.x) * 190 - 15 * this.vx) * dt / 4; this.x += this.vx * dt / 4; this.vy += ((to[1] - this.y) * 190 - 15 * this.vy) * dt / 4; this.y += this.vy * dt / 4 }
    this.walk = [play.sway * cos(play.way * 2.1), play.sway * abs(sin(play.way * 2.1))]
  }

  /** A friend says once that it is there, to who plays and has not taken it out: a while after the first lamp. */
  hint(play) {
    if (this.self || this.known) return; if (this.held) { this.known = true; return } if (play.lit.length && this.lit === undefined) this.lit = play.clock
    if (play.over || play.busy || play.floats || !(play.clock > 45 || play.clock > (this.lit ?? 99) + 8)) return; this.known = true; play.talk('phone')
  }

  /** The game that plays by itself: once, before the first lamp, one stops, takes the phone out, asks where a lamp is, and goes on. */
  alone(dt, play) {
    if (play.clock < this.clock) this.owed = true; this.clock = play.clock
    const { stage } = this, first = !play.lit.length && play.clock < 18, doc = this.frame.contentWindow?.program && this.frame.contentDocument
    if (this.show === undefined && this.held) { if (this.owed) { this.owed = false; this.show = 0.9 } else { if (!this.under) this.out = false; return } }
    if (this.show === undefined) {
      if (!this.owed || !doc) return; if (first && play.clock > 4.4) play.pause = max(play.pause, 0.2) // (it waits for the right moment, never for the page)
      // (Not while the sheets come apart, nor near something to do.)
      const lamp = play.world.lamps.some((l, i) => !play.lit.includes(i) && hypot(l.x - play.x, l.z - play.z) < 4), busy = play.busy || play.over || !play.floor || lamp || play.wisps.some((w) => w.power > 0.2 && hypot(w.x - play.x, w.z - play.z) < 6)
      if (busy || play.clock < 4.4 || stage.classList.contains('opening') || (first && play.clock < 9 && !stage.classList.contains('lifted'))) return
      this.show = 0; this.owed = false; this.out = true
    }
    // (The pointer on it keeps it out.)
    const before = this.show, passed = (t) => before < t && this.show >= t; play.pause = max(play.pause, 0.6); if (!this.under || this.show < 4.9) this.show += dt
    const find = doc?.querySelector('.find'), r = find?.getBoundingClientRect(), there = r?.width && r.bottom < this.page[1] - 6 && !find.classList.contains('home')
    if (passed(1.5) && there) this.aim = [((r.left + r.width * 0.6) / this.page[0] - 0.5) * SCREEN[0], (0.5 - (r.top + r.height * 0.55) / this.page[1]) * SCREEN[1], 27]
    if (passed(2.05) && there) this.aim = along(this.aim, [0, 0, 1], -9)
    if (passed(2.15) && there) { find.animate([{ transform: 'none' }, { transform: 'scale(.94)' }, { transform: 'none' }], 260); find.click() }
    if (passed(2.5)) this.aim = REST; if (this.show > 5.4 || play.over) { this.show = undefined; this.out = false }
  }

  // ---- its light: the colours of the page itself, at a few places
  colours() {
    const doc = this.frame.contentDocument, [w, h] = this.page, sum = [0, 0, 0]; let n = 0; if (!doc?.body || !w) return
    for (let j = 0; j < 5; j++) for (let i = 0; i < 3; i++) {
      let c; for (let e = doc.elementFromPoint((i + 0.5) / 3 * w, (j + 0.5) / 5 * h); e && !c; e = e.parentElement) { const st = getComputedStyle(e), v = (e.ownerSVGElement ? st.fill : st.backgroundColor).match(/[\d.]+/g); if (v && (v[3] === undefined || +v[3] > 0.5)) c = v }
      if (c) { n++; for (let k = 0; k < 3; k++) sum[k] += (c[k] / 255) ** 2.2 }
    }
    if (n) { const m = max(...sum, 0.01); this.tint = this.tint.map((v, i) => mix(v, sum[i] / m, 0.6)); this.bright = sqrt(m / n) }
  }
  /** What the world around gets of it, before a picture: the reeds and the ground close by. */
  shine(s, { right, up, ahead }) { return this.on ? { at: [0, 1, 2].map((i) => s.eye[i] + right[i] * 0.3 - up[i] * 0.1 + ahead[i] * 0.5), power: 3.2 * this.on * this.bright, tint: this.tint, soon: 0.45 } : null }

  // ---- where it is
  /** The eye, in pixels of the picture: the game's, or the visitor's when the sheets are apart; and how far apart they are, from 0 to 1. */
  eye(f) {
    const { w, h } = this, own = [w / 2, -h / 2, this.far = f * h / 2], m = new DOMMatrix(getComputedStyle(this.deck).transform), s = hypot(m.m31, m.m32) / hypot(m.m31, m.m32, m.m33); if (s < 0.004) return [own, 0]
    const st = getComputedStyle(this.stage), [x, y] = st.perspectiveOrigin.split(' ').map(parseFloat), e = m.inverse().transformPoint(new DOMPoint(x - w / 2, y - h / 2, parseFloat(st.perspective))), t = min(1, s / 0.58), u = t * t * (3 - 2 * t)
    return [own.map((v, i) => mix(v, [e.x + w / 2, -(e.y + h / 2), e.z][i], u)), u]
  }
  /** How it stands for that eye. Place and size are those one sees on the picture; `z`: how many pixels it comes out of it. */
  pose([ex, ey, ez], u) {
    const { w, h, x, y, walk, far } = this, small = w < 700, q = 1 - this.p, s = this.scale = small ? min(w * 0.84 / W, h * 0.975 / H) : clamp(h * 0.745 / SCREEN[1], min(0.84, h * 0.93 / H), 1.25)
    const flat = { x: w / 2 + max(s * 244, w * 0.184), y: -h / 2 + min(s * 36, (h - s * H) / 2 + 3), s, z: far * 0.34, roll: 0.1, yaw: -0.12, pitch: -0.1 }, apart = { x: w * 0.7, y: -h * 0.636, s: h * 0.633 / SCREEN[1], z: h * 0.22, roll: 0.07, yaw: 0.3, pitch: -0.12 }
    // (On a small screen the site fills the picture when one asks for it; it stays in the hand when the game plays by itself.)
    if (small) { Object.assign(flat, this.self ? { x: w * 0.68, y: -h * 0.56, s: s * 0.62 } : { x: w / 2, y: -h / 2, roll: 0, yaw: 0, pitch: 0 }); Object.assign(apart, { x: w * 0.66, y: -h * 0.575, s: s * 0.62 }) }
    const g = Object.fromEntries(Object.keys(flat).map((i) => [i, mix(flat[i], apart[i], u)])), k = 1 - g.z / ez, px = g.x + (x + 5 * walk[0]) * s + q * 90, py = g.y + (y - 8 * walk[1]) * s - q * h * 1.06
    return mul(move(ex + (px - ex) * k, ey + (py - ey) * k, g.z), turnZ(g.roll - x * 0.0011 + walk[0] * 0.008 - q * 0.5), turnY(g.yaw - x * 0.0029), turnX(g.pitch + y * 0.0029 - q * 0.7), size(g.s * k))
  }
  /** The two parts of the thumb, from the hand to its tip: the joint between them comes out of the screen. */
  thumb() {
    const root = along(ROOT, minus(this.tip, REST), 0.36), d = minus(this.tip, root), l = hypot(...d), [a, b] = THUMB.map((v) => v * max(1, l / (THUMB[0] + THUMB[1] - 4)))
    const e = unit(d), c = clamp((a * a + l * l - b * b) / (2 * a * l), -1, 1), n = [0.42, 0.05, 0.9], side = unit(along(n, e, -dot(n, e))), joint = along(along(root, e, a * c), side, a * sqrt(1 - c * c))
    const part = (p, q, own) => { const y = unit(minus(q, p)), x = unit(cross(y, [0, 0, 1])), z = cross(x, y), k = hypot(...minus(q, p)) / own; return [...x, 0, ...y.map((v) => v * k), 0, ...z, 0, ...p.map((v, i) => (v + q[i]) / 2), 1] }
    return [part(root, joint, THUMB[0]), part(joint, this.tip, THUMB[1])]
  }

  // ---- one picture: the solids on the canvas, the page on the glass
  draw(picture, s) {
    const here = this.p > 0.004 || this.held; if (this.hand.hidden === here) this.hand.hidden = !here; if (!here) return
    const { g, world } = picture, { right, up, ahead, f } = picture.view, { eye } = s; this.w = this.stage.clientWidth; this.h = this.stage.clientHeight
    const { w, h } = this, [E, apart] = this.eye(f), A = this.pose(E, apart), joints = this.thumb(); this.lay(E, A, joints)
    // from the pixels of the picture to the metres of the game, and back again
    const F = this.far, k = 0.9 / F, base = [right, up, ahead.map((v) => -v)], o = [0, 1, 2].map((i) => eye[i] + (-right[i] * w / 2 + up[i] * h / 2 + ahead[i] * F) * k)
    const out = [...base.flatMap((a) => [...a.map((v) => v * k), 0]), ...o, 1], back = [...[0, 1, 2].flatMap((j) => [...base.map((a) => a[j] / k), 0]), ...base.map((a) => -dot(a, o) / k), 1], M = mul(out, A)
    const { p, u } = picture.solid; g.useProgram(p); g.clear(g.DEPTH_BUFFER_BIT); g.enable(g.DEPTH_TEST); g.depthMask(true); g.disable(g.BLEND); g.enable(g.CULL_FACE); g.frontFace(g.CCW); g.bindVertexArray(picture.vao); g.uniform1f(u.Turned, 0); g.uniformMatrix4fv(u.VP, false, mul(lens(E, w, h), back))
    // two lights: its own screen, felt just in front of the glass, and the nearest lamp, or the lantern at the belt
    const lamp = world.lamps.map((l, i) => [l.light, s.lamps[i], hypot(l.light[0] - eye[0], l.light[2] - eye[2])]).filter((l) => l[1] > 0 && l[2] < 9).sort((a, b) => a[2] - b[2])[0]
    g.uniform4fv(u.Page, [...at(M, [-10, FOOT + 170, 95]), 2.1 * this.on * this.bright, 0, 0, 0, 0, 0, 0, 0, 0]); g.uniform4fv(u.Tint, [...this.tint, 9, 0, 0, 0, 0, 0, 0, 0, 0]); g.uniform3fv(u.Hand, lamp ? lamp[0] : [0, 1, 2].map((i) => eye[i] + right[i] * 0.55 + up[i] * 0.3 + ahead[i] * 0.05)); g.uniform1f(u.Power, lamp ? 5 * lamp[1] : 0.75)
    const part = (name, m) => { const [from, count] = world.parts[name]; g.uniformMatrix4fv(u.M, false, m); g.drawElements(g.TRIANGLES, count, g.UNSIGNED_INT, from * 4) }; part('phone', M); part('glove', M); part('thumb', mul(M, joints[0])); part('tip', mul(M, joints[1]))
    g.disable(g.CULL_FACE); g.bindVertexArray(null)
  }
  /** Lays the page on the glass, cut where the thumb is before it. */
  lay(E, A, joints) {
    const { sheet: { style } } = this, wide = max(300, round(300 * this.scale)), high = round(wide * SCREEN[1] / SCREEN[0]), q = SCREEN[0] / wide
    if (this.page[0] !== wide) { this.page = [wide, high]; style.width = `${wide}px`; style.height = `${high}px`; style.borderRadius = `${RADIUS / q}px` }
    const S = mul(seen(E), A), T = mul(S, [q, 0, 0, 0, 0, -q, 0, 0, 0, 0, 1, 0, -SCREEN[0] / 2, SCREEN[1] / 2, 1, 1]), css = `matrix3d(${[T[0], -T[1], 0, T[3], T[4], -T[5], 0, T[7], 0, 0, T[15], 0, T[12], -T[13], 0, T[15]].map((v) => +(v / T[15]).toFixed(9)).join(',')})`; if (this.css !== css) style.transform = this.css = css; style.opacity = this.on
    // the eye as the phone sees it, and what the thumb hides from there
    const d = minus(E, axis(A, 3)), e = [0, 1, 2].map((i) => dot(axis(A, i), d) / dot(axis(A, 0), axis(A, 0)))
    const part = (loops, m) => { const l = loops.map((c) => c.map((p) => at(m, p))), front = l.flat(); for (let k = 1; k < l.length; k++) l[k].forEach((p, n) => { const o = l[k - 1][n]; if (p[2] * o[2] < 0) front.push(along(p, minus(o, p), p[2] / (p[2] - o[2]))) }); return around(front.filter((p) => p[2] > -0.01).map((p) => { const t = e[2] / (e[2] - p[2]); return [(e[0] + (p[0] - e[0]) * t + SCREEN[0] / 2) / q, (SCREEN[1] / 2 - e[1] - (p[1] - e[1]) * t) / q] })) }
    const P = both(part(PARTS.thumb, joints[0]), part(PARTS.tip, joints[1]))
    const clip = P.some((p) => p[0] < wide) ? `path(evenodd,"M0 0H${wide}V${high}H0ZM${P.map((p) => p.map((v) => v.toFixed(1)).join(' ')).join('L')}Z")` : 'none'; if (this.clip !== clip) style.clipPath = this.clip = clip
    // (Where the whole thing is on the picture: a press there is not a press beside it.)
    this.edge = around([...outline(W, H, 46, Y).flatMap((p) => [[...p, 0], [...p, -36]]), [-W / 2 - 34, FOOT + 260, 0], [-W / 2 - 34, FOOT + 40, 0], [226, FOOT + 150, 0], [226, FOOT, 0]].map((p) => { const [x, y, , z] = [0, 1, 2, 3].map((i) => S[i] * p[0] + S[4 + i] * p[1] + S[8 + i] * p[2] + S[12 + i]); return [x / z, -y / z] }))
  }
  /** Is this place of the picture on the phone or on the hand? */
  holds(x, y) { return this.held && !!this.edge && within(this.edge, x, y) }
}
