// An old computer on a pond at night, with a living page on its screen. One uses the page there, where it is, and always sees the machine.
//
//   const pc = computer({ canvas, screen, place, lang })
//   pc.pause()  pc.resume()  pc.tape = 1
//
// `canvas` and `screen` (a frame, or any element) have the same positioned parent, `screen` under the canvas. The canvas takes no event: what is pressed
// on the glass is pressed in the page behind it. `place`, an empty element: where the machine stands, with its keyboard; the style of the page decides.
// Also: `lang` for the letters of the keys; `drawn`, a promise: the page has been drawn, the tube may warm up; `tape`, from 0 (none) to 1: the marks of an old video tape.
import { tan, sin, exp, min, max, abs, hypot, sqrt, mix, clamp, smooth, add, times, undo, at, along, frame } from './math.js'
import { scene } from './scene.js'
import { imprint, neutral } from './imprint.js'

const POINTS = 2.6e6 // the canvas never has more
const AWAY = 150, NEARER = .025 // how far one stands from the glass, in centimetres; how much nearer one comes while using the page
const FILL = .985 // a page that does not bend is a little smaller than the box of the picture

export function computer({ canvas, screen, place, lang = 'en', tape = 0, drawn = null }) {
  const stage = canvas.parentElement, calm = matchMedia('(prefers-reduced-motion: reduce)').matches
  let S = null, W = 1, H = 1, tall = false, view = null, stale = true // the renderer; the canvas; is it the upright machine; the camera; has the canvas the wrong size?
  let time = 40, last = 0, since = 0, due = 3, asked = 0, touched = 0, awake = true, seen = true
  let loaded = false, lit = false, warm = 0, over = false             // the tube warms up when the page is there; is the pointer in the screen?
  const on = (o, names, f, how) => names.split(' ').forEach(n => o.addEventListener(n, f, how))

  // ---- Where the machine is: as large as its place allows, whatever the window.
  let page = [4, 3]
  /** Where one stands: in front, a little to the right and higher than the middle of the picture. */
  const standing = () => { const C = at(S.SW, [0, 0, 0]), r = tall ? [5, 7] : [11, 4.6]; return { C, eye: [C[0] + r[0], C[1] + r[1], C[2] + AWAY] } }
  function measure() {
    const r = canvas.getBoundingClientRect(), b = place.getBoundingClientRect(); W = r.width || 1; H = r.height || 1
    const box = { x: b.left - r.left, y: b.top - r.top, w: b.width || W, h: b.height || H }, up = box.w / box.h < .82
    if (S && up !== tall) return again(up); tall = up; stale = true; due = max(due, 2); if (!S) return flat(box)
    // what must be seen, on the plane of the picture: the case, the keyboard, the front of the planks
    const { C, eye } = standing(), { face, picture } = S.M.measures, [, machine] = S.M.groups, see = (m, p) => { const q = at(m, p), k = AWAY / (eye[2] - q[2]); return [(q[0] - eye[0]) * k + eye[0] - C[0], (q[1] - eye[1]) * k + eye[1] - C[1]] }
    const P = [[-1, 1], [1, 1], [-1, 0], [1, 0]].flatMap(([x, y]) => [see(machine, [x * face.w / 2, y * face.h, 0]), see(machine, [x * face.w / 2, y * face.h, -13])]), front = see(S.M.deck.frame, [-6, S.M.deck.y - 1.9, S.M.deck.deep / 2])
    const xs = P.map(p => p[0]), top = max(...P.map(p => p[1])), wide = [min(...xs), max(...xs)]
    const scale = min(box.w / (wide[1] - wide[0]), box.h / (top - front[1])), cx = box.x + box.w / 2 - (wide[0] + wide[1]) / 2 * scale, cy = box.y + top * scale
    view = { C, eye, scale, cx, cy }; fit(picture)
  }
  /** The size of the page: that of the picture, but never so narrow that a site would think it is on a phone when it is not. */
  function fit(p) { const w = Math.round(tall ? max(360, p.w * view.scale) : clamp(p.w * view.scale, 900, 1180)); page = [w, Math.round(w * p.h / p.w)]; screen.style.width = page[0] + 'px'; screen.style.height = page[1] + 'px' }
  /** Without WebGL 2 the page stands in a plain frame. */
  function flat(b) { const w = min(b.w, b.h * 1.6), l = max(900, w); if (!b.w) return; Object.assign(screen.style, tall ? { width: b.w + 'px', height: b.h + 'px', transform: `translate(${b.x}px,${b.y}px)` } : { width: l + 'px', height: l / 1.6 + 'px', transform: `translate(${b.x + (b.w - w) / 2}px,${b.y}px) scale(${w / l})` }) }
  /** The other machine, when a phone is turned: everything is made again. */
  function again(up) { tall = up; const lose = S.g.getExtension('WEBGL_lose_context'); S = null; stage.classList.remove('ready'); since = 0; if (lose) { lose.loseContext(); setTimeout(() => lose.restoreContext(), 60) } }

  // ---- The camera. It looks straight ahead and its lens is shifted, so that the picture stays where it is while one moves a little around it.
  function camera() {
    const { C, scale, cx, cy } = view, d = AWAY * (1 - NEARER * drift.z), eye = [view.eye[0] + drift.x * 5, view.eye[1] + drift.y * 2, C[2] + d], f = scale * AWAY, k = f / d
    return { view: frame([1, 0, 0], [0, 1, 0], [0, 0, 1], eye), eye, fov: 2 * Math.atan(H / 2 / f), shift: [2 * cx / W - 1 - 2 * k * (C[0] - eye[0]) / W, 1 - 2 * cy / H - 2 * k * (C[1] - eye[1]) / H], focus: d, k }
  }
  /** Puts the page behind the glass, by the same matrices as the solids. */
  function hang(c) {
    const f = H / 2 / tan(c.fov / 2), [w, h] = page, p = S.M.measures.picture, rw = p.w / 2 * FILL, rh = p.h / 2 * FILL, lens = [f, 0, 0, 0, 0, -f, 0, 0, -W / 2 * (1 + c.shift[0]), -H / 2 * (1 - c.shift[1]), 0, -1, 0, 0, 0, 0]
    const m = times(times(lens, undo(c.view)), times(S.SW, [2 * rw / w, 0, 0, 0, 0, -2 * rh / h, 0, 0, 0, 0, 1, 0, -rw, rh, 0, 1])).map((v, i, m) => v / m[15])
    m[2] = m[6] = m[8] = m[9] = m[11] = m[14] = 0; m[10] = 1; const css = `matrix3d(${m.map(v => +v.toFixed(9)).join()})`; if (css !== hang.css) screen.style.transform = hang.css = css
  }

  // ---- The rough picture of the page, for the light: made in slices, soon after something happens in the page, and now and then. The light goes to it softly.
  const paper = neutral(document.createElement('canvas')), shown = neutral(document.createElement('canvas')), slice = { until: 0, still: true }; let work = null, next = 0, fade = 0, looks = []
  function soon(...ms) { const now = performance.now(); looks = [...new Set([...looks, ...ms.map(m => Math.round((now + m) / 60) * 60)])].sort((a, b) => a - b).slice(0, 4) }
  function look(until) {
    if (!work) { const h = Math.round(512 * page[1] / page[0]); if (paper.height !== h) { paper.height = shown.height = h; neutral(paper); neutral(shown); paper.height = shown.height = h } }
    work ||= imprint(screen, paper, ...page, slice); slice.until = until; let r; try { r = work.next() } catch { r = { done: true } } if (!r.done) return
    work = null; next = performance.now() + 4000; fade = calm || warm < .05 ? 1 : 9
  }
  function light() { if (!fade) return; const x = shown.getContext('2d'); x.globalAlpha = 1 / fade--; x.drawImage(paper, 0, 0); x.globalAlpha = 1; S.picture(shown); due = max(due, 2) }

  // ---- One picture after the other, while something moves: sixty a second at most, and thirty when nobody touches anything.
  const drift = { x: 0, y: 0, z: 0, tx: 0, ty: 0 }, rings = new Float32Array(32), keys = []; let ring = 0
  const used = () => over || document.activeElement === screen
  function ask() { if (!asked && awake && seen) asked = requestAnimationFrame(tick) }
  function tick(now) {
    asked = 0; if (!S || !view) return; const late = now - last, lively = warm < 1 || fade || now - touched < 1200 || keys.some(k => k.v > .01); if (late < (lively ? 10 : 27) && !stale) return ask()
    const dt = clamp(late / 1000, .001, .1), inUse = used(); last = now
    if (!since) stage.classList.add('ready'); since += dt; if (!calm) time += dt; if (!lit && since > (calm ? 0 : .7) && (loaded || since > 5)) lit = true
    if (looks.length && now >= looks[0] && !work) { looks.shift(); next = now } if (loaded && (work || now >= next)) look(performance.now() + 2.5); light()
    if (lit) warm = calm ? 1 : min(1, warm + dt / 1.5)
    if (!calm) { const k = 1 - exp(-dt * 2.4); drift.x = mix(drift.x, inUse ? 0 : drift.tx, k); drift.y = mix(drift.y, inUse ? 0 : drift.ty, k); drift.z = mix(drift.z, +inUse, k) }
    for (const k of keys) k.v = calm ? +k.down : mix(k.v, +k.down, 1 - exp(-dt * (k.down ? 42 : 16)))
    if (stale) { sharpen(); stale = false }
    const c = camera(), a = time * 7.3, shake = calm ? 1 : 1 + .010 * sin(a) + .008 * sin(a * 2.7 + 1) + .006 * sin(a * 6.1); hang(c); screen.style.visibility = lit ? '' : 'hidden'
    const cut = tape && lit ? smooth(1, .2, warm) * .8 : 0, glow = lit ? smooth(0, .75, warm) * shake : 0
    const more = S.draw({ ...c, tape: tape * (calm ? .8 : 1), cut, fill: FILL, glow, time, live: calm ? 0 : 1, pxy: S.M.measures.picture.h * c.k * S.size[2], rings, lensing: .9, led: lit || calm || time * 3 % 1 < .5 ? 1 : .15, pressed: keys })
    pace(late - (lively ? 0 : 16)); due = more ? 2 : due - 1; if (!calm || due > 0 || !lit || work || looks.length || now < 4000) ask()
  }
  /** The size of the canvas. When pictures come late it gets fewer points; if that changed nothing, it gets them back. */
  let ratio = 1, sum = 0, count = 0, was = 0
  function sharpen() { const k = min(devicePixelRatio || 1, 2, sqrt(POINTS / (W * H))) * ratio, [w, h] = S.size; if (abs(w - W * k) > 1 || abs(h - H * k) > 1) S.resize(W, H, k) }
  function pace(late) {
    if (late > 200 || S.baking || was < 0) return; sum += late; if (++count < 45) return; const mean = sum / count; sum = count = 0
    if (was && mean > was * .92) { ratio /= .8; was = -1; stale = true } else if (mean > 24 && ratio > .5 && !(S.cost && S.cost < 12)) { was = mean; ratio *= .8; stale = true } else was = 0
  }

  // ---- The hand. On the glass everything belongs to the page; around it the pointer moves the view a little and leaves rings on the water.
  /** The point of the water under the pointer, or nothing. */
  function water(e) {
    const r = canvas.getBoundingClientRect(), c = camera(), f = tan(c.fov / 2), d = along(c.view, [((e.clientX - r.left) / W * 2 - 1 - c.shift[0]) * f * W / H, (1 - (e.clientY - r.top) / H * 2 - c.shift[1]) * f, -1]); if (d[1] > -.01) return null
    const o = at(S.SC, c.eye), l = along(S.SC, d), t = -o[2] / l[2], { face, picture } = S.M.measures; if (abs(o[0] + l[0] * t) < face.w / 2 && abs(o[1] + l[1] * t - (face.h / 2 - picture.y)) < face.h / 2) return null
    const D = S.M.deck, p = at(undo(D.frame), add(c.eye, d, (D.y - c.eye[1]) / d[1])); if (abs(p[0]) < D.w / 2 + 2 && abs(p[2]) < D.deep / 2 + 2) return null
    const k = -c.eye[1] / d[1]; return k < 900 ? add(c.eye, d, k) : null
  }
  function drop(p, strength) { rings.set([p[0], p[2], time, strength], ring * 4); ring = (ring + 1) % 8 }
  let trail = [0, 0, 0]; const busy = e => e.target.closest?.('a,button,input,select,textarea,summary')
  on(stage, 'pointermove', e => {
    touched = performance.now(); if (!S || !view || calm || e.pointerType !== 'mouse') return; const r = stage.getBoundingClientRect(); drift.tx = clamp((e.clientX - r.left) / W * 2 - 1, -1, 1); drift.ty = clamp(1 - e.clientY / innerHeight * 2, -1, 1)
    if (busy(e) || hypot(e.clientX - trail[0], e.clientY - trail[1]) < 34 || time - trail[2] < .16) return; const p = water(e); if (p) { drop(p, .45); trail = [e.clientX, e.clientY, time] }
  })
  on(stage, 'pointerleave', () => { drift.tx = drift.ty = 0 })
  on(stage, 'pointerdown', e => { touched = performance.now(); const p = S && view && !calm && !busy(e) && water(e); if (p) drop(p, 1) })
  on(screen, 'pointerenter', () => { over = true; touched = performance.now() }); on(screen, 'pointerleave', () => { over = false; touched = performance.now() })

  // ---- The keys: what one presses goes down on the machine too, in the page of the screen and in the frames of it.
  function press(code, down) {
    const i = S ? S.key(code) : -1; if (i < 0) return; let k = keys.find(k => k.i === i); if (!k) { if (!down) return; k = keys.length < 4 ? keys[keys.push({}) - 1] : keys.reduce((a, b) => (b.v < a.v ? b : a)); k.i = i; k.v = 0 }
    k.down = down; touched = performance.now(); due = max(due, 2); ask()
  }
  const up = () => keys.forEach(k => { k.down = false }), heard = new WeakSet()
  /** What happens in a page of the same origin is heard, never stopped: its keys, and what may have changed its light. */
  function listen(win) {
    try { if (!win || !win.document || heard.has(win.document)) return } catch { return } const doc = win.document; heard.add(doc)
    on(win, 'keydown', e => { press(e.code, true); soon(160, 700) }, true); on(win, 'keyup', e => press(e.code, false), true); on(win, 'blur', up)
    on(doc, 'pointerdown pointerup', () => { touched = performance.now(); soon(120, 500, 1200, 2400) }, true); on(doc, 'scroll', () => soon(200, 600), { capture: true, passive: true }); on(doc, 'pointermove', () => { touched = performance.now() }, { capture: true, passive: true })
    const each = () => doc.querySelectorAll('iframe').forEach(f => listen(f.contentWindow)); each(); on(doc, 'load', e => { if (e.target.localName === 'iframe') { each(); soon(80, 500, 1500, 3000) } }, true); new win.MutationObserver(each).observe(doc, { childList: true, subtree: true })
  }
  on(window, 'keydown', e => press(e.code, true)); on(window, 'keyup', e => press(e.code, false)); on(window, 'blur', up)

  // ---- It begins: the night, the dark machine; then the tube warms up.
  Object.assign(screen.style, { position: 'absolute', left: 0, top: 0, transformOrigin: '0 0', border: 0, visibility: 'hidden' }); canvas.style.pointerEvents = 'none'
  const arrived = () => { loaded = true; next = 0; soon(500, 1500, 3000); listen(screen.contentWindow); ask() }, there = () => { try { return screen.contentDocument.readyState === 'complete' && screen.contentDocument.URL !== 'about:blank' } catch { return false } }
  if (drawn) drawn.then(arrived); else if (screen.localName !== 'iframe') arrived(); else { on(screen, 'load', arrived); if (there()) arrived() }
  { const b = place.getBoundingClientRect(); tall = b.width / b.height < .82 }
  const start = () => scene(canvas, { lang, tall }).catch(e => { console.warn(e); return null }).then(s => { S = s; stage.classList.toggle('flat', !S); measure(); if (S) { S.picture(shown); next = 0; stale = true; due = 3; last = performance.now(); ask() } else screen.style.visibility = ''; return !!S })
  on(canvas, 'webglcontextlost', e => { e.preventDefault(); S = null }); on(canvas, 'webglcontextrestored', start)
  const wake = () => { last = performance.now(); ask() }, sizes = new ResizeObserver(() => { measure(); ask() }); sizes.observe(canvas); sizes.observe(place)
  new IntersectionObserver(([e]) => { seen = e.isIntersecting; wake() }).observe(canvas); on(document, 'visibilitychange', () => { if (!document.hidden) wake() })
  return { ready: start(), pause() { awake = false; cancelAnimationFrame(asked); asked = 0 }, resume() { awake = true; wake() }, get tape() { return tape }, set tape(v) { tape = clamp(+v); due = max(due, 2); wake() }, get warm() { return warm }, get cost() { return S ? S.cost : 0 }, get view() { return view && { ...view, page, tall, near: drift.z } } }
}
