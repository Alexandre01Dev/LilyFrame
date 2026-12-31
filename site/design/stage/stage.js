// A dark table with one or more real things on it: solids lit by their own screen, and on that screen a living page. One turns them by hand,
// within limits, and they come back by themselves. The solids and their light are those of the first page (home/pond).
// A thing without a solid, `flat`, is a page as it is, which comes and goes with the others.
//   const s = stage(root); s.set([{ dev, el, at: (W, H) => ({ x, foot, c }), yaw, glow: () => '#rrggbb', picture: () => canvas, stamp: () => another when the picture is another, peel }]); s.resume()
import { bench } from '../../home/pond/solid.js'
import { stand } from '../../home/pond/stand.js'
import { layers } from '../ecrans/gadgets.js'
import { rest } from '../rest/rest.js'
const { PI, min, max, abs, round, tanh, exp } = Math, light = c => [1, 3, 5].map(i => (parseInt(c.slice(i, i + 2), 16) / 255) ** 2.2)
const ONE = [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1]
const MOST = .62 // how far a hand turns a thing, however hard it pulls

export function stage(root, { calm = matchMedia('(prefers-reduced-motion: reduce)').matches } = {}) {
  root.classList.add('stage'); root.innerHTML = '<i class="stage-pool" aria-hidden="true"></i><canvas class="stage-below" aria-hidden="true"></canvas><div class="stage-pages"></div><canvas class="stage-solid" aria-hidden="true"></canvas>'
  const [below, pages, solid] = ['.stage-below', '.stage-pages', '.stage-solid'].map(q => root.querySelector(q)), ink = below.getContext('2d'), tool = bench(solid)
  let things = [], W = 0, H = 0, k = 1, live = false, run = 0, then = 0, need = 2, pull = 0, held = null, turn = 0, speed = 0, way = null
  const small = document.createElement('canvas'); small.width = small.height = 8
  /** What a screen gives to the table when its page is not a drawing: its colour, brighter in the middle. */
  const wash = c => { const x = small.getContext('2d'), g = x.createLinearGradient(0, 0, 0, 8); g.addColorStop(0, c + '99'); g.addColorStop(1, c); x.fillStyle = '#0B1417'; x.fillRect(0, 0, 8, 8); x.fillStyle = g; x.fillRect(0, 0, 8, 8); return small }
  const measure = () => { W = root.clientWidth; H = root.clientHeight; if (!W) return; k = min(2, devicePixelRatio || 1); tool?.size(round(W * k), round(H * k)); anew = true; below.width = round(W * .75); below.height = round(H * .75); need = 2; draw() }
  /** Where a point of a solid is on the stage, in pixels. */
  const spot = (p, R) => { const { M, V } = p.view(R), by = (m, v) => [0, 1, 2, 3].map(i => m[i] * v[0] + m[4 + i] * v[1] + m[8 + i] * v[2] + m[12 + i] * v[3]); return (x, y, z) => { const a = by(V, by(M, [x, y, z, 1])); return [(a[0] / a[3] + 1) / 2 * W, (1 - a[1] / a[3]) / 2 * H] } }
  const pose = t => { const { x, foot, c } = t.at(W, H), d = t.dev; return stand(d, { o: 1, x: x + (t.shift ?? 0) * W, foot, eye: (d.eye ?? 130) * c, sink: 0, a: 1, b: 1, k0: 1, K: d.screen.w * c / d.page[0], c, yaw: (t.yaw ?? 0) + turn * (t.swing ?? 1) }) }
  /** Is it the picture that is there already, to a hundredth of a pixel? Then it is not drawn again: a thing that lives on its page alone stands still. */
  let drawn = [], anew = true; const same = (set, R) => {
    const l = [set.length]; for (const [t, p, , c] of set) { const v = p.view(R); l.push(t, c, t.picture && !t.stamp ? NaN : t.stamp?.(), v.V.join(), ...v.M, v.eye, v.lens, v.cut, v.shine, ...v.lamp, ...v.lampSize, ...v.lampTurn, ...v.disc, ...v.part); for (const q of p.parts) l.push(q.mesh, q.colour, ...q.base ?? [], ...q.skin ?? [], ...q.at, ...q.glass ?? []) }
    if (!anew && l.length === drawn.length && l.every((v, i) => v === drawn[i] || typeof v === 'number' && abs(v - drawn[i]) < 2e-5)) return true
    drawn = l; anew = false; return false
  }
  const draw = () => {
    if (!W || !things.length) return; const R = { x: 0, y: 0, w: W, h: H }, all = [0, 0, solid.width, solid.height], now = performance.now()
    for (const t of things) if (t.flat) t.el.style.transform = t.shift ? `translateX(${(t.shift * W).toFixed(1)}px)` : ''
    const set = things.filter(t => !t.flat).map(t => { t.each?.(); const p = pose(t), c = t.glow?.() ?? '#4FE0EE'; if (t.placed) t.placed(spot(p, R), t.at(W, H).c); t.el.style.transform = p.css; t.peeled?.set(turn, 0, 1); t.p = p; return [t, p, light(c), c] })
    const lead = set.find(([t]) => !t.leaves) ?? set[0]; if (lead) root.style.setProperty('--glow', lead[3]); root.classList.toggle('bare', !lead)
    if (!tool || same(set, R)) return; if (!set.length) { tool.draw([], { M: ONE, V: ONE, glow: [0, 0, 0], lamp: [0, 0, 0], lampSize: [1, 1], lampTurn: [1, 0, 0, 0, 1, 0, 0, 0, 1], cut: 0, lens: 1, eye: 0 }, all, true); ink.clearRect(0, 0, below.width, below.height); return }
    set.forEach(([t, p, glow, c], i) => { tool.page(t, t.picture?.() ?? wash(c), t.picture ? t.stamp?.() ?? now : c); tool.draw(p.parts, { ...p.view(R, true), glow, dim: .8 }, all, !i) })
    ink.clearRect(0, 0, below.width, below.height); ink.drawImage(solid, 0, 0, below.width, below.height)
    set.forEach(([, p, glow], i) => tool.draw(p.parts, { ...p.view(R), glow }, all, !i))
  }
  const step = now => {
    run = live ? requestAnimationFrame(step) : 0; const h = min(.04, (now - then) / 1000 || .016); then = now
    const to = held ? MOST * tanh(pull / MOST) : 0, was = turn; speed += ((to - turn) * (held ? 210 : 46) - speed * (held ? 28 : 9.5)) * h; turn += speed * h; if (!held && abs(turn) < .0004 && abs(speed) < .002) turn = speed = 0
    for (const t of things) if (!t.leaves) t.tick?.(h)
    if (way) { way.t = min(1, way.t + h / .95); const k = way.t * way.t * way.t * (way.t * (6 * way.t - 15) + 10); for (const t of things) t.shift = t.leaves ? -way.d * k * 1.15 : way.d * (1 - k) * 1.15; need = max(need, 2); if (way.t === 1) { const end = way.end; way = null; keep(things.filter(t => !t.leaves)); end?.() } }
    if (turn !== was) need = max(need, 1); if (need > 0 || things.some(t => typeof t.always === 'function' ? t.always() : t.always)) { need--; draw() }
  }
  const keep = list => { things = list; for (const e of [...pages.children]) if (!list.some(t => t.el === e)) e.remove(); for (const t of list) if (t.el.parentNode !== pages) pages.append(t.el) }
  const dress = list => { for (const t of list) { t.el.classList.toggle('stage-flat', !!t.flat); if (t.flat) continue; const [w, h] = t.dev.page, s = t.dev.screen; t.el.classList.add('stage-page'); Object.assign(t.el.style, { width: w + 'px', height: h + 'px', borderRadius: s.r * w / s.w + 'px' }); if (t.peel) t.peeled ??= layers(t.el, t.peel, w, h); tool?.warm([...t.dev.body, ...t.dev.around]) } }
  const free = e => !things.every(t => t.flat) &&  !e.target.closest('button,a,input,label,[role=slider],[data-hold]')
  root.addEventListener('pointerdown', e => { if (e.button || !free(e)) return; held = { id: e.pointerId, x: e.clientX, from: MOST * Math.atanh(max(-.98, min(.98, turn / MOST))) }; pull = held.from })
  addEventListener('pointermove', e => { if (held?.id !== e.pointerId) return; const d = e.clientX - held.x; if (abs(d) > 5 && !held.on) { held.on = true; root.classList.add('held') } if (!held.on) return; pull = held.from + d * (W < 700 ? .0062 : .0034); if (calm) { turn = MOST * tanh(pull / MOST); draw() } })
  const let_go = e => { if (held?.id !== e.pointerId) return; held = null; root.classList.remove('held'); if (calm) { turn = 0; draw() } }; for (const n of ['pointerup', 'pointercancel']) addEventListener(n, let_go)
  new ResizeObserver(measure).observe(root); solid.addEventListener('webglcontextrestored', () => { need = 3; anew = true; if (!live) requestAnimationFrame(draw) })
  return {
    pages, draw, get turn() { return turn },
    /** Other things on the table. Each page stands on the screen of its solid, at the size that screen has. */
    set(list) { way = null; turn = speed = 0; dress(list); for (const t of list) { t.shift = 0; t.leaves = false } keep(list); measure() },
    /** The same, but one sees them come: from the right (d 1) or from the left (-1), while the others leave. */
    swap(list, d, end) { if (calm || !live) { this.set(list); return end?.() } if (way) { const last = way.end; keep(things.filter(t => !t.leaves)); last?.() } dress(list); for (const t of things) t.leaves = true; for (const t of list) { t.leaves = false; t.shift = d * 1.15 } keep([...things, ...list]); way = { t: 0, d, end }; held = null; root.classList.remove('held') },
    wake(n = 2) { need = max(need, n); if (!live) draw() },
    pause() { live = false; cancelAnimationFrame(run); run = 0 },
    resume() { need = max(need, 2); if (calm) { live = false; return draw() } if (live) return; live = true; then = performance.now(); run ||= requestAnimationFrame(step) },
  }
}
/** Tells `on` whether `e` is seen, in a page that is itself in front. `fine`: what it shows goes round by itself; it stops as well when nobody has been there for a while, once `fine()` says that it may (rest.js): then `on` is told `true` after it. */
export const seen = (e, on, margin = '0px', fine) => { let near = false, was = null, still = false; const say = rests => { const v = near && !still && !document.hidden; if (v !== was) on(was = v, !!rests) }; if (fine) rest(v => { still = v; say(true) }, () => !near || fine()); new IntersectionObserver(l => { near = l.at(-1).isIntersecting; say() }, { rootMargin: margin }).observe(e); document.addEventListener('visibilitychange', () => say()) }

/** A thing that a finger turns around its middle, as a ring or a knob: gives how far, in radians. `on(d, first)`; the arrows are the caller's. */
export function twist(e, on, done) {
  let id = null, was = 0; const angle = v => { const r = e.getBoundingClientRect(); return Math.atan2(v.clientY - r.top - r.height / 2, v.clientX - r.left - r.width / 2) }
  e.addEventListener('pointerdown', v => { if (v.button) return; id = v.pointerId; e.setPointerCapture(id); was = angle(v); on(0, true); v.preventDefault(); e.focus({ preventScroll: true, focusVisible: false }) })
  e.addEventListener('pointermove', v => { if (id !== v.pointerId) return; const a = angle(v); let d = a - was; if (d > PI) d -= 2 * PI; if (d < -PI) d += 2 * PI; was = a; if (d) on(d, false) })
  for (const n of ['pointerup', 'pointercancel', 'lostpointercapture']) e.addEventListener(n, v => { if (id !== v.pointerId) return; id = null; done?.() })
}
/** A knob that is too small to turn around: one pulls it to the right or up. `on(d)` in pixels, `tap()` when it was only touched. */
export function pull(e, on, tap, done) {
  let id = null, x = 0, y = 0, far = 0
  e.addEventListener('pointerdown', v => { if (v.button) return; id = v.pointerId; e.setPointerCapture(id); [x, y, far] = [v.clientX, v.clientY, 0]; v.preventDefault(); e.focus({ preventScroll: true, focusVisible: false }) })
  e.addEventListener('pointermove', v => { if (id !== v.pointerId) return; const d = v.clientX - x - (v.clientY - y); [x, y] = [v.clientX, v.clientY]; far += abs(d); if (far > 4) on(d) })
  e.addEventListener('pointerup', v => { if (id !== v.pointerId) return; id = null; if (far <= 4) tap?.(); done?.() }); e.addEventListener('pointercancel', () => { id = null; done?.() })
}
export const near = (a, b, s, h) => a + (b - a) * (1 - exp(-h * s))
