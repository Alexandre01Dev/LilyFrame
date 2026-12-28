// A screen that stands in the game: the old computer's, or a laptop's. What it shows is a real page, in a frame.
// From afar the game draws a picture of that page, painted from its own elements: things may stand before it, the water shows it, its colours
// light what is around. When one sits down before it, the page itself lies on the glass, sharp and alive. JOIN.md says how the game uses this.
const { sin, cos, tan, atan2, asin, abs, hypot, min, max, round, PI } = Math
const clamp = (v, a, b) => max(a, min(b, v)), mix = (a, b, t) => a + (b - a) * t, turned = (a) => atan2(sin(a), cos(a))
const dot = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2], away = (o, ...all) => all.reduce((p, [v, k]) => p.map((c, i) => c + v[i] * k), o)
/** How long it takes to sit down, and to stand up again. */
const DOWN = 1.05, UP = 0.85

// ---- the glass: a piece of a sphere (or flat) before the picture. The picture follows its bulge; its corners are round, its rim is darker
const GLASS_V = `#version 300 es
precision highp float; uniform mat4 VP, Place; uniform vec2 Half, Ball; uniform float Turned, Level; out vec3 P, Q;
void main() {
  int c = gl_VertexID / 6, k = gl_VertexID % 6; vec2 p = (vec2(c % 16, c / 16) + vec2(k == 1 || k == 2 || k == 4, k == 2 || k == 4 || k == 5)) / vec2(16., 10.) * 2. - 1.;
  Q = vec3(p * Half, 0.); if (Ball.x > 0.) { Q.xy *= vec2(1.085, 1.14); Q.z = sqrt(Ball.x * Ball.x - dot(Q.xy, Q.xy)) - Ball.x + Ball.y; }
  vec4 w = Place * vec4(Q, 1.); P = w.xyz; if (Turned > .5) w.y = 2. * Level - w.y; gl_Position = VP * w;
}`
const GLASS_F = `#version 300 es
precision highp float; in vec3 P, Q; out vec4 o; uniform sampler2D Shown; uniform vec3 Eye, Own, Hand; uniform vec2 Half, Bow, Ball; uniform float Round, Turned, Level, Mist, On, Flat, Spark;
float shape(vec2 p) { vec2 a = abs(p) - Half + Round; return length(max(a, 0.)) + min(max(a.x, a.y), 0.) - Round; }
void main() {
  if (Turned > .5 && P.y < Level - .02) discard;
  // where this look meets the picture, which lies flat behind the glass; and where the bulge brings it on the page
  vec3 l = Q - Own; vec2 q = Own.xy - l.xy * Own.z / l.z, u = q / Half, t = u * (1. + u.yx * u.yx * Bow); float s = shape(t * Half), px = length(vec2(dFdx(q.y), dFdy(q.y))) + 1e-5;
  vec2 v = mix(t, u, Flat); vec3 c = pow(texture(Shown, vec2(v.x, -v.y) * .5 + .5).rgb, vec3(2.2)) * smoothstep(px, -px, s);
  if (Ball.x > 0.) c *= (1. - .24 * smoothstep(.45, 2., dot(u * u, u * u) + .25 * dot(u, u))) * mix(.45, 1., smoothstep(.0009, -.0165, s));
  // the glass itself: the lantern somewhere in it, and a little of the night at its edges
  vec3 n = normalize(vec3(Ball.x > 0. ? Q.xy : vec2(0.), Ball.x > 0. ? Q.z - Ball.y + Ball.x : 1.)), r = reflect(normalize(l), n); float edge = pow(1. - max(dot(r, n), 0.), 5.), near = max(dot(r, normalize(Hand - Q)), 0.);
  c = c * On + vec3(.010, .026, .031) * (.35 + 5. * edge) + vec3(1., .57, .20) * Spark * (.10 * pow(near, 420.) + .012 * pow(near, 24.));
  vec3 d = P - Eye; float m = max(dot(normalize(d.xz), vec2(-.2588, -.9659)), 0.); vec3 haze = vec3(.047, .142, .167) + vec3(.026, .042, .040) * m * m * m * m * m * m;
  o = vec4(pow(mix(c, haze * haze * 1.05, 1. - exp(-length(d) * Mist)), vec3(.4545)), 1.);
}`

export class Screen {
  /** `picture`, `canvas`: the game's. `src`, `title`: the page.
   *  `at`: where the middle of the picture is and how it stands, [x, y, z, turn, lean] or a frame { o, X, Y, Z }; `size`: how wide it is, in metres; `format`: [width, height] of the page.
   *  All the rest has a value of its own. `bow`, `round`, `ball`, `rise`: the bulge of an old tube. `sill`: the front edge of the table: how far before the picture, how high from its middle, and how much farther for each metre to the right.
   *  `seat`: from how far one looks when one sits, how much higher than the middle, how far below it one looks, and what must be seen, in metres.
   *  `letters`: a picture of the letters of its keys. `calm`: no movement. `turn(on)`: told when one sits down or stands up. `again()`: asks for a picture while the game stands still.
   *  `over(x, y)`: is a button of the HUD over this place of the picture? (It presses it, and the page under it feels nothing.) */
  constructor({ picture, canvas, src, title, at, size, format, bow = [0, 0], round: corner = 0, ball = 0, rise = 0, sill = [size * 0.5, -size * 0.36, 0], light = 13, reach = 5, seat, letters, calm = false, turn, again, over }) {
    if (Array.isArray(at)) { const [x, y, z, a, b = 0] = at, [s, c, sl, cl] = [sin(a), cos(a), sin(b), cos(b)]; at = { o: [x, y, z], X: [c, 0, -s], Y: [-s * sl, cl, -c * sl], Z: [s * cl, sl, c * cl] } }
    Object.assign(this, { picture, canvas, at, size, format, bow, corner, ball, rise, sill, light, reach, letters, calm, turn, again, over, half: [size / 2, size / 2 * format[1] / format[0]], on: false, p: 0, lit: 0, rest: 0, dirty: true, job: null, page: format })
    this.seat = { far: size * 2.5, up: size * 0.28, low: size * 0.13, wide: size * 1.26, tall: size * 1.11, ...seat }
    // the page: its frame, and over it the shade of the rim
    this.sheet = Object.assign(document.createElement('div'), { inert: true }); this.sheet.style.cssText = 'position:absolute;left:0;top:0;transform-origin:0 0;visibility:hidden;opacity:0;background:#0B1216'
    this.frame = Object.assign(document.createElement('iframe'), { title, src }); this.shade = document.createElement('i'); this.shade.style.cssText = 'position:absolute;inset:0;pointer-events:none;background-size:100% 100%'; this.sheet.append(this.frame, this.shade); canvas.after(this.sheet)
    this.frame.style.pointerEvents = 'auto'; this.frame.addEventListener('load', () => this.wire())
  }

  // ---- the page in the frame
  /** Its keys are the game's too (E, Escape, a step back), unless one writes in it or presses something of it. It is painted when it has changed. */
  wire() {
    const win = this.frame.contentWindow, doc = win.document
    const send = (e) => {
      const { type, code, key, repeat, shiftKey, ctrlKey, altKey, metaKey, target: t } = e; if (!this.on || e.defaultPrevented || (code !== 'Escape' && t.closest?.('input,textarea,select,[contenteditable]')) || (/^(Enter|Space)$/.test(code) && t.closest?.('a,button'))) return
      if (!window.dispatchEvent(new KeyboardEvent(type, { code, key, repeat, shiftKey, ctrlKey, altKey, metaKey, bubbles: true, cancelable: true }))) e.preventDefault()
    }
    win.addEventListener('keydown', send); win.addEventListener('keyup', send)
    // (What the HUD shows over the glass, a message for instance, is pressed first.)
    let taken = false; for (const n of ['pointerdown', 'pointerup', 'click']) win.addEventListener(n, (e) => { if (n === 'pointerdown') taken = !!this.over?.(...this.spot(e.clientX, e.clientY)); if (taken) { e.preventDefault(); e.stopImmediatePropagation() } }, true)
    // (With reduced motion the game may stand still: then a change is painted at once, when the page is quiet again.)
    const now = () => { this.paint(); this.again?.() }, stale = () => { this.dirty = true; if (this.calm && this.known) { clearTimeout(this.soon); this.soon = setTimeout(now, 120) } }; new win.MutationObserver(stale).observe(doc.documentElement, { subtree: true, childList: true, attributes: true, characterData: true }); win.addEventListener('resize', stale)
    doc.documentElement.classList.toggle('asleep', this.sheet.inert); this.fit(); Promise.race([doc.fonts?.ready, new Promise((r) => setTimeout(r, 1500))]).then(() => { this.known = true; if (this.calm) now() }) // (its letters are there)
  }
  /** Paints the page now, all at once. */
  paint() { this.begin(); while (this.job) this.work(Infinity) }
  begin() {
    const doc = this.frame.contentDocument; if (!doc?.body || !this.frame.clientWidth) return; const [w, h] = this.page
    if (this.sheet2d?.ownerDocument !== doc) { this.sheet2d = doc.createElement('canvas'); this.sheet2d.width = 1024; this.sheet2d.height = round(1024 * h / w) } // (a canvas of that page: its letters are at hand)
    this.dirty = false; this.job = print(doc, this.sheet2d, w, this.slice = { until: 0 })
  }
  work(ms) { this.slice.until = performance.now() + ms; if (!this.job.next().done) return; this.job = null; this.fresh = true; if (this.calm || !this.lit) this.lit = this.calm ? 1 : 0.01 }

  // ---- the card (the four names below are those that picture.js calls)
  /** The card is new, or was lost. */
  start(picture) {
    const { g } = picture; this.program = picture.program(GLASS_V, GLASS_F); this.fresh = !!this.sheet2d && !this.job
    const texture = (from) => { const t = g.createTexture(), fine = g.getExtension('EXT_texture_filter_anisotropic'); g.bindTexture(g.TEXTURE_2D, t); for (const [k, v] of [[g.TEXTURE_MIN_FILTER, g.LINEAR_MIPMAP_LINEAR], [g.TEXTURE_MAG_FILTER, g.LINEAR], [g.TEXTURE_WRAP_S, g.CLAMP_TO_EDGE], [g.TEXTURE_WRAP_T, g.CLAMP_TO_EDGE]]) g.texParameteri(g.TEXTURE_2D, k, v); if (fine) g.texParameterf(g.TEXTURE_2D, fine.TEXTURE_MAX_ANISOTROPY_EXT, 8); g.texImage2D(g.TEXTURE_2D, 0, g.RGBA, g.RGBA, g.UNSIGNED_BYTE, from); g.generateMipmap(g.TEXTURE_2D); return t }
    g.activeTexture(g.TEXTURE5); this.ink = texture(new ImageData(1, 1)); if (this.letters) { g.activeTexture(g.TEXTURE6); texture(this.letters) } g.activeTexture(g.TEXTURE0)
  }
  /** Before a picture. The nearest screen gives its light to all the solids: the exact light of a rectangle, whose colours are those of the page. */
  shine(s, view) {
    const { picture, at, half } = this, { g, solid: { p, u } } = picture, far = hypot(...at.o.map((v, i) => v - s.eye[i])); g.useProgram(p); g.uniform1i(u.Shown, 5); g.uniform1i(u.Caps, 6)
    g.activeTexture(g.TEXTURE5); if (this.fresh) { this.fresh = false; g.bindTexture(g.TEXTURE_2D, this.ink); g.texImage2D(g.TEXTURE_2D, 0, g.RGBA, g.RGBA, g.UNSIGNED_BYTE, this.sheet2d); g.generateMipmap(g.TEXTURE_2D) }
    if (!(view.near < far)) {
      view.near = far; g.bindTexture(g.TEXTURE_2D, this.ink); g.uniform4f(u.Pane, ...half, this.light * this.lit * this.lit, this.reach); g.uniform3f(u.Sill, ...this.sill)
      g.uniformMatrix4fv(u.Screen, false, [0, 1, 2].flatMap((i) => [at.X[i], at.Y[i], at.Z[i], 0]).concat(-dot(at.X, at.o), -dot(at.Y, at.o), -dot(at.Z, at.o), 1))
    } g.activeTexture(g.TEXTURE0)
  }
  /** The glass, among the solids; `flipped`: as the water sees it. */
  stand(picture, s, flipped) {
    const { at, half, program: { p, u } } = this, { g, view } = picture, into = (q) => [at.X, at.Y, at.Z].map((a) => dot(a, q.map((v, i) => v - at.o[i]))), eye = flipped ? [s.eye[0], 2 * s.water - s.eye[1], s.eye[2]] : s.eye
    g.useProgram(p); g.activeTexture(g.TEXTURE7); g.bindTexture(g.TEXTURE_2D, this.ink); g.uniform1i(u.Shown, 7); g.activeTexture(g.TEXTURE0); g.bindVertexArray(picture.none)
    g.uniformMatrix4fv(u.VP, false, view.VP); g.uniformMatrix4fv(u.Place, false, [...at.X, 0, ...at.Y, 0, ...at.Z, 0, ...at.o, 1]); g.uniform2f(u.Half, ...half); g.uniform2f(u.Bow, ...this.bow); g.uniform2f(u.Ball, this.ball, this.rise); g.uniform1f(u.Round, this.corner)
    g.uniform1f(u.Turned, +flipped); g.uniform1f(u.Level, s.water); g.uniform3fv(u.Eye, eye); g.uniform3fv(u.Own, into(eye)); g.uniform3fv(u.Hand, into(view.hand)); g.uniform1f(u.Mist, 0.0105); g.uniform1f(u.On, this.lit); g.uniform1f(u.Flat, clamp(this.p * 2 - 1, 0, 1)); g.uniform1f(u.Spark, flipped ? 0 : s.glow * (1 - this.p))
    g.drawArrays(g.TRIANGLES, 0, 960); g.bindVertexArray(null)
  }

  // ---- sitting down before it
  /** What the act key would do here: { text, act, at }, or nothing. */
  wants(play) {
    const { t } = play; if (this.on) return { text: t.aim.rise, act: () => this.leave(), at: null }; if (play.alone || play.busy || !this.lit) return null
    const { o, Z } = this.at, d = [play.x - o[0], 0, play.z - o[2]], far = hypot(d[0], d[2]); return far < 2.9 && dot(d, Z) > 0.25 && play.facing(o[0], o[2]) < 0.7 ? { text: t.aim.sit, act: () => this.sit(), at: away(o, [this.at.Y, this.half[1] + 0.35]) } : null
  }
  sit() { if (this.on) return; this.on = true; this.fly(1, DOWN); this.rest = 0; this.dirty = true; this.turn?.(true) }
  /** `now`: at once, for instance when the game is left. */
  leave(now) {
    if (!this.on && !(now && this.p)) return; const was = this.on; this.on = false; if (this.sheet.style.visibility === 'visible') { this.frame.contentDocument?.activeElement?.blur(); this.paint(); this.lay(false) }
    if (now) { this.p = 0; this.way = null } else this.fly(0, UP); if (was) this.turn?.(false)
  }
  /** From where it is, at the pace it has, to the other end: a way of least jerk, which can turn back at any moment. */
  fly(to, all) { if (this.calm) { this.p = to; this.way = null; return } const v = this.way ? this.pace : 0, h = to - this.p; this.way = { t: 0, all, from: this.p, v, a: (10 * h - 6 * v * all) / all ** 3, b: (8 * v * all - 15 * h) / all ** 4, c: (6 * h - 3 * v * all) / all ** 5, to } }

  /** One step of time, before the game's own. */
  step(dt, play) {
    if (this.lit) this.lit = min(1, this.lit + dt * 0.9)
    if (this.way) { const w = this.way, t = min(w.all, w.t += dt); this.p = clamp(w.from + t * (w.v + t * t * (w.a + t * (w.b + t * w.c))), 0, 1); this.pace = w.v + t * t * (3 * w.a + t * (4 * w.b + t * 5 * w.c)); if (t >= w.all) { this.p = w.to; this.way = null } }
    if (this.on) { play.keys.clear(); if (play.over || play.stick[1] > 0.6) this.leave(); play.stick = [0, 0]; play.vx = play.vz = 0; play.pause = 1 }
    // its picture is painted when the page has changed: often when one is near, seldom from afar, never behind one's back
    const d = this.at.o.map((v, i) => v - (play.eye?.[i] ?? 0)), far = hypot(...d), ahead = this.p > 0 || d[0] * sin(play.turn) - d[2] * cos(play.turn) > -1.5
    this.rest -= dt; if (this.job) this.work(2.5); else if (this.dirty && ahead && this.rest <= 0 && this.known) { this.begin(); this.rest = far > 14 ? 6 : far > 5 || this.p === 1 ? 1.6 : far > 3.4 ? 0.7 : 0.18 }
  }

  /** The game as one sees it now: from the seat, or on the way to it. What is in the hand goes down. */
  view(play) {
    const { p } = this, { w, h } = this.fit(); if (!p || !w) return play; const { o, Y, Z } = this.at, { far, up } = this.seat, [much, high] = this.reckon(w, h), f = 1 / max(tan(PI / 6), min(0.95, tan(0.62) * h / w)) // (the game's own lens, as in picture.js)
    const eye = away(o, [[Z[0], 0, Z[2]].map((v) => v / hypot(Z[0], Z[2])), far], [[0, 1, 0], up]), to = away(o, [Y, high]).map((v, i) => v - eye[i]), k = much * 2 * hypot(...to) / h
    const { held } = play; return Object.assign(Object.create(play), { eye: play.eye.map((v, i) => mix(v, eye[i], p)), turn: play.turn + turned(atan2(to[0], -to[2]) - play.turn) * p, nod: mix(play.nod, asin(to[1] / hypot(...to)), p), zoom: (k / f) ** p, glow: mix(play.glow, 1.6, p), held: held && p < 0.9 ? { ...held, at: [held.at[0], held.at[1] - p * 1.1, held.at[2]] } : null })
  }
  /** From the seat: how many pixels a metre takes, and how far above the middle of the glass one looks. */
  reckon(w, h) {
    const { wide, tall, low } = this.seat, b = this.half[1]; if (w > 860) return [min(w / wide, h / tall), -low]
    // (On a small picture the HUD's own pieces come above the glass, and nothing but the glass must be seen whole; on a low one it takes all the height.)
    const flat = h < 420, top = flat ? h * 0.04 : w > 640 ? 150 : 120, foot = flat ? b * 1.08 : low + tall / 2, k = min(w / (this.size * 1.05), (h - top) / (b + foot)), a = top + b * k, z = h - foot * k; return [k, (mix(a, z, 0.8) - h / 2) / k]
  }
  /** Where a place of the page is on the picture. */
  spot(x, y) { const [a, b, o] = this.laid ?? [[1, 0, 0], [0, 1, 0], [0, 0, 1]], z = a[2] * x + b[2] * y + o[2]; return [(a[0] * x + b[0] * y + o[0]) / z, (a[1] * x + b[1] * y + o[1]) / z] }
  /** How large the page is laid out: as large as one sees it from the seat, so that its letters are sharp; never so small that it would change into a telephone's. */
  fit() {
    const [w, h] = this.picture.asked ?? []; if (!w || (this.w === w && this.h === h)) return this; Object.assign(this, { w, h }); const [a, b] = this.format, l = round(clamp(this.reckon(w, h)[0] * this.size, min(600, a), a * 1.6)); this.page = [l, round(l * b / a)]; this.sheet.style.width = `${this.page[0]}px`; this.sheet.style.height = `${this.page[1]}px`; this.dirty = true; this.cut(); return this
  }
  /** The outline of the glass, and the shade of its rim, on the page. */
  cut() {
    const [w, h] = this.page, { half, bow, corner: r } = this; if (!this.ball) { this.sheet.style.borderRadius = `${r / this.size * w}px`; this.sheet.style.overflow = 'hidden'; return }
    const back = (x, y) => { let u = x, v = y; for (let i = 0; i < 8; i++) { u = x / (1 + v * v * bow[0]); v = y / (1 + u * u * bow[1]) } return [u, v] }, out = [] // (from a place on the picture to where one sees it)
    for (const [i, [a, b]] of [[1, 1], [-1, 1], [-1, -1], [1, -1]].entries()) { for (let k = 0; k <= 6; k++) { const t = (i + k / 6) * PI / 2; out.push([a * (half[0] - r) + r * cos(t), b * (half[1] - r) + r * sin(t)]) } const across = i % 2 === 0; for (let k = 1; k < 16; k++) { const t = 1 - k / 8; out.push(across ? [a * t * (half[0] - r), b * half[1]] : [a * half[0], b * t * (half[1] - r)]) } }
    this.sheet.style.clipPath = `path("M${out.map(([x, y]) => { const [u, v] = back(x / half[0], y / half[1]); return `${((u + 1) / 2 * w).toFixed(1)} ${((1 - v) / 2 * h).toFixed(1)}` }).join('L')}Z")`
    const c = document.createElement('canvas'), x = c.getContext('2d'), W = c.width = 192, H = c.height = round(192 * h / w), d = x.createImageData(W, H), soft = (a, b, v) => { const t = clamp((v - a) / (b - a), 0, 1); return t * t * (3 - 2 * t) }
    for (let j = 0, i = 3; j < H; j++) for (let k = 0; k < W; k++, i += 4) { const u = (k + 0.5) / W * 2 - 1, v = 1 - (j + 0.5) / H * 2, a = abs(u * (1 + v * v * bow[0])) * half[0] - half[0] + r, b = abs(v * (1 + u * u * bow[1])) * half[1] - half[1] + r, s = hypot(max(a, 0), max(b, 0)) + min(max(a, b), 0) - r; d.data[i] = 255 * (1 - ((1 - 0.24 * soft(0.45, 2, u ** 4 + v ** 4 + 0.25 * (u * u + v * v))) * mix(0.45, 1, soft(0.0009, -0.0165, s))) ** 0.4545) }
    x.putImageData(d, 0, 0); this.shade.style.backgroundImage = `url(${c.toDataURL()})`
  }
  /** After a picture: the page is laid on the glass, once one sits. */
  draw(picture) { if (this.on && this.p === 1) this.lay(true, picture.view.VP) }
  lay(on, V) {
    const { sheet, w, h, page } = this, st = sheet.style; if (on) {
      const { o, X, Y } = this.at, [a, b] = this.half, k = 2 * a / page[0], M = [...X.map((v) => v * k), 0, ...Y.map((v) => -v * k), 0, ...away(o, [X, -a], [Y, b]), 1], c = [0, 1, 2].map((i) => [0, 1, 2, 3].map((r) => V[r] * M[i * 4] + V[4 + r] * M[i * 4 + 1] + V[8 + r] * M[i * 4 + 2] + V[12 + r] * M[i * 4 + 3])), q = c.map(([x, y, , z]) => [(x + z) / 2 * w, (z - y) / 2 * h, z]), e = q[2][2]; this.laid = q
      const css = `matrix3d(${[q[0][0], q[0][1], 0, q[0][2], q[1][0], q[1][1], 0, q[1][2], 0, 0, e, 0, q[2][0], q[2][1], 0, e].map((v) => +(v / e).toFixed(9)).join(',')})`; if (this.css !== css) st.transform = this.css = css
    }
    if (on === !sheet.inert) return; sheet.inert = !on; this.frame.contentDocument?.documentElement.classList.toggle('asleep', !on); st.transition = on ? 'opacity .18s' : 'opacity .12s, visibility 0s .12s'; st.visibility = on ? 'visible' : 'hidden'; st.opacity = +on; if (on) this.frame.focus({ preventScroll: true })
  }
}

// ---- a page painted again from its own elements: boxes, letters, drawings, pictures. It stops when `slice.until` has passed, and goes on at the next call
const shapes = new WeakMap()
function* print(doc, c, wide, slice) {
  const win = doc.defaultView, x = c.getContext('2d'), k = c.width / wide, none = 'rgba(0, 0, 0, 0)', num = (v) => parseFloat(v) || 0; x.setTransform(k, 0, 0, k, 0, 0); x.globalAlpha = 1
  const round4 = (st, w, h) => ['TopLeft', 'TopRight', 'BottomRight', 'BottomLeft'].map((n) => { const v = st[`border${n}Radius`]; return min(v.endsWith('%') ? num(v) / 100 * w : num(v), w / 2, h / 2) }), box = (r, st, by = 0) => { x.beginPath(); x.roundRect(r.left - by, r.top - by, r.width + 2 * by, r.height + 2 * by, round4(st, r.width, r.height).map((v) => v && v + by)) }
  const words = (n, st) => {
    const all = doc.createRange(); all.selectNodeContents(n); const rows = [...all.getClientRects()].filter((r) => r.width > 0.5); if (!rows.length) return; x.fillStyle = st.color; x.font = `${st.fontStyle} ${st.fontWeight} ${st.fontSize} ${st.fontFamily}`; x.letterSpacing = st.letterSpacing === 'normal' ? '0px' : st.letterSpacing; x.textBaseline = 'middle'; x.textAlign = 'left'
    if (rows.length === 1) { x.fillText(n.data.replace(/\s+/g, ' ').trim(), rows[0].left, rows[0].top + rows[0].height / 2); return } // (on several lines: each word where it stands)
    for (const w of n.data.matchAll(/\S+/g)) { const one = doc.createRange(); one.setStart(n, w.index); one.setEnd(n, w.index + w[0].length); const r = one.getBoundingClientRect(); x.fillText(w[0], r.left, r.top + r.height / 2) }
  }
  function* walk(n) {
    if (performance.now() > slice.until) yield; if (!n.isConnected) return // (the page may change meanwhile)
    if (n.nodeType === 3) { if (n.data.trim()) { const st = win.getComputedStyle(n.parentElement); if (st.visibility !== 'hidden') words(n, st) } return } if (n.nodeType !== 1 || /^(script|style|template|link|meta|head)$/.test(n.localName)) return
    const st = win.getComputedStyle(n), r = n.getBoundingClientRect(), root = n === doc.documentElement || n === doc.body; if (st.display === 'none' || +st.opacity < 0.02) return; x.save(); x.globalAlpha *= +st.opacity
    if (st.visibility !== 'hidden' && r.width > 0 && r.height > 0) {
      for (const [, hue, by] of [...st.boxShadow.matchAll(/(rgba?\([^)]+\)) 0px 0px 0px ([\d.]+)px(?! inset)/g)].reverse()) { x.fillStyle = hue; box(r, st, +by); x.fill() }
      if (st.backgroundColor !== none) { x.fillStyle = st.backgroundColor; if (root) x.fillRect(0, 0, 1e4, 1e4); else { box(r, st); x.fill() } }
      if (n.localName === 'img' || n.localName === 'canvas' || n.localName === 'video') { try { box(r, st); x.clip(); x.drawImage(n, r.left, r.top, r.width, r.height) } catch {} x.restore(); return }
      if (n.localName === 'svg') { yield* drawing(n); x.restore(); return }
      if (st.overflowX !== 'visible' && !root) { box(r, st); x.clip() }
    }
    const kids = [...n.childNodes], over = new Map(kids.map((q) => [q, q.nodeType === 1 ? num(win.getComputedStyle(q).zIndex) : 0])); for (const q of kids.sort((a, b) => over.get(a) - over.get(b))) yield* walk(q)
    x.restore()
  }
  function* drawing(n) {
    for (const f of n.querySelectorAll('path,circle,ellipse,rect,line,polygon')) {
      if (performance.now() > slice.until) yield; if (!f.isConnected || f.closest('defs,clipPath,mask,symbol')) continue
      const st = win.getComputedStyle(f), m = f.getScreenCTM(), v = (i) => +f.getAttribute(i) || 0, text = f.getAttribute('d') || f.getAttribute('points') || ''; if (!m || st.display === 'none' || st.visibility === 'hidden') continue
      let P = shapes.get(f); if (P?.text !== text || !text) { P = { text, line: new Path2D(f.localName === 'path' ? text : f.localName === 'polygon' ? `M${text}Z` : '') }; if (f.localName === 'circle') P.line.arc(v('cx'), v('cy'), v('r'), 0, 7); if (f.localName === 'ellipse') P.line.ellipse(v('cx'), v('cy'), v('rx'), v('ry'), 0, 0, 7); if (f.localName === 'rect') P.line.rect(v('x'), v('y'), v('width'), v('height')); if (f.localName === 'line') { P.line.moveTo(v('x1'), v('y1')); P.line.lineTo(v('x2'), v('y2')) } shapes.set(f, P) }
      x.save(); x.transform(m.a, m.b, m.c, m.d, m.e, m.f); x.globalAlpha *= +st.opacity
      if (st.fill !== 'none' && !st.fill.startsWith('url')) { x.fillStyle = st.fill; x.fill(P.line) } if (st.stroke !== 'none' && !st.stroke.startsWith('url')) { x.strokeStyle = st.stroke; x.lineWidth = num(st.strokeWidth); x.lineCap = st.strokeLinecap; x.lineJoin = st.strokeLinejoin; if (st.strokeDasharray !== 'none') x.setLineDash(st.strokeDasharray.split(/[ ,]+/).map(num)); x.stroke(P.line) } x.restore()
    }
  }
  yield* walk(doc.documentElement)
}
