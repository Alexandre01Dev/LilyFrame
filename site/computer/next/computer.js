// An old computer on a pond at night, with a living page on its tube. One goes into the screen; the page is then an ordinary page.
//
//   const pc = computer({ canvas, screen, words, onIn, onOut })
//   pc.enter()  pc.leave()  pc.inside  pc.pause()  pc.resume()
//
// `screen` (a frame, or any element) lies under the canvas, exactly behind the glass; `words` fade while one goes in.
// Also: `onGo(to)` when one starts, 1 inwards, 0 back; `keeps(event)` says that the page needs this Escape for itself; `lang` for the keys;
// `drawn`, a promise: the page on the screen has been drawn, the tube may warm up; `pc.lean(true)` while the pointer rests on what leads in; `tape` from 0 (none) to 1: the marks of an old video tape, also `pc.tape = 1`.
import { PI, tan, sin, cos, exp, log, min, max, abs, hypot, sqrt, mix, clamp, smooth, add, mix3, dot, cross, unit, length, times, undo, at, along, frame } from './math.js'
import { PICTURE } from './model.js'
import { scene } from './scene.js'
import { imprint, neutral } from './imprint.js'

const FLIGHT = 1.55, PAUSE = .1 // seconds, from far away to the glass; and before one leaves
const POINTS = 2.4e6 // the canvas never has more
const NEAR = 15 * PI / 180 // half the angle of the lens, once at the glass

/** Where one stands far away, for a window `a` times as wide as it is high. A tall window has the machine above and the words below. */
export const standing = a => {
  if (a < .95) return { fov: 2 * Math.atan(max(33 / a, 54) / 190), away: 190, height: 34, look: [-2, 18, 2], shift: [.07, .42] }
  const narrow = clamp(1.6 / a, 1, 1.35)
  return { fov: 26 * PI / 180 * narrow, away: 156, height: 30, look: [1, 18, 2], shift: [mix(.19, .27, smooth(1.2, 1.8, a)) * (narrow > 1 ? .9 : 1), .09] }
}

/** The bulge of the tube: a filter bends the page exactly as the glass shader cuts its outline (`bent` in glsl.js), then softens it by as much as it is made smaller, which a browser does not do by itself. Only Chromium does this on the card, for a page that lives; elsewhere the page stays flat behind the same curved outline. */
const SLANT = [.05, -.014], BENDS = 'userAgentData' in navigator
export function bulge(el) {
  if (!BENDS) return { fit() {}, set() {} }
  const NS = 'http://www.w3.org/2000/svg', put = (up, name, o) => { const n = document.createElementNS(NS, name); for (const k in o) n.setAttribute(k, o[k]); up.append(n); return n }
  const id = 'bulge-' + document.querySelectorAll('filter').length, f = put(put(document.body, 'svg', { width: 0, height: 0, 'aria-hidden': true, style: 'position:absolute' }), 'filter', { id, x: 0, y: 0, width: 1, height: 1, 'color-interpolation-filters': 'sRGB' })
  const map = put(f, 'feImage', { x: 0, y: 0, preserveAspectRatio: 'none', result: 'map' }), move = put(f, 'feDisplacementMap', { in: 'SourceGraphic', in2: 'map', xChannelSelector: 'R', yChannelSelector: 'G' }), soft = put(f, 'feGaussianBlur', {})
  const c = document.createElement('canvas'), w = c.width = 128, h = c.height = 96, x = c.getContext('2d'), d = x.createImageData(w, h); let span = 0, on = false
  return {
    /** For a page laid out in `W` x `H`: how far each of its points moves, as a picture. */
    fit(W, H) {
      span = hypot(W, H) * .13
      for (let j = 0, i = 0; j < h; j++) for (let q = 0; q < w; q++, i += 4) {
        const u = (q + .5) / w * 2 - 1, v = 1 - (j + .5) / h * 2, r = u * u * .62 + v * v * .38
        d.data[i] = 127.5 + (u * v * v * .045 - SLANT[0] * (r - .62)) * W / 2 / span * 255; d.data[i + 1] = 127.5 - (v * u * u * .06 - SLANT[1] * (r - .38)) * H / 2 / span * 255; d.data[i + 3] = 255
      }
      x.putImageData(d, 0, 0); map.setAttribute('href', c.toDataURL()); map.setAttribute('width', W); map.setAttribute('height', H)
    },
    /** `k`: from 0, flat, to 1. `scale`: how large the page is shown. */
    set(k, scale) {
      const yes = k > 0; if (yes !== on) { on = yes; el.style.filter = on ? `url(#${id})` : '' }
      if (on) { move.setAttribute('scale', (span * k).toFixed(2)); soft.setAttribute('stdDeviation', (.34 * sqrt(max(0, 1 / scale ** 2 - 1)) / (devicePixelRatio || 1)).toFixed(2)) }
    },
  }
}

export function computer({ canvas, screen, words = null, onIn = () => {}, onOut = () => {}, onGo = () => {}, lang = 'en', tape = 0, drawn = null, keeps = e => e.defaultPrevented }) {
  const stage = canvas.parentElement, calm = matchMedia('(prefers-reduced-motion: reduce)').matches
  let S = null, W = 1, H = 1, view = null, stale = true           // the renderer; the window; the camera far away; is the canvas of the wrong size?
  let u = 0, speed = 0, plan = null, goal = 0, inside = false     // the way in: 0 far away, 1 inside
  let time = 40, last = 0, since = 0, due = 3, asked = 0, touched = 0, awake = true, seen = true
  let loaded = false, lit = false, warm = 0, wide = false, cutAt = -9 // the tube warms up when the page is there; it changes its format before the way in
  const on = (o, names, f, how) => names.split(' ').forEach(n => o.addEventListener(n, f, how))

  // ---- The window, and the page in it.
  const bend = bulge(screen); let page = [4, 3]
  function measure() {
    W = canvas.clientWidth || innerWidth; H = canvas.clientHeight || innerHeight; view = standing(W / H)
    stale = true; due = max(due, 2); fit(); if (!S) flat()
  }
  /** The size of the page: 4:3 on the far tube, the whole window once inside. */
  function fit() { const h = W / H < .95 ? 480 : max(600, H); page = wide ? [W, H] : [Math.round(h * 4 / 3), h]; screen.style.width = page[0] + 'px'; screen.style.height = page[1] + 'px'; bend.fit(...page) }
  /** Without WebGL 2 the page stands in a plain frame beside the words; one goes in all the same. */
  function flat() { bend.set(0); const tall = W / H < .95, w = tall ? W - 40 : min(W * .48, H * .95); screen.style.transform = u ? 'none' : `translate(${tall ? 20 : W * .95 - w}px,${tall ? 90 : (H - w * .75) / 2}px) scale(${w / page[0]})`; if (words) words.style.visibility = u ? 'hidden' : '' }

  // ---- The camera on its way: it turns to face the glass early, comes nearer by equal ratios, and ends where the page is exactly as large as the window.
  function camera() {
    const a = W / H, hw = PICTURE.w / 2, hh = PICTURE.h / 2, end = a > hw / hh ? [hw, hw / a] : [hh * a, hh], m = smooth(.015, .17, u), k = smooth(0, .8, u)
    const C = at(S.SW, [0, 0, 0]), N = along(S.SW, [0, 0, 1]), UP = along(S.SW, [0, 1, 0]), L = view.look, fov = mix(view.fov, NEAR * 2, smooth(0, 1, u)), sway = (1 - u) ** 2, away = view.away * (1 - .035 * drift.z * sway), ax = drift.x * .034 * sway
    const far = add([L[0] + sin(ax) * away, view.height + drift.y * .016 * sway * away, L[2] + cos(ax) * away], C, -1)
    const eye = add(C, unit(mix3(unit(far), N, smooth(0, .92, u))), exp(mix(log(length(far)), log(end[1] / tan(NEAR)), u)))
    const Z = unit(add(eye, mix3(L, C, k), -1)), X = unit(cross(unit(mix3([0, 1, 0], UP, k)), Z)), Y = cross(Z, X)
    return { view: frame(X, Y, Z, eye), eye, fov, shift: view.shift.map(s => s * (1 - k)), rect: [0, 0, mix(hw, end[0], m), mix(hh, end[1], m)], focus: max(8, dot(add(eye, C, -1), Z)) }
  }
  /** Puts the page behind the glass, by the same matrices as the solids. Inside, it has no transformation at all. */
  function hang(c) {
    if (u === 1) { bend.set(0); return void (screen.style.transform = 'none') }
    c.bend = [...SLANT, 1 - smooth(.15, .8, u)]; bend.set(c.bend[2], c.rect[2] * H / tan(c.fov / 2) / c.focus / page[0])
    const f = 1 / tan(c.fov / 2), [w, h] = page, [, , rw, rh] = c.rect, lens = [f * H / 2, 0, 0, 0, 0, -f * H / 2, 0, 0, -W / 2 * (1 + c.shift[0]), -H / 2 * (1 - c.shift[1]), 0, -1, 0, 0, 0, 0]
    const m = times(times(lens, undo(c.view)), times(S.SW, [2 * rw / w, 0, 0, 0, 0, -2 * rh / h, 0, 0, 0, 0, 1, 0, -rw, rh, 0, 1])).map((v, i, m) => v / m[15])
    m[2] = m[6] = m[8] = m[9] = m[11] = m[14] = 0; m[10] = 1; screen.style.transform = `matrix3d(${m.map(v => +v.toFixed(9)).join()})`
  }

  // ---- Going in, stepping back: a path of least jerk, from wherever one is and at the speed one has. It can be turned round at any moment.
  function go(to) {
    if (goal === to) return; goal = to; if (to) { lit = true; format(true) } if (inside) out(); drift.tz = 0; onGo(to)
    if (calm || !S) { u = to; speed = 0; plan = null; settle(); if (!S) flat(); due = 2; return ask() }
    plan = { t: u ? 0 : -PAUSE, T: FLIGHT * mix(.42, 1, abs(to - u)), from: u, v: speed, to }; ask()
  }
  function fly(dt) {
    if (!plan || (plan.t = min(plan.T, plan.t + dt)) <= 0) return; const { T, from, to } = plan, s = plan.t / T, D = to - from, v = plan.v * T
    const next = clamp(from + v * s + s ** 3 * (10 * D - 6 * v + s * (8 * v - 15 * D + s * (6 * D - 3 * v)))); speed = (next - u) / dt; u = next
    if (plan.t >= T) { u = to; speed = 0; plan = null; settle() }
  }
  /** The page is laid out again only while the camera is at rest, before the way in and after the way back: the lamp sinks for a moment, as when a tube changes its format. */
  function format(yes) { if (yes === wide) return; wide = yes; fit(); cutAt = time; fresh = false; later(90) }
  function settle() {
    if (u === 1) { inside = true; canvas.style.pointerEvents = 'none'; screen.style.visibility = ''; screen.inert = false; screen.removeAttribute('aria-hidden'); listen(screen.contentWindow); (screen.contentWindow || screen).focus({ preventScroll: true }); onIn() }
    else { format(false); made = 3; later(300); onOut() }
  }
  function out() {
    inside = false; canvas.style.pointerEvents = ''; screen.inert = true; screen.setAttribute('aria-hidden', 'true'); if (document.activeElement === screen) screen.blur(); window.focus()
    if (S) { work = null; look(performance.now() + 60) } // (the lamp takes the colours of what is on the page now)
  }

  // ---- The rough picture of the page, for the light. Made in slices; again after a change of format, and now and then while one is far away.
  const paper = neutral(document.createElement('canvas')), slice = { until: 0, still: true }; let work = null, next = 0, made = 0, fresh = false, ghost = 0 // (fresh: it is the page as it is laid out now)
  function later(ms) { next = performance.now() + ms; work = null }
  function look(until) {
    work ||= imprint(screen, paper, ...page, slice); slice.until = until; slice.still = goal === u; let r; try { r = work.next() } catch { r = { done: true, value: false } } if (!r.done) return
    work = null; fresh = !!r.value; next = performance.now() + (++made < 5 ? 700 : 9000); S.picture(paper); due = max(due, 2)
  }

  // ---- One picture after the other, while something moves: sixty a second at most, and thirty when nobody touches anything.
  const drift = { x: 0, y: 0, z: 0, tx: 0, ty: 0, tz: 0 }, rings = new Float32Array(32), keys = []; let ring = 0
  function ask() { if (!asked && awake && seen) asked = requestAnimationFrame(tick) }
  function tick(now) {
    asked = 0; if (!S) return; const late = now - last, lively = plan || warm < 1 || now - touched < 1200; if (late < (lively ? 10 : 27) && !stale) return ask()
    const dt = clamp(late / 1000, .001, .1); last = now
    if (!since) stage.classList.add('ready'); since += dt; if (!calm) time += dt; if (!lit && since > (calm ? 0 : .9) && (loaded || since > 5)) lit = true
    fly(dt); if (loaded && !inside && (work || now >= next) && !(goal && (u > .8 || (u > .3 && fresh)))) look(performance.now() + 2.5)
    if (lit) warm = calm ? 1 : min(1, warm + dt / 1.5); ghost = fresh ? mix(ghost, 1, 1 - exp(-dt * 6)) : 0
    for (const q of ['x', 'y']) drift[q] = mix(drift[q], drift['t' + q] + (calm ? 0 : .22 * sin(time * (q === 'x' ? .21 : .17))), 1 - exp(-dt * 2.2))
    drift.z = mix(drift.z, calm ? 0 : drift.tz, 1 - exp(-dt * 3.2)); for (const k of keys) k.v = calm ? +k.down : mix(k.v, +k.down, 1 - exp(-dt * (k.down ? 42 : 16)))
    if (stale) { sharpen(); stale = false }
    const c = camera(), near = smooth(.45, 1, u), a = time * 7.3, shake = calm ? 1 : 1 + .012 * sin(a) + .010 * sin(a * 2.7 + 1) + .008 * sin(a * 6.1); hang(c); screen.style.visibility = lit ? '' : 'hidden'
    const change = time - cutAt < 2 && !calm ? exp((cutAt - time) * 7.5) : 0, cut = tape ? max(change, lit ? smooth(1, .2, warm) * .8 : 0) : 0, glow = near === 1 ? 1 : lit ? smooth(0, .75, warm) * shake * (tape ? 1 : 1 - .75 * change) : 0
    const more = S.draw({ ...c, near, tape: tape * (calm ? .8 : 1) * (1 - near), ghost, cut, glow, time, live: calm ? 0 : 1, rect: [...c.rect, c.rect[3] * H / tan(c.fov / 2) / c.focus], rings, lensing: 1.5 * (1 - near), led: lit || calm || time * 3 % 1 < .5 ? 1 : .15, pressed: keys })
    if (words) { const f = smooth(0, .24, u); words.style.opacity = 1 - f; words.style.transform = f ? `translate3d(${-70 * f}px,0,0)` : ''; words.style.visibility = f === 1 ? 'hidden' : ''; words.inert = u > .2 }
    pace(late - (lively ? 0 : 16)); due = more ? 2 : due - 1
    if (inside) { if (due > 0) ask(); else { S.rest(); stale = true } } else if (!calm || due > 0 || !lit || made < 3) ask() // (inside nothing moves any more: the scene stops and gives its memory back)
  }
  /** The size of the canvas. When pictures come late it gets fewer points; if that changed nothing, it gets them back. */
  let ratio = 1, sum = 0, count = 0, was = 0
  function sharpen() { const k = min(devicePixelRatio || 1, 2, sqrt(POINTS / (W * H))) * ratio, [w, h] = S.size; if (abs(w - W * k) > 1 || abs(h - H * k) > 1) S.resize(W, H, k) }
  function pace(late) {
    if (late > 200 || S.baking || was < 0) return; sum += late; if (++count < 45) return; const mean = sum / count; sum = count = 0
    if (was && mean > was * .92) { ratio /= .8; was = -1; stale = true } else if (mean > 24 && ratio > .5 && !(S.cost && S.cost < 12)) { was = mean; ratio *= .8; stale = true } else was = 0
  }

  // ---- The hand, the wheel, the keys. Far away the page takes none of them; inside it has them all.
  /** What lies under the pointer: 'glass', 'machine', or a point of the water; null elsewhere. */
  function under(e) {
    const r = canvas.getBoundingClientRect(), c = camera(), f = tan(c.fov / 2), d = along(c.view, [((e.clientX - r.left) / W * 2 - 1 - c.shift[0]) * f * W / H, (1 - (e.clientY - r.top) / H * 2 - c.shift[1]) * f, -1])
    const o = at(S.SC, c.eye), l = along(S.SC, d), t = -o[2] / l[2], x = o[0] + l[0] * t, y = o[1] + l[1] * t; if (t > 0 && abs(x) < 12.4 && abs(y) < 9.4) return 'glass'; if (t > 0 && abs(x) < 19 && y > -21 && y < 14) return 'machine'
    if (d[1] > -.01) return null; const D = S.M.deck, q = undo(D.frame), p = at(q, add(c.eye, d, (D.y - c.eye[1]) / d[1])); if (abs(p[0]) < D.w / 2 + 2 && abs(p[2]) < D.deep / 2 + 2) return null
    const k = -c.eye[1] / d[1]; return k < 900 ? add(c.eye, d, k) : null
  }
  function drop(p, strength) { rings.set([p[0], p[2], time, strength], ring * 4); ring = (ring + 1) % 8 }
  let trail = [0, 0, 0], from = null
  on(stage, 'pointermove pointerdown', () => { touched = performance.now() })
  on(stage, 'pointermove', e => {
    if (!S || u > .5) return; if (e.pointerType === 'mouse') { const r = canvas.getBoundingClientRect(); drift.tx = clamp((e.clientX - r.left) / W * 2 - 1, -1, 1); drift.ty = clamp(1 - (e.clientY - r.top) / H * 2, -1, 1) }
    if (e.target !== canvas) return; const p = under(e); canvas.style.cursor = p === 'glass' ? 'pointer' : ''; lean(p === 'glass')
    if (!calm && Array.isArray(p) && hypot(e.clientX - trail[0], e.clientY - trail[1]) > 34 && time - trail[2] > .16) { drop(p, .45); trail = [e.clientX, e.clientY, time] }
  })
  on(stage, 'pointerleave', () => { drift.tx = drift.ty = drift.tz = 0 })
  /** One leans towards the machine before going in: while the pointer rests on the glass, or on the button that leads there. */
  function lean(yes) { drift.tz = +yes }
  on(canvas, 'pointerdown', e => { from = [e.clientX, e.clientY]; const p = S && !calm && under(e); if (Array.isArray(p)) drop(p, 1) })
  on(canvas, 'click', e => { const r = screen.getBoundingClientRect(); if (S ? under(e) === 'glass' : e.clientX > r.left && e.clientX < r.right && e.clientY > r.top && e.clientY < r.bottom) go(1) })
  on(canvas, 'pointerup', e => { if (from && e.pointerType !== 'mouse' && from[1] - e.clientY > max(46, abs(from[0] - e.clientX))) go(1); from = null })
  let pull = 0, rest = 0 // (the wheel, added up; a pause empties it)
  on(stage, 'wheel', e => { if (inside) return; e.preventDefault(); if (e.timeStamp - rest > 260) pull = 0; rest = e.timeStamp; pull += e.deltaY; if (pull > 50 && !goal && !plan) { pull = 0; go(1) } else if (pull < -80 && goal) { pull = 0; go(0) } }, { passive: false })
  const busy = e => e.target.closest?.('a,button,input,select,textarea,summary,[contenteditable]')
  on(window, 'keydown', e => {
    if (e.defaultPrevented || e.metaKey || e.ctrlKey || e.altKey) return; if (e.key === 'Escape' && goal) { e.preventDefault(); return go(0) }
    if (inside) return; press(e.code, true); if (e.key === 'PageDown' || (/^(Enter|ArrowDown)$/.test(e.key) && !busy(e))) { e.preventDefault(); go(1) }
  })
  on(window, 'keyup', e => press(e.code, false)); on(window, 'blur', () => keys.forEach(k => { k.down = false }))
  /** The key one presses goes down on the machine too. */
  function press(code, down) {
    const i = S ? S.key(code) : -1; if (i < 0) return; let k = keys.find(k => k.i === i); if (!k) { if (!down) return; k = keys.length < 4 ? keys[keys.push({}) - 1] : keys.reduce((a, b) => (b.v < a.v ? b : a)); k.i = i; k.v = 0 }
    k.down = down; touched = performance.now(); due = max(due, 2); ask()
  }
  /** Escape, pressed in the page or in a frame of it: the page has it first, then one steps back. */
  const heard = new WeakSet()
  function listen(win) {
    try { if (!win || !win.document || heard.has(win.document)) return } catch { return } heard.add(win.document)
    win.addEventListener('keydown', e => { if (e.key === 'Escape' && inside && !keeps(e)) setTimeout(() => { if (inside && !e.defaultPrevented) go(0) }) }, true)
    const each = () => win.document.querySelectorAll('iframe').forEach(f => listen(f.contentWindow)); each(); win.document.addEventListener('load', e => { if (e.target.localName === 'iframe') each() }, true)
  }

  // ---- It begins: the night, the dark machine; then the tube warms up.
  Object.assign(screen.style, { position: 'absolute', left: 0, top: 0, transformOrigin: '0 0', border: 0, visibility: 'hidden' }); screen.inert = true; screen.setAttribute('aria-hidden', 'true'); measure()
  const arrived = () => { loaded = true; made = 0; later(150); if (inside) listen(screen.contentWindow); ask() }, there = () => { try { return screen.contentDocument.readyState === 'complete' && screen.contentDocument.URL !== 'about:blank' } catch { return false } }
  if (drawn) drawn.then(arrived); else if (screen.localName !== 'iframe') arrived(); else { on(screen, 'load', arrived); if (there()) arrived() }
  const start = () => scene(canvas, { lang }).catch(e => { console.warn(e); return null }).then(s => { S = s; stage.classList.toggle('flat', !S); if (S) { S.picture(paper); made = 0; later(0); stale = true; due = 3; last = performance.now(); ask() } else { screen.style.visibility = ''; flat() } return !!S })
  on(canvas, 'webglcontextlost', e => { e.preventDefault(); S = null }); on(canvas, 'webglcontextrestored', start)
  const wake = () => { last = performance.now(); ask() }; new ResizeObserver(() => { measure(); ask() }).observe(canvas); new IntersectionObserver(([e]) => { seen = e.isIntersecting; wake() }).observe(canvas); on(document, 'visibilitychange', () => { if (!document.hidden) wake() })
  return { enter: () => go(1), leave: () => go(0), lean, ready: start(), pause() { awake = false; cancelAnimationFrame(asked); asked = 0 }, resume() { awake = true; wake() }, get inside() { return inside }, get tape() { return tape }, set tape(v) { tape = clamp(+v); due = max(due, 2); wake() }, get way() { return u }, get warm() { return warm }, get cost() { return S ? S.cost : 0 } }
}
