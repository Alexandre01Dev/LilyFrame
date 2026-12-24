// An old computer on a pond at night, with a living page on its screen. One uses the page there, where it is, and always sees the machine.
//
//   const pc = computer({ canvas, screen, place, lang })
//   pc.pause()  pc.resume()  pc.tape = 1
//
// `canvas` and `screen` have the same positioned parent, `screen` under the canvas; `screen` holds the page: a frame, or anything else. The canvas takes no event:
// what is pressed on the glass is pressed in the page behind it. `place`, an empty element: where the machine stands, with its keyboard; the style of the page decides.
// Also: `lang` for the letters of the keys; `drawn`, a promise: the page has been drawn, the tube may warm up; `tape`, from 0 (none) to 1: the marks of an old video tape.
import { tan, sin, exp, min, max, abs, sign, hypot, sqrt, mix, clamp, smooth, add, times, undo, at, along, frame } from './math.js'
import { scene } from './scene.js'
import { imprint } from './imprint.js'
import { bend, bends } from './bend.js'

const FINE = self === top ? 7e6 : 1.5e6, QUICK = self === top ? 2.2e6 : 1e6, DOTS = 5.2e6 // the canvas never has more dots; nor has the machine while the camera moves; nor the page, drawn fine enough to bend
const AWAY = 150 // how far one stands from the glass, in centimetres: always the same, nothing comes nearer
const FLAT = [.968, .985] // a page that does not bend is a little smaller than the box of the picture, or the corners of the glass would hide its first tab; less so on the upright machine
const least = tall => (tall ? 390 : innerWidth < 1200 ? 720 : clamp(innerWidth * .6, 800, 880)), ROOMY = 1.12 // a page is never narrower than that (just under 800, sites that go by 768 have a bar for a large window and no room for it); it has a little more room than its place in the window, so more of a site is seen

export function computer({ canvas, screen, place, lang = 'en', tape = 0, drawn = null }) {
  const stage = canvas.parentElement, calm = matchMedia('(prefers-reduced-motion: reduce)').matches, inside = screen.querySelector('iframe') || screen
  let S = null, W = 1, H = 1, tall = false, view = null, stale = true // the renderer; the canvas; is it the upright machine; the camera; has the canvas the wrong size?
  let time = 40, last = 0, since = 0, due = 3, asked = 0, touched = 0, turned = -1e3, awake = true, seen = true
  let loaded = false, lit = false, warm = 0, over = false             // the tube warms up when the page is there; is the pointer in the screen?
  const on = (o, names, f, how) => names.split(' ').forEach(n => o.addEventListener(n, f, how))

  // ---- Where the machine is: as large as its place allows, whatever the window.
  let page = [4, 3], fine = 1, glass = null, bending = null // the page, in its own pixels; how many times larger it is drawn, so that it stays sharp when it bends; what bends it; does it bend here?
  /** Where one stands: in front, a little to the right and higher than the middle of the picture. */
  const standing = () => { const C = at(S.SW, [0, 0, 0]), r = tall ? [5, 7] : [11, 4.6]; return { C, eye: [C[0] + r[0], C[1] + r[1], C[2] + AWAY] } }
  function measure() {
    const r = canvas.getBoundingClientRect(), b = place.getBoundingClientRect(); W = r.width || 1; H = r.height || 1
    const box = { x: b.left - r.left, y: b.top - r.top, w: b.width || W, h: b.height || H }, up = box.w / box.h < .82
    if (S && up !== tall) return again(up); tall = up; stale = true; due = max(due, 2); if (!S) return flat(box)
    // what must be seen, on the plane of the picture: the case, the keyboard, the front of the planks
    const { C, eye } = standing(), { face, picture } = S.M.measures, [, machine, keyboard] = S.M.groups, { hull } = S.M, see = (m, p) => { const q = at(m, p), k = AWAY / (eye[2] - q[2]); return [(q[0] - eye[0]) * k + eye[0] - C[0], (q[1] - eye[1]) * k + eye[1] - C[1]] }
    const P = [[-1, 1], [1, 1], [-1, 0], [1, 0]].flatMap(([x, y]) => [see(machine, [x * face.w / 2, y * face.h, 0]), see(machine, [x * face.w / 2, y * face.h, -13])]), front = see(S.M.deck.frame, [-6, S.M.deck.y - 1.9, S.M.deck.deep / 2])
    const posts = see(S.M.deck.frame, [0, -S.M.deck.frame[13], S.M.deck.deep / 2 - 20]), xs = P.map(p => p[0]), top = max(...P.map(p => p[1])), wide = [min(...xs), max(...xs)]
    const scale = min(box.w / (wide[1] - wide[0]), box.h / (top - front[1])), cy = box.y + top * scale; let cx = box.x + box.w / 2 - (wide[0] + wide[1]) / 2 * scale
    const end = cx + see(keyboard, [.7 - hull[4], 0, hull[6] - 1])[0] * scale; if (end < 14) cx += clamp(W - 10 - cx - wide[1] * scale, 0, 14 - end) // (the keyboard is not cut when there is room on the other side)
    view = { C, eye, scale, cx, cy, low: Math.ceil(cy - min(front[1], posts[1]) * scale + 44) }; fit(picture)
  }
  /** The size of the page: that of the picture. When it bends it is drawn finer than it is shown. */
  function fit(p) {
    const w = Math.round(clamp(p.w * view.scale * ROOMY, least(tall), 1280)), sized = (el, l, k) => { el.style.width = l + 'px'; el.style.height = k + 'px' }; page = [w, Math.round(w * p.h / p.w)]
    if (bending ??= inside !== screen && bends()) {
      const dots = devicePixelRatio || 1; fine = clamp(min(2.4, sqrt(DOTS / (page[0] * page[1]))) / dots, 1, 2); glass ||= bend(inside); glass.size(...page, fine * dots, S.M.bow); inside.style.zoom = fine; sized(inside, ...page)
      screen.style.filter = 'brightness(1)' // (changes nothing to see: with it the page is bent at its own fineness first, and only then put in perspective)
    }
    sized(screen, w * fine, page[1] * fine)
  }
  /** Without WebGL 2 the page stands in a plain frame. */
  function flat(b) {
    if (!b.w) return; hang.css = ''; const m = tall ? 12 : 44, room = [b.w - m * 1.5, b.h - m * 1.5], w = tall ? room[0] : min(room[0], room[1] * 1.6), l = max(least(tall), w), h = tall ? room[1] / w * l : l / 1.6
    Object.assign(screen.style, { width: l + 'px', height: h + 'px', transform: `translate(${b.x + b.w - m / 2 - w}px,${b.y + m}px) scale(${w / l})` })
  }
  /** The other machine, when a phone is turned: everything is made again. */
  function again(up) { tall = up; const lose = S.g.getExtension('WEBGL_lose_context'); S = null; stage.classList.remove('ready'); since = 0; if (lose) { lose.loseContext(); setTimeout(() => lose.restoreContext(), 60) } }

  // ---- The camera. It looks straight ahead and its lens is shifted, so that the picture stays where it is while one moves a little around it.
  function camera() {
    const { C, scale, cx, cy } = view, d = AWAY, eye = [view.eye[0] + drift.x * 5, view.eye[1] + drift.y * 2, C[2] + d], f = scale * AWAY, k = f / d
    return { view: frame([1, 0, 0], [0, 1, 0], [0, 0, 1], eye), eye, fov: 2 * Math.atan(H / 2 / f), shift: [2 * cx / W - 1 - 2 * k * (C[0] - eye[0]) / W, 1 - 2 * cy / H - 2 * k * (C[1] - eye[1]) / H], focus: d, k }
  }
  const fill = () => (glass ? 1 : FLAT[+tall])
  /** Puts the page behind the glass, by the same matrices as the solids. */
  function hang(c) {
    const f = H / 2 / tan(c.fov / 2), w = page[0] * fine, h = page[1] * fine, p = S.M.measures.picture, rw = p.w / 2 * fill(), rh = p.h / 2 * fill(), [ox, oy] = glass ? glass.shift : [0, 0], lens = [f, 0, 0, 0, 0, -f, 0, 0, -W / 2 * (1 + c.shift[0]), -H / 2 * (1 - c.shift[1]), 0, -1, 0, 0, 0, 0]
    const m = times(times(lens, undo(c.view)), times(S.SW, [2 * rw / w, 0, 0, 0, 0, -2 * rh / h, 0, 0, 0, 0, 1, 0, -rw - ox * 2 * rw / page[0], rh + oy * 2 * rh / page[1], 0, 1])).map((v, i, m) => v / m[15])
    m[2] = m[6] = m[8] = m[9] = m[11] = m[14] = 0; m[10] = 1; const css = `matrix3d(${m.map(v => +v.toFixed(9)).join()})`; if (css !== hang.css) screen.style.transform = hang.css = css
  }

  // ---- The rough picture of the page, for the light: made in slices, soon after something happens in the page, and now and then. The light goes to it softly.
  const paper = document.createElement('canvas'), shown = document.createElement('canvas'), slice = { until: 0, still: true }; let work = null, begun = 0, parts = 0, next = 0, fade = 0, looks = [], changed = 0
  /** Look again in so many milliseconds: never two looks closer than a fifth of a second, and always the last one, when the page has settled. (With less motion nothing is drawn at rest: it has to be woken.) */
  function soon(...ms) { const now = performance.now(), all = [...looks, ...ms.map(m => now + m)].sort((a, b) => a - b); looks = all.reduce((kept, t, i) => (kept.length && t - kept.at(-1) < 200 && i < all.length - 1 ? kept : [...kept, t]), []); ask() }
  /** The same after something that may have put another page there: what was being looked at is no longer right. */
  function change(...ms) { changed = performance.now(); soon(...ms) }
  /** The two pictures are as high as the one the card keeps: with one row more it would be refused. Says whether they still hold what was seen. */
  function sheets() { const p = S.M.measures.picture, h = Math.round(512 * p.h / p.w); work = null; fade = 0; if (paper.height === h) return true; for (const c of [paper, shown]) { c.getContext('2d', { willReadFrequently: true }); c.width = 512; c.height = h } }
  /** Looks at the page, five milliseconds at a time, between the pictures; a little longer each time, for a computer so busy that it takes many. */
  function look() {
    if (!work) { work = imprint(inside, paper, ...page, slice); begun = performance.now(); parts = 0 }
    const mine = work; slice.until = performance.now() + min(16, 5 + parts++); let r; try { r = mine.next() } catch { r = { done: true } }
    if (!r.done) { setTimeout(() => { if (work === mine) look() }); return }
    work = null; next = performance.now() + 4000; if (begun >= changed) { fade = calm || warm < .05 ? 1 : 9; ask() }
  }
  function light() { // (while the camera moves the new light comes in nine steps; at rest it is given at once, and the scene goes from one picture to the other)
    if (!fade) return; if (S.resting) fade = 1; const x = shown.getContext('2d'); x.globalAlpha = 1 / fade--; x.drawImage(paper, 0, 0); x.globalAlpha = 1; S.picture(shown); due = max(due, 2)
  }

  // ---- One picture after the other, while something moves: sixty a second at most, and thirty when nobody touches anything.
  const drift = { x: 0, y: 0, tx: 0, ty: 0 }, rings = new Float32Array(32), keys = []; let ring = 0
  const used = () => over || document.activeElement === inside
  function ask() { if (!asked && awake && seen) asked = requestAnimationFrame(tick) }
  function tick(now) {
    asked = 0; if (!S || !view) return; const late = now - last, lively = warm < 1 || fade || now - touched < 1200 || keys.some(k => k.v > .01); if (late < (lively ? 10 : 27) && !stale) return ask()
    const dt = clamp(late / 1000, .001, .1), inUse = used(); last = now
    if (!since) stage.classList.add('ready'); since += dt; if (!calm) time += dt; if (!lit && since > (calm ? 0 : .7) && (loaded || since > 5)) lit = true
    if (now >= looks[0] && (!work || begun < changed)) { while (now >= looks[0]) looks.shift(); work = null; next = now } if (loaded && !fade && !work && now >= next) look(); light()
    if (lit) warm = calm ? 1 : min(1, warm + dt / 1.5)
    if (!calm) for (const k of ['x', 'y']) { const way = (inUse ? 0 : drift['t' + k]) - drift[k], go = max(abs(way) * (1 - exp(-dt * 3)), dt * .15); drift[k] = abs(way) <= go ? (inUse ? 0 : drift['t' + k]) : drift[k] + go * sign(way) } // (it comes to rest, so that the machine can be drawn once, in all its fineness)
    for (const k of keys) k.v = calm ? +k.down : mix(k.v, +k.down, 1 - exp(-dt * (k.down ? 42 : 16)))
    if (stale) { sharpen(); stale = false }
    const c = camera(), a = time * 7.3, shake = calm ? 1 : 1 + .010 * sin(a) + .008 * sin(a * 2.7 + 1) + .006 * sin(a * 6.1); hang(c); screen.style.visibility = lit ? '' : 'hidden'
    const cut = tape && lit ? smooth(1, .2, warm) * .8 : 0, glow = lit ? smooth(0, .75, warm) : 0, r = canvas.getBoundingClientRect(), all = now - turned < 400
    const more = S.draw({ ...c, tape: tape * (calm ? .8 : 1), cut, fill: fill(), glow, pulse: lit ? shake : 1, time, step: dt, live: calm ? 0 : 1, pxy: S.M.measures.picture.h * c.k, rings, lensing: .9, rows: all ? [0, H] : [-r.top - 90, innerHeight - r.top + 130], led: lit || calm || time * 3 % 1 < .5 ? 1 : .15, pressed: keys })
    pace(late - (lively ? 0 : 16)); due = more ? 2 : due - 1; if (!calm || due > 0 || !lit || work || looks.length || now < 4000) ask()
  }
  /** How fine the scene is drawn: as fine as the window at rest, less while the camera moves. When those pictures come late, still less; if that changed nothing, it gets its dots back. */
  let ratio = 1, sum = 0, count = 0, was = 0, poor = 0
  function sharpen() { const all = W * H, k = min(devicePixelRatio || 1, 2, sqrt(FINE / all)), q = min(k, sqrt(QUICK / (W * min(H, view.low)))) * ratio, [w, h, , quick, rows] = S.size; if (abs(w - W * k) > 1 || abs(h - H * k) > 1 || abs(q - quick) > .01 || rows !== min(H, view.low)) S.resize(W, H, k, q, view.low) }
  function pace(late) {
    // (at rest the scene costs little: when pictures come very late for ten seconds, it is the page that bends, and it goes flat)
    if (S.resting) { poor = glass && late > 70 && late < 1000 ? poor + 1 : max(0, poor - 2); if (poor > 140) { poor = 0; bending = false; glass.stop(); glass = null; fine = 1; for (const k of ['zoom', 'width', 'height']) inside.style[k] = ''; screen.style.filter = ''; measure() } return }
    if (late > 200 || S.baking || was < 0) return; sum += late; if (++count < 45) return; const mean = sum / count, card = S.cost.moving; sum = count = 0
    if (was && mean > was * .92) { ratio /= .8; was = -1; stale = true } else if (mean > 24 && S.size[3] > (devicePixelRatio > 1.4 ? 1.1 : .6) && !(card && card < 12)) { was = mean; ratio *= .8; stale = true } else was = 0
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
  // ---- The wheel. The browser would turn a page that is drawn finer than it is shown too slowly: here it follows the hand. Where a page ends, the one that holds it goes on, the site at last.
  const turn = { el: null, x: 0, y: 0, at: 0, last: 0, on: false }
  /** What moves this way from the element `el`: a list, the page, the page around it. Nothing: the site itself, which the browser scrolls. */
  function moves(el, dx, dy) {
    const [side, start, all, shown, d] = abs(dx) > abs(dy) ? ['X', 'scrollLeft', 'scrollWidth', 'clientWidth', dx] : ['Y', 'scrollTop', 'scrollHeight', 'clientHeight', dy]
    for (let doc = el.ownerDocument; doc !== document;) {
      const s = doc.defaultView.getComputedStyle(el), root = el === doc.scrollingElement, can = root ? s['overflow' + side] !== 'hidden' : /auto|scroll/.test(s['overflow' + side]), far = el[all] - el[shown]
      if (can && far > 1 && ((d > 0 ? el[start] < far - 1 : el[start] > 0) || (!root && s['overscrollBehavior' + side] !== 'auto'))) return el
      el = el.parentElement || doc.defaultView.frameElement; doc = el.ownerDocument
    }
  }
  function wheel(e) {
    touched = performance.now(); if (fine === 1 || !S || !view || e.defaultPrevented || e.ctrlKey) return
    const k = fine * page[0] / (S.M.measures.picture.w * view.scale), dx = e.deltaX * k, dy = e.deltaY * k, same = touched - turn.last < 160 // (one gesture stays with what it began to move)
    const el = same && turn.el?.isConnected ? turn.el : moves(e.target.nodeType === 1 ? e.target : e.target.documentElement, dx, dy); turn.last = touched; if (!el) { turn.el = null; return }
    e.preventDefault(); if (el !== turn.el) { turn.el = el; turn.x = turn.y = 0 } turn.x += dx; turn.y += dy; if (!turn.on) { turn.on = true; turn.at = touched; requestAnimationFrame(slide) }
  }
  function slide(now) {
    const k = calm ? 1 : 1 - exp(-clamp((now - turn.at) / 1000, .004, .05) * 28), step = v => (abs(v) < .6 ? v : v * k), x = step(turn.x), y = step(turn.y); turn.at = now
    try { turn.el?.scrollBy({ left: x, top: y, behavior: 'instant' }) } catch { turn.x = turn.y = 0 } turn.x -= x; turn.y -= y; turn.on = !!(turn.x || turn.y); if (turn.on) requestAnimationFrame(slide)
  }

  const up = () => keys.forEach(k => { k.down = false }), heard = new WeakSet()
  /** The pointer is over the page: when it is bent, the point one sees has to be the one that is there. */
  function point(e, win) {
    touched = performance.now(); if (!glass || !S || !view) return; let x = e.clientX, y = e.clientY
    for (let w = win; w !== inside.contentWindow; w = w.parent) { const f = w.frameElement, r = f.getBoundingClientRect(), k = r.width / f.offsetWidth || 1; x = r.left + (x + f.clientLeft) * k; y = r.top + (y + f.clientTop) * k }
    if (glass.aim(x, y)) hang(camera())
  }
  /** What happens in a page of the same origin is heard, never stopped: its keys, and what may have changed its light. */
  function listen(win) {
    try { if (!win || !win.document || heard.has(win.document)) return } catch { return } const doc = win.document; heard.add(doc)
    on(win, 'keydown', e => { press(e.code, true); soon(160, 700) }, true); on(win, 'keyup', e => press(e.code, false), true); on(win, 'blur', up); on(win, 'wheel', wheel, { passive: false })
    on(doc, 'pointerdown pointerup', e => { point(e, win); change(120, 500, 1200, 2400) }, true); on(doc, 'scroll', () => soon(200, 600), { capture: true, passive: true }); on(doc, 'pointermove', e => point(e, win), { capture: true, passive: true })
    const each = () => doc.querySelectorAll('iframe').forEach(f => listen(f.contentWindow)); each(); on(doc, 'load', e => { if (e.target.localName === 'iframe') { each(); change(80, 500, 1500, 3000) } }, true); new win.MutationObserver(each).observe(doc, { childList: true, subtree: true })
  }
  on(document, 'scroll', () => { touched = turned = performance.now(); due = max(due, 2); ask() }, { capture: true, passive: true }) // (only what is seen of the scene is drawn, all of it while the site moves)
  on(window, 'keydown', e => press(e.code, true)); on(window, 'keyup', e => press(e.code, false)); on(window, 'blur', up)

  // ---- It begins: the night, the dark machine; then the tube warms up.
  Object.assign(screen.style, { position: 'absolute', left: 0, top: 0, transformOrigin: '0 0', border: 0, visibility: 'hidden' }); canvas.style.pointerEvents = 'none'
  const arrived = () => { loaded = true; next = 0; change(500, 1500, 3000); listen(inside.contentWindow); ask() }, there = () => { try { return inside.contentDocument.readyState === 'complete' && inside.contentDocument.URL !== 'about:blank' } catch { return false } }
  if (drawn) drawn.then(arrived); else if (inside.localName !== 'iframe') arrived(); else { on(inside, 'load', arrived); if (there()) arrived() }
  { const b = place.getBoundingClientRect(); tall = b.width / b.height < .82 }
  const start = () => scene(canvas, { lang, tall }).catch(e => { console.warn(e); return null }).then(s => { S = s; stage.classList.toggle('flat', !S); measure(); if (S) { if (sheets()) S.picture(shown); next = 0; stale = true; due = 3; last = performance.now(); ask() } else screen.style.visibility = ''; return !!S })
  on(canvas, 'webglcontextlost', e => { e.preventDefault(); S = null }); on(canvas, 'webglcontextrestored', start)
  const wake = () => { last = performance.now(); ask() }, sizes = new ResizeObserver(() => { measure(); change(150, 800) }); sizes.observe(canvas); sizes.observe(place)
  new IntersectionObserver(([e]) => { seen = e.isIntersecting; wake() }).observe(canvas); on(document, 'visibilitychange', () => { if (!document.hidden) wake() })
  return { ready: start(), pause() { awake = false; cancelAnimationFrame(asked); asked = 0 }, resume() { awake = true; wake() }, get tape() { return tape }, set tape(v) { tape = clamp(+v); due = max(due, 2); wake() }, get warm() { return warm }, get cost() { return S ? S.cost : null }, get view() { return view && { ...view, page, tall, dots: S?.size, resting: !!S?.resting } } }
}
